//! Pet spar service: validates and runs spars against Postgres, posts each
//! one's `LoungeCard` in the lounge, moves the house's rug, settles the
//! challenger's play clock, stores the picks of a side and each owner's
//! style, and fans recent cards to every session through a
//! `pg_listener`-fed `watch`.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::db::Db;
use late_core::models::chat_room::ChatRoom;
use late_core::models::pet::{PetCompanion, SparStyle, Stage};
use late_core::models::pet_spar::{
    CornerOutcome, CornerPick, PetRug, PetSpar, PetSparParams, SparCorner, SparRecord, SparStake,
};
use late_core::models::user::User;
use tokio::sync::{mpsc, watch};
use tracing::{Instrument, info_span};
use uuid::Uuid;

use crate::app::chat::svc::ChatService;
use crate::app::pet::spar::state::{
    BOUT_SECS, Fighter, Opening, Phase, REST_SECS, SparReplay, WEIGH_IN_SECS, simulate,
};
use crate::app::pet::state::{Growth, fed_today};
use crate::pg_listener::{Channel, Refresh, Signal, read_until_ok};

/// Maximum recent spar cards held in the process-shared `watch` mirror.
const SPAR_LOUNGE_CARD_LIMIT: i64 = 64;

/// One decoded spar card ready for chat rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparCard {
    pub id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub challenger_id: Uuid,
    pub defender_id: Uuid,
    pub stake: SparStake,
    /// Who held the rug when it was posted, whatever it was fought for.
    pub holder_id: Option<Uuid>,
    /// The holder's defenses going into a `Title` spar; zero for the rest.
    pub holder_defenses: i32,
    pub replay: SparReplay,
    /// Who stands in which corner, first pick first.
    pub corners: Vec<CornerPick>,
    /// When its clock started: when it was posted, and in a session playing
    /// it again, when that began less the weigh-in.
    pub created: DateTime<Utc>,
}

impl SparCard {
    /// Who holds the rug as this card shows it in `phase`: its holder going
    /// in, and once settled, whoever it left holding it.
    pub fn holder_in(&self, phase: Phase) -> Option<Uuid> {
        let winner = match phase {
            Phase::WeighIn { .. } | Phase::Live { .. } => return self.holder_id,
            Phase::Settled => self.replay.finish.winner(),
        };
        match (self.stake, winner) {
            (SparStake::Claim, Some(corner)) => Some(self.replay.fighter(corner).user_id),
            (SparStake::Title, Some(SparCorner::Challenger)) => Some(self.challenger_id),
            (SparStake::Friendly, Some(_) | None)
            | (SparStake::Claim, None)
            | (SparStake::Title, Some(SparCorner::Defender) | None) => self.holder_id,
        }
    }

    /// The names standing in `corner`, first pick first.
    pub fn corner_names(&self, corner: SparCorner) -> Vec<&str> {
        self.corners
            .iter()
            .filter(|pick| pick.corner == corner)
            .map(|pick| pick.username.as_str())
            .collect()
    }

    /// The corner `user_id` stands in, if they picked one.
    pub fn corner_of(&self, user_id: Uuid) -> Option<SparCorner> {
        self.corners
            .iter()
            .find(|pick| pick.user_id == user_id)
            .map(|pick| pick.corner)
    }
}

/// Process-shared map of recent spar cards keyed by chat message id.
pub type SparCards = Arc<HashMap<Uuid, SparCard>>;

/// Who a `/spar` is aimed at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SparTarget {
    /// `/spar @user`.
    User(String),
    /// A bare `/spar`: whoever holds the rug.
    RugHolder,
}

/// Outcome of a `/spar` request sent back to the caller's session.
#[derive(Debug, Clone)]
pub(crate) enum SparStartOutcome {
    Started {
        card: Box<SparCard>,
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
    /// A bout is still playing: the seconds until the rug is free.
    RugBusy(i64),
    /// The challenger's pet rests after the last spar they started: the
    /// seconds left.
    Resting(i64),
    /// The challenger may not post in the lounge, where every card goes.
    LoungeClosed,
    /// A bare `/spar` while nobody holds the rug.
    RugVacant,
    /// A bare `/spar` from the holder: their defenses so far.
    YouHoldRug(i32),
}

impl SparRefusal {
    pub(crate) fn message(&self) -> String {
        match self {
            SparRefusal::SelfSpar => "Your pet cannot spar with itself!".to_string(),
            SparRefusal::UserNotFound(name) => format!("No member named @{name} found."),
            SparRefusal::OwnAway => {
                "Your pet is put away: /pet out brings it back to spar.".to_string()
            }
            SparRefusal::OwnEgg => "Your egg can't spar yet: hatch it first (press p)!".to_string(),
            SparRefusal::TargetAway(name) => format!("@{name}'s pet is put away right now."),
            SparRefusal::TargetEgg(name) => format!("@{name}'s pet is still an egg!"),
            SparRefusal::RugBusy(secs) => {
                format!("A bout is on in #lounge: the rug is free in {secs}s.")
            }
            SparRefusal::Resting(secs) => {
                format!(
                    "Your pet is resting: it can spar again in {}.",
                    rest_label(*secs)
                )
            }
            SparRefusal::LoungeClosed => {
                "Bouts are held in #lounge, and you can't post there.".to_string()
            }
            SparRefusal::RugVacant => {
                "Nobody holds the rug: /spar @user, and the winner takes it.".to_string()
            }
            SparRefusal::YouHoldRug(defenses) => format!(
                "Your pet holds the rug ({}). /spar @user is a friendly.",
                defenses_label(*defenses)
            ),
        }
    }
}

/// `2h 14m`, `14m`, `under a minute`.
fn rest_label(secs: i64) -> String {
    match (secs / 3600, secs % 3600 / 60) {
        (0, 0) => "under a minute".to_string(),
        (0, mins) => format!("{mins}m"),
        (hours, mins) => format!("{hours}h {mins}m"),
    }
}

/// `no defenses`, `1 defense`, `N defenses`.
pub(crate) fn defenses_label(defenses: i32) -> String {
    match defenses {
        0 => "no defenses yet".to_string(),
        1 => "1 defense".to_string(),
        n => format!("{n} defenses"),
    }
}

/// How a `/spar` settled, for the counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparStartLabel {
    Friendly,
    Claim,
    Title,
    Refused,
    Failed,
}

/// How a corner pick settled, for the counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparCornerLabel {
    Picked,
    Refused,
    Failed,
}

/// Outcome of a viewer picking a side on a spar's card.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SparCornerResult {
    Settled {
        corner: SparCorner,
        outcome: CornerOutcome,
    },
    Failed,
}

/// What a session shows of its owner's spars outside a card: the lifetime
/// record and the style the pet fights in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SparSheet {
    pub(crate) record: SparRecord,
    pub(crate) style: SparStyle,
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
        let spar_ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut corners: HashMap<Uuid, Vec<CornerPick>> = HashMap::new();
        for pick in PetSpar::corners(&client, &spar_ids).await? {
            corners.entry(pick.spar_id).or_default().push(pick);
        }
        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            let picks = corners.remove(&row.id).unwrap_or_default();
            match decode_card(row, picks) {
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

    /// Start a spar between `challenger_id`'s pet and `target`'s, posting
    /// one `LoungeCard` in the lounge. Every way it settles is counted and,
    /// when it failed, logged here. The bout is rolled from a seed made
    /// here and stamped with this replica's clock.
    pub(crate) fn start_spar_task(
        &self,
        challenger_id: Uuid,
        challenger_username: String,
        target: SparTarget,
        reply: mpsc::UnboundedSender<SparStartOutcome>,
    ) {
        let svc = self.clone();
        let span = info_span!(
            "pet.spar.start_task",
            challenger_id = %challenger_id,
            target = ?target
        );
        tokio::spawn(
            async move {
                let seed = {
                    let raw = Uuid::now_v7().as_u128();
                    (raw as u64) ^ ((raw >> 64) as u64)
                };
                let outcome = match svc
                    .start_spar(
                        challenger_id,
                        &challenger_username,
                        target,
                        Utc::now(),
                        seed,
                    )
                    .await
                {
                    Ok(outcome) => outcome,
                    Err(err) => {
                        tracing::error!(error = ?err, "failed to start pet spar");
                        SparStartOutcome::Failed
                    }
                };
                crate::metrics::record_pet_spar(match &outcome {
                    SparStartOutcome::Started { card, .. } => match card.stake {
                        SparStake::Friendly => SparStartLabel::Friendly,
                        SparStake::Claim => SparStartLabel::Claim,
                        SparStake::Title => SparStartLabel::Title,
                    },
                    SparStartOutcome::Refused(_) => SparStartLabel::Refused,
                    SparStartOutcome::Failed => SparStartLabel::Failed,
                });
                let _ = reply.send(outcome);
            }
            .instrument(span),
        );
    }

    pub(crate) async fn start_spar(
        &self,
        challenger_id: Uuid,
        challenger_username: &str,
        target: SparTarget,
        now: DateTime<Utc>,
        seed: u64,
    ) -> Result<SparStartOutcome> {
        let (Some(db), Some(chat)) = (&self.db, &self.chat) else {
            return Ok(SparStartOutcome::Failed);
        };
        let refused = |refusal| Ok(SparStartOutcome::Refused(refusal));
        let today = now.date_naive();
        let client = db.get().await?;

        // One bout at a time, and none before the last has shown how it
        // ended.
        if let Some(last) = PetSpar::latest(&client).await? {
            let elapsed = (now - last).num_seconds();
            if elapsed < BOUT_SECS {
                return refused(SparRefusal::RugBusy((BOUT_SECS - elapsed).max(1)));
            }
        }

        let Some(mine) = PetCompanion::find_out(&**client, challenger_id).await? else {
            return refused(SparRefusal::OwnAway);
        };
        if mine.stage() == Stage::Egg {
            return refused(SparRefusal::OwnEgg);
        }

        // The rug is held only by a pet that can be met on it: one whose
        // holder put it away or reset it to an egg is free again. No bout
        // is playing, so the row stands as the house has seen it.
        let standing = match PetRug::find(&**client).await? {
            Some(rug) => rug.standing_at(now),
            None => None,
        };
        let rug = match standing {
            Some(rug) => match PetCompanion::find_out(&**client, rug.holder_id).await? {
                Some(pet) if pet.stage() != Stage::Egg => Some(rug),
                Some(_) | None => None,
            },
            None => None,
        };

        let target = match target {
            SparTarget::RugHolder => match &rug {
                None => return refused(SparRefusal::RugVacant),
                Some(rug) if rug.holder_id == challenger_id => {
                    return refused(SparRefusal::YouHoldRug(rug.defenses));
                }
                Some(rug) => User::get(&client, rug.holder_id)
                    .await?
                    .context("the rug's holder has no user row")?,
            },
            SparTarget::User(name) => {
                let name = name.trim().trim_start_matches('@');
                match User::find_by_username(&client, name).await? {
                    Some(user) => user,
                    None => return refused(SparRefusal::UserNotFound(name.to_string())),
                }
            }
        };
        if target.id == challenger_id {
            return refused(SparRefusal::SelfSpar);
        }

        let Some(theirs) = PetCompanion::find_out(&**client, target.id).await? else {
            return refused(SparRefusal::TargetAway(target.username.clone()));
        };
        if theirs.stage() == Stage::Egg {
            return refused(SparRefusal::TargetEgg(target.username.clone()));
        }

        // The rug is on the line only when its holder is the one challenged.
        let (stake, holder_defenses) = match &rug {
            None => (SparStake::Claim, 0),
            Some(rug) if rug.holder_id == target.id => (SparStake::Title, rug.defenses),
            Some(_) => (SparStake::Friendly, 0),
        };
        let opening = match stake {
            SparStake::Title => Opening::HoldersRug,
            SparStake::Friendly | SparStake::Claim => Opening::Center,
        };

        // A pet rests after a spar its owner started.
        if let Some(last) = PetSpar::last_started_by(&client, challenger_id).await? {
            let elapsed = (now - last).num_seconds();
            if elapsed < REST_SECS {
                return refused(SparRefusal::Resting(REST_SECS - elapsed));
            }
        }

        let lounge = ChatRoom::find_lounge(&client)
            .await?
            .context("no lounge to post a pet spar in")?;

        let my_fed = fed_today(
            PetCompanion::last_fed(&**client, challenger_id).await?,
            today,
        );
        let their_fed = fed_today(PetCompanion::last_fed(&**client, target.id).await?, today);
        drop(client);

        let challenger = Fighter {
            user_id: challenger_id,
            username: challenger_username.to_string(),
            name: pet_display_name(&mine),
            species: mine.species(),
            form: mine.form(),
            treat: my_fed,
            bond_days: mine.bond_days,
            style: mine.spar_style(),
        };
        let defender = Fighter {
            user_id: target.id,
            username: target.username.clone(),
            name: pet_display_name(&theirs),
            species: theirs.species(),
            form: theirs.form(),
            treat: their_fed,
            bond_days: theirs.bond_days,
            style: theirs.spar_style(),
        };

        let replay = simulate(seed, challenger, defender, opening);
        let winner_id = replay
            .finish
            .winner()
            .map(|corner| replay.fighter(corner).user_id);

        // The card's message first, so the spar links to it. Its text is
        // what a client that draws no card shows: who meets whom, never how
        // it ends, since the card has not shown that yet.
        let fallback_line = fallback_line(stake, &replay);
        let message = match chat
            .send_house_card_to_room(lounge.id, challenger_id, fallback_line)
            .await
        {
            Ok(Some(msg)) => msg,
            Ok(None) => return Ok(SparStartOutcome::Failed),
            Err(crate::app::chat::svc::SendError::Refused(_)) => {
                return refused(SparRefusal::LoungeClosed);
            }
            Err(crate::app::chat::svc::SendError::Failed(err)) => return Err(err),
        };

        let replay_json = serde_json::to_value(&replay).context("encoding spar replay")?;

        let mut client = db.get().await?;
        let tx = client.transaction().await?;
        let spar = PetSpar::create(
            &tx,
            PetSparParams {
                room_id: lounge.id,
                message_id: message.id,
                challenger_id,
                defender_id: target.id,
                winner_id,
                replay: &replay_json,
                stake,
                holder_id: rug.map(|rug| rug.holder_id),
                holder_defenses,
                created: now,
            },
        )
        .await?;

        // The rug moves now and is shown moving when the card has played.
        let moved_at = now + chrono::Duration::seconds(replay.settles_after());
        match (stake, replay.finish.winner()) {
            (SparStake::Friendly, Some(_) | None) | (SparStake::Claim, None) => {}
            (SparStake::Claim, Some(corner)) => {
                PetRug::crown(&tx, replay.fighter(corner).user_id, moved_at).await?;
            }
            (SparStake::Title, Some(SparCorner::Challenger)) => {
                PetRug::crown(&tx, challenger_id, moved_at).await?;
            }
            (SparStake::Title, Some(SparCorner::Defender) | None) => {
                PetRug::defended(&tx, target.id, moved_at).await?;
            }
        }

        // A spar counts as play for the challenger's pet: it settles
        // restlessness and bonds once a day.
        let mut settled_restless = false;
        let row = PetCompanion::lock(&*tx, challenger_id).await?;
        if row.enabled {
            let mut growth = Growth::from_row(&row);
            settled_restless = growth.unplayed_days().is_some();
            growth.play(today);
            growth.bond(today);
            PetCompanion::store(&*tx, growth.to_write(challenger_id)).await?;
            PetCompanion::notify_changed(&*tx, challenger_id).await?;
        }
        tx.commit().await?;

        // The insert's notify reaches every replica, this one included; the
        // read here only shows the caller its card a moment sooner, so a
        // failure is logged and the stored spar still stands.
        if let Err(err) = self.refresh_cards().await {
            tracing::warn!(error = ?err, "pet spar stored, its card will show on the next refresh");
        }

        let card = SparCard {
            id: spar.id,
            room_id: spar.room_id,
            message_id: spar.message_id,
            challenger_id: spar.challenger_id,
            defender_id: spar.defender_id,
            stake: spar.stake,
            holder_id: spar.holder_id,
            holder_defenses: spar.holder_defenses,
            replay,
            corners: Vec::new(),
            created: spar.created,
        };
        Ok(SparStartOutcome::Started {
            card: Box::new(card),
            settled_restless,
        })
    }

    /// Stand `viewer_id` in `corner` of `spar_id`. Counted and, when it
    /// failed, logged here.
    pub(crate) fn pick_corner_task(
        &self,
        spar_id: Uuid,
        viewer_id: Uuid,
        corner: SparCorner,
        reply: mpsc::UnboundedSender<SparCornerResult>,
    ) {
        let svc = self.clone();
        let span =
            info_span!("pet.spar.pick_corner_task", spar_id = %spar_id, viewer_id = %viewer_id);
        tokio::spawn(
            async move {
                let (result, label) = match svc.pick_corner(spar_id, viewer_id, corner).await {
                    Ok(outcome) => (
                        SparCornerResult::Settled { corner, outcome },
                        match outcome {
                            CornerOutcome::Picked => SparCornerLabel::Picked,
                            CornerOutcome::AlreadyPicked(_)
                            | CornerOutcome::Closed
                            | CornerOutcome::OwnSpar
                            | CornerOutcome::NotFound => SparCornerLabel::Refused,
                        },
                    ),
                    Err(err) => {
                        tracing::error!(error = ?err, "failed to pick a pet spar corner");
                        (SparCornerResult::Failed, SparCornerLabel::Failed)
                    }
                };
                crate::metrics::record_pet_spar_corner(label);
                let _ = reply.send(result);
            }
            .instrument(span),
        );
    }

    async fn pick_corner(
        &self,
        spar_id: Uuid,
        viewer_id: Uuid,
        corner: SparCorner,
    ) -> Result<CornerOutcome> {
        let Some(db) = &self.db else {
            return Ok(CornerOutcome::NotFound);
        };
        let client = db.get().await?;
        PetSpar::pick_corner(&client, spar_id, viewer_id, corner, WEIGH_IN_SECS).await
    }

    /// Load `user_id`'s spar sheet (for the care box). A failure is logged
    /// here and answers nothing: the session keeps the sheet it has.
    pub(crate) fn sheet_task(&self, user_id: Uuid, reply: mpsc::UnboundedSender<SparSheet>) {
        let svc = self.clone();
        tokio::spawn(async move {
            match svc.sheet(user_id).await {
                Ok(Some(sheet)) => {
                    let _ = reply.send(sheet);
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::error!(error = ?err, user_id = %user_id, "failed to load pet spar sheet");
                }
            }
        });
    }

    async fn sheet(&self, user_id: Uuid) -> Result<Option<SparSheet>> {
        let Some(db) = &self.db else {
            return Ok(None);
        };
        let client = db.get().await?;
        let pet = PetCompanion::ensure(&client, user_id).await?;
        let record = PetSpar::record_for_user(&client, user_id).await?;
        Ok(Some(SparSheet {
            record,
            style: pet.spar_style(),
        }))
    }

    /// Store `user_id`'s pick of a style, then answer with the sheet as it
    /// stands. Counted and, when it failed, logged here.
    pub(crate) fn set_style_task(
        &self,
        user_id: Uuid,
        style: SparStyle,
        reply: mpsc::UnboundedSender<SparSheet>,
    ) {
        let svc = self.clone();
        tokio::spawn(async move {
            match svc.set_style(user_id, style).await {
                Ok(Some(sheet)) => {
                    crate::metrics::record_pet_spar_style(style);
                    let _ = reply.send(sheet);
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::error!(error = ?err, user_id = %user_id, "failed to set pet spar style");
                }
            }
        });
    }

    async fn set_style(&self, user_id: Uuid, style: SparStyle) -> Result<Option<SparSheet>> {
        let Some(db) = &self.db else {
            return Ok(None);
        };
        let client = db.get().await?;
        PetCompanion::set_spar_style(&**client, user_id, style).await?;
        drop(client);
        self.sheet(user_id).await
    }
}

/// The text of a spar's chat message: who meets whom and for what.
fn fallback_line(stake: SparStake, replay: &SparReplay) -> String {
    let a = &replay.challenger;
    let d = &replay.defender;
    match stake {
        SparStake::Friendly => format!(
            "⚔ pet spar: {} ({}) meets {} ({}) on the rug",
            a.name, a.username, d.name, d.username
        ),
        SparStake::Claim => format!(
            "⚔ rug bout: {} ({}) and {} ({}) push for a free rug",
            a.name, a.username, d.name, d.username
        ),
        SparStake::Title => format!(
            "⚔ rug bout: {} ({}) challenges {} ({}) for the rug",
            a.name, a.username, d.name, d.username
        ),
    }
}

fn decode_card(row: PetSpar, corners: Vec<CornerPick>) -> Result<SparCard> {
    let replay: SparReplay =
        serde_json::from_value(row.replay).context("decoding pet spar replay json")?;
    Ok(SparCard {
        id: row.id,
        room_id: row.room_id,
        message_id: row.message_id,
        challenger_id: row.challenger_id,
        defender_id: row.defender_id,
        stake: row.stake,
        holder_id: row.holder_id,
        holder_defenses: row.holder_defenses,
        replay,
        corners,
        created: row.created,
    })
}

fn pet_display_name(row: &PetCompanion) -> String {
    match row.name.as_deref() {
        Some(name) if !name.trim().is_empty() => name.trim().to_string(),
        _ => row.species().as_str().to_string(),
    }
}

#[cfg(test)]
#[path = "svc_test.rs"]
mod svc_test;
