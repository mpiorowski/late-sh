//! The bulletin's I/O and its tick: the process's cache of the week's item
//! stamps, the read behind the modal, the mark's write when it is closed,
//! and the once-a-tick decision to pop. Every metric and log line of the
//! domain is here.

use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use chrono::{DateTime, Utc};
use late_core::db::Db;
use late_core::models::bulletin::{BulletinEntry, BulletinItem};
use late_core::models::user::User;
use tokio::sync::{broadcast, mpsc, watch};
use tracing::Instrument;
use uuid::Uuid;

use super::state::{
    Ask, BulletinModal, BulletinState, Quiet, RETRY, Trigger, floor, pop_due, unread, window_start,
};
use crate::app::common::away::session_is_away;
use crate::app::common::primitives::Banner;
use crate::app::state::App;
use crate::metrics::{self, BulletinOpenResult};
use crate::pg_listener::{Channel, Refresh, Signal, read_until_ok};

/// How many events a session may fall behind before it loses the oldest.
/// At the pop time every quiet session on the pod asks inside one tick and
/// every answer rides this channel, so it is sized above the pod's session
/// ceiling (`SCALE.md`, about 225): a burst that fits loses nobody.
const EVENT_CHANNEL_CAP: usize = 512;

/// What the service tells the sessions of this replica.
#[derive(Clone, Debug)]
pub(crate) enum BulletinEvent {
    /// The answer to one session's ask, `ask` being the id it was made
    /// under (`Ask`).
    Open {
        user_id: Uuid,
        ask: Uuid,
        trigger: Trigger,
        outcome: Outcome,
    },
    /// The account closed its bulletin, here or on a sibling session: it
    /// has read everything up to `mark`.
    Seen { user_id: Uuid, mark: DateTime<Utc> },
}

#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    /// The week's entries, with the moment after which one is new to the
    /// account and the mark the row holds.
    Ready {
        entries: Arc<Vec<BulletinEntry>>,
        floor: DateTime<Utc>,
        mark: Option<DateTime<Utc>>,
    },
    /// A pop with nothing to show: the account read it elsewhere, turned
    /// the pop off, or the item that made it due is gone. `mark` is what
    /// the row holds.
    NothingDue {
        mark: Option<DateTime<Utc>>,
    },
    Failed,
}

/// How one read came out, before the orchestration layer maps it to a
/// metric and an outcome.
enum Read {
    Ready {
        entries: Vec<BulletinEntry>,
        floor: DateTime<Utc>,
        mark: Option<DateTime<Utc>>,
    },
    /// A pop whose items the account's mark already covers.
    AlreadySeen { mark: Option<DateTime<Utc>> },
    /// A pop with no item behind it at all.
    Nothing { mark: Option<DateTime<Utc>> },
    /// A pop for an account whose row says it wants none: the tweak, saved
    /// where this session's profile has not heard (another replica).
    TurnedOff { mark: Option<DateTime<Utc>> },
}

#[derive(Clone)]
pub struct BulletinService {
    db: Db,
    event_tx: broadcast::Sender<BulletinEvent>,
    stamps_tx: watch::Sender<Arc<Vec<DateTime<Utc>>>>,
}

impl BulletinService {
    pub fn new(db: Db) -> Self {
        let (event_tx, _) = broadcast::channel(EVENT_CHANNEL_CAP);
        let (stamps_tx, _) = watch::channel(Arc::new(Vec::new()));
        Self {
            db,
            event_tx,
            stamps_tx,
        }
    }

    /// What the notify worker subscribes to.
    pub const CHANNELS: &'static [Channel] = &[Channel::BulletinChanged];

    /// Keep this replica's copy of the week's stamps in step with
    /// `bulletin_items`. Every insert and delete fires `bulletin_changed`
    /// (migration 312), routed here by the process listener, so an item
    /// written on any replica reaches every session. A resync and a notify
    /// are the same re-read, and a failed read retries until it lands: the
    /// resync read is what seeds this replica.
    pub fn start_notify_worker(
        &self,
        mut signals: mpsc::UnboundedReceiver<Signal>,
    ) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            while signals.recv().await.is_some() {
                while signals.try_recv().is_ok() {}
                read_until_ok(Refresh::Bulletin, || service.refresh_stamps()).await;
            }
        })
    }

    /// One re-read of the week's stamps into the shared cache. A stamp
    /// that ages past the week stays until the next item: every reader
    /// floors at the week itself.
    #[tracing::instrument(skip(self))]
    pub(crate) async fn refresh_stamps(&self) -> Result<()> {
        let client = self.db.get().await?;
        let stamps = BulletinItem::list_stamps_since(&client, window_start(Utc::now())).await?;
        self.stamps_tx.send_replace(Arc::new(stamps));
        Ok(())
    }

    /// Ask for the bulletin; the answer arrives as a [`BulletinEvent`]
    /// carrying the id returned here. Nothing is claimed or written: the
    /// account's mark moves when the modal is closed (`acknowledge`).
    fn request(&self, user_id: Uuid, trigger: Trigger) -> Uuid {
        let ask = Uuid::now_v7();
        let service = self.clone();
        tokio::spawn(
            async move {
                let outcome = service.resolve(user_id, trigger).await;
                let _ = service.event_tx.send(BulletinEvent::Open {
                    user_id,
                    ask,
                    trigger,
                    outcome,
                });
            }
            .instrument(tracing::info_span!("bulletin.open", user_id = %user_id, ?trigger)),
        );
        ask
    }

    /// The one place an ask's metrics and log lines live.
    async fn resolve(&self, user_id: Uuid, trigger: Trigger) -> Outcome {
        match self.read(user_id, trigger, Utc::now()).await {
            Ok(Read::Ready {
                entries,
                floor,
                mark,
            }) => {
                metrics::record_bulletin_open(match trigger {
                    Trigger::Pop => BulletinOpenResult::Pop,
                    Trigger::Command => BulletinOpenResult::Command,
                    Trigger::Row => BulletinOpenResult::Row,
                });
                Outcome::Ready {
                    entries: Arc::new(entries),
                    floor,
                    mark,
                }
            }
            Ok(Read::AlreadySeen { mark }) => {
                metrics::record_bulletin_open(BulletinOpenResult::AlreadySeen);
                Outcome::NothingDue { mark }
            }
            Ok(Read::Nothing { mark }) => {
                metrics::record_bulletin_open(BulletinOpenResult::Nothing);
                Outcome::NothingDue { mark }
            }
            Ok(Read::TurnedOff { mark }) => {
                metrics::record_bulletin_open(BulletinOpenResult::TurnedOff);
                Outcome::NothingDue { mark }
            }
            Err(error) => {
                metrics::record_bulletin_open(BulletinOpenResult::Failed);
                late_core::error_span!(
                    "bulletin_open_failed",
                    error = ?error,
                    %user_id,
                    "failed to read the bulletin"
                );
                Outcome::Failed
            }
        }
    }

    /// The week's entries for one account. `/bulletin` and the row always
    /// get them; a pop gets them only while the account wants one and
    /// something it has not read was posted by the last pop time, both
    /// checked again here against the rows, since the session asked on a
    /// mirror.
    async fn read(&self, user_id: Uuid, trigger: Trigger, now: DateTime<Utc>) -> Result<Read> {
        let client = self.db.get().await?;
        let reader = User::bulletin_reader(&client, user_id).await?;
        let (account_created, mark) = (reader.created, reader.seen);
        let entries = BulletinItem::list_entries_since(&client, window_start(now)).await?;
        let floor = floor(mark, account_created, now);
        match trigger {
            Trigger::Command | Trigger::Row => Ok(Read::Ready {
                entries,
                floor,
                mark,
            }),
            Trigger::Pop if !reader.pop => Ok(Read::TurnedOff { mark }),
            Trigger::Pop => {
                let stamps: Vec<DateTime<Utc>> =
                    entries.iter().map(|entry| entry.created).collect();
                let unmarked = super::state::floor(None, account_created, now);
                match (
                    pop_due(&stamps, floor, now),
                    pop_due(&stamps, unmarked, now),
                ) {
                    (true, _) => Ok(Read::Ready {
                        entries,
                        floor,
                        mark,
                    }),
                    (false, true) => Ok(Read::AlreadySeen { mark }),
                    (false, false) => Ok(Read::Nothing { mark }),
                }
            }
        }
    }

    /// The account closed a bulletin whose newest entry was `through`:
    /// store it, then tell this replica's sessions. Fire-and-forget, so
    /// the failure is logged here. The write only moves the mark forward,
    /// so two sessions closing at once need no claim.
    fn acknowledge(&self, user_id: Uuid, through: DateTime<Utc>) {
        let service = self.clone();
        tokio::spawn(
            async move {
                match service.store_seen(user_id, through).await {
                    Ok(()) => {
                        let _ = service.event_tx.send(BulletinEvent::Seen {
                            user_id,
                            mark: through,
                        });
                    }
                    Err(error) => {
                        late_core::error_span!(
                            "bulletin_seen_failed",
                            error = ?error,
                            %user_id,
                            "failed to store the bulletin mark"
                        );
                    }
                }
            }
            .instrument(tracing::info_span!("bulletin.seen", user_id = %user_id)),
        );
    }

    async fn store_seen(&self, user_id: Uuid, through: DateTime<Utc>) -> Result<()> {
        let client = self.db.get().await?;
        User::advance_bulletin_seen(&client, user_id, through).await
    }
}

impl BulletinState {
    /// Built at session start from the account's row as the login read it.
    pub(crate) fn new(
        service: BulletinService,
        mark: Option<DateTime<Utc>>,
        account_created: DateTime<Utc>,
    ) -> Self {
        let rx = service.event_tx.subscribe();
        let stamps_rx = service.stamps_tx.subscribe();
        Self {
            service,
            rx,
            stamps_rx,
            mark,
            account_created,
            modal: None,
            awaiting: None,
            retry_after: None,
            unread: 0,
        }
    }
}

/// Once per world tick: the answers and siblings' closes, the `now` row's
/// count, and the pop when one is due and the screen is quiet.
/// True when anything a frame shows moved.
pub(crate) fn tick(app: &mut App) -> bool {
    let mut changed = drain_events(app);

    let stamps = app.bulletin.stamps_rx.borrow_and_update().clone();
    let now = Utc::now();
    let floor = floor(app.bulletin.mark, app.bulletin.account_created, now);
    let count = unread(&stamps, floor);
    if count != app.bulletin.unread {
        app.bulletin.unread = count;
        changed = true;
    }

    let may_ask = app.bulletin.awaiting.is_none()
        && app.bulletin.modal.is_none()
        && match app.bulletin.retry_after {
            Some(at) => Instant::now() >= at,
            None => true,
        };
    // The tweak turns the pop off, not the bulletin: the row above still
    // counts, and `/bulletin` still opens it.
    let wanted = app.profile_state.profile().bulletin_pop;
    if wanted && may_ask && pop_due(&stamps, floor, now) && quiet(app).holds() {
        ask(app, Trigger::Pop);
    }
    changed
}

/// The `now` row: open the bulletin because its reader asked.
pub(crate) fn open_from_row(app: &mut App) {
    open_by_hand(app, Trigger::Row);
}

/// `/bulletin`, on the key that sent it (`chat/input.rs`), so the modal is
/// up before the next key of the same burst is read.
pub(crate) fn open_from_command(app: &mut App) {
    open_by_hand(app, Trigger::Command);
}

/// Close the modal, and store what the account has now read.
pub(crate) fn close(app: &mut App) {
    match app.bulletin.close_modal() {
        Some(through) => app.bulletin.service.acknowledge(app.user_id, through),
        None => {}
    }
}

fn open_by_hand(app: &mut App, trigger: Trigger) {
    app.bulletin.modal = Some(BulletinModal::loading(trigger));
    ask(app, trigger);
}

/// Send one ask and wait on its answer. An earlier ask still in flight is
/// let go: its answer carries another id.
fn ask(app: &mut App, trigger: Trigger) {
    let id = app.bulletin.service.request(app.user_id, trigger);
    app.bulletin.awaiting = Some(Ask { trigger, id });
}

fn drain_events(app: &mut App) -> bool {
    use tokio::sync::broadcast::error::TryRecvError;
    let mut changed = false;
    let mut lagged = false;
    loop {
        let event = match app.bulletin.rx.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Lagged(_)) => {
                // The oldest events were dropped; the newest are still
                // here, and this session's answer may be one of them.
                // Settled once they are read, below.
                lagged = true;
                continue;
            }
            Err(TryRecvError::Empty | TryRecvError::Closed) => break,
        };
        match event {
            BulletinEvent::Open {
                user_id,
                ask,
                trigger,
                outcome,
            } => {
                if user_id != app.user_id {
                    continue;
                }
                // Any answer about this account carries its row's mark.
                match &outcome {
                    Outcome::Ready {
                        mark: Some(mark), ..
                    }
                    | Outcome::NothingDue { mark: Some(mark) } => app.bulletin.note_seen(*mark),
                    Outcome::Ready { mark: None, .. }
                    | Outcome::NothingDue { mark: None }
                    | Outcome::Failed => {}
                }
                // Only the answer this session still waits for opens
                // anything: a closed spinner dropped its ask, and a
                // sibling's pop is the sibling's.
                if app.bulletin.awaiting != Some(Ask { trigger, id: ask }) {
                    continue;
                }
                app.bulletin.awaiting = None;
                changed = true;
                show(app, trigger, outcome);
            }
            BulletinEvent::Seen { user_id, mark } => {
                if user_id != app.user_id {
                    continue;
                }
                app.bulletin.note_seen(mark);
                // A pop still up here that shows nothing newer was read on
                // the sibling: it closes on its own.
                let read_elsewhere = match &app.bulletin.modal {
                    Some(modal) => {
                        modal.trigger == Trigger::Pop
                            && modal.through.is_some_and(|through| through <= mark)
                    }
                    None => false,
                };
                if read_elsewhere {
                    app.bulletin.modal = None;
                }
                changed = true;
            }
        }
    }
    // An answer this session still waits on after a lag was among what
    // was dropped, and waiting on would never ask again. A pop is owed
    // still, after the pause every ask that showed nothing takes; an ask
    // by hand is sent again, so its spinner never stays.
    match (lagged, app.bulletin.awaiting) {
        (
            true,
            Some(Ask {
                trigger: Trigger::Pop,
                ..
            }),
        ) => {
            app.bulletin.awaiting = None;
            app.bulletin.retry_after = Some(Instant::now() + RETRY);
        }
        (
            true,
            Some(Ask {
                trigger: trigger @ (Trigger::Command | Trigger::Row),
                ..
            }),
        ) => ask(app, trigger),
        (true, None) | (false, Some(_) | None) => {}
    }
    changed
}

/// One awaited answer, one arm per outcome.
fn show(app: &mut App, trigger: Trigger, outcome: Outcome) {
    match (outcome, trigger) {
        (Outcome::Ready { entries, floor, .. }, Trigger::Pop) => {
            // Both may have moved while the read ran. A sibling may have
            // read it (its `Seen` landed first) or the pop was turned off
            // meanwhile: nothing is owed, and the
            // next ask waits like any that showed nothing. Or the screen
            // filled: dropped, and asked again once it is quiet.
            let stamps: Vec<DateTime<Utc>> = entries.iter().map(|entry| entry.created).collect();
            let still_due = app.profile_state.profile().bulletin_pop
                && pop_due(&stamps, session_floor(app, floor), Utc::now());
            match (still_due, quiet(app).holds()) {
                (true, true) => {
                    app.bulletin.modal = Some(modal_of(app, &entries, floor, trigger));
                }
                (true, false) => {}
                (false, true | false) => {
                    app.bulletin.retry_after = Some(Instant::now() + RETRY);
                }
            }
        }
        (Outcome::Ready { entries, floor, .. }, Trigger::Command | Trigger::Row) => {
            app.bulletin.modal = Some(modal_of(app, &entries, floor, trigger));
        }
        (Outcome::NothingDue { .. } | Outcome::Failed, Trigger::Pop) => {
            app.bulletin.retry_after = Some(Instant::now() + RETRY);
        }
        (Outcome::NothingDue { .. } | Outcome::Failed, Trigger::Command | Trigger::Row) => {
            app.bulletin.modal = None;
            app.banner = Some(Banner::error("Could not read the bulletin"));
        }
    }
}

/// The modal for a read. What is new is judged against the later of the
/// row's floor and this session's own mark: a bulletin closed a moment ago
/// is read here before its write has landed.
fn modal_of(
    app: &App,
    entries: &[BulletinEntry],
    floor: DateTime<Utc>,
    trigger: Trigger,
) -> BulletinModal {
    BulletinModal::of(entries, session_floor(app, floor), trigger)
}

/// A read's floor, moved up to this session's own mark when that is later.
fn session_floor(app: &App, floor: DateTime<Utc>) -> DateTime<Utc> {
    match app.bulletin.mark {
        Some(mark) => floor.max(mark),
        None => floor,
    }
}

/// The session as a pop sees it. Read through each domain's own surface.
fn quiet(app: &App) -> Quiet {
    let idle = app.last_active_at.elapsed();
    Quiet {
        opening_done: !app.show_splash && app.clubhouse.tutorial_settled(),
        overlay_open: app.foreground_overlay_open()
            || app.paper.is_opening()
            || app.chat.has_overlay()
            || app.chat.has_image_modal()
            || app.home.arrange
            || app.home.kind_picker.is_some()
            || app.layout_list.is_some(),
        composing: app.chat.is_composing()
            || app.chat.has_unsent_draft()
            || app.chat.news.composing()
            || app.chat.cyberspace.room_composing()
            || app.chat.discover.is_filtering(),
        watching: app.video.is_open()
            || app.voice.is_joined(app.user_id)
            || app.haunt.breakthrough_playing(),
        // The world tick runs this ahead of `sync_away`, so the rule is
        // read, not the flag it last set.
        away: session_is_away(idle, app.sent_away),
        idle,
        screen: app.screen,
    }
}

#[cfg(test)]
#[path = "svc_test.rs"]
mod svc_test;
