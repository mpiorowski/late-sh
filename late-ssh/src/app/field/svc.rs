//! The house field: orchestration. Every move, mark and vote is one
//! transaction under the field's lock; this module owns
//! every refusal, every log line, the metrics, the #lounge lines for a
//! board opening and a board cleared, and the process-shared snapshot
//! every session draws from. `late_core::models::field` owns the tables,
//! `board.rs` the rules.
//!
//! Distribution is the pot's three channels: a `watch` for the board every
//! session reads, a `broadcast` for the answer that belongs to the one
//! session that acted, and the `field_changed` Postgres notify (fired by
//! triggers) so a write on one replica reaches every other one.
//!
//! A board's answer (`board::Spec`: the mine map's seed, a mural's picture,
//! a quilt's digits)
//! is read inside the transaction that needs it and dropped with it.
//! Nothing here hands it out.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Days, Utc};
use late_core::{
    db::Db,
    models::{
        chips::{ChipMove, UserChips},
        field::{
            FieldBoard, FieldCell, FieldGame, FieldMark, FieldMarkKind, FieldMiss, FieldMove,
            FieldMoveParams, FieldOutcome, FieldSetup, FieldVote,
        },
        mural::MuralPicture,
    },
};
use rand_core::{OsRng, RngCore};
use tokio::sync::{Mutex, broadcast, mpsc, watch};
use tokio_postgres::{IsolationLevel, Transaction};
use tracing::{Instrument, info_span};
use uuid::Uuid;

use crate::{
    app::activity::{
        event::{ClearedField, FieldClearedStory, FieldOpenedStory},
        publisher::ActivityPublisher,
    },
    metrics,
    pg_listener::{Channel, Refresh, Signal, read_until_ok},
};

use super::board::{
    Answer, BoardView, FieldRules, FieldSnapshot, Play, Ration, Resolved, Spec, Stage, move_words,
    mural_params, quilt_params, resolve, took,
};
use super::quilt::{self, Digit, Quilt};
use super::vote::VoteView;

/// Answers are per-session and short-lived; a session this far behind has
/// bigger problems than a stale banner.
const FIELD_EVENT_CAP: usize = 64;

/// How often every replica looks for a vote that has closed and for a
/// standing board that has opened and was not told to #lounge yet. The lock
/// makes one replica raise the board and the claim one post it; this is how
/// late after the house hour either can be.
const OPENING_SWEEP_INTERVAL: Duration = Duration::from_secs(30);

/// How many of a board's last opens the snapshot carries, for the log and
/// the tile's live line.
pub const LOG_ROWS: i64 = 20;

/// Why an open or a mark did not happen. Every arm is a rule the person
/// can act on, and every arm costs nothing: a refusal writes no row and
/// spends no open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRefusal {
    /// The board the session was looking at is no longer the standing one:
    /// it was cleared, and a cell number means another cell now.
    BoardMoved,
    /// Somebody opened the cell first.
    AlreadyOpen,
    /// The cell wears a flag. Opening it takes clearing the flag first, so
    /// a slip of the hand cannot spend an open on a cell someone called
    /// bad.
    Flagged { game: FieldGame },
    /// The cell is on a mural's finished line: everybody can see it is
    /// blank, so a slip there does not cost a day.
    NothingThere,
    /// The digit is already in that cell's row, column or box on a quilt:
    /// everybody can see it, so it does not cost a day.
    DigitSeen { digit: Digit },
    /// Somebody already tried the digit there and it was wrong.
    DigitTried { digit: Digit },
    /// The vote the session was looking at has closed.
    VoteClosed,
    /// Today's moves are spent, wherever they went; `game` is the board's.
    RationSpent { game: FieldGame },
    /// They opened a bad cell today, on a board of this game.
    CraterToday { game: FieldGame },
    /// They already hold today's share of marks on this board.
    MarkCap { marks: u8 },
    /// The board stands but opens later; until then nothing opens or marks.
    /// It carries the board's own opening, so the banner names the day and
    /// the hour.
    NotOpenYet { opens_at: DateTime<Utc> },
}

impl FieldRefusal {
    /// Sentence-case banner copy, the one place a refusal is worded.
    pub fn message(self, rules: FieldRules) -> String {
        match self {
            Self::BoardMoved => "That board was just cleared".to_string(),
            Self::AlreadyOpen => "Somebody got that cell first".to_string(),
            Self::Flagged { game } => match game {
                FieldGame::Minefield | FieldGame::Quilt => {
                    "That cell is flagged, press f to clear the flag first"
                }
                FieldGame::Mural => "That cell is crossed out, press x to clear it first",
            }
            .to_string(),
            Self::NothingThere => "That line is done, the rest of it is blank".to_string(),
            Self::DigitSeen { digit } => {
                format!(
                    "There's already a {} in its row, column or box",
                    digit.get()
                )
            }
            Self::DigitTried { digit } => {
                format!("Somebody tried {} there, it's wrong", digit.get())
            }
            Self::VoteClosed => "Voting just closed".to_string(),
            Self::RationSpent { game } => format!(
                "You're out of {1} today, you get {0} more at 00:00 UTC",
                rules.daily_opens,
                move_words(game).1
            ),
            Self::CraterToday { game } => match game {
                FieldGame::Minefield => "You blew up today, back at 00:00 UTC",
                FieldGame::Mural => "You filled a wrong cell today, back at 00:00 UTC",
                FieldGame::Quilt => "You placed a wrong digit today, back at 00:00 UTC",
            }
            .to_string(),
            Self::MarkCap { marks } => {
                format!("You've set {marks} marks today, clear one first")
            }
            Self::NotOpenYet { opens_at } => {
                format!("This board opens {} UTC", opens_at.format("%A at %H:%M"))
            }
        }
    }
}

/// An open or a mark that did not land: a rule said no, or the database
/// did. Only the first is the person's business.
#[derive(Debug)]
pub enum FieldError {
    Refused(FieldRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for FieldError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

impl From<tokio_postgres::Error> for FieldError {
    fn from(error: tokio_postgres::Error) -> Self {
        Self::Failed(error.into())
    }
}

/// What an open did to the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenedWhat {
    /// It uncovered this many cells.
    Cells(u32),
    /// It was a mine, a blank of the picture or a wrong digit.
    Crater,
}

/// The board a closed vote raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub number: i64,
    pub game: FieldGame,
    pub votes: u32,
    /// Pictures still to be played after this.
    pub pictures_left: i64,
}

/// How many of a cleared board's hands the #lounge headline names.
const TOP_HANDS: usize = 3;

/// A settled open: what the opener is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub game: FieldGame,
    pub what: OpenedWhat,
    /// What the opener may still open today, after this.
    pub ration: Ration,
    /// `Some` when this open took the board's last good cell: how the board
    /// went and who was paid, as #lounge is told it.
    pub cleared: Option<FieldClearedStory>,
}

impl Opened {
    /// The opener's banner.
    pub fn message(&self) -> String {
        let (one, many) = move_words(self.game);
        let left = match self.ration.opens_left {
            0 => format!("no {many} left today"),
            1 => format!("1 {one} left today"),
            left => format!("{left} {many} left today"),
        };
        match (&self.cleared, self.what, self.game) {
            (Some(_), _, FieldGame::Minefield) => {
                "You opened the last cell, the minefield is cleared!".to_string()
            }
            (Some(_), _, FieldGame::Mural) => {
                "You filled the last cell, the mural is done!".to_string()
            }
            (Some(_), _, FieldGame::Quilt) => {
                "You placed the last digit, the quilt is done!".to_string()
            }
            (None, OpenedWhat::Cells(1), FieldGame::Minefield) => format!("Opened 1 cell, {left}"),
            (None, OpenedWhat::Cells(cells), FieldGame::Minefield) => {
                format!("Opened {cells} cells, {left}")
            }
            (None, OpenedWhat::Cells(_), FieldGame::Mural) => {
                format!("That's part of the picture, {left}")
            }
            (None, OpenedWhat::Cells(_), FieldGame::Quilt) => format!("That's right, {left}"),
            (None, OpenedWhat::Crater, FieldGame::Minefield) => {
                "Boom, that was a mine. You're out until 00:00 UTC".to_string()
            }
            (None, OpenedWhat::Crater, FieldGame::Mural) => {
                "Wrong, that cell is blank. You're out until 00:00 UTC".to_string()
            }
            (None, OpenedWhat::Crater, FieldGame::Quilt) => {
                "Wrong digit. You're out until 00:00 UTC".to_string()
            }
        }
    }
}

/// What the session asked to do to a cell's mark. The session decides from
/// the mark it sees (none, a flag, a question), so two people cycling the
/// same cell never fight over what "next" means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkIntent {
    Set(FieldMarkKind),
    Clear,
}

/// How a mark write ended, for the metric.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkResult {
    Set(FieldMarkKind),
    Cleared,
    Refused(FieldRefusal),
    Failed,
}

/// How an open ended, for the metric.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenResult {
    Opened,
    Crater,
    Refused(FieldRefusal),
    Failed,
}

/// How a vote ended, for the metric.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoteResult {
    Cast(FieldGame),
    Refused(FieldRefusal),
    Failed,
}

/// How a sweep's opening claim ended, for the metric. A sweep that found
/// no opening due records nothing: that is every sweep but one a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningOutcome {
    /// Claimed and handed to #lounge.
    Posted,
    /// The read or the claim errored; nothing was claimed, so the next
    /// sweep retries.
    Failed,
}

/// The answer to one session's key. Broadcast to every session in this
/// process; each picks out what is addressed to it. Sent by the replica
/// that ran the write, which is the one the actor is connected to.
#[derive(Clone, Debug)]
pub enum FieldEvent {
    Opened {
        user_id: Uuid,
        opened: Opened,
    },
    Refused {
        user_id: Uuid,
        refusal: FieldRefusal,
    },
    /// The write failed. Nothing was spent.
    Failed {
        user_id: Uuid,
    },
}

/// The answer to a session that asked for a board by its number.
#[derive(Debug)]
pub enum PastLoad {
    Board(Box<BoardView>),
    /// No board has that number.
    Gone,
    Failed,
}

#[derive(Clone)]
pub struct FieldService {
    db: Db,
    rules: FieldRules,
    /// The #lounge feed publisher. `None` in tests and in any process that
    /// runs without the activity broadcast; a board still clears, it just
    /// tells nobody.
    activity: Option<ActivityPublisher>,
    snapshot_tx: watch::Sender<Arc<FieldSnapshot>>,
    /// Held across a whole read-and-publish, so the snapshot only ever
    /// moves forward: this replica refreshes from its notify worker and
    /// from every write of its own, and a read that started first must
    /// not be the one that lands last.
    refresh_lock: Arc<Mutex<()>>,
    evt_tx: broadcast::Sender<FieldEvent>,
}

impl FieldService {
    pub fn new(db: Db, rules: FieldRules) -> Self {
        let (snapshot_tx, _) = watch::channel(Arc::new(FieldSnapshot::default()));
        let (evt_tx, _) = broadcast::channel(FIELD_EVENT_CAP);
        Self {
            db,
            rules,
            activity: None,
            snapshot_tx,
            refresh_lock: Arc::new(Mutex::new(())),
            evt_tx,
        }
    }

    pub fn with_activity(mut self, activity: ActivityPublisher) -> Self {
        self.activity = Some(activity);
        self
    }

    pub fn rules(&self) -> FieldRules {
        self.rules
    }

    /// The process-shared board, drained by every session's tick so no
    /// render ever queries for it.
    pub fn subscribe_snapshot(&self) -> watch::Receiver<Arc<FieldSnapshot>> {
        let mut rx = self.snapshot_tx.subscribe();
        // `subscribe` marks the current value as seen, which would leave a
        // session connecting to a quiet board with an empty tile until the
        // next open.
        rx.mark_changed();
        rx
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<FieldEvent> {
        self.evt_tx.subscribe()
    }

    /// What the notify worker subscribes to.
    pub const CHANNELS: &'static [Channel] = &[Channel::FieldChanged];

    /// Keep every replica's board in step with `field_changed`. A resync
    /// makes sure a board stands and re-reads it, retrying until it lands,
    /// so a write committed while the listener was reconnecting is not
    /// lost; a notify is a re-read.
    pub fn start_notify_worker(
        &self,
        mut signals: mpsc::UnboundedReceiver<Signal>,
    ) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            while let Some(signal) = signals.recv().await {
                match signal {
                    Signal::Resync => {
                        read_until_ok(Refresh::Field, || service.resync()).await;
                    }
                    Signal::Notify { .. } => {
                        if let Err(error) = service.refresh().await {
                            tracing::warn!(error = ?error, "failed to refresh the field");
                        }
                    }
                }
            }
        })
    }

    /// The seed and the reconnect catch-up: raise the first board on a
    /// database that has none, then read the field.
    pub async fn resync(&self) -> Result<()> {
        self.ensure_standing().await?;
        self.refresh().await
    }

    /// Raise the first board, a minefield, when there has never been one:
    /// every board after it is raised by a vote. Every replica may call it;
    /// the lock makes one of them raise.
    pub(super) async fn ensure_standing(&self) -> Result<()> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let standing = FieldBoard::lock_standing(&tx).await?;
        match (standing, FieldBoard::find_last_cleared(&*tx).await?) {
            (Some(_), _) | (None, Some(_)) => {}
            (None, None) => {
                // It opens at once: there is no vote to wait for.
                let board = FieldBoard::raise_in_tx(
                    &tx,
                    self.rules.minefield_params(OsRng.next_u64()),
                    Utc::now(),
                )
                .await?;
                tx.commit().await?;
                tracing::info!(number = board.number, "raised the first field board");
            }
        }
        Ok(())
    }

    /// Re-read the field and publish it: the standing board, or the vote
    /// that follows the last one. One repeatable-read
    /// transaction, so every cell's opener is among the hands read beside
    /// it, and one refresh at a time, so a later call publishes a later
    /// read.
    pub async fn refresh(&self) -> Result<()> {
        let _in_order = self.refresh_lock.lock().await;
        let mut client = self.db.get().await?;
        let tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await?;
        let stage = match FieldBoard::find_standing(&*tx).await? {
            Some(board) => Stage::Board(Box::new(read_board(&tx, &board).await?)),
            None => match FieldBoard::find_last_cleared(&*tx).await? {
                Some(cleared) => Stage::Vote(self.read_vote(&tx, &cleared).await?),
                None => Stage::Unread,
            },
        };
        // Every day somebody could still be waited on for: each session
        // holds an account's latest day against its own clock, for the
        // ration (which so holds across midnight) and for who still plays.
        let since = Utc::now().date_naive() - Days::new(u64::from(self.rules.lapse_days));
        let days = FieldMove::days_since(&*tx, since).await?;
        tx.commit().await?;
        self.snapshot_tx
            .send_replace(Arc::new(FieldSnapshot::new(stage, days)));
        Ok(())
    }

    /// The re-read after this replica's own write. A failure is this
    /// replica's board lagging until the write's notify lands, so it is
    /// logged and the answer still goes out.
    async fn refresh_after_write(&self) {
        if let Err(error) = self.refresh().await {
            tracing::warn!(error = ?error, "failed to refresh the field after a write");
        }
    }

    /// Play on a cell. Fire-and-forget: the key returns at once and the
    /// banner arrives with the answer.
    ///
    /// This is the orchestration layer: every refusal, every failure and
    /// the metrics are decided here, and [`Self::open_at`] below does
    /// nothing but the transaction.
    pub fn open_task(&self, user_id: Uuid, board_id: Uuid, cell: u32, play: Play) {
        let service = self.clone();
        let span = info_span!("field.open", user_id = %user_id, board_id = %board_id, cell);
        tokio::spawn(
            async move {
                match service
                    .open_at(user_id, board_id, cell, play, Utc::now())
                    .await
                {
                    Ok(opened) => {
                        match opened.what {
                            OpenedWhat::Cells(cells) => {
                                metrics::record_field_open(OpenResult::Opened);
                                metrics::record_field_cells_opened(cells);
                            }
                            OpenedWhat::Crater => metrics::record_field_open(OpenResult::Crater),
                        }
                        if let Some(cleared) = &opened.cleared {
                            metrics::record_field_board_cleared(opened.game);
                            metrics::record_field_rewards_paid(cleared.paid);
                            tracing::info!(
                                number = cleared.number,
                                game = opened.game.as_str(),
                                "a field board was cleared"
                            );
                            service.announce_cleared(user_id, cleared.clone());
                        }
                        // The opener's replica reads the board now, so
                        // the answer and what it changed land together;
                        // the notify does the same for every other one.
                        service.refresh_after_write().await;
                        let _ = service.evt_tx.send(FieldEvent::Opened { user_id, opened });
                    }
                    Err(FieldError::Refused(refusal)) => {
                        metrics::record_field_open(OpenResult::Refused(refusal));
                        let _ = service
                            .evt_tx
                            .send(FieldEvent::Refused { user_id, refusal });
                    }
                    Err(FieldError::Failed(error)) => {
                        metrics::record_field_open(OpenResult::Failed);
                        late_core::error_span!(
                            "field_open_failed",
                            error = ?error,
                            "failed to open a field cell"
                        );
                        let _ = service.evt_tx.send(FieldEvent::Failed { user_id });
                    }
                }
            }
            .instrument(span),
        );
    }

    /// The open transaction: lock the standing board, resolve the open
    /// against what is uncovered, claim the ration with the move row,
    /// write the cells, and when that was the last good cell clear the
    /// board, which opens the vote on the next. Every early return drops
    /// the transaction, which rolls it back, so a refusal spends nothing.
    ///
    /// The ration is asked last, after the open is resolved, and its
    /// refusal says nothing about the cell: somebody out of opens learns
    /// nothing by trying.
    pub(super) async fn open_at(
        &self,
        user_id: Uuid,
        board_id: Uuid,
        cell: u32,
        play: Play,
        now: DateTime<Utc>,
    ) -> Result<Opened, FieldError> {
        let today = now.date_naive();
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let board = lock_board(&tx, board_id, now).await?;
        let spec = read_spec(&tx, &board).await?;
        if cell >= spec.size.area() {
            return Err(anyhow::anyhow!("cell {cell} is off field board {}", board.number).into());
        }
        let cell_id = cell as i32;

        let uncovered_cells = FieldCell::list(&*tx, board.id).await?;
        let mut uncovered: Vec<bool> = (0..spec.size.area())
            .map(|cell| spec.is_fixed(cell))
            .collect();
        for open in &uncovered_cells {
            uncovered[open.cell as usize] = true;
        }
        let mut good = good_cells(&spec, &uncovered_cells);
        if uncovered[cell as usize] {
            return Err(FieldError::Refused(FieldRefusal::AlreadyOpen));
        }
        match FieldMark::find_in_tx(&tx, board.id, cell_id).await? {
            Some(FieldMarkKind::Flag) => {
                return Err(FieldError::Refused(FieldRefusal::Flagged {
                    game: board.game(),
                }));
            }
            Some(FieldMarkKind::Question) | None => {}
        }
        if spec
            .settled(|cell| good[cell as usize], cell)
            .contains(&cell)
        {
            return Err(FieldError::Refused(FieldRefusal::NothingThere));
        }

        let digit = match (&spec.answer, play) {
            (Answer::Quilt(quilt), Play::Place(digit)) => {
                let placed: HashMap<u32, Digit> = uncovered_cells
                    .iter()
                    .filter_map(|open| Some((open.cell as u32, Digit::new(open.adjacent as u8)?)))
                    .collect();
                let shown = |cell| match quilt.stitch(cell) {
                    quilt::Stitch::Given(digit) => Some(digit),
                    quilt::Stitch::Hole | quilt::Stitch::Blank(_) => placed.get(&cell).copied(),
                };
                if quilt::clash(spec.size, shown, cell, digit).is_some() {
                    return Err(FieldError::Refused(FieldRefusal::DigitSeen { digit }));
                }
                let tried = FieldMiss::list(&*tx, board.id)
                    .await?
                    .iter()
                    .any(|miss| miss.cell == cell_id && miss.digit == i16::from(digit.get()));
                if tried {
                    return Err(FieldError::Refused(FieldRefusal::DigitTried { digit }));
                }
                Some(i16::from(digit.get()))
            }
            (Answer::Minefield(_) | Answer::Mural(_), Play::Open | Play::Place(_))
            | (Answer::Quilt(_), Play::Open) => None,
        };

        let resolved = resolve(&spec, &uncovered, cell, play)?;
        let (outcome, cells, adjacent): (FieldOutcome, Vec<i32>, Vec<i16>) = match &resolved {
            Resolved::Opened(opened) => (
                FieldOutcome::Opened,
                opened.iter().map(|(cell, _)| *cell as i32).collect(),
                opened
                    .iter()
                    .map(|(_, adjacent)| i16::from(*adjacent))
                    .collect(),
            ),
            Resolved::Crater => (FieldOutcome::Crater, vec![cell_id], vec![0]),
            // The cell still wants its digit, so it stays open to everyone.
            Resolved::Miss => (FieldOutcome::Crater, vec![], vec![]),
        };
        let good_opened = match outcome {
            FieldOutcome::Opened => cells.len() as u32,
            FieldOutcome::Crater => 0,
        };

        let params = FieldMoveParams {
            board_id: board.id,
            user_id,
            cell: cell_id,
            digit,
            outcome,
            cells: good_opened as i32,
            day: today,
        };
        let Some(move_id) =
            FieldMove::claim_in_tx(&tx, params, i64::from(self.rules.daily_opens)).await?
        else {
            let used = FieldMove::day_use_by_user(&*tx, user_id, today).await?;
            return Err(FieldError::Refused(match used.crater {
                true => FieldRefusal::CraterToday { game: board.game() },
                false => FieldRefusal::RationSpent { game: board.game() },
            }));
        };
        match board.setup {
            FieldSetup::Minefield {
                safe_cell: None, ..
            } => {
                FieldBoard::set_safe_cell_in_tx(&tx, board.id, cell_id).await?;
            }
            FieldSetup::Minefield {
                safe_cell: Some(_), ..
            }
            | FieldSetup::Mural { .. }
            | FieldSetup::Quilt { .. } => {}
        }
        FieldCell::insert_in_tx(
            &tx,
            board.id,
            move_id,
            &cells,
            &adjacent,
            outcome == FieldOutcome::Crater,
        )
        .await?;
        // The marks go with the cells they were on, and with the blanks a
        // fill settles: nobody sees a mark there any more or can clear it,
        // and it would go on counting against its setter's day.
        if outcome == FieldOutcome::Opened {
            for cell in &cells {
                good[*cell as usize] = true;
            }
        }
        let settled = spec.settled(|cell| good[cell as usize], cell);
        let unmarked: Vec<i32> = cells
            .iter()
            .copied()
            .chain(settled.into_iter().map(|cell| cell as i32))
            .collect();
        FieldMark::clear_in_tx(&tx, board.id, &unmarked).await?;

        let good_before = uncovered_cells.iter().filter(|open| !open.crater).count() as u32;
        let reward_opens = i64::from(self.rules.reward_opens);
        let cleared = match good_before + good_opened == spec.total() {
            false => None,
            true => {
                if FieldBoard::clear_in_tx(&tx, board.id, now).await?.is_none() {
                    return Err(anyhow::anyhow!(
                        "field board {} was cleared under its own lock",
                        board.number
                    )
                    .into());
                }
                let hands = FieldMove::hands(&*tx, board.id).await?;
                // Everyone who put enough moves into the board, slips
                // included, is paid the same, here, so a board pays exactly
                // once.
                let mut paid = 0;
                for hand in &hands {
                    let moves = hand.good + hand.craters;
                    let user_id = match (hand.user_id, moves >= reward_opens) {
                        (Some(user_id), true) => user_id,
                        (Some(_), false) | (None, _) => continue,
                    };
                    UserChips::apply(
                        &*tx,
                        user_id,
                        ChipMove::FieldCleared,
                        self.rules.reward_chips,
                        &board.id.to_string(),
                    )
                    .await?;
                    paid += 1;
                }
                let mut top: Vec<(String, u32)> = hands
                    .iter()
                    .filter_map(|hand| Some((hand.username.clone()?, hand.good as u32)))
                    .collect();
                // Stable: hands level on good moves stay in the order they
                // joined.
                top.sort_by_key(|(_, good)| std::cmp::Reverse(*good));
                top.truncate(TOP_HANDS);
                // With no board standing, the house is voting.
                let Some(board) = FieldBoard::find_last_cleared(&*tx).await? else {
                    return Err(anyhow::anyhow!("no field board reads as cleared").into());
                };
                let vote = self.read_vote(&tx, &board).await?;
                Some(FieldClearedStory {
                    board_id: board.id,
                    number: board.number,
                    field: match &spec.answer {
                        Answer::Minefield(_) => ClearedField::Minefield,
                        Answer::Mural(picture) => ClearedField::Mural {
                            title: picture.title.clone(),
                        },
                        Answer::Quilt(_) => ClearedField::Quilt,
                    },
                    took: took(board.opens_at, now),
                    hands: hands.len() as u32,
                    cells: spec.total(),
                    craters: hands.iter().map(|hand| hand.craters).sum::<i64>() as u32,
                    top,
                    paid,
                    reward_opens: self.rules.reward_opens,
                    reward_chips: self.rules.reward_chips,
                    next: vote.options.iter().map(|option| option.game).collect(),
                    vote_closes_at: vote.closes_at,
                })
            }
        };
        let used = FieldMove::day_use_by_user(&*tx, user_id, today).await?;
        tx.commit().await?;

        Ok(Opened {
            game: board.game(),
            what: match outcome {
                FieldOutcome::Opened => OpenedWhat::Cells(good_opened),
                FieldOutcome::Crater => OpenedWhat::Crater,
            },
            ration: Ration::after(used, self.rules.daily_opens),
            cleared,
        })
    }

    /// The vote that follows `cleared`, as it stands.
    async fn read_vote(&self, tx: &Transaction<'_>, cleared: &FieldBoard) -> Result<VoteView> {
        let cleared_at = cleared
            .cleared_at
            .with_context(|| format!("field board {} is not cleared", cleared.number))?;
        Ok(VoteView::build(
            cleared,
            self.rules.next_opening(cleared_at),
            &FieldBoard::last_numbers(tx).await?,
            MuralPicture::count_unplayed(tx).await? > 0,
            &FieldVote::list(tx, cleared.id).await?,
        ))
    }

    /// Vote for what follows the cleared board `after`, or change a vote.
    /// Fire-and-forget like a mark: one that lands says so by showing up in
    /// the count.
    pub fn vote_task(&self, user_id: Uuid, after: Uuid, game: FieldGame) {
        let service = self.clone();
        let span =
            info_span!("field.vote", user_id = %user_id, after = %after, game = game.as_str());
        tokio::spawn(
            async move {
                match service.vote_at(user_id, after, game, Utc::now()).await {
                    Ok(()) => {
                        metrics::record_field_vote(VoteResult::Cast(game));
                        service.refresh_after_write().await;
                    }
                    Err(FieldError::Refused(refusal)) => {
                        metrics::record_field_vote(VoteResult::Refused(refusal));
                        let _ = service
                            .evt_tx
                            .send(FieldEvent::Refused { user_id, refusal });
                    }
                    Err(FieldError::Failed(error)) => {
                        metrics::record_field_vote(VoteResult::Failed);
                        late_core::error_span!(
                            "field_vote_failed",
                            error = ?error,
                            "failed to cast a field vote"
                        );
                        let _ = service.evt_tx.send(FieldEvent::Failed { user_id });
                    }
                }
            }
            .instrument(span),
        );
    }

    /// The vote transaction, under the field's lock so none lands after the
    /// count in [`Self::settle_vote`].
    pub(super) async fn vote_at(
        &self,
        user_id: Uuid,
        after: Uuid,
        game: FieldGame,
        now: DateTime<Utc>,
    ) -> Result<(), FieldError> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let standing = FieldBoard::lock_standing(&tx).await?;
        let cleared = match (standing, FieldBoard::find_last_cleared(&*tx).await?) {
            (None, Some(cleared)) if cleared.id == after => cleared,
            (Some(_), _) | (None, _) => return Err(FieldError::Refused(FieldRefusal::VoteClosed)),
        };
        let vote = self.read_vote(&tx, &cleared).await?;
        if !vote.is_open(now) {
            return Err(FieldError::Refused(FieldRefusal::VoteClosed));
        }
        if !vote.options.iter().any(|option| option.game == game) {
            return Err(anyhow::anyhow!("{} is not on the ballot", game.as_str()).into());
        }
        FieldVote::cast_in_tx(&tx, cleared.id, user_id, game).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Count a vote that has closed by `now` and raise the board it picked,
    /// open from the hour the vote closed. `None` when no vote is due.
    /// Every replica may call it; the lock makes one of them raise.
    pub(super) async fn settle_vote(&self, now: DateTime<Utc>) -> Result<Option<Raised>> {
        let mut client = self.db.get().await?;
        // Read before locking: nearly every sweep finds nothing to do.
        if FieldBoard::find_standing(&**client).await?.is_some() {
            return Ok(None);
        }
        let tx = client.transaction().await?;
        let standing = FieldBoard::lock_standing(&tx).await?;
        let cleared = match (standing, FieldBoard::find_last_cleared(&*tx).await?) {
            (None, Some(cleared)) => cleared,
            (Some(_), _) | (None, None) => return Ok(None),
        };
        let vote = self.read_vote(&tx, &cleared).await?;
        if vote.is_open(now) {
            return Ok(None);
        }
        let params = match vote.winner() {
            FieldGame::Minefield => self.rules.minefield_params(OsRng.next_u64()),
            FieldGame::Mural => {
                let picture = MuralPicture::draw_unplayed_in_tx(&tx)
                    .await?
                    .context("the mural won the vote with no picture to play")?;
                mural_params(&picture)
            }
            FieldGame::Quilt => {
                let (layout, seed) = (self.rules.quilt, OsRng.next_u64());
                // The lock is held through it. Nobody waits on it: no board
                // stands and the vote is closed.
                let quilt = tokio::task::spawn_blocking(move || Quilt::sew(layout, seed))
                    .await
                    .context("sewing a quilt")??;
                quilt_params(&quilt)
            }
        };
        let board = FieldBoard::raise_in_tx(&tx, params, vote.closes_at).await?;
        let pictures_left = MuralPicture::count_unplayed(&*tx).await?;
        tx.commit().await?;
        Ok(Some(Raised {
            number: board.number,
            game: board.game(),
            votes: vote.votes(),
            pictures_left,
        }))
    }

    /// Set or clear a cell's mark. Fire-and-forget like an open; a mark
    /// that lands says so by appearing on the board, so only a refusal or a
    /// failure answers.
    pub fn mark_task(&self, user_id: Uuid, board_id: Uuid, cell: u32, intent: MarkIntent) {
        let service = self.clone();
        let span = info_span!("field.mark", user_id = %user_id, board_id = %board_id, cell);
        tokio::spawn(
            async move {
                match service
                    .mark_at(user_id, board_id, cell, intent, Utc::now())
                    .await
                {
                    Ok(()) => {
                        metrics::record_field_mark(match intent {
                            MarkIntent::Set(kind) => MarkResult::Set(kind),
                            MarkIntent::Clear => MarkResult::Cleared,
                        });
                        service.refresh_after_write().await;
                    }
                    Err(FieldError::Refused(refusal)) => {
                        metrics::record_field_mark(MarkResult::Refused(refusal));
                        let _ = service
                            .evt_tx
                            .send(FieldEvent::Refused { user_id, refusal });
                    }
                    Err(FieldError::Failed(error)) => {
                        metrics::record_field_mark(MarkResult::Failed);
                        late_core::error_span!(
                            "field_mark_failed",
                            error = ?error,
                            "failed to mark a field cell"
                        );
                        let _ = service.evt_tx.send(FieldEvent::Failed { user_id });
                    }
                }
            }
            .instrument(span),
        );
    }

    /// The mark transaction, under the same lock as an open so the cap is
    /// exact and a mark never lands on a cell an open is uncovering.
    pub(super) async fn mark_at(
        &self,
        user_id: Uuid,
        board_id: Uuid,
        cell: u32,
        intent: MarkIntent,
        now: DateTime<Utc>,
    ) -> Result<(), FieldError> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let board = lock_board(&tx, board_id, now).await?;
        let spec = read_spec(&tx, &board).await?;
        if cell >= spec.size.area() {
            return Err(anyhow::anyhow!("cell {cell} is off field board {}", board.number).into());
        }
        let cell_id = cell as i32;
        match intent {
            MarkIntent::Clear => {
                FieldMark::clear_in_tx(&tx, board.id, &[cell_id]).await?;
            }
            MarkIntent::Set(kind) => {
                let marks = self.rules.marks_a_day(board.game());
                let uncovered = FieldCell::list(&*tx, board.id).await?;
                if uncovered.iter().any(|open| open.cell == cell_id) {
                    return Err(FieldError::Refused(FieldRefusal::AlreadyOpen));
                }
                let good = good_cells(&spec, &uncovered);
                if spec
                    .settled(|cell| good[cell as usize], cell)
                    .contains(&cell)
                {
                    return Err(FieldError::Refused(FieldRefusal::NothingThere));
                }
                let set = FieldMark::set_in_tx(
                    &tx,
                    board.id,
                    cell_id,
                    user_id,
                    kind,
                    now.date_naive(),
                    i64::from(marks),
                )
                .await?;
                if !set {
                    return Err(FieldError::Refused(FieldRefusal::MarkCap { marks }));
                }
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Read one board by its number for a session paging back through the
    /// boards the house has finished, and hand it to that session.
    /// Read on demand: a cleared board never changes.
    pub fn load_board_task(&self, number: i64, reply: mpsc::UnboundedSender<PastLoad>) {
        let service = self.clone();
        let span = info_span!("field.load_board", number);
        tokio::spawn(
            async move {
                let load = match service.board_by_number(number).await {
                    Ok(Some(board)) => PastLoad::Board(Box::new(board)),
                    Ok(None) => PastLoad::Gone,
                    Err(error) => {
                        late_core::error_span!(
                            "field_board_load_failed",
                            error = ?error,
                            "failed to load a field board"
                        );
                        PastLoad::Failed
                    }
                };
                // The session may have closed since it asked.
                let _ = reply.send(load);
            }
            .instrument(span),
        );
    }

    /// One board by its number, standing or cleared.
    pub(super) async fn board_by_number(&self, number: i64) -> Result<Option<BoardView>> {
        let mut client = self.db.get().await?;
        let tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await?;
        let view = match FieldBoard::find_by_number(&*tx, number).await? {
            Some(board) => Some(read_board(&tx, &board).await?),
            None => None,
        };
        tx.commit().await?;
        Ok(view)
    }

    /// Tell #lounge a board is cleared. Called once, by the replica whose
    /// open cleared it: the clear is a guarded status change in that
    /// open's transaction, so no other write can announce the same board.
    fn announce_cleared(&self, last_hand: Uuid, cleared: FieldClearedStory) {
        if let Some(activity) = &self.activity {
            activity.field_cleared_task(last_hand, cleared);
        }
    }

    /// The one background loop: raise the board a closed vote picked, then
    /// tell #lounge of a board that has opened. Every replica runs it; the
    /// lock in [`Self::settle_vote`] makes one of them raise and the claim
    /// in [`Self::claim_opening`] one of them post. The first
    /// sweep is at start, so a board that opened while no replica was up,
    /// or before this was built, is told as soon as one is.
    pub fn start_opening_task(&self) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                match service.settle_vote(Utc::now()).await {
                    Ok(None) => {}
                    Ok(Some(raised)) => {
                        metrics::record_field_board_raised(raised.game);
                        tracing::info!(
                            number = raised.number,
                            game = raised.game.as_str(),
                            votes = raised.votes,
                            pictures_left = raised.pictures_left,
                            "raised the field board the vote picked"
                        );
                    }
                    Err(error) => {
                        metrics::record_field_opening(OpeningOutcome::Failed);
                        late_core::error_span!(
                            "field_vote_settle_failed",
                            error = ?error,
                            "failed to raise the field board a vote picked"
                        );
                    }
                }
                match service.claim_opening(Utc::now()).await {
                    Ok(None) => {}
                    Ok(Some(opened)) => {
                        metrics::record_field_opening(OpeningOutcome::Posted);
                        tracing::info!(number = opened.number, "a field board opened");
                        if let Some(activity) = &service.activity {
                            activity.field_opened(opened);
                        }
                    }
                    Err(error) => {
                        metrics::record_field_opening(OpeningOutcome::Failed);
                        late_core::error_span!(
                            "field_opening_failed",
                            error = ?error,
                            "failed to claim a field board's opening"
                        );
                    }
                }
                tokio::time::sleep(OPENING_SWEEP_INTERVAL).await;
            }
        })
    }

    /// The standing board's opening, when it is due at `now` and this call
    /// claimed it: what #lounge is told, every number read from the rules.
    /// The claim's write is what tells every replica the board opened.
    pub(super) async fn claim_opening(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Option<FieldOpenedStory>> {
        let client = self.db.get().await?;
        // Read first: the claim's trigger notifies every replica even when
        // it updates nothing, so it is only run when it would land.
        let Some(board) = FieldBoard::find_standing(&**client).await? else {
            return Ok(None);
        };
        if board.announced_at.is_some() || now < board.opens_at {
            return Ok(None);
        }
        if !FieldBoard::claim_announcement(&**client, board.id, now).await? {
            return Ok(None);
        }
        Ok(Some(FieldOpenedStory {
            board_id: board.id,
            number: board.number,
            game: board.game(),
            daily_opens: u32::from(self.rules.daily_opens),
            reward_opens: self.rules.reward_opens,
            reward_chips: self.rules.reward_chips,
        }))
    }
}

/// The standing board under its lock, or the refusal for a session that
/// was looking at one that has since been cleared, or at one that does not
/// open until later.
async fn lock_board(
    tx: &Transaction<'_>,
    board_id: Uuid,
    now: DateTime<Utc>,
) -> Result<FieldBoard, FieldError> {
    let Some(board) = FieldBoard::lock_standing(tx).await? else {
        // It was cleared a moment ago and the house is voting.
        return Err(FieldError::Refused(FieldRefusal::BoardMoved));
    };
    match (board.id == board_id, now >= board.opens_at) {
        (true, true) => Ok(board),
        (true, false) => Err(FieldError::Refused(FieldRefusal::NotOpenYet {
            opens_at: board.opens_at,
        })),
        (false, _) => Err(FieldError::Refused(FieldRefusal::BoardMoved)),
    }
}

/// Which cells of the board are open and good, by index.
fn good_cells(spec: &Spec, uncovered: &[FieldCell]) -> Vec<bool> {
    let mut good = vec![false; spec.size.area() as usize];
    for open in uncovered {
        good[open.cell as usize] = !open.crater;
    }
    good
}

/// A board with its answer, a mural's picture read from the pool.
async fn read_spec(tx: &Transaction<'_>, board: &FieldBoard) -> Result<Spec> {
    match &board.setup {
        FieldSetup::Minefield {
            mines,
            seed,
            safe_cell,
        } => Spec::minefield(board, *mines, *seed, *safe_cell),
        FieldSetup::Mural { picture_id } => {
            Ok(Spec::mural(MuralPicture::get(tx, *picture_id).await?))
        }
        FieldSetup::Quilt { cells } => Spec::quilt(board, cells),
    }
}

/// Everything a board's view is made of, read on the caller's transaction.
async fn read_board(tx: &Transaction<'_>, board: &FieldBoard) -> Result<BoardView> {
    let spec = read_spec(tx, board).await?;
    let cells = FieldCell::list(tx, board.id).await?;
    let hands = FieldMove::hands(tx, board.id).await?;
    let log = FieldMove::recent(tx, board.id, LOG_ROWS).await?;
    let marks = FieldMark::list(tx, board.id).await?;
    let misses = FieldMiss::list(tx, board.id).await?;
    BoardView::build(board, &spec, &cells, hands, log, marks, &misses)
        .with_context(|| format!("reading field board {}", board.number))
}
