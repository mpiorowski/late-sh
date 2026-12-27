//! The atlas: orchestration. A launch, a landing and a gift are each one
//! transaction under the atlas's lock; this module owns every refusal,
//! every log line, the metrics and the process-shared map every session
//! draws from. `late_core::models::atlas` owns the tables, `world.rs` and
//! `expedition.rs` the rules, `records.rs` the way from one to the other.
//!
//! A ship lands by the clock and nobody has to be there. The settle step
//! ([`AtlasService::settle_at`]) takes every trip whose time has come, in
//! landing order, and works each out against the map as the one before it
//! left it. Every replica runs it on a timer, and before every command and
//! every read of the map; the lock and the rows make a trip land once.
//!
//! Distribution is the field's three channels: a `watch` for the map every
//! session reads, a `broadcast` for what belongs to one player, and the
//! `atlas_changed` Postgres notify (fired by triggers) so a write on one
//! replica reaches every other one.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use late_core::{
    db::Db,
    models::atlas::{
        AtlasAloft, AtlasFind, AtlasGift, AtlasOutpost, AtlasShip, AtlasTrip, AtlasTripParams,
        AtlasWorld,
    },
};
use rand_core::{OsRng, RngCore};
use tokio::sync::{Mutex, broadcast, mpsc, watch};
use tokio_postgres::{GenericClient, IsolationLevel, Transaction};
use tracing::{Instrument, info_span};
use uuid::Uuid;

use super::expedition::{
    BadGround, Chart, Delivery, Hours, Loadout, Misfit, Outcome, Outpost, Reach, Refusal, RollSeed,
    Salvage, ShipPoints, check_ground, plan, resolve,
};
use super::name::SiteName;
use super::records::{
    self, AtlasSnapshot, Grounds, Landing, MapRows, PlayerShip, Voyage, coord, salvage, spot,
    stored_salvage,
};
use super::world::{Coord, SiteSlot};
use crate::{
    app::deadchannel::runner::svc::RunnerLooks,
    metrics::{self, AtlasBeat},
    pg_listener::{Channel, Refresh, Signal, read_until_ok},
};

/// Answers are per-session and short-lived; a session this far behind has
/// bigger problems than a stale banner.
const ATLAS_EVENT_CAP: usize = 64;

/// How often every replica looks for ships that have landed: how late the
/// map can hear of a landing nobody asked about.
const SETTLE_INTERVAL: Duration = Duration::from_secs(10);

/// How the player split their ship, which need not add up: the service
/// makes a [`Loadout`] of it or refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    pub fuel: u8,
    pub scanner: u8,
    pub hold: u8,
}

/// Salvage somebody puts into an outpost: some, never none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gift(Salvage);

impl Gift {
    pub fn new(salvage: Salvage) -> Option<Gift> {
        match salvage {
            Salvage(0) => None,
            salvage => Some(Gift(salvage)),
        }
    }
}

/// What a player asks of the atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtlasCommand {
    Launch {
        target: Coord,
        split: Split,
    },
    /// Look at what a trip came back with.
    Open {
        trip_id: Uuid,
    },
    /// Name a site they found.
    Name {
        at: Coord,
        slot: SiteSlot,
        name: SiteName,
    },
    /// Buy the ship's next point.
    Upgrade,
    /// Lay out an outpost and put the first salvage in it.
    StartOutpost {
        at: Coord,
        gift: Gift,
    },
    /// Put salvage into one being built. No more is taken than it needs.
    Deliver {
        at: Coord,
        gift: Gift,
    },
}

/// What a command that went through did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtlasDone {
    Launched(Voyage),
    Opened(Landing),
    Named {
        at: Coord,
        slot: SiteSlot,
        name: SiteName,
    },
    Upgraded {
        to: ShipPoints,
    },
    OutpostStarted {
        at: Coord,
        delivery: Delivery,
    },
    Delivered {
        at: Coord,
        delivery: Delivery,
    },
}

/// Why a command did not happen. Every arm is a rule the player can act on,
/// and a refusal writes nothing and spends nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasRefusal {
    /// The split is not the whole ship and no more.
    Misfit(Misfit),
    /// The ship cannot go there, or the player may not build there.
    Route(Refusal),
    /// Their ship is out.
    InTheAir,
    /// No landing of theirs by that id is waiting to be opened.
    NothingToOpen,
    /// Nobody has found that site.
    NotFound,
    /// Somebody else found it.
    NotTheFinder,
    /// They named it before.
    AlreadyNamed,
    /// The ship is as big as a ship gets.
    FullSize,
    NotEnoughSalvage {
        cost: Salvage,
        have: Salvage,
    },
    BadGround(BadGround),
    /// Nobody is building there.
    NoOutpost,
    /// It is built and takes no more.
    AlreadyStanding,
}

/// A command that did not land: a rule said no, or the database did. Only
/// the first is the player's business.
#[derive(Debug)]
pub enum AtlasError {
    Refused(AtlasRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for AtlasError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

impl From<tokio_postgres::Error> for AtlasError {
    fn from(error: tokio_postgres::Error) -> Self {
        Self::Failed(error.into())
    }
}

/// What one player is told. Broadcast to every session in this process;
/// each picks out what is addressed to it. Sent by the replica that ran the
/// command, which is the one the player is connected to.
#[derive(Clone, Debug)]
pub enum AtlasEvent {
    /// Their own ship, read just now: the answer to
    /// [`AtlasService::load_ship_task`], and sent ahead of the answer to
    /// every command.
    Ship {
        user_id: Uuid,
        ship: PlayerShip,
    },
    Done {
        user_id: Uuid,
        done: AtlasDone,
    },
    Refused {
        user_id: Uuid,
        refusal: AtlasRefusal,
    },
    /// The database failed. Nothing was spent.
    Failed {
        user_id: Uuid,
    },
}

impl AtlasEvent {
    /// Whose business it is.
    pub fn user_id(&self) -> Uuid {
        match self {
            AtlasEvent::Ship { user_id, .. }
            | AtlasEvent::Done { user_id, .. }
            | AtlasEvent::Refused { user_id, .. }
            | AtlasEvent::Failed { user_id } => *user_id,
        }
    }
}

#[derive(Clone)]
pub struct AtlasService {
    db: Db,
    /// How long an hour of flight takes (`Config::atlas_hour`).
    hour: Duration,
    /// Who is a runner, for [`Self::reach`].
    runners_rx: watch::Receiver<RunnerLooks>,
    snapshot_tx: watch::Sender<Option<Arc<AtlasSnapshot>>>,
    /// Held across a whole read-and-publish, so the snapshot only ever
    /// moves forward: this replica refreshes from its notify worker and
    /// from every write of its own, and a read that started first must not
    /// be the one that lands last.
    refresh_lock: Arc<Mutex<()>>,
    evt_tx: broadcast::Sender<AtlasEvent>,
}

impl AtlasService {
    pub fn new(db: Db, hour: Duration, runners_rx: watch::Receiver<RunnerLooks>) -> Self {
        let (snapshot_tx, _) = watch::channel(None);
        let (evt_tx, _) = broadcast::channel(ATLAS_EVENT_CAP);
        Self {
            db,
            hour,
            runners_rx,
            snapshot_tx,
            refresh_lock: Arc::new(Mutex::new(())),
            evt_tx,
        }
    }

    /// The process-shared map. `None` until this replica has read it.
    pub fn subscribe_snapshot(&self) -> watch::Receiver<Option<Arc<AtlasSnapshot>>> {
        let mut rx = self.snapshot_tx.subscribe();
        // `subscribe` marks the current value as seen, which would leave a
        // session with no map until the next ship moves.
        rx.mark_changed();
        rx
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<AtlasEvent> {
        self.evt_tx.subscribe()
    }

    /// How far a player may go: past the wall for a standing deadchannel
    /// runner, by the directory `App::is_runner` reads.
    pub fn reach(&self, user_id: Uuid) -> Reach {
        match self.runners_rx.borrow().contains_key(&user_id) {
            true => Reach::Deep,
            false => Reach::Near,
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
                tracing::debug!(signal = ?signal, "atlas changed");
                while let Ok(signal) = signals.try_recv() {
                    tracing::debug!(signal = ?signal, "atlas changed");
                }
                read_until_ok(Refresh::Atlas, || service.refresh_at(Utc::now())).await;
            }
        })
    }

    /// Land the ships whose time has come, whether or not anybody looks.
    /// The rows' notify is what carries a landing to every replica's map,
    /// this one's included.
    pub fn start_settle_task(&self) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                match service.settle_at(Utc::now()).await {
                    Ok(_) => {}
                    Err(error) => {
                        metrics::record_atlas(AtlasBeat::SettleFailed);
                        late_core::error_span!(
                            "atlas_settle_failed",
                            error = ?error,
                            "failed to land the atlas ships that are due"
                        );
                    }
                }
                tokio::time::sleep(SETTLE_INTERVAL).await;
            }
        })
    }

    /// Re-read the map and publish it. One repeatable-read transaction, so
    /// a ship is in the air or its sector is lit and never both or neither,
    /// and one refresh at a time, so a later call publishes a later read.
    pub(super) async fn refresh_at(&self, now: DateTime<Utc>) -> Result<()> {
        let _in_order = self.refresh_lock.lock().await;
        let world = self.settle_at(now).await?;
        let mut client = self.db.get().await?;
        let tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await?;
        let rows = MapRows {
            world,
            surveys: AtlasTrip::surveys(&*tx, world.id).await?,
            finds: AtlasFind::list(&*tx, world.id).await?,
            outposts: AtlasOutpost::list(&*tx, world.id).await?,
            gifts: AtlasGift::list(&*tx, world.id).await?,
            aloft: AtlasTrip::list_aloft(&*tx, world.id).await?,
        };
        tx.commit().await?;
        let snapshot = AtlasSnapshot::read(rows)?;
        self.snapshot_tx.send_replace(Some(Arc::new(snapshot)));
        Ok(())
    }

    /// Land every ship that is due, and hand back the open world, raising
    /// one if none is. One transaction under the atlas's lock: a second
    /// caller finds nothing left to land.
    pub(super) async fn settle_at(&self, now: DateTime<Utc>) -> Result<AtlasWorld> {
        let mut client = self.db.get().await?;
        // Nearly every call finds nothing to do, and takes no lock.
        if let Some(world) = AtlasWorld::find_open(&**client).await?
            && AtlasTrip::list_due(&**client, world.id, now)
                .await?
                .is_empty()
        {
            return Ok(world);
        }
        let tx = client.transaction().await?;
        let (world, raised) = match AtlasWorld::lock_open(&tx).await? {
            Some(world) => (world, false),
            None => (
                AtlasWorld::raise_in_tx(&tx, OsRng.next_u64() as i64, now).await?,
                true,
            ),
        };
        let landed = land_due(&tx, &world, now).await?;
        tx.commit().await?;
        if raised {
            tracing::info!(world_id = %world.id, "opened an atlas world");
        }
        for landed in landed {
            landed.report();
        }
        Ok(world)
    }

    /// Read the player's own ship, for a session opening the atlas or one
    /// whose ship has left the map's `aloft`. The answer is an
    /// [`AtlasEvent::Ship`].
    pub fn load_ship_task(&self, user_id: Uuid, username: String) {
        let service = self.clone();
        let span = info_span!("atlas.load_ship", user_id = %user_id, username = %username);
        tokio::spawn(
            async move {
                match service.load_ship_at(user_id, Utc::now()).await {
                    Ok(ship) => {
                        let _ = service.evt_tx.send(AtlasEvent::Ship { user_id, ship });
                    }
                    Err(error) => {
                        metrics::record_atlas(AtlasBeat::Failed);
                        late_core::error_span!(
                            "atlas_ship_load_failed",
                            error = ?error,
                            user_id = %user_id,
                            username = %username,
                            "failed to read an atlas ship"
                        );
                        let _ = service.evt_tx.send(AtlasEvent::Failed { user_id });
                    }
                }
            }
            .instrument(span),
        );
    }

    pub(super) async fn load_ship_at(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<PlayerShip> {
        let world = self.settle_at(now).await?;
        let mut client = self.db.get().await?;
        let tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await?;
        let ship = AtlasShip::find_by_user(&*tx, world.id, user_id).await?;
        let aloft = AtlasTrip::find_aloft_by_user(&*tx, world.id, user_id).await?;
        let landed = AtlasTrip::list_unopened_by_user(&*tx, world.id, user_id).await?;
        tx.commit().await?;
        PlayerShip::read(&records::world(&world), ship, aloft, &landed)
    }

    /// Do what a player asked. Fire-and-forget: the key returns at once,
    /// and their ship and the answer arrive as [`AtlasEvent`]s.
    ///
    /// This is the orchestration layer: every outcome is logged, counted
    /// and answered here, and [`Self::act_at`] does nothing but the work.
    pub fn act_task(&self, user_id: Uuid, username: String, command: AtlasCommand) {
        let service = self.clone();
        let span =
            info_span!("atlas.act", user_id = %user_id, username = %username, command = ?command);
        tokio::spawn(
            async move {
                let answer = match service.act_at(user_id, command, Utc::now()).await {
                    Ok(done) => {
                        report_done(user_id, &username, &done);
                        AtlasEvent::Done { user_id, done }
                    }
                    Err(AtlasError::Refused(refusal)) => {
                        metrics::record_atlas(AtlasBeat::Refused);
                        tracing::info!(user_id = %user_id, username = %username, refusal = ?refusal, "atlas command refused");
                        AtlasEvent::Refused { user_id, refusal }
                    }
                    Err(AtlasError::Failed(error)) => {
                        metrics::record_atlas(AtlasBeat::Failed);
                        late_core::error_span!(
                            "atlas_command_failed",
                            error = ?error,
                            user_id = %user_id,
                            username = %username,
                            "atlas command failed"
                        );
                        AtlasEvent::Failed { user_id }
                    }
                };
                // The player's replica reads the map now, so the answer and
                // what it changed land together; the notify does the same
                // for every other one, and for this one if the read fails.
                if let Err(error) = service.refresh_at(Utc::now()).await {
                    tracing::warn!(error = ?error, "failed to refresh the atlas after a command");
                }
                match service.load_ship_at(user_id, Utc::now()).await {
                    Ok(ship) => {
                        let _ = service.evt_tx.send(AtlasEvent::Ship { user_id, ship });
                    }
                    Err(error) => {
                        tracing::warn!(error = ?error, user_id = %user_id, username = %username, "failed to read an atlas ship after a command");
                    }
                }
                let _ = service.evt_tx.send(answer);
            }
            .instrument(span),
        );
    }

    pub(super) async fn act_at(
        &self,
        user_id: Uuid,
        command: AtlasCommand,
        now: DateTime<Utc>,
    ) -> Result<AtlasDone, AtlasError> {
        // Its own transaction, so a refusal below does not undo a landing.
        let world = self.settle_at(now).await?;
        match command {
            AtlasCommand::Launch { target, split } => {
                self.launch(&world, user_id, target, split, now).await
            }
            AtlasCommand::Open { trip_id } => self.open(&world, user_id, trip_id, now).await,
            AtlasCommand::Name { at, slot, name } => {
                self.name(&world, user_id, at, slot, name).await
            }
            AtlasCommand::Upgrade => self.upgrade(&world, user_id).await,
            AtlasCommand::StartOutpost { at, gift } => {
                self.start_outpost(&world, user_id, at, gift, now).await
            }
            AtlasCommand::Deliver { at, gift } => {
                self.deliver(&world, user_id, at, gift, now).await
            }
        }
    }

    async fn launch(
        &self,
        world: &AtlasWorld,
        user_id: Uuid,
        target: Coord,
        split: Split,
        now: DateTime<Utc>,
    ) -> Result<AtlasDone, AtlasError> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        AtlasWorld::lock_open(&tx).await?;
        AtlasShip::ensure_in_tx(&tx, world.id, user_id, i16::from(ShipPoints::START.get())).await?;
        let ship = AtlasShip::find_by_user(&*tx, world.id, user_id)
            .await?
            .context("the ship just ensured is gone")?;
        let points = records::ship_points(ship.points)?;
        let loadout = match Loadout::new(points, split.fuel, split.scanner, split.hold) {
            Ok(loadout) => loadout,
            Err(misfit) => return Err(AtlasError::Refused(AtlasRefusal::Misfit(misfit))),
        };
        let chart = read_chart(&*tx, world.id).await?;
        let grounds = Grounds::read(&AtlasOutpost::list(&*tx, world.id).await?)?;
        let plan = match plan(
            &records::world(world),
            &chart,
            &grounds.bases,
            target,
            loadout,
            self.reach(user_id),
        ) {
            Ok(plan) => plan,
            Err(refusal) => return Err(AtlasError::Refused(AtlasRefusal::Route(refusal))),
        };
        let Hours(hours) = plan.flight.hours();
        let flight = chrono::Duration::from_std(self.hour * hours).context("timing a flight")?;
        let launched = AtlasTrip::launch_in_tx(
            &tx,
            AtlasTripParams {
                world_id: world.id,
                user_id,
                target: spot(plan.target),
                base: spot(plan.from),
                distance: i16::from(plan.distance.0),
                fuel: i16::from(loadout.fuel().0),
                scanner: i16::from(loadout.scanner()),
                hold: i16::from(loadout.hold()),
                roll_seed: OsRng.next_u64() as i64,
                launched_at: now,
                lands_at: now + flight,
            },
        )
        .await?;
        let trip = match launched {
            Some(trip) => trip,
            None => return Err(AtlasError::Refused(AtlasRefusal::InTheAir)),
        };
        tx.commit().await?;
        Ok(AtlasDone::Launched(Voyage::read(&trip)?))
    }

    async fn open(
        &self,
        world: &AtlasWorld,
        user_id: Uuid,
        trip_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<AtlasDone, AtlasError> {
        let client = self.db.get().await?;
        match AtlasTrip::open_by_user(&**client, world.id, user_id, trip_id, now).await? {
            Some(landed) => Ok(AtlasDone::Opened(Landing::read(
                &records::world(world),
                &landed,
            )?)),
            None => Err(AtlasError::Refused(AtlasRefusal::NothingToOpen)),
        }
    }

    async fn name(
        &self,
        world: &AtlasWorld,
        user_id: Uuid,
        at: Coord,
        slot: SiteSlot,
        name: SiteName,
    ) -> Result<AtlasDone, AtlasError> {
        let client = self.db.get().await?;
        let (sector, number) = (spot(at), i16::from(slot.number()));
        let named =
            AtlasFind::name_by_user(&**client, world.id, user_id, sector, number, name.as_str())
                .await?;
        if named {
            return Ok(AtlasDone::Named { at, slot, name });
        }
        let refusal = match AtlasFind::find_at(&**client, world.id, sector, number).await? {
            None => AtlasRefusal::NotFound,
            Some(find) => match find.finder.is_some_and(|finder| finder.user_id == user_id) {
                true => AtlasRefusal::AlreadyNamed,
                false => AtlasRefusal::NotTheFinder,
            },
        };
        Err(AtlasError::Refused(refusal))
    }

    async fn upgrade(&self, world: &AtlasWorld, user_id: Uuid) -> Result<AtlasDone, AtlasError> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        AtlasWorld::lock_open(&tx).await?;
        let (points, have) = match AtlasShip::find_by_user(&*tx, world.id, user_id).await? {
            Some(ship) => (records::ship_points(ship.points)?, salvage(ship.salvage)?),
            None => (ShipPoints::START, Salvage(0)),
        };
        let upgrade = match points.upgrade() {
            Some(upgrade) => upgrade,
            None => return Err(AtlasError::Refused(AtlasRefusal::FullSize)),
        };
        let upgraded = AtlasShip::upgrade_in_tx(
            &tx,
            world.id,
            user_id,
            i16::from(upgrade.to.get()),
            stored_salvage(upgrade.cost)?,
        )
        .await?;
        if !upgraded {
            return Err(AtlasError::Refused(AtlasRefusal::NotEnoughSalvage {
                cost: upgrade.cost,
                have,
            }));
        }
        tx.commit().await?;
        Ok(AtlasDone::Upgraded { to: upgrade.to })
    }

    async fn start_outpost(
        &self,
        world: &AtlasWorld,
        user_id: Uuid,
        at: Coord,
        gift: Gift,
        now: DateTime<Utc>,
    ) -> Result<AtlasDone, AtlasError> {
        self.check_wall(user_id, at)?;
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        AtlasWorld::lock_open(&tx).await?;
        let chart = read_chart(&*tx, world.id).await?;
        let grounds = Grounds::read(&AtlasOutpost::list(&*tx, world.id).await?)?;
        match check_ground(&chart, &grounds.bases, &grounds.rising, at) {
            Ok(()) => {}
            Err(ground) => return Err(AtlasError::Refused(AtlasRefusal::BadGround(ground))),
        }
        let outpost = AtlasOutpost::start_in_tx(&tx, world.id, spot(at)).await?;
        let delivery = give(&tx, world.id, user_id, &outpost, gift, now).await?;
        tx.commit().await?;
        Ok(AtlasDone::OutpostStarted { at, delivery })
    }

    async fn deliver(
        &self,
        world: &AtlasWorld,
        user_id: Uuid,
        at: Coord,
        gift: Gift,
        now: DateTime<Utc>,
    ) -> Result<AtlasDone, AtlasError> {
        self.check_wall(user_id, at)?;
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        AtlasWorld::lock_open(&tx).await?;
        let outposts = AtlasOutpost::list(&*tx, world.id).await?;
        let outpost = match outposts.iter().find(|outpost| outpost.at == spot(at)) {
            None => return Err(AtlasError::Refused(AtlasRefusal::NoOutpost)),
            Some(outpost) => match outpost.stood_at {
                Some(_) => return Err(AtlasError::Refused(AtlasRefusal::AlreadyStanding)),
                None => outpost,
            },
        };
        let delivery = give(&tx, world.id, user_id, outpost, gift, now).await?;
        tx.commit().await?;
        Ok(AtlasDone::Delivered { at, delivery })
    }

    /// Nobody builds where their ship may not go.
    fn check_wall(&self, user_id: Uuid, at: Coord) -> Result<(), AtlasError> {
        match (self.reach(user_id), at.is_deep()) {
            (Reach::Near, true) => Err(AtlasError::Refused(AtlasRefusal::Route(
                Refusal::BeyondTheWall,
            ))),
            (Reach::Near, false) | (Reach::Deep, true | false) => Ok(()),
        }
    }
}

/// What the players know of the map, as the rows stand.
async fn read_chart(client: &impl GenericClient, world_id: Uuid) -> Result<Chart> {
    let surveys = AtlasTrip::surveys(client, world_id).await?;
    let finds = AtlasFind::list(client, world_id).await?;
    records::chart(&surveys, &finds)
}

/// A trip that just settled, for the log and the counters.
struct Landed {
    aloft: AtlasAloft,
    outcome: Outcome,
}

/// Settle every trip that is due, in landing order, each against the chart
/// the one before it left. The caller holds the atlas's lock.
async fn land_due(
    tx: &Transaction<'_>,
    world: &AtlasWorld,
    now: DateTime<Utc>,
) -> Result<Vec<Landed>> {
    let due = AtlasTrip::list_due(tx, world.id, now).await?;
    if due.is_empty() {
        return Ok(Vec::new());
    }
    let map = records::world(world);
    let mut chart = read_chart(tx, world.id).await?;
    let mut landed = Vec::with_capacity(due.len());
    for aloft in due {
        let trip = &aloft.trip;
        let target = coord(trip.target)?;
        let voyage = Voyage::read(trip)?;
        let outcome = resolve(
            &map,
            target,
            chart.survey(target),
            voyage.loadout,
            voyage.distance,
            RollSeed(trip.roll_seed as u64),
        );
        let brought = stored_salvage(outcome.salvage())?;
        let end = records::trip_end(outcome);
        if !AtlasTrip::settle_in_tx(tx, trip.id, end, brought, now).await? {
            bail!(
                "atlas trip {} settled under the lock it was read in",
                trip.id
            );
        }
        for (slot, _) in outcome.finds() {
            if !AtlasFind::claim_in_tx(tx, world.id, trip, i16::from(slot.number())).await? {
                bail!("atlas trip {} found a site that has a finder", trip.id);
            }
        }
        // An account that is gone has no ship to load.
        if let Some(user_id) = trip.user_id {
            AtlasShip::credit_in_tx(tx, world.id, user_id, brought).await?;
        }
        chart.record(target, outcome);
        landed.push(Landed { aloft, outcome });
    }
    Ok(landed)
}

impl Landed {
    fn report(&self) {
        metrics::record_atlas(match self.outcome {
            Outcome::TurnedBack { .. } => AtlasBeat::LandedTurnedBack,
            Outcome::Found { .. } => AtlasBeat::LandedFound,
            Outcome::Uncovered { .. } => AtlasBeat::LandedUncovered,
            Outcome::SalvageOnly { .. } => AtlasBeat::LandedSalvage,
            Outcome::Nothing => AtlasBeat::LandedEmpty,
        });
        for (slot, site) in self.outcome.finds() {
            metrics::record_atlas(AtlasBeat::SiteFound);
            if site.signal.is_source() {
                tracing::info!(trip_id = %self.aloft.trip.id, slot = ?slot, "the atlas source was found");
            }
        }
        let captain = self.aloft.captain.as_ref();
        tracing::info!(
            trip_id = %self.aloft.trip.id,
            user_id = ?captain.map(|captain| captain.user_id),
            username = ?captain.map(|captain| &captain.username),
            x = self.aloft.trip.target.x,
            y = self.aloft.trip.target.y,
            outcome = records::trip_end(self.outcome).as_str(),
            salvage = self.outcome.salvage().0,
            "atlas ship landed"
        );
    }
}

/// Move a gift off a player's ship and into an outpost still being built.
/// The caller holds the atlas's lock.
async fn give(
    tx: &Transaction<'_>,
    world_id: Uuid,
    user_id: Uuid,
    outpost: &AtlasOutpost,
    gift: Gift,
    now: DateTime<Utc>,
) -> Result<Delivery, AtlasError> {
    let delivery = Outpost::with(salvage(outpost.paid)?).deliver(gift.0);
    let taken = stored_salvage(delivery.taken)?;
    if !AtlasShip::spend_in_tx(tx, world_id, user_id, taken).await? {
        let have = match AtlasShip::find_by_user(tx, world_id, user_id).await? {
            Some(ship) => salvage(ship.salvage)?,
            None => Salvage(0),
        };
        return Err(AtlasError::Refused(AtlasRefusal::NotEnoughSalvage {
            cost: delivery.taken,
            have,
        }));
    }
    let stood_at = match delivery.outpost.is_standing() {
        true => Some(now),
        false => None,
    };
    AtlasOutpost::give_in_tx(tx, outpost.id, user_id, taken, stood_at).await?;
    Ok(delivery)
}

/// Count and log a command that went through.
fn report_done(user_id: Uuid, username: &str, done: &AtlasDone) {
    match done {
        AtlasDone::Launched(voyage) => {
            metrics::record_atlas(AtlasBeat::Launched);
            tracing::info!(user_id = %user_id, username = %username, target = ?voyage.target, distance = voyage.distance.0, lands_at = %voyage.lands_at, "atlas ship launched");
        }
        AtlasDone::Opened(landing) => {
            metrics::record_atlas(AtlasBeat::Opened);
            tracing::info!(user_id = %user_id, username = %username, trip_id = %landing.trip_id, "atlas landing opened");
        }
        AtlasDone::Named { at, slot, name } => {
            metrics::record_atlas(AtlasBeat::Named);
            tracing::info!(user_id = %user_id, username = %username, at = ?at, slot = ?slot, name = name.as_str(), "atlas site named");
        }
        AtlasDone::Upgraded { to } => {
            metrics::record_atlas(AtlasBeat::Upgraded);
            tracing::info!(user_id = %user_id, username = %username, points = to.get(), "atlas ship upgraded");
        }
        AtlasDone::OutpostStarted { at, delivery } => {
            metrics::record_atlas(AtlasBeat::OutpostStarted);
            report_gift(user_id, username, *at, *delivery);
        }
        AtlasDone::Delivered { at, delivery } => {
            metrics::record_atlas(AtlasBeat::Delivered);
            report_gift(user_id, username, *at, *delivery);
        }
    }
}

fn report_gift(user_id: Uuid, username: &str, at: Coord, delivery: Delivery) {
    let standing = delivery.outpost.is_standing();
    if standing {
        metrics::record_atlas(AtlasBeat::OutpostStanding);
    }
    tracing::info!(user_id = %user_id, username = %username, at = ?at, salvage = delivery.taken.0, paid = delivery.outpost.paid().0, standing, "salvage put into an atlas outpost");
}
