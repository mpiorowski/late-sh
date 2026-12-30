//! What the tests that need a database share: a house with a world open and
//! two players in it. The clock is handed in, so a ship comes in the moment a
//! test says it is time, and the world has a fixed seed, so a sector is what
//! it was the last time the test ran. A captain is put where a test needs
//! them through the one way a captain is stored, and everything after that
//! goes through the service.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use late_core::models::atlas::{AtlasCaptain, AtlasRest, AtlasSector, AtlasWorld, AtlasWorldState};
use late_core::models::user::User;
use late_core::test_utils::{TestDb, create_test_user};
use tokio::time::Instant;

use super::act::Acted;
use super::command::{CaptainCommand, CaptainDone, CaptainError, CaptainRefusal, CaptainState};
use super::lease::{LeaseId, Reached, TakeOver, UnderLease};
use super::ledger::Ledger;
use super::queue::PATIENCE;
use super::rows::{self, HouseSnapshot};
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::model::Habit;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::house::bearing;
use crate::app::atlas::house::model::{Deed, HouseMap};
use crate::app::atlas::records::spot;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::svc::AtlasService;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::model::{Cargo, Encounter, HelmOrder, Situation, Told, Voyage};
use crate::app::atlas::world::{Coord, Dice, Distance, HOME, Stream, World, WorldSeed};
use crate::test_helpers::new_test_db;

const SEED: WorldSeed = WorldSeed(7);
const HOUR: Duration = Duration::from_secs(5);

pub(in crate::app::atlas) struct House {
    pub(in crate::app::atlas) test_db: TestDb,
    pub(in crate::app::atlas) svc: AtlasService,
    pub(in crate::app::atlas) kira: User,
    pub(in crate::app::atlas) ola: User,
    /// When the world opened.
    pub(in crate::app::atlas) start: DateTime<Utc>,
}

/// A house with a map to read.
pub(in crate::app::atlas) async fn house() -> House {
    let test_db = new_test_db().await;
    let kira = create_test_user(&test_db.db, "kira").await;
    let ola = create_test_user(&test_db.db, "ola").await;
    let start = Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap();
    let mut client = test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    AtlasWorld::raise_in_tx(&tx, SEED.0 as i64, start)
        .await
        .expect("open a world");
    tx.commit().await.expect("commit");
    drop(client);
    let svc = AtlasService::new(test_db.db.clone(), HOUR);
    svc.refresh_house_at(start).await.expect("a first look");
    House {
        test_db,
        svc,
        kira,
        ola,
        start,
    }
}

pub(in crate::app::atlas) fn sky() -> World {
    World::new(SEED)
}

/// The nearest sector this far out or farther that holds what is asked for.
pub(in crate::app::atlas) fn sector_with(away: u8, wanted: impl Fn(Encounter) -> bool) -> Coord {
    Coord::all()
        .filter(|at| at.distance(HOME) >= Distance(away))
        .filter(|at| wanted(encounter::holds(&sky(), *at).encounter))
        .min_by_key(|at| at.distance(HOME))
        .expect("a sector like that")
}

/// The station nearest to home.
pub(in crate::app::atlas) fn a_station() -> (Coord, StationId) {
    let sky = sky();
    let nearest = sky
        .stations()
        .iter()
        .min_by_key(|station| station.at.distance(HOME));
    let station = nearest.expect("every world has its stations");
    (station.at, station.kind)
}

/// What an outpost at `at` takes to stand.
pub(in crate::app::atlas) fn post_cost(map: &HouseMap, at: Coord) -> Salvage {
    outpost::next_cost(map, at, OutpostState::Rising { paid: Salvage(0) }).expect("a price")
}

/// With a foe in it that fights to the end: one that runs when it is hurt
/// leaves it to luck whether it is beaten.
pub(in crate::app::atlas) fn a_nest() -> Coord {
    sector_with(2, |holds| match holds {
        Encounter::Nest(foe) => match foe.spec().habit {
            Habit::Runs { .. } => false,
            Habit::Hunts(_) | Habit::Boards | Habit::Hungry | Habit::Smothers => true,
        },
        Encounter::Event(_) | Encounter::Still | Encounter::OldSignal => false,
    })
}

pub(in crate::app::atlas) fn voyage(captain: &Captain) -> &Voyage {
    match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage,
        other => panic!("expected a trip by hand, got {other:?}"),
    }
}

pub(in crate::app::atlas) fn fight(captain: &Captain) -> &Fight {
    match &voyage(captain).now {
        Situation::Fight { fight, .. } => fight,
        other => panic!("expected a fight, got {other:?}"),
    }
}

/// The fight the captain is in, over.
pub(in crate::app::atlas) fn ended(captain: &Captain, end: FightEnd) -> CaptainCommand {
    let mut fight = fight(captain).clone();
    fight.end = Some(end);
    CaptainCommand::FinishFight {
        fight: Box::new(fight),
    }
}

impl House {
    pub(in crate::app::atlas) async fn captain(
        &self,
        user: &User,
        now: DateTime<Utc>,
    ) -> CaptainState {
        self.svc
            .load_captain_at(user.id, now)
            .await
            .expect("a captain")
    }

    /// Change a captain as stored.
    pub(in crate::app::atlas) async fn edit(
        &self,
        user: &User,
        now: DateTime<Utc>,
        change: impl FnOnce(&mut Captain),
    ) {
        let mut captain = self.captain(user, now).await.captain;
        change(&mut captain);
        let mut client = self.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let params =
            rows::captain_params(world.id, CaptainId(user.id), &captain).expect("a stored captain");
        AtlasCaptain::store_in_tx(&tx, &params)
            .await
            .expect("store");
        tx.commit().await.expect("commit");
    }

    /// Leave something as no version of the game stores it.
    pub(in crate::app::atlas) async fn spoil(&self, statement: &str) {
        let client = self.test_db.db.get().await.expect("db client");
        client.batch_execute(statement).await.expect("spoil");
    }

    /// Light a sector nobody flew to, with no hunt in it for either of them:
    /// which sectors have one is the captain's id and luck.
    pub(in crate::app::atlas) async fn light_in_peace(&self, at: Coord, now: DateTime<Utc>) {
        self.light([at], now).await;
        for user in [&self.kira, &self.ola] {
            self.edit(user, now, |captain| captain.today.hunted.push(at))
                .await;
        }
    }

    /// Light sectors nobody flew to.
    pub(in crate::app::atlas) async fn light(
        &self,
        sectors: impl IntoIterator<Item = Coord>,
        now: DateTime<Utc>,
    ) {
        let mut client = self.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        for at in sectors {
            AtlasSector::light_in_tx(&tx, world.id, spot(at), now)
                .await
                .expect("light");
        }
        tx.commit().await.expect("commit");
    }

    /// The bearings of the `count` days before today's: kira lights ground past
    /// the wall on each, none of it the source, with all that comes of it.
    pub(in crate::app::atlas) async fn take_bearings(&self, count: i64, now: DateTime<Utc>) {
        let sky = sky();
        let deep = Coord::all().filter(|at| at.is_deep() && !sky.is_source(*at));
        for (at, days) in deep.zip((1..=count).rev()) {
            let then = now - TimeDelta::days(days);
            let mut client = self.test_db.db.get().await.expect("db client");
            let tx = client.transaction().await.expect("tx");
            let world = AtlasWorld::lock_open(&tx).await.expect("lock");
            let world = world.expect("a world");
            let ledger = Ledger::open(&tx, world, self.svc.clock(then)).await;
            let mut ledger = ledger.expect("ledger");
            let mut deeds = vec![Deed::Lit { at }];
            deeds.extend(bearing::taken(&ledger.map, &deeds, then.date_naive()));
            let wrote = ledger.write(Some(CaptainId(self.kira.id)), deeds, then);
            wrote.await.expect("write");
            ledger.close().await.expect("close");
            tx.commit().await.expect("commit");
        }
    }

    pub(in crate::app::atlas) async fn reach(
        &self,
        user: &User,
        take_over: TakeOver,
        now: DateTime<Utc>,
    ) -> (LeaseId, Reached) {
        let lease = LeaseId::draw();
        let reached = self
            .svc
            .take_helm_at(user.id, lease, take_over, now)
            .await
            .expect("reach for the helm")
            .reached;
        (lease, reached)
    }

    /// Take the helm, from whoever has it.
    pub(in crate::app::atlas) async fn helm(&self, user: &User, now: DateTime<Utc>) -> LeaseId {
        self.reach(user, TakeOver::Always, now).await.0
    }

    pub(in crate::app::atlas) fn under(&self, lease: LeaseId) -> UnderLease {
        UnderLease {
            lease,
            ticket: self.svc.ticket(),
        }
    }

    pub(in crate::app::atlas) async fn ask_under(
        &self,
        user: &User,
        under: Option<UnderLease>,
        command: CaptainCommand,
        now: DateTime<Utc>,
    ) -> Result<CaptainDone, CaptainRefusal> {
        let until = Instant::now() + PATIENCE;
        match self
            .svc
            .command_at(user.id, under, command, until, now)
            .await
        {
            Ok(Acted { done, .. }) => Ok(done),
            Err(CaptainError::Refused(refusal)) => Err(refusal),
            Err(CaptainError::Failed(error)) => panic!("the atlas failed: {error:?}"),
        }
    }

    pub(in crate::app::atlas) async fn ask(
        &self,
        user: &User,
        lease: LeaseId,
        command: CaptainCommand,
        now: DateTime<Utc>,
    ) -> Result<CaptainDone, CaptainRefusal> {
        self.ask_under(user, Some(self.under(lease)), command, now)
            .await
    }

    pub(in crate::app::atlas) async fn order(
        &self,
        user: &User,
        lease: LeaseId,
        order: HelmOrder,
        now: DateTime<Utc>,
    ) -> Result<Told, CaptainRefusal> {
        match self
            .ask(user, lease, CaptainCommand::Helm(order), now)
            .await
        {
            Ok(CaptainDone::Helm { told, .. }) => Ok(told),
            Ok(other) => panic!("expected an answer from the helm, got {other:?}"),
            Err(refusal) => Err(refusal),
        }
    }

    /// Launched, and a jump away from `at` with `aboard` in the hold: a
    /// trip that got this far without what it met on the way.
    pub(in crate::app::atlas) async fn beside(
        &self,
        user: &User,
        lease: LeaseId,
        at: Coord,
        aboard: Salvage,
        now: DateTime<Utc>,
    ) {
        self.order(user, lease, HelmOrder::Launch { from: HOME }, now)
            .await
            .expect("launch");
        let near = at
            .neighbours()
            .min_by_key(|near| near.distance(HOME))
            .expect("a neighbour");
        self.edit(user, now, |captain| {
            if let Whereabouts::Voyage(voyage) = &mut captain.whereabouts {
                voyage.at = near;
                voyage.cargo.salvage = aboard;
            }
        })
        .await;
    }

    /// In the fight at `at`.
    pub(in crate::app::atlas) async fn into_fight(
        &self,
        user: &User,
        lease: LeaseId,
        at: Coord,
        aboard: Salvage,
        now: DateTime<Utc>,
    ) -> Captain {
        self.beside(user, lease, at, aboard, now).await;
        self.order(user, lease, HelmOrder::Jump { to: at }, now)
            .await
            .expect("jump");
        self.captain(user, now).await.captain
    }

    /// In the fight at the nest, with nobody at the helm.
    pub(in crate::app::atlas) async fn left_in_a_fight(&self, user: &User, now: DateTime<Utc>) {
        let lease = self.helm(user, now).await;
        self.into_fight(user, lease, a_nest(), Salvage(0), now)
            .await;
        self.svc
            .leave_helm_at(user.id, self.under(lease), None)
            .await
            .expect("leave");
    }

    pub(in crate::app::atlas) async fn house(&self, now: DateTime<Utc>) -> Arc<HouseSnapshot> {
        self.svc.refresh_house_at(now).await.expect("refresh");
        let rx = self.svc.subscribe_house();
        let house = rx.borrow().clone();
        house.expect("a house once it is read")
    }

    /// The world is over, and the next one may open. The one that was.
    pub(in crate::app::atlas) async fn end_world(&self, now: DateTime<Utc>) -> AtlasWorld {
        self.finish_world(now, now).await
    }

    /// The world is over, and the next one may open at `next_at`.
    pub(in crate::app::atlas) async fn finish_world(
        &self,
        now: DateTime<Utc>,
        next_at: DateTime<Utc>,
    ) -> AtlasWorld {
        let mut client = self.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let rest = AtlasRest {
            finished_at: now,
            next_at,
        };
        let finished = AtlasWorldState::finish_in_tx(&tx, world.id, rest).await;
        assert!(finished.expect("finish"));
        tx.commit().await.expect("commit");
        world
    }

    /// A standing outpost at `at`, built by `user`.
    pub(in crate::app::atlas) async fn build(&self, user: &User, at: Coord, now: DateTime<Utc>) {
        self.light([at], now).await;
        let salvage = post_cost(&self.house(now).await.map, at);
        let before = self.captain(user, now).await.captain.whereabouts;
        self.edit(user, now, |captain| captain.bank = salvage).await;
        self.stand_at(user, at, now).await;
        let command = CaptainCommand::StartOutpost { at, salvage };
        self.ask_under(user, None, command, now)
            .await
            .expect("an outpost");
        self.edit(user, now, |captain| captain.whereabouts = before)
            .await;
    }

    /// `count` more captains who have just played: a bigger house asks for
    /// more wins.
    pub(in crate::app::atlas) async fn crowd(&self, count: usize, now: DateTime<Utc>) {
        for one in 0..count {
            let user = create_test_user(&self.test_db.db, &format!("crowd-{one}")).await;
            self.captain(&user, now).await;
            let mut client = self.test_db.db.get().await.expect("db client");
            let tx = client.transaction().await.expect("tx");
            let world = AtlasWorld::lock_open(&tx)
                .await
                .expect("lock")
                .expect("a world");
            AtlasCaptain::note_flown_in_tx(&tx, world.id, user.id, now)
                .await
                .expect("note");
            tx.commit().await.expect("commit");
        }
    }

    /// On a trip from home, and at `at` with nothing going on.
    pub(in crate::app::atlas) async fn stand_at(&self, user: &User, at: Coord, now: DateTime<Utc>) {
        self.edit(user, now, |captain| {
            captain.whereabouts = Whereabouts::Voyage(Box::new(Voyage {
                from: HOME,
                at,
                came_from: at,
                cargo: Cargo::EMPTY,
                now: Situation::Clear,
                lit: Vec::new(),
                launched_at: now,
                dice: Dice::new(1, Stream::Voyage),
            }));
        })
        .await;
    }
}
