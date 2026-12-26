//! Pet spar service: validates and posts spars against Postgres, each one's
//! `LoungeCard` in the lounge, rolls each at its bell with the corners as
//! they stand and moves the house's rug, settles the starter's play clock,
//! takes a challenger's stake on a shot at the rug, stores the picks of a
//! side with their stakes and pays every stake once the card has played,
//! and fans recent cards to every session through a `pg_listener`-fed
//! `watch`.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::db::{Db, PooledTransaction};
use late_core::models::chips::{ChipMove, UserChips};
use late_core::models::pet::{PetCompanion, Stage};
use late_core::models::pet_spar::{
    CornerOutcome, CornerPick, PetRug, PetSpar, PetSparParams, PetSparRoll, SparCorner, SparRecord,
    SparStake,
};
use late_core::models::user::User;
use tokio::sync::{mpsc, watch};
use tracing::{Instrument, info_span};
use uuid::Uuid;

use crate::app::chat::svc::{ChatService, SendError, Wording};
use crate::app::common::primitives::thousands;
use crate::app::pet::spar::state::{
    BOUT_SECS, Bill, Bout, Crowd, Fighter, LONGEST_BOUT_SECS, Opening, PAYOUT_TIMES, REST_SECS,
    STAKE_CHIPS, Scene, Stance, TitlePay, WEIGH_IN_SECS, pays, simulate, title_pays,
};
use crate::app::pet::state::{Growth, fed_today};
use crate::app::pet::svc::{Did, PetCommand, PetService};
use crate::pg_listener::{Channel, Refresh, Signal, read_until_ok};

/// Maximum recent spar cards held in the process-shared `watch` mirror.
const SPAR_LOUNGE_CARD_LIMIT: i64 = 64;
/// How long a chore that failed (a bell, a payout) waits before it is tried
/// again.
const CHORE_RETRY: std::time::Duration = std::time::Duration::from_secs(5);

/// One decoded spar card ready for chat rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparCard {
    pub id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub stake: SparStake,
    /// Who held the rug when it was posted, whatever it was fought for.
    pub holder_id: Option<Uuid>,
    /// The holder's defenses going into a `Title` spar; zero for the rest.
    pub holder_defenses: i32,
    /// What a shot at the holder's rug cost its challenger: nothing for
    /// every other bout.
    pub challenger_stake: i64,
    pub bout: Bout,
    /// Who stands in which corner, first pick first.
    pub corners: Vec<CornerPick>,
    /// When its clock started: when it was posted, and in a session playing
    /// it again, when that began less the weigh-in.
    pub created: DateTime<Utc>,
}

impl SparCard {
    /// What this card shows at `now`.
    pub fn scene(&self, now: DateTime<Utc>) -> Scene<'_> {
        self.bout.scene(self.created, now)
    }

    /// Who holds the rug as this card shows it in `scene`: its holder going
    /// in, and once settled, whoever it left holding it.
    pub fn holder_in(&self, scene: Scene<'_>) -> Option<Uuid> {
        let winner = match scene {
            Scene::WeighIn { .. } | Scene::Live { .. } => return self.holder_id,
            Scene::Settled { replay } => replay.finish.winner(),
        };
        match (self.stake, winner) {
            (SparStake::Claim, Some(corner))
            | (SparStake::Title, Some(corner @ SparCorner::Challenger)) => {
                Some(self.bout.fighter(corner).user_id)
            }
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

    /// What each corner is worth in `scene`: as the corners stand while the
    /// room still picks, and as the bell found them from the first beat on.
    pub fn crowd_in(&self, scene: Scene<'_>) -> Crowd {
        match scene {
            Scene::WeighIn { .. } => crowd_of(&self.corners),
            Scene::Live { replay, .. } | Scene::Settled { replay } => replay.crowd,
        }
    }
}

/// What the corners in `picks` are worth to their pets.
fn crowd_of(picks: &[CornerPick]) -> Crowd {
    let backers = |corner: SparCorner| picks.iter().filter(|pick| pick.corner == corner).count();
    Crowd::of(
        backers(SparCorner::Challenger),
        backers(SparCorner::Defender),
    )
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
    /// The starter's pet rests after the last spar they started: the
    /// seconds left.
    Resting(i64),
    /// The challenger may not post in the lounge, where every card goes.
    LoungeClosed,
    /// A bare `/spar` while nobody holds the rug.
    RugVacant,
    /// A bare `/spar` from the holder: their defenses so far.
    YouHoldRug(i32),
    /// The starter has not the chips a shot at the holder's rug costs.
    Broke,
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
                "Your pet holds the rug ({}). /spar @user puts it up against their pet.",
                defenses_label(*defenses)
            ),
            SparRefusal::Broke => format!(
                "A shot at the rug costs {} chips, and pays {} if your pet takes it.",
                thousands(STAKE_CHIPS),
                thousands(STAKE_CHIPS * PAYOUT_TIMES)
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

/// The challenges `pet` has seen off, while it holds the rug: the rug as
/// the house has been shown it at `now`, never ahead of a bout still
/// playing. An egg holds nothing.
pub(crate) async fn rug_defenses(
    client: &impl tokio_postgres::GenericClient,
    pet: &PetCompanion,
    now: DateTime<Utc>,
) -> Result<Option<i32>> {
    let standing = match (pet.stage(), PetRug::find(client).await?) {
        (Stage::Egg, _) | (_, None) => None,
        (Stage::Baby | Stage::Young | Stage::Adult | Stage::Elder, Some(rug)) => {
            rug.standing_at(now)
        }
    };
    Ok(match standing {
        Some(standing) if standing.holder_id == pet.user_id => Some(standing.defenses),
        Some(_) | None => None,
    })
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

/// What ringing a bout's bell came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rung {
    /// Rolled here, with the corners as they stood.
    Rolled,
    /// Rolled before this bell reached it, here or on another replica.
    Already,
}

/// What settling a bout's stakes came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Paid {
    /// Settled here: every stake paid, returned or gone.
    Settled,
    /// Settled before, or its card has not shown how it ended yet.
    Already,
}

/// How a payout settled, for the counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparPayoutLabel {
    Paid,
    Already,
    Failed,
}

/// What a pick of a side came to, its stake asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Staked {
    Outcome(CornerOutcome),
    /// The viewer has not the chips for the stake: nothing was stored.
    Broke,
}

/// How a bell settled, for the counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparBellLabel {
    Rolled,
    Already,
    Failed,
}

/// Outcome of a viewer picking a side on a spar's card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SparCornerResult {
    Settled {
        corner: SparCorner,
        outcome: CornerOutcome,
    },
    /// The viewer has not the chips for the stake.
    Broke,
    Failed,
}

/// What a session shows of its owner's spars outside a card: the lifetime
/// record, and the rug while its pet holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SparSheet {
    pub(crate) record: SparRecord,
    /// The challenges it has seen off, while it holds the rug.
    pub(crate) rug_defenses: Option<i32>,
}

/// What a bout next waits on a replica for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chore {
    /// Its weigh-in ends: the bout is rolled.
    Bell,
    /// Its card has shown how it ended: its stakes are paid.
    Payout,
}

/// A bout waiting on a chore, and when that falls due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Due {
    spar_id: Uuid,
    at: DateTime<Utc>,
    chore: Chore,
}

#[derive(Clone)]
pub struct SparService {
    db: Db,
    chat: ChatService,
    cards_tx: Arc<watch::Sender<SparCards>>,
    cards_rx: watch::Receiver<SparCards>,
    /// The next chore due, as the last read of the bouts found it.
    due_tx: Arc<watch::Sender<Option<Due>>>,
}

impl SparService {
    pub const CHANNELS: &'static [Channel] = &[Channel::PetSparsChanged];

    pub fn new(db: Db, chat: ChatService) -> Self {
        let (cards_tx, cards_rx) = watch::channel(SparCards::default());
        Self {
            db,
            chat,
            cards_tx: Arc::new(cards_tx),
            cards_rx,
            due_tx: Arc::new(watch::channel(None).0),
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
            loop {
                // Every replica does every chore it knows of: a bout is
                // rolled, and its stakes paid, by the first, and a replica
                // gone mid bout leaves nothing waiting.
                let due = *service.due_tx.borrow();
                let until_due = match due {
                    Some(due) => (due.at - Utc::now()).to_std().unwrap_or_default(),
                    None => std::time::Duration::MAX,
                };
                tokio::select! {
                    signal = signals.recv() => match signal {
                        Some(Signal::Resync | Signal::Notify { .. }) => {}
                        None => return,
                    },
                    _ = tokio::time::sleep(until_due) => {
                        if let Some(due) = due
                            && !service.attend(due).await
                        {
                            tokio::time::sleep(CHORE_RETRY).await;
                        }
                    }
                }
                read_until_ok(Refresh::PetSpars, || service.refresh_cards()).await;
            }
        })
    }

    pub async fn refresh_cards(&self) -> Result<()> {
        let client = self.db.get().await?;
        let rows = PetSpar::recent(&client, SPAR_LOUNGE_CARD_LIMIT).await?;
        // Newest first, so the last one not rolled is the first to ring.
        let bell = rows.iter().rfind(|row| !row.rolled).map(|row| Due {
            spar_id: row.id,
            at: row.created + chrono::Duration::seconds(WEIGH_IN_SECS),
            chore: Chore::Bell,
        });
        // Stakes wait by a read of their own, so a payout is never lost
        // behind newer cards.
        let payout = PetSpar::oldest_unpaid(&client).await?.map(|row| Due {
            spar_id: row.id,
            at: row.settles_at,
            chore: Chore::Payout,
        });
        let due = match (bell, payout) {
            (Some(bell), Some(payout)) => Some(match bell.at <= payout.at {
                true => bell,
                false => payout,
            }),
            (Some(due), None) | (None, Some(due)) => Some(due),
            (None, None) => None,
        };
        self.due_tx.send_replace(due);
        let spar_ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut corners: HashMap<Uuid, Vec<CornerPick>> = HashMap::new();
        for pick in PetSpar::corners(&client, &spar_ids).await? {
            corners.entry(pick.spar_id).or_default().push(pick);
        }
        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            // A bout whose chat line was deleted has no card to draw.
            let Some(message_id) = row.message_id else {
                continue;
            };
            let picks = corners.remove(&row.id).unwrap_or_default();
            match decode_card(row, message_id, picks) {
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

    /// Start a spar between `starter_id`'s pet and `target`'s, posting
    /// one `LoungeCard` in the lounge. Every way it settles is counted and,
    /// when it failed, logged here. The bout is stamped with this replica's
    /// clock and carries a seed made here, for its bell to roll it from.
    pub(crate) fn start_spar_task(
        &self,
        starter_id: Uuid,
        starter_username: String,
        target: SparTarget,
        reply: mpsc::UnboundedSender<SparStartOutcome>,
    ) {
        let svc = self.clone();
        let span = info_span!(
            "pet.spar.start_task",
            starter_id = %starter_id,
            target = ?target
        );
        tokio::spawn(
            async move {
                let seed = {
                    let raw = Uuid::now_v7().as_u128();
                    (raw as u64) ^ ((raw >> 64) as u64)
                };
                let outcome = match svc
                    .start_spar(starter_id, &starter_username, target, Utc::now(), seed)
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
        starter_id: Uuid,
        starter_username: &str,
        target: SparTarget,
        now: DateTime<Utc>,
        seed: u64,
    ) -> Result<SparStartOutcome> {
        let refused = |refusal| Ok(SparStartOutcome::Refused(refusal));
        let today = now.date_naive();
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        // One bout is started at a time, on any replica: what is read below
        // (the latest bout, the rug, the starter's rest) still stands
        // when this bout is written, and the next start reads this one.
        PetSpar::lock_starts(&tx).await?;

        // One bout at a time, and none before the last has shown how it
        // ended.
        if let Some(last) = PetSpar::latest(&tx).await? {
            let elapsed = (now - last.created).num_seconds();
            if elapsed < BOUT_SECS {
                return refused(SparRefusal::RugBusy((BOUT_SECS - elapsed).max(1)));
            }
            // Its bell rang long ago. A bout no replica rolled is rolled
            // now, so the rug read below is the one it left.
            match last.rolled {
                true => {}
                false => {
                    tracing::warn!(spar_id = %last.id, "rolling a pet spar whose bell nobody rang");
                    roll_in(&tx, last.id).await?;
                }
            }
        }

        let Some(mine) = PetCompanion::find_out(&*tx, starter_id).await? else {
            return refused(SparRefusal::OwnAway);
        };
        if mine.stage() == Stage::Egg {
            return refused(SparRefusal::OwnEgg);
        }

        // The rug is held only by a pet that can be met on it: one whose
        // holder put it away or reset it to an egg is free again. No bout
        // is playing, so the row stands as the house has seen it.
        let standing = match PetRug::find(&*tx).await? {
            Some(rug) => rug.standing_at(now),
            None => None,
        };
        let rug = match standing {
            Some(rug) => match PetCompanion::find_out(&*tx, rug.holder_id).await? {
                Some(pet) if pet.stage() != Stage::Egg => Some(rug),
                Some(_) | None => None,
            },
            None => None,
        };

        let target = match target {
            SparTarget::RugHolder => match &rug {
                None => return refused(SparRefusal::RugVacant),
                Some(rug) if rug.holder_id == starter_id => {
                    return refused(SparRefusal::YouHoldRug(rug.defenses));
                }
                Some(rug) => User::get(tx.client(), rug.holder_id)
                    .await?
                    .context("the rug's holder has no user row")?,
            },
            SparTarget::User(name) => {
                let name = name.trim().trim_start_matches('@');
                match User::find_by_username(tx.client(), name).await? {
                    Some(user) => user,
                    None => return refused(SparRefusal::UserNotFound(name.to_string())),
                }
            }
        };
        if target.id == starter_id {
            return refused(SparRefusal::SelfSpar);
        }

        let Some(theirs) = PetCompanion::find_out(&*tx, target.id).await? else {
            return refused(SparRefusal::TargetAway(target.username.clone()));
        };
        if theirs.stage() == Stage::Egg {
            return refused(SparRefusal::TargetEgg(target.username.clone()));
        }

        // The rug is on the line whenever its holder is in the bout: a pet
        // that beats the holder takes it, whoever started the bout. The
        // holder stands in the defender's corner either way. A shot at the
        // holder's rug costs the one who takes it a stake on their own pet.
        let (stake, holder_defenses, starts_in, challenger_stake) = match &rug {
            None => (SparStake::Claim, 0, SparCorner::Challenger, 0),
            Some(rug) if rug.holder_id == target.id => (
                SparStake::Title,
                rug.defenses,
                SparCorner::Challenger,
                STAKE_CHIPS,
            ),
            Some(rug) if rug.holder_id == starter_id => {
                (SparStake::Title, rug.defenses, SparCorner::Defender, 0)
            }
            Some(_) => (SparStake::Friendly, 0, SparCorner::Challenger, 0),
        };
        // A pet rests after a spar its owner started.
        if let Some(last) = PetSpar::last_started_by(&tx, starter_id).await? {
            let elapsed = (now - last).num_seconds();
            if elapsed < REST_SECS {
                return refused(SparRefusal::Resting(REST_SECS - elapsed));
            }
        }

        // The stake is taken with the bout or not at all: nothing is
        // posted for a starter short of it, and a bout that fails to store
        // takes this back with it.
        let spar_id = Uuid::now_v7();
        match challenger_stake {
            0 => {}
            stake => {
                // A starter who never held chips starts from the stipend.
                UserChips::ensure_in(&*tx, starter_id).await?;
                let staked = UserChips::apply(
                    &*tx,
                    starter_id,
                    ChipMove::PetSparStake,
                    stake,
                    &spar_id.to_string(),
                )
                .await?;
                match staked {
                    Some(_) => {}
                    None => return refused(SparRefusal::Broke),
                }
            }
        }

        // Both pets as they stand when the bout is posted: a restless pet
        // fights restless, and only the play its starter's spar is settles
        // it, for the next one. The starter's today counts as a day
        // together even when the spar reaches the row before the day's
        // first key is counted (the two commands race, and `Growth::play`
        // stamps the play the same way), so the order never decides who
        // fights restless. Their opponent may not be here at all: its
        // days are the ones the row holds.
        let mut my_growth = Growth::from_row(&mine);
        let _ = my_growth.count_day(today);
        let my_fed = fed_today(PetCompanion::last_fed(&*tx, starter_id).await?, today);
        let their_fed = fed_today(PetCompanion::last_fed(&*tx, target.id).await?, today);

        let mine = Fighter {
            user_id: starter_id,
            username: starter_username.to_string(),
            name: pet_display_name(&mine),
            species: mine.species(),
            form: mine.form(),
            treat: my_fed,
            bond_days: mine.bond_days,
            restless: my_growth.unplayed_days().is_some(),
        };
        let theirs = Fighter {
            user_id: target.id,
            username: target.username.clone(),
            name: pet_display_name(&theirs),
            species: theirs.species(),
            form: theirs.form(),
            treat: their_fed,
            bond_days: theirs.bond_days,
            restless: Growth::from_row(&theirs).unplayed_days().is_some(),
        };

        let (challenger, defender) = match starts_in {
            SparCorner::Challenger => (mine, theirs),
            SparCorner::Defender => (theirs, mine),
        };
        let bill = Bill {
            challenger,
            defender,
            seed,
        };
        let bill_json = stored_bout(&bill, &bill.challenger, &bill.defender)?;

        // The card's message first, so the spar links to it. Its text is
        // what a client that draws no card shows: who meets whom.
        let message = match self
            .chat
            .send_lounge_message_returning(
                starter_id,
                fallback_line(stake, &bill, starts_in),
                false,
                Wording::HouseCard,
            )
            .await
        {
            Ok(message) => message.context("a pet spar's chat line was empty")?,
            Err(SendError::Refused(_)) => return refused(SparRefusal::LoungeClosed),
            Err(SendError::Failed(err)) => return Err(err),
        };

        // The bout, the stake its challenger put down and the play it is
        // for the starter's pet (it settles restlessness and bonds once a
        // day) land together. The rug waits for the bell.
        let stored: Result<(PetSpar, bool)> = async {
            let spar = PetSpar::create(
                &tx,
                PetSparParams {
                    id: spar_id,
                    room_id: message.room_id,
                    message_id: message.id,
                    challenger_id: bill.challenger.user_id,
                    defender_id: bill.defender.user_id,
                    started_by: starter_id,
                    bill: &bill_json,
                    stake,
                    holder_id: rug.map(|rug| rug.holder_id),
                    holder_defenses,
                    challenger_stake,
                    created: now,
                    settles_by: now + chrono::Duration::seconds(LONGEST_BOUT_SECS),
                },
            )
            .await?;
            let played = PetService::act_in(&tx, starter_id, PetCommand::Play, today).await?;
            let settled_restless = match played.did {
                Did::Played { settled, .. } => settled,
                Did::Patted
                | Did::AlreadyPatted
                | Did::DayCounted(_)
                | Did::DayAlreadyCounted
                | Did::Hatched(_)
                | Did::Grew(_)
                | Did::Earned(_)
                | Did::NotEarned(_)
                | Did::Gave { .. }
                | Did::NothingToGive
                | Did::VisitsSeen
                | Did::Became(_)
                | Did::StartedOver
                | Did::Refused(_) => false,
            };
            Ok((spar, settled_restless))
        }
        .await;
        let stored = match stored {
            Ok(stored) => match tx.commit().await {
                Ok(()) => Ok(stored),
                Err(err) => Err(anyhow::Error::new(err).context("committing a pet spar")),
            },
            Err(err) => Err(err),
        };
        let (spar, settled_restless) = match stored {
            Ok(stored) => stored,
            Err(err) => {
                // The line is in the lounge with no bout behind it: take it
                // back, so nothing announces a bout that never plays.
                if let Err(cleanup) = self.chat.delete_house_card(starter_id, message.id).await {
                    tracing::warn!(
                        error = ?cleanup,
                        message_id = %message.id,
                        "a pet spar's chat line outlived its failed bout"
                    );
                }
                return Err(err);
            }
        };

        // The insert's notify reaches every replica, this one included; the
        // read here only shows the caller its card a moment sooner, so a
        // failure is logged and the stored spar still stands.
        if let Err(err) = self.refresh_cards().await {
            tracing::warn!(error = ?err, "pet spar stored, its card will show on the next refresh");
        }

        Ok(SparStartOutcome::Started {
            card: Box::new(spar_card(spar, message.id, Bout::Billed(bill), Vec::new())),
            settled_restless,
        })
    }

    /// Do the chore `due` names: `true` unless it failed.
    async fn attend(&self, due: Due) -> bool {
        match due.chore {
            Chore::Bell => self.ring_counted(due.spar_id).await,
            Chore::Payout => self.pay_counted(due.spar_id).await,
        }
    }

    /// Ring `spar_id`'s bell: `true` unless it failed. Counted and, when it
    /// failed, logged here.
    async fn ring_counted(&self, spar_id: Uuid) -> bool {
        let span = info_span!("pet.spar.ring", spar_id = %spar_id);
        let (label, rung) = match self.ring(spar_id).instrument(span).await {
            Ok(Rung::Rolled) => (SparBellLabel::Rolled, true),
            Ok(Rung::Already) => (SparBellLabel::Already, true),
            Err(err) => {
                tracing::error!(error = ?err, spar_id = %spar_id, "failed to roll a pet spar at its bell");
                (SparBellLabel::Failed, false)
            }
        };
        crate::metrics::record_pet_spar_bell(label);
        rung
    }

    /// The bell of `spar_id`: its weigh-in is over, so the bout is rolled
    /// with the corners as they stand and the rug moves. For a bout whose
    /// weigh-in has run out; it closes the picks whenever it is called.
    pub(crate) async fn ring(&self, spar_id: Uuid) -> Result<Rung> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let rung = roll_in(&tx, spar_id).await?;
        tx.commit().await.context("committing a pet spar's roll")?;
        Ok(rung)
    }

    /// Settle `spar_id`'s stakes: `true` unless it failed. Counted and,
    /// when it failed, logged here.
    async fn pay_counted(&self, spar_id: Uuid) -> bool {
        let span = info_span!("pet.spar.pay", spar_id = %spar_id);
        let (label, done) = match self.pay(spar_id, Utc::now()).instrument(span).await {
            Ok(Paid::Settled) => (SparPayoutLabel::Paid, true),
            Ok(Paid::Already) => (SparPayoutLabel::Already, true),
            Err(err) => {
                tracing::error!(error = ?err, spar_id = %spar_id, "failed to pay a pet spar's stakes");
                (SparPayoutLabel::Failed, false)
            }
        };
        crate::metrics::record_pet_spar_payout(label);
        done
    }

    /// Settle `spar_id`'s stakes once its card has shown how it ended
    /// (`now`): a pick of the winner is paid `PAYOUT_TIMES` its stake, a
    /// draw returns every pick's stake, a lost stake is gone. A
    /// challenger's own stake on a shot at the rug is paid the same when
    /// they take it, and is gone when the holder keeps it, by a win or a
    /// draw, the holder paid their cut (`title_pays`). Whoever a lost
    /// stake left under the chip floor is topped back up with it, as after
    /// a lost round at a house table: all of it lands together or is tried
    /// again.
    pub(crate) async fn pay(&self, spar_id: Uuid, now: DateTime<Utc>) -> Result<Paid> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let Some(row) = PetSpar::lock_unpaid(&tx, spar_id, now).await? else {
            return Ok(Paid::Already);
        };
        let winner = match row.winner_id {
            None => None,
            Some(id) if id == row.challenger_id => Some(SparCorner::Challenger),
            Some(_) => Some(SparCorner::Defender),
        };
        let source = spar_id.to_string();
        // The picks a replica of the build before this one paid already
        // are not paid again: it knew nothing of the challenger's stake,
        // which still waits.
        let picks = match row.paid {
            true => Vec::new(),
            false => PetSpar::corners(&tx, &[spar_id]).await?,
        };
        for pick in picks {
            // A pick from before picks were stakes has nothing riding on it.
            if pick.stake == 0 {
                continue;
            }
            match pays(pick.stake, pick.corner, winner) {
                0 => {
                    UserChips::restore_floor(tx.client(), pick.user_id, &source).await?;
                }
                back => {
                    UserChips::apply(&*tx, pick.user_id, ChipMove::PetSparPayout, back, &source)
                        .await?;
                }
            }
        }
        match (row.challenger_paid, row.challenger_stake) {
            // Settled, or a bout nobody staked a shot at the rug on.
            (true, _) | (false, 0) => {}
            (false, stake) => match title_pays(stake, winner) {
                TitlePay::Challenger(back) => {
                    UserChips::apply(
                        &*tx,
                        row.challenger_id,
                        ChipMove::PetSparPayout,
                        back,
                        &source,
                    )
                    .await?;
                }
                TitlePay::Holder(cut) => {
                    UserChips::apply(&*tx, row.defender_id, ChipMove::PetSparPayout, cut, &source)
                        .await?;
                    UserChips::restore_floor(tx.client(), row.challenger_id, &source).await?;
                }
            },
        }
        PetSpar::mark_paid(&tx, spar_id).await?;
        tx.commit()
            .await
            .context("committing a pet spar's payout")?;
        Ok(Paid::Settled)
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
                    Ok(Staked::Outcome(outcome)) => (
                        SparCornerResult::Settled { corner, outcome },
                        match outcome {
                            CornerOutcome::Picked => SparCornerLabel::Picked,
                            CornerOutcome::AlreadyPicked(_)
                            | CornerOutcome::Closed
                            | CornerOutcome::OwnSpar
                            | CornerOutcome::NotFound => SparCornerLabel::Refused,
                        },
                    ),
                    Ok(Staked::Broke) => (SparCornerResult::Broke, SparCornerLabel::Refused),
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

    /// Stand `viewer_id` in `corner` of `spar_id` for `STAKE_CHIPS`: the
    /// pick and its stake land together or not at all.
    async fn pick_corner(
        &self,
        spar_id: Uuid,
        viewer_id: Uuid,
        corner: SparCorner,
    ) -> Result<Staked> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let outcome =
            PetSpar::pick_corner(&tx, spar_id, viewer_id, corner, WEIGH_IN_SECS, STAKE_CHIPS)
                .await?;
        match outcome {
            CornerOutcome::Picked => {
                // A viewer who never held chips starts from the stipend.
                UserChips::ensure_in(&*tx, viewer_id).await?;
                let staked = UserChips::apply(
                    &*tx,
                    viewer_id,
                    ChipMove::PetSparStake,
                    STAKE_CHIPS,
                    &spar_id.to_string(),
                )
                .await?;
                match staked {
                    Some(_) => {
                        tx.commit().await.context("committing a pet spar stake")?;
                        Ok(Staked::Outcome(outcome))
                    }
                    // The pick goes with the transaction it could not pay in.
                    None => Ok(Staked::Broke),
                }
            }
            CornerOutcome::AlreadyPicked(_)
            | CornerOutcome::Closed
            | CornerOutcome::OwnSpar
            | CornerOutcome::NotFound => Ok(Staked::Outcome(outcome)),
        }
    }

    /// Load `user_id`'s spar sheet (for the care box). A failure is logged
    /// here and answers nothing: the session keeps the sheet it has.
    pub(crate) fn sheet_task(&self, user_id: Uuid, reply: mpsc::UnboundedSender<SparSheet>) {
        let svc = self.clone();
        tokio::spawn(async move {
            match svc.sheet(user_id).await {
                Ok(sheet) => {
                    let _ = reply.send(sheet);
                }
                Err(err) => {
                    tracing::error!(error = ?err, user_id = %user_id, "failed to load pet spar sheet");
                }
            }
        });
    }

    /// The record and the rug as the house has been shown them: a bout
    /// still playing is not on the sheet yet.
    async fn sheet(&self, user_id: Uuid) -> Result<SparSheet> {
        let client = self.db.get().await?;
        let now = Utc::now();
        let pet = PetCompanion::ensure(&client, user_id).await?;
        let record = PetSpar::record_for_user(&client, user_id, now).await?;
        Ok(SparSheet {
            record,
            rug_defenses: rug_defenses(&**client, &pet, now).await?,
        })
    }
}

/// `bout` (a bill or a replay) as it is stored. A replica of the build
/// before a style came from the treat reads a `style` on each fighter, and
/// can neither draw nor roll a bout without one: each is written that
/// build's name for its stance, and an unfed pet, which that build has no
/// word for, the shove's. Nothing here reads it back (`Fighter::style`).
fn stored_bout(
    bout: &impl serde::Serialize,
    challenger: &Fighter,
    defender: &Fighter,
) -> Result<serde_json::Value> {
    let mut json = serde_json::to_value(bout).context("encoding a pet spar bout")?;
    for (corner, fighter) in [("challenger", challenger), ("defender", defender)] {
        let style = match fighter.style() {
            Some(Stance::Shove) | None => "Scrappy",
            Some(Stance::Brace) => "Stubborn",
            Some(Stance::Sidestep) => "Sly",
        };
        json[corner]["style"] = serde_json::Value::from(style);
    }
    Ok(json)
}

/// Roll `spar_id`'s bout, unless it is rolled already: its beats from the
/// seed on its bill and the corners as they stand, then the rug it moves.
/// The bout's row is held from here to the end of `tx`, so no pick of a
/// side lands behind this reading of the corners.
async fn roll_in(tx: &PooledTransaction<'_>, spar_id: Uuid) -> Result<Rung> {
    let Some(mut row) = PetSpar::lock_unrolled(tx, spar_id).await? else {
        return Ok(Rung::Already);
    };
    let bill: Bill =
        serde_json::from_value(row.replay.take()).context("decoding pet spar bill json")?;
    let picks = PetSpar::corners(tx, &[spar_id]).await?;
    let replay = simulate(
        bill.seed,
        bill.challenger,
        bill.defender,
        Opening::of(row.stake),
        crowd_of(&picks),
    );
    let winner = replay.finish.winner();
    // When the card has played: the rug is shown moving then, and the
    // result is on the record from then.
    let settles_at = row.created + chrono::Duration::seconds(replay.settles_after());
    PetSpar::roll(
        tx,
        spar_id,
        PetSparRoll {
            winner_id: winner.map(|corner| replay.fighter(corner).user_id),
            replay: &stored_bout(&replay, &replay.challenger, &replay.defender)?,
            settles_at,
        },
    )
    .await?;
    match (row.stake, winner) {
        (SparStake::Friendly, Some(_) | None) | (SparStake::Claim, None) => {}
        (SparStake::Claim, Some(corner)) => {
            PetRug::crown(tx, replay.fighter(corner).user_id, settles_at).await?;
        }
        (SparStake::Title, Some(SparCorner::Challenger)) => {
            PetRug::crown(tx, row.challenger_id, settles_at).await?;
        }
        (SparStake::Title, Some(SparCorner::Defender) | None) => {
            PetRug::defended(tx, row.defender_id, settles_at).await?;
        }
    }
    Ok(Rung::Rolled)
}

/// The text of a spar's chat message: who meets whom and for what, as the
/// one who started it (`starts_in` their corner) would say it.
fn fallback_line(stake: SparStake, bill: &Bill, starts_in: SparCorner) -> String {
    let a = &bill.challenger;
    let d = &bill.defender;
    match (stake, starts_in) {
        (SparStake::Friendly, SparCorner::Challenger | SparCorner::Defender) => format!(
            "⚔ pet spar: {} ({}) meets {} ({}) on the rug",
            a.name, a.username, d.name, d.username
        ),
        (SparStake::Claim, SparCorner::Challenger | SparCorner::Defender) => format!(
            "⚔ rug bout: {} ({}) and {} ({}) push for a free rug",
            a.name, a.username, d.name, d.username
        ),
        (SparStake::Title, SparCorner::Challenger) => format!(
            "⚔ rug bout: {} ({}) challenges {} ({}) for the rug",
            a.name, a.username, d.name, d.username
        ),
        (SparStake::Title, SparCorner::Defender) => format!(
            "⚔ rug bout: {} ({}) puts the rug up against {} ({})",
            d.name, d.username, a.name, a.username
        ),
    }
}

fn decode_card(mut row: PetSpar, message_id: Uuid, corners: Vec<CornerPick>) -> Result<SparCard> {
    let bout = match row.rolled {
        false => Bout::Billed(
            serde_json::from_value(row.replay.take()).context("decoding pet spar bill json")?,
        ),
        true => Bout::Rolled(
            serde_json::from_value(row.replay.take()).context("decoding pet spar replay json")?,
        ),
    };
    Ok(spar_card(row, message_id, bout, corners))
}

/// The card of a stored spar on the chat line `message_id`, its bout
/// already read.
fn spar_card(row: PetSpar, message_id: Uuid, bout: Bout, corners: Vec<CornerPick>) -> SparCard {
    SparCard {
        id: row.id,
        room_id: row.room_id,
        message_id,
        stake: row.stake,
        holder_id: row.holder_id,
        holder_defenses: row.holder_defenses,
        challenger_stake: row.challenger_stake,
        bout,
        corners,
        created: row.created,
    }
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
