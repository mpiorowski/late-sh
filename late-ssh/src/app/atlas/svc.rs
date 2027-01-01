//! The atlas: orchestration. A player's command, what the clock has due and
//! a refresh of the map each start here, and here is every log line, every
//! beat and the one place a failure is told of. The work is in `service/`,
//! the rules in the folders beside it, and `late_core::models::atlas` owns
//! the tables.
//!
//! A ship comes in by the clock and nobody has to be there. The settle step
//! ([`AtlasService::settle_house_at`]) takes everything whose time has come.
//! Every replica runs it on a timer, and before every command and every read
//! of the map; the lock and the rows make each thing happen once.
//!
//! Distribution is the field's three channels: a `watch` for the map every
//! session reads, a `broadcast` for what belongs to one player, and the
//! `atlas_changed` Postgres notify (fired by triggers) so a write on one
//! replica reaches every other one.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::{db::Db, models::atlas::AtlasWorld};
use tokio::sync::{Mutex, broadcast, mpsc, watch};
use tokio::time::Instant;
use tracing::{Instrument, info_span};
use uuid::Uuid;

use super::fight::model::Fight;
use super::service::act::{self, Acted, Asked, Boarded};
use super::service::command::{
    AskId, CaptainAnswer, CaptainCommand, CaptainError, CaptainEvent, CaptainState,
};
use super::service::lease::{
    self, Checkpoint, Grip, LeaseId, Reached, TakeOver, Ticket, Tickets, UnderLease,
};
use super::service::public::{self, Hung};
use super::service::queue::Queue;
use super::service::rows::{HouseSnapshot, Unreadable};
use super::service::{report, settle};
use super::unit::CaptainId;
use super::voyage::model::Clock;
use crate::{
    metrics::{self, AtlasBeat},
    pg_listener::{Channel, Refresh, Signal, read_until_ok},
};

/// Answers are per-session and short-lived; a session this far behind reads
/// its captain again.
const ATLAS_EVENT_CAP: usize = 256;

/// How often every replica looks for what the clock has due: how late the
/// map can hear of a landing nobody asked about.
const SETTLE_INTERVAL: Duration = Duration::from_secs(10);

/// What an `atlas_changed` is about.
enum Changed {
    Map,
    /// Something of one captain's that no map shows.
    Captain(Uuid),
}

impl Changed {
    /// The payload is the captain's id, or nothing. After a resync anything
    /// may have changed, and the map says what of it matters.
    fn of(signal: &Signal) -> Changed {
        match signal {
            Signal::Resync => Changed::Map,
            Signal::Notify { payload, .. } => match Uuid::parse_str(payload) {
                Ok(user_id) => Changed::Captain(user_id),
                Err(_) => Changed::Map,
            },
        }
    }
}

#[derive(Clone)]
pub struct AtlasService {
    db: Db,
    /// How long an hour of flight takes (`Config::atlas_hour`).
    hour: Duration,
    house_tx: watch::Sender<Option<Arc<HouseSnapshot>>>,
    /// Held across a whole read-and-publish, so the snapshot only ever
    /// moves forward: this replica refreshes from its notify worker and
    /// from every write of its own, and a read that started first must not
    /// be the one that lands last. In it, the rows that did not read back and
    /// were reported: they are still there the next time.
    house_refresh_lock: Arc<Mutex<HashSet<Uuid>>>,
    captain_tx: broadcast::Sender<CaptainEvent>,
    /// The order in which what is written under a lease was sent.
    tickets: Tickets,
}

impl AtlasService {
    pub fn new(db: Db, hour: Duration) -> Self {
        let (house_tx, _) = watch::channel(None);
        let (captain_tx, _) = broadcast::channel(ATLAS_EVENT_CAP);
        Self {
            db,
            hour,
            house_tx,
            house_refresh_lock: Arc::new(Mutex::new(HashSet::new())),
            captain_tx,
            tickets: Tickets::default(),
        }
    }

    /// What the notify worker subscribes to.
    pub const CHANNELS: &'static [Channel] = &[Channel::AtlasChanged];

    /// Keep every replica's map in step with `atlas_changed`. A resync and
    /// a notify are the same re-read, a burst of changes collapses into
    /// one, and a failed read retries until it lands.
    pub fn start_notify_worker(
        &self,
        mut signals: mpsc::UnboundedReceiver<Signal>,
    ) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            while let Some(signal) = signals.recv().await {
                let mut is_map = false;
                let mut captains = HashSet::new();
                let mut next = Some(signal);
                while let Some(signal) = next {
                    tracing::debug!(signal = ?signal, "atlas changed");
                    match Changed::of(&signal) {
                        Changed::Map => is_map = true,
                        Changed::Captain(user_id) => {
                            captains.insert(user_id);
                        }
                    }
                    next = signals.try_recv().ok();
                }
                if is_map {
                    read_until_ok(Refresh::Atlas, || service.refresh_house_at(Utc::now())).await;
                }
                for user_id in captains {
                    let _ = service.captain_tx.send(CaptainEvent::Changed { user_id });
                }
                // Here and not in the refresh: nobody waits for it, and one
                // replica writes what it read in the order it read it.
                if is_map {
                    service.show_outside(Utc::now()).await;
                }
            }
        })
    }

    /// Write the map as this replica holds it for the web page. One that did
    /// not get through is made up for by the next change.
    async fn show_outside(&self, now: DateTime<Utc>) {
        match self.hang_house_at(now).await {
            Ok(Hung::New) => tracing::debug!("atlas written for the web"),
            Ok(Hung::Same) => {}
            Err(error) => {
                metrics::record_atlas(AtlasBeat::PublicWriteFailed);
                late_core::error_span!(
                    "atlas_public_write_failed",
                    error = ?error,
                    "failed to write the atlas for the web"
                );
            }
        }
    }

    /// Bring in the ships whose time has come and move the house's affairs
    /// on, whether or not anybody looks. The rows' notify is what carries it
    /// to every replica's map, this one's included.
    pub fn start_settle_task(&self) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                match service.settle_house_at(Utc::now()).await {
                    Ok(_) => {}
                    Err(error) => {
                        metrics::record_atlas(AtlasBeat::HouseSettleFailed);
                        late_core::error_span!(
                            "atlas_house_settle_failed",
                            error = ?error,
                            "failed to look at what the atlas clock has due"
                        );
                    }
                }
                tokio::time::sleep(SETTLE_INTERVAL).await;
            }
        })
    }

    /// The process-shared map, with everything drawn beside it. `None`
    /// until this replica has read it.
    pub fn subscribe_house(&self) -> watch::Receiver<Option<Arc<HouseSnapshot>>> {
        let mut rx = self.house_tx.subscribe();
        // `subscribe` marks the current value as seen, which would leave a
        // session with no map until the next ship moves.
        rx.mark_changed();
        rx
    }

    pub fn subscribe_captain_events(&self) -> broadcast::Receiver<CaptainEvent> {
        self.captain_tx.subscribe()
    }

    /// Read the player's captain, made new if there is none, with the
    /// reports they have not read and whoever is at the helm. The answer is
    /// the [`CaptainEvent::Captain`] with the id this hands back.
    pub fn load_captain_task(&self, user_id: Uuid, username: String) -> AskId {
        let service = self.clone();
        let ask = AskId::draw();
        let span = info_span!("atlas.load_captain", user_id = %user_id, username = %username);
        tokio::spawn(
            async move {
                let state = service.read_captain_state(user_id, &username).await;
                let _ = service.captain_tx.send(CaptainEvent::Captain {
                    user_id,
                    ask,
                    state,
                });
            }
            .instrument(span),
        );
        ask
    }

    /// Read the player's captain for the card on the hub, if they are one:
    /// a player who only walks past it is not made a captain. The answer,
    /// where there is one, is a [`CaptainEvent::Captain`] nobody waits for.
    pub fn find_captain_task(&self, user_id: Uuid, username: String) {
        let service = self.clone();
        let span = info_span!("atlas.find_captain", user_id = %user_id, username = %username);
        tokio::spawn(
            async move {
                match service.find_captain_at(user_id, Utc::now()).await {
                    Ok(None) => {}
                    Ok(Some(state)) => {
                        let _ = service.captain_tx.send(CaptainEvent::Captain {
                            user_id,
                            ask: AskId::draw(),
                            state: Some(Box::new(state)),
                        });
                    }
                    Err(error) => report::captain_unread(user_id, &username, &error),
                }
            }
            .instrument(span),
        );
    }

    /// Do what a player asked. The answer is the [`CaptainEvent::Answer`]
    /// with the id this hands back, and the captain as it left them is in
    /// it. `lease` is needed by whatever moves the ship or changes it
    /// ([`CaptainCommand::takes_the_helm`]).
    pub fn command_task(
        &self,
        queue: &Queue,
        user_id: Uuid,
        username: String,
        lease: Option<LeaseId>,
        command: CaptainCommand,
    ) -> AskId {
        let service = self.clone();
        let ask = AskId::draw();
        // Drawn before the task is, so it is the order they were sent in.
        let under = lease.map(|lease| UnderLease {
            lease,
            ticket: self.ticket(),
        });
        let mut turn = queue.join();
        let asks = report::command(&command);
        let span = info_span!("atlas.command", user_id = %user_id, username = %username, asks);
        tokio::spawn(
            async move {
                turn.come().await;
                let (answer, state) = match service
                    .command_at(user_id, under, command, turn.until, Utc::now())
                    .await
                {
                    Ok(Acted { done, log, unread }) => {
                        report::unread(&unread);
                        report::done(user_id, &username, &done);
                        report::log_lines(&log);
                        // This replica reads the map now, so the answer and
                        // what it changed land together; the notify is for
                        // the others, and for this one if the read fails.
                        if let Err(error) = service.refresh_house_at(Utc::now()).await {
                            tracing::warn!(error = ?error, "failed to refresh the atlas house after a command");
                        }
                        let state = service.read_captain_state(user_id, &username).await;
                        (CaptainAnswer::Done(done), state)
                    }
                    Err(CaptainError::Refused(refusal)) => {
                        metrics::record_atlas(report::refusal(refusal));
                        tracing::info!(user_id = %user_id, username = %username, asks, refusal = ?refusal, "atlas captain refused");
                        let state = service.read_captain_state(user_id, &username).await;
                        (CaptainAnswer::Refused(refusal), state)
                    }
                    Err(CaptainError::Failed(error)) => {
                        metrics::record_atlas(AtlasBeat::CaptainCommandFailed);
                        late_core::error_span!(
                            "atlas_captain_command_failed",
                            error = ?error,
                            user_id = %user_id,
                            username = %username,
                            asks,
                            "atlas captain command failed"
                        );
                        // What is in the way of it is likely in the way of
                        // this too: the asker reads the captain when it is
                        // ready to.
                        (CaptainAnswer::Failed, None)
                    }
                };
                let _ = service.captain_tx.send(CaptainEvent::Answer {
                    user_id,
                    ask,
                    answer,
                    state,
                });
            }
            .instrument(span),
        );
        ask
    }

    /// Take the helm of the player's ship, from another session of theirs
    /// if `take_over` says so. The answer is a [`CaptainEvent::HelmTaken`],
    /// [`CaptainEvent::HelmHeld`] or [`CaptainEvent::HelmUnreached`] with
    /// the lease this hands back.
    pub fn take_helm_task(
        &self,
        queue: &Queue,
        user_id: Uuid,
        username: String,
        take_over: TakeOver,
    ) -> LeaseId {
        let service = self.clone();
        let mut turn = queue.join();
        let lease = LeaseId::draw();
        let span = info_span!("atlas.take_helm", user_id = %user_id, username = %username, take_over = ?take_over);
        tokio::spawn(
            async move {
                turn.come().await;
                let reached = service
                    .take_helm_at(user_id, lease, take_over, Utc::now())
                    .await;
                if let Ok(boarded) = &reached {
                    report::unread(&boarded.mended);
                    report::log_lines(&boarded.log);
                }
                let answer = match reached {
                    Ok(Boarded {
                        reached: Reached::Taken { from },
                        mended,
                        log: _,
                    }) => {
                        metrics::record_atlas(match from {
                            Some(_) => AtlasBeat::HelmTakenOver,
                            None => AtlasBeat::HelmTaken,
                        });
                        tracing::info!(user_id = %user_id, username = %username, lease = ?lease, from = ?from, "atlas helm taken");
                        if let Some(from) = from {
                            // On another replica it hears of it through
                            // the row's notify.
                            let _ = service.captain_tx.send(CaptainEvent::HelmLost {
                                user_id,
                                lease: from,
                            });
                        }
                        CaptainEvent::HelmTaken {
                            user_id,
                            lease,
                            was_cut_off: mended
                                .iter()
                                .any(|unread| unread.what == Unreadable::Encounter),
                            state: service.read_captain_state(user_id, &username).await,
                        }
                    }
                    Ok(Boarded {
                        reached: Reached::Held(by),
                        mended: _,
                        log: _,
                    }) => {
                        // A session that waits for it asks every few
                        // seconds: counted, and no line in the log.
                        metrics::record_atlas(AtlasBeat::HelmHeld);
                        CaptainEvent::HelmHeld {
                            user_id,
                            lease,
                            by,
                            state: service.read_captain_state(user_id, &username).await,
                        }
                    }
                    Err(error) => {
                        report::helm_failed(user_id, "take", &error);
                        CaptainEvent::HelmUnreached { user_id, lease }
                    }
                };
                let _ = service.captain_tx.send(answer);
            }
            .instrument(span),
        );
        lease
    }

    /// Say that the session at the helm is still there, every
    /// [`lease::HEARTBEAT`]. `now` is when it says so, and the lease runs
    /// from there. One that does not get through is made up for by the next.
    pub fn keep_helm_task(&self, user_id: Uuid, lease: LeaseId, now: DateTime<Utc>) {
        let service = self.clone();
        tokio::spawn(async move {
            match service.keep_helm_at(user_id, lease, now).await {
                Ok(Grip::Kept) => service.tell_helm_kept(user_id, lease, now),
                Ok(Grip::Lost) => service.tell_helm_lost(user_id, lease),
                Err(error) => report::helm_failed(user_id, "keep", &error),
            }
        });
    }

    /// Store the running fight and keep the helm. Sent every few seconds of
    /// an unpaused fight and on every pause. `now` as in
    /// [`Self::keep_helm_task`].
    pub fn checkpoint_task(
        &self,
        user_id: Uuid,
        lease: LeaseId,
        fight: Box<Fight>,
        now: DateTime<Utc>,
    ) {
        let service = self.clone();
        // Drawn before the task is, so it is the order they were sent in.
        let under = UnderLease {
            lease,
            ticket: self.ticket(),
        };
        tokio::spawn(async move {
            match service.checkpoint_at(user_id, under, &fight, now).await {
                Ok(Checkpoint::Stored) => service.tell_helm_kept(user_id, lease, now),
                Ok(Checkpoint::Overtaken) => {
                    tracing::debug!(user_id = %user_id, beat = fight.beat.0, "atlas checkpoint overtaken");
                }
                Ok(Checkpoint::HelmLost) => service.tell_helm_lost(user_id, lease),
                Err(error) => {
                    metrics::record_atlas(AtlasBeat::CheckpointFailed);
                    late_core::error_span!(
                        "atlas_checkpoint_failed",
                        error = ?error,
                        user_id = %user_id,
                        beat = fight.beat.0,
                        "failed to store a running atlas fight"
                    );
                }
            }
        });
    }

    /// Leave the helm, so the next session finds it free, with the fight as
    /// it stands if one is running: a checkpoint of its own could come after
    /// the helm is left, and be nobody's. Tried again for as long as the queue
    /// waits for it, for the fight's sake. A session that never says so is gone
    /// when its lease runs out.
    pub fn leave_helm_task(
        &self,
        queue: &Queue,
        user_id: Uuid,
        lease: LeaseId,
        running: Option<Box<Fight>>,
    ) {
        let service = self.clone();
        // Drawn before the task is, so it is the order they were sent in.
        let under = UnderLease {
            lease,
            ticket: self.ticket(),
        };
        let mut turn = queue.join();
        tokio::spawn(async move {
            turn.come().await;
            let mut pause = Duration::from_secs(1);
            loop {
                match service
                    .leave_helm_at(user_id, under, running.as_deref())
                    .await
                {
                    Ok(()) => return,
                    Err(error) => report::helm_failed(user_id, "leave", &error),
                }
                if Instant::now() + pause >= turn.until {
                    return;
                }
                tokio::time::sleep(pause).await;
                pause *= 2;
            }
        });
    }

    fn tell_helm_kept(&self, user_id: Uuid, lease: LeaseId, since: DateTime<Utc>) {
        let _ = self.captain_tx.send(CaptainEvent::HelmKept {
            user_id,
            lease,
            since,
        });
    }

    fn tell_helm_lost(&self, user_id: Uuid, lease: LeaseId) {
        metrics::record_atlas(AtlasBeat::HelmLost);
        tracing::info!(user_id = %user_id, lease = ?lease, "atlas helm lost");
        let _ = self
            .captain_tx
            .send(CaptainEvent::HelmLost { user_id, lease });
    }

    /// The captain as stored now, for an answer.
    async fn read_captain_state(&self, user_id: Uuid, username: &str) -> Option<Box<CaptainState>> {
        match self.load_captain_at(user_id, Utc::now()).await {
            Ok(state) => Some(Box::new(state)),
            Err(error) => {
                report::captain_unread(user_id, username, &error);
                None
            }
        }
    }

    /// The clock the rules go by, for what a page works out for itself.
    pub(super) fn clock(&self, now: DateTime<Utc>) -> Clock {
        Clock {
            now,
            hour: self.hour,
        }
    }

    pub(super) fn ticket(&self) -> Ticket {
        self.tickets.draw()
    }

    pub(super) async fn load_captain_at(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<CaptainState> {
        let world = self.settle_house_at(now).await?;
        let me = CaptainId(user_id);
        let mut client = self.db.get().await?;
        act::meet_captain(&mut client, &world, me, now).await?;
        act::read_captain(&mut client, &world, me).await
    }

    pub(super) async fn find_captain_at(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<CaptainState>> {
        let world = self.settle_house_at(now).await?;
        let mut client = self.db.get().await?;
        act::find_captain(&mut client, &world, CaptainId(user_id)).await
    }

    pub(super) async fn command_at(
        &self,
        user_id: Uuid,
        under: Option<UnderLease>,
        command: CaptainCommand,
        until: Instant,
        now: DateTime<Utc>,
    ) -> Result<Acted, CaptainError> {
        // Its own transactions, so a refusal below undoes nothing of it.
        self.settle_house_at(now).await?;
        let mut client = self.db.get().await.context("reaching the database")?;
        let asked = Asked {
            me: CaptainId(user_id),
            under,
            until,
            clock: self.clock(now),
        };
        act::run(&mut client, asked, command).await
    }

    pub(super) async fn take_helm_at(
        &self,
        user_id: Uuid,
        lease: LeaseId,
        take_over: TakeOver,
        now: DateTime<Utc>,
    ) -> Result<Boarded> {
        let world = self.settle_house_at(now).await?;
        let me = CaptainId(user_id);
        let mut client = self.db.get().await?;
        act::meet_captain(&mut client, &world, me, now).await?;
        act::take_helm(&mut client, &world, me, lease, take_over, self.clock(now)).await
    }

    pub(super) async fn keep_helm_at(
        &self,
        user_id: Uuid,
        lease: LeaseId,
        now: DateTime<Utc>,
    ) -> Result<Grip> {
        let client = self.db.get().await?;
        lease::keep(&**client, CaptainId(user_id), lease, now).await
    }

    pub(super) async fn leave_helm_at(
        &self,
        user_id: Uuid,
        under: UnderLease,
        running: Option<&Fight>,
    ) -> Result<()> {
        let client = self.db.get().await?;
        lease::leave(&**client, CaptainId(user_id), under, running).await
    }

    pub(super) async fn checkpoint_at(
        &self,
        user_id: Uuid,
        under: UnderLease,
        fight: &Fight,
        now: DateTime<Utc>,
    ) -> Result<Checkpoint> {
        let client = self.db.get().await?;
        lease::checkpoint(&**client, CaptainId(user_id), under, fight, now).await
    }

    /// Do what the clock has due, log and count it, and hand back the world
    /// that is played. A ship that could not be brought in is logged here
    /// and tried again by the next call. An error is the database out of
    /// reach, or the house not up to date: then nobody may go by it.
    pub(super) async fn settle_house_at(&self, now: DateTime<Utc>) -> Result<AtlasWorld> {
        let glimpse = self.house_tx.borrow().clone();
        let mut client = self.db.get().await?;
        let glimpse = glimpse.as_ref().map(|house| &house.map);
        let settled = settle::settle(&mut client, glimpse, self.clock(now)).await?;
        report::settled(&settled);
        settled.house.context("settling the atlas house")?;
        Ok(settled.world)
    }

    pub(super) async fn hang_house_at(&self, now: DateTime<Utc>) -> Result<Hung> {
        let Some(house) = self.house_tx.borrow().clone() else {
            return Ok(Hung::Same);
        };
        let client = self.db.get().await?;
        public::hang(&**client, &house, now).await
    }

    /// Re-read the house's map and publish it, one refresh at a time.
    pub(super) async fn refresh_house_at(&self, now: DateTime<Utc>) -> Result<()> {
        let mut reported = self.house_refresh_lock.lock().await;
        let world = self.settle_house_at(now).await?;
        let mut client = self.db.get().await?;
        let (house, mut unread) = act::read_house(&mut client, world, now).await?;
        unread.retain(|row| reported.insert(row.id));
        report::unread(&unread);
        self.house_tx.send_replace(Some(Arc::new(house)));
        Ok(())
    }
}
