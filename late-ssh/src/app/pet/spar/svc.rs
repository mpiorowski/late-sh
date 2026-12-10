//! Pet spar service: validates and runs spars against Postgres, posts the
//! `#lounge` / room `LoungeCard`, settles the daily +50 chip reward and play
//! clock, handles spectator cheers, and fans recent cards to every session
//! through a `pg_listener`-fed `watch`.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, Utc};
use late_core::db::Db;
use late_core::models::chips::{ChipMove, UserChips};
use late_core::models::pet::{PetCompanion, Stage};
use late_core::models::pet_spar::{CheerOutcome, PetSpar, SparRecord};
use late_core::models::user::User;
use tokio::sync::{mpsc, watch};
use tracing::{Instrument, info_span};
use uuid::Uuid;

use crate::app::chat::svc::ChatService;
use crate::app::pet::spar::state::{
    Corner, Fighter, ROOM_COOLDOWN_SECS, SPAR_CHIP_BONUS, SparReplay, simulate,
};
use crate::app::pet::state::{Growth, fed_today};
use crate::pg_listener::{Channel, Refresh, Signal, read_until_ok};

/// Maximum recent spar cards held in the process-shared `watch` mirror.
const SPAR_LOUNGE_CARD_LIMIT: i64 = 64;

/// One decoded spar card ready for chat rendering and replay modals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparCard {
    pub id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub challenger_id: Uuid,
    pub defender_id: Uuid,
    pub winner_id: Option<Uuid>,
    pub replay: SparReplay,
    pub cheers: i32,
    pub created: DateTime<Utc>,
}

/// Process-shared map of recent spar cards keyed by chat message id.
pub type SparCards = Arc<HashMap<Uuid, SparCard>>;

/// Outcome of a `/spar @user` request sent back to the caller's session.
#[derive(Debug, Clone)]
pub(crate) enum SparStartOutcome {
    Started {
        card: Box<SparCard>,
        paid_chips: bool,
        settled_restless: bool,
    },
    Refused(SparRefusal),
    Failed,
}

/// Why a spar could not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SparRefusal {
    SelfSpar,
    UserNotFound(String),
    OwnAway,
    OwnEgg,
    TargetAway(String),
    TargetEgg(String),
    RoomCooldown(i64),
    RoomReadOnly,
}

impl SparRefusal {
    pub(crate) fn message(&self) -> String {
        match self {
            SparRefusal::SelfSpar => "Your pet cannot spar with itself!".to_string(),
            SparRefusal::UserNotFound(name) => format!("No member named @{name} found."),
            SparRefusal::OwnAway => {
                "Your pet is put away: /pet out brings it back to spar.".to_string()
            }
            SparRefusal::OwnEgg => {
                "Your egg can't spar yet — hatch it first (press p)!".to_string()
            }
            SparRefusal::TargetAway(name) => format!("@{name}'s pet is put away right now."),
            SparRefusal::TargetEgg(name) => format!("@{name}'s pet is still an egg!"),
            SparRefusal::RoomCooldown(secs) => {
                format!("Pets are catching their breath here ({secs}s cooldown).")
            }
            SparRefusal::RoomReadOnly => "Pets can't spar in this room.".to_string(),
        }
    }
}

/// Outcome of a spectator cheering a spar from its modal.
#[derive(Debug, Clone)]
pub(crate) enum SparCheerResult {
    Cheered { spar_id: Uuid, cheers: i32 },
    AlreadyCheered { spar_id: Uuid, cheers: i32 },
    NotFound,
    Failed,
}

#[derive(Clone)]
pub struct SparService {
    db: Option<Db>,
    chat: Option<ChatService>,
    cards_tx: Arc<watch::Sender<SparCards>>,
    cards_rx: watch::Receiver<SparCards>,
}

impl SparService {
    pub const CHANNELS: &'static [Channel] = &[Channel::PetSparsChanged];

    pub fn new(db: Db, chat: ChatService) -> Self {
        let (cards_tx, cards_rx) = watch::channel(SparCards::default());
        Self {
            db: Some(db),
            chat: Some(chat),
            cards_tx: Arc::new(cards_tx),
            cards_rx,
        }
    }

    pub fn disabled() -> Self {
        let (cards_tx, cards_rx) = watch::channel(SparCards::default());
        Self {
            db: None,
            chat: None,
            cards_tx: Arc::new(cards_tx),
            cards_rx,
        }
    }

    pub fn subscribe_cards(&self) -> watch::Receiver<SparCards> {
        self.cards_rx.clone()
    }

    pub fn start_notify_worker(
        &self,
        mut signals: mpsc::UnboundedReceiver<Signal>,
    ) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            while let Some(signal) = signals.recv().await {
                match signal {
                    Signal::Resync | Signal::Notify { .. } => {
                        read_until_ok(Refresh::PetSpars, || service.refresh_cards()).await;
                    }
                }
            }
        })
    }

    pub async fn refresh_cards(&self) -> Result<()> {
        let Some(db) = &self.db else {
            return Ok(());
        };
        let client = db.get().await?;
        let rows = PetSpar::recent(&client, SPAR_LOUNGE_CARD_LIMIT).await?;
        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            match decode_card(row) {
                Ok(card) => {
                    map.insert(card.message_id, card);
                }
                Err(err) => {
                    tracing::warn!(error = ?err, "skipping unreadable pet spar replay");
                }
            }
        }
        let next = Arc::new(map);
        if *self.cards_tx.borrow() != next {
            let _ = self.cards_tx.send(next);
        }
        Ok(())
    }

    /// Start a cozy spar in `room_id` between `challenger_id`'s pet and
    /// `target_username`'s pet, posting one `LoungeCard` in `room_id`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_spar_task(
        &self,
        room_id: Uuid,
        challenger_id: Uuid,
        challenger_username: String,
        target_username: String,
        challenger_tipsy: bool,
        defender_tipsy: bool,
        reply: mpsc::UnboundedSender<SparStartOutcome>,
    ) {
        let svc = self.clone();
        let span = info_span!(
            "pet.spar.start_task",
            room_id = %room_id,
            challenger_id = %challenger_id,
            target = %target_username
        );
        tokio::spawn(
            async move {
                let outcome = match svc
                    .start_spar(
                        room_id,
                        challenger_id,
                        &challenger_username,
                        &target_username,
                        challenger_tipsy,
                        defender_tipsy,
                        Utc::now().date_naive(),
                    )
                    .await
                {
                    Ok(outcome) => outcome,
                    Err(err) => {
                        tracing::error!(error = ?err, "failed to start pet spar");
                        SparStartOutcome::Failed
                    }
                };
                let _ = reply.send(outcome);
            }
            .instrument(span),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn start_spar(
        &self,
        room_id: Uuid,
        challenger_id: Uuid,
        challenger_username: &str,
        target_username: &str,
        challenger_tipsy: bool,
        defender_tipsy: bool,
        today: NaiveDate,
    ) -> Result<SparStartOutcome> {
        let (Some(db), Some(chat)) = (&self.db, &self.chat) else {
            return Ok(SparStartOutcome::Failed);
        };
        let target_clean = target_username.trim().trim_start_matches('@');
        if target_clean.is_empty() {
            return Ok(SparStartOutcome::Refused(SparRefusal::UserNotFound(
                String::new(),
            )));
        }

        let client = db.get().await?;
        let Some(target) = User::find_by_username(&client, target_clean).await? else {
            return Ok(SparStartOutcome::Refused(SparRefusal::UserNotFound(
                target_clean.to_string(),
            )));
        };
        if target.id == challenger_id {
            return Ok(SparStartOutcome::Refused(SparRefusal::SelfSpar));
        }

        // Room cooldown keeps `#lounge` crisp and prevents spam.
        if let Some(last) = PetSpar::last_in_room(&client, room_id).await? {
            let elapsed = (Utc::now() - last).num_seconds();
            if elapsed < ROOM_COOLDOWN_SECS {
                return Ok(SparStartOutcome::Refused(SparRefusal::RoomCooldown(
                    (ROOM_COOLDOWN_SECS - elapsed).max(1),
                )));
            }
        }

        let Some(mine) = PetCompanion::find_out(&**client, challenger_id).await? else {
            return Ok(SparStartOutcome::Refused(SparRefusal::OwnAway));
        };
        if mine.stage() == Stage::Egg {
            return Ok(SparStartOutcome::Refused(SparRefusal::OwnEgg));
        }
        let Some(theirs) = PetCompanion::find_out(&**client, target.id).await? else {
            return Ok(SparStartOutcome::Refused(SparRefusal::TargetAway(
                target.username.clone(),
            )));
        };
        if theirs.stage() == Stage::Egg {
            return Ok(SparStartOutcome::Refused(SparRefusal::TargetEgg(
                target.username.clone(),
            )));
        }

        let my_fed = fed_today(
            PetCompanion::last_fed(&**client, challenger_id).await?,
            today,
        );
        let their_fed = fed_today(PetCompanion::last_fed(&**client, target.id).await?, today);

        let fighter_a = Fighter {
            user_id: challenger_id,
            username: challenger_username.to_string(),
            name: pet_display_name(&mine),
            species: mine.species(),
            form: mine.form(),
            treat: my_fed,
            tricks: mine.tricks(),
            bond_days: mine.bond_days,
            tipsy: challenger_tipsy,
        };
        let fighter_b = Fighter {
            user_id: target.id,
            username: target.username.clone(),
            name: pet_display_name(&theirs),
            species: theirs.species(),
            form: theirs.form(),
            treat: their_fed,
            tricks: theirs.tricks(),
            bond_days: theirs.bond_days,
            tipsy: defender_tipsy,
        };

        let seed = {
            let raw = Uuid::now_v7().as_u128();
            (raw as u64) ^ ((raw >> 64) as u64)
        };
        let mut replay = simulate(seed, fighter_a, fighter_b);
        let winner_id = match replay.winner {
            Some(Corner::Challenger) => Some(challenger_id),
            Some(Corner::Defender) => Some(target.id),
            None => None,
        };

        // Compute the new rug streak if there is a winner.
        if let Some(win_id) = winner_id {
            let prev = PetSpar::room_rug_streak(&client, room_id, today).await?;
            replay.rug_streak = match prev {
                Some(streak) if streak.winner_id == win_id => streak.wins + 1,
                _ => 1,
            };
        }

        // Check first-spar-of-day before inserting the spar row.
        let already_fought_today = PetSpar::fought_on_day(&client, challenger_id, today).await?;
        drop(client);

        // Post the house card message first so the spar links to it cleanly.
        let fallback_line = format!("⚔ pet spar: {}", replay.summary);
        let message = match chat
            .send_house_card_to_room(room_id, challenger_id, fallback_line)
            .await
        {
            Ok(Some(msg)) => msg,
            Ok(None) => return Ok(SparStartOutcome::Failed),
            Err(crate::app::chat::svc::SendError::Refused(_)) => {
                return Ok(SparStartOutcome::Refused(SparRefusal::RoomReadOnly));
            }
            Err(crate::app::chat::svc::SendError::Failed(err)) => return Err(err),
        };

        let replay_json = serde_json::to_value(&replay).context("encoding spar replay")?;

        let mut client = db.get().await?;
        let tx = client.transaction().await?;
        let spar = PetSpar::create(
            &tx,
            room_id,
            message.id,
            challenger_id,
            target.id,
            winner_id,
            &replay_json,
        )
        .await?;

        // A spar counts as play for the challenger's pet (settles restlessness,
        // bonds once a day) and pays +50 chips on the first spar of the UTC day.
        let mut paid_chips = false;
        let mut settled_restless = false;
        if let Ok(row) = PetCompanion::lock(&*tx, challenger_id).await
            && row.enabled
        {
            let mut growth = Growth::from_row(&row);
            settled_restless = growth.unplayed_days().is_some();
            growth.play(today);
            growth.bond(today);
            PetCompanion::store(&*tx, growth.to_write(challenger_id)).await?;
            PetCompanion::notify_changed(&*tx, challenger_id).await?;
        }
        if !already_fought_today {
            UserChips::apply(
                &*tx,
                challenger_id,
                ChipMove::PetSpar,
                SPAR_CHIP_BONUS,
                &today.to_string(),
            )
            .await
            .context("crediting daily pet spar chips")?;
            paid_chips = true;
        }
        tx.commit().await?;

        // Refresh our local watch immediately so the caller sees the card right away.
        let _ = self.refresh_cards().await;

        let card = SparCard {
            id: spar.id,
            room_id: spar.room_id,
            message_id: spar.message_id,
            challenger_id: spar.challenger_id,
            defender_id: spar.defender_id,
            winner_id: spar.winner_id,
            replay,
            cheers: spar.cheers,
            created: spar.created,
        };
        Ok(SparStartOutcome::Started {
            card: Box::new(card),
            paid_chips,
            settled_restless,
        })
    }

    pub(crate) fn cheer_task(
        &self,
        spar_id: Uuid,
        viewer_id: Uuid,
        reply: mpsc::UnboundedSender<SparCheerResult>,
    ) {
        let svc = self.clone();
        tokio::spawn(async move {
            let result = match svc.cheer(spar_id, viewer_id).await {
                Ok(CheerOutcome::Cheered(cheers)) => SparCheerResult::Cheered { spar_id, cheers },
                Ok(CheerOutcome::AlreadyCheered(cheers)) => {
                    SparCheerResult::AlreadyCheered { spar_id, cheers }
                }
                Ok(CheerOutcome::NotFound) => SparCheerResult::NotFound,
                Err(err) => {
                    tracing::error!(error = ?err, "failed to cheer pet spar");
                    SparCheerResult::Failed
                }
            };
            let _ = reply.send(result);
        });
    }

    async fn cheer(&self, spar_id: Uuid, viewer_id: Uuid) -> Result<CheerOutcome> {
        let Some(db) = &self.db else {
            return Ok(CheerOutcome::NotFound);
        };
        let client = db.get().await?;
        let outcome = PetSpar::cheer(&client, spar_id, viewer_id).await?;
        if matches!(outcome, CheerOutcome::Cheered(_)) {
            let _ = self.refresh_cards().await;
        }
        Ok(outcome)
    }

    /// Load lifetime spar record for one owner's pet (for the Care Modal).
    pub(crate) fn record_task(&self, user_id: Uuid, reply: mpsc::UnboundedSender<SparRecord>) {
        let Some(db) = self.db.clone() else {
            return;
        };
        tokio::spawn(async move {
            if let Ok(client) = db.get().await
                && let Ok(record) = PetSpar::record_for_user(&client, user_id).await
            {
                let _ = reply.send(record);
            }
        });
    }
}

fn decode_card(row: PetSpar) -> Result<SparCard> {
    let replay: SparReplay =
        serde_json::from_value(row.replay).context("decoding pet spar replay json")?;
    Ok(SparCard {
        id: row.id,
        room_id: row.room_id,
        message_id: row.message_id,
        challenger_id: row.challenger_id,
        defender_id: row.defender_id,
        winner_id: row.winner_id,
        replay,
        cheers: row.cheers,
        created: row.created,
    })
}

fn pet_display_name(row: &PetCompanion) -> String {
    match row.name.as_deref() {
        Some(name) if !name.trim().is_empty() => name.trim().to_string(),
        _ => row.species().as_str().to_string(),
    }
}
