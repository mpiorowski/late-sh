//! The atlas's service against a real ephemeral DB. The clock is handed in,
//! so a ship lands the moment a test says it is time.
//!
//! Each test opens its own world under a fixed seed, so a sector is what it
//! was the last time it ran, and flies the kind of trip that has no luck in
//! how it ends: a tank that covers the true danger, and no scanner.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use late_core::db::Db;
use late_core::models::atlas::{AtlasShip, AtlasWorld};
use late_core::models::user::User;
use late_core::test_utils::{TestDb, create_test_user};
use uuid::Uuid;

use super::expedition::{
    BadGround, Fuel, OUTPOST_COST, Outcome, Reach, Refusal, Salvage, ShipPoints, Survey,
};
use super::name::SiteName;
use super::records::{AtlasSnapshot, Landing, PlayerShip};
use super::svc::{
    AtlasCommand, AtlasDone, AtlasError, AtlasEvent, AtlasRefusal, AtlasService, Gift, Split,
};
use super::world::{
    Coord, Danger, Distance, HOME, Richness, SiteSlot, WALL_RADIUS, World, WorldSeed,
};
use crate::app::deadchannel::runner::state::Look;
use crate::app::deadchannel::runner::svc::{RunnerEntry, fixed_looks_rx};
use crate::test_helpers::new_test_db;

const SEED: WorldSeed = WorldSeed(7);
const HOUR: Duration = Duration::from_secs(5);

pub(super) struct House {
    pub(super) test_db: TestDb,
    pub(super) svc: AtlasService,
    pub(super) kira: User,
    pub(super) ola: User,
    /// When the world opened.
    pub(super) start: DateTime<Utc>,
}

/// A house with a world open and `runners` holding a standing runner.
pub(super) async fn house_with(runners: &[&str]) -> House {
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
    let directory: HashMap<Uuid, RunnerEntry> = [&kira, &ola]
        .into_iter()
        .filter(|user| runners.contains(&user.username.as_str()))
        .map(|user| {
            let entry = RunnerEntry {
                look: Look::random(1, &mut rand::thread_rng()),
                level: 1,
                peak_level: 1,
                marks: 0,
            };
            (user.id, entry)
        })
        .collect();
    let svc = AtlasService::new(test_db.db.clone(), HOUR, fixed_looks_rx(directory));
    House {
        test_db,
        svc,
        kira,
        ola,
        start,
    }
}

impl House {
    /// The time `hours` of flight after the world opened.
    pub(super) fn hour(&self, hours: i64) -> DateTime<Utc> {
        self.start + chrono::Duration::from_std(HOUR).expect("an hour") * hours as i32
    }

    pub(super) async fn act(
        &self,
        user: &User,
        command: AtlasCommand,
        now: DateTime<Utc>,
    ) -> Result<AtlasDone, AtlasRefusal> {
        match self.svc.act_at(user.id, command, now).await {
            Ok(done) => Ok(done),
            Err(AtlasError::Refused(refusal)) => Err(refusal),
            Err(AtlasError::Failed(error)) => panic!("the atlas failed: {error:?}"),
        }
    }

    async fn ship(&self, user: &User, now: DateTime<Utc>) -> PlayerShip {
        self.svc.load_ship_at(user.id, now).await.expect("a ship")
    }

    pub(super) async fn map(&self, now: DateTime<Utc>) -> std::sync::Arc<AtlasSnapshot> {
        self.svc.refresh_at(now).await.expect("refresh");
        let rx = self.svc.subscribe_snapshot();
        let map = rx.borrow().clone();
        map.expect("a map once it is read")
    }

    pub(super) async fn fund(&self, user: &User, salvage: i32) {
        fund(&self.test_db.db, user.id, salvage).await;
    }
}

/// Salvage on a ship without flying for it.
async fn fund(db: &Db, user_id: Uuid, salvage: i32) {
    let mut client = db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let world = AtlasWorld::lock_open(&tx)
        .await
        .expect("lock")
        .expect("a world");
    let points = i16::from(ShipPoints::START.get());
    AtlasShip::ensure_in_tx(&tx, world.id, user_id, points)
        .await
        .expect("ship");
    AtlasShip::credit_in_tx(&tx, world.id, user_id, salvage)
        .await
        .expect("credit");
    tx.commit().await.expect("commit");
}

/// The first sector `away` from home with this danger, a main site, and
/// something to haul.
pub(super) fn sector(away: u8, danger: Danger) -> Coord {
    let world = World::new(SEED);
    Coord::all()
        .find(|at| {
            let sector = world.sector(*at);
            at.distance(HOME) == Distance(away)
                && sector.danger == danger
                && sector.richness != Richness::Barren
                && sector.site(SiteSlot::Main).is_some()
        })
        .expect("a sector like that")
}

/// A new ship with fuel for the distance and the rest in the hold.
fn launch(target: Coord) -> AtlasCommand {
    let fuel = target.distance(HOME).0;
    AtlasCommand::Launch {
        target,
        split: Split {
            fuel,
            scanner: 0,
            hold: ShipPoints::START.get() - fuel,
        },
    }
}

fn gift(salvage: u32) -> Gift {
    Gift::new(Salvage(salvage)).expect("some salvage")
}

fn only(landings: &[Landing]) -> Landing {
    let [landing] = landings else {
        panic!("expected one landing, got {landings:?}");
    };
    *landing
}

#[tokio::test]
async fn a_ship_lands_once_while_its_captain_is_away() {
    let house = house_with(&[]).await;
    let kira = &house.kira;
    let target = sector(2, Danger::Quiet);

    let done = house.act(kira, launch(target), house.start).await;
    let Ok(AtlasDone::Launched(voyage)) = done else {
        panic!("expected a launch, got {done:?}");
    };
    // A hop is six hours, and an hour is what the service was given.
    assert_eq!(voyage.lands_at, house.hour(6));
    let early = house.map(house.hour(5)).await;
    assert_eq!(early.aloft[0].voyage, voyage);
    assert_eq!(early.chart.survey(target), Survey::Dark);

    let (one, two) = tokio::join!(
        house.svc.settle_at(house.hour(6)),
        house.svc.settle_at(house.hour(6))
    );
    one.expect("one settle");
    two.expect("the other");
    house.svc.settle_at(house.hour(7)).await.expect("a third");

    let map = house.map(house.hour(7)).await;
    assert!(map.aloft.is_empty());
    assert!(map.chart.is_lit(target));
    let [find] = map.finds[&target].as_slice() else {
        panic!("expected one find, got {:?}", map.finds);
    };
    assert_eq!(find.finder.as_ref().map(|who| who.user_id), Some(kira.id));
    assert_eq!(find.found_at, voyage.lands_at);

    let ship = house.ship(kira, house.hour(7)).await;
    assert_eq!(ship.aloft, None);
    let landing = only(&ship.landings);
    let Outcome::Found {
        main,
        hidden: None,
        salvage,
    } = landing.outcome
    else {
        panic!("expected a find, got {:?}", landing.outcome);
    };
    assert_eq!(main, find.site);
    assert!(salvage > Salvage(0));
    assert_eq!(ship.salvage, salvage, "paid once");

    let open = AtlasCommand::Open {
        trip_id: landing.trip_id,
    };
    assert_eq!(
        house.act(kira, open.clone(), house.hour(8)).await,
        Ok(AtlasDone::Opened(landing))
    );
    assert_eq!(
        house.act(kira, open, house.hour(8)).await,
        Err(AtlasRefusal::NothingToOpen)
    );
    assert!(house.ship(kira, house.hour(8)).await.landings.is_empty());
}

#[tokio::test]
async fn the_first_ship_down_is_the_finder_whoever_launched_first() {
    let house = house_with(&[]).await;
    let target = sector(2, Danger::Quiet);

    // Ola's launch is written first and lands second.
    house
        .act(&house.ola, launch(target), house.hour(1))
        .await
        .expect("ola launches");
    house
        .act(&house.kira, launch(target), house.start)
        .await
        .expect("kira launches");

    let map = house.map(house.hour(10)).await;
    let finders: Vec<_> = map.finds[&target]
        .iter()
        .map(|find| find.finder.as_ref().map(|who| who.user_id))
        .collect();
    assert_eq!(finders, [Some(house.kira.id)]);
    let second = house.ship(&house.ola, house.hour(10)).await;
    assert!(matches!(
        only(&second.landings).outcome,
        Outcome::SalvageOnly { .. }
    ));
}

#[tokio::test]
async fn a_ship_is_in_one_place_at_a_time() {
    let house = house_with(&[]).await;
    let command = launch(sector(2, Danger::Quiet));
    let (one, two) = tokio::join!(
        house.act(&house.kira, command.clone(), house.start),
        house.act(&house.kira, command.clone(), house.start)
    );
    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused, [AtlasRefusal::InTheAir]);
    assert_eq!(house.map(house.start).await.aloft.len(), 1);
    // Landed, it may go again.
    house
        .act(&house.kira, command, house.hour(6))
        .await
        .expect("a second trip");
}

#[tokio::test]
async fn a_tank_that_falls_short_of_the_danger_only_scouts() {
    let house = house_with(&[]).await;
    let target = sector(4, Danger::Rough);
    house
        .act(&house.kira, launch(target), house.start)
        .await
        .expect("launch");

    let map = house.map(house.hour(24)).await;
    assert_eq!(map.chart.survey(target), Survey::Scouted);
    assert!(map.finds.is_empty());
    let ship = house.ship(&house.kira, house.hour(24)).await;
    assert_eq!(ship.salvage, Salvage(0));
    assert_eq!(
        only(&ship.landings).outcome,
        Outcome::TurnedBack {
            danger: Danger::Rough,
            short: Fuel(2)
        }
    );
}

#[tokio::test]
async fn a_find_is_named_once_and_by_its_finder() {
    let house = house_with(&[]).await;
    let at = sector(2, Danger::Quiet);
    let later = house.hour(6);
    let name = |typed: &str| AtlasCommand::Name {
        at,
        slot: SiteSlot::Main,
        name: SiteName::parse(typed).expect("a name"),
    };
    assert_eq!(
        house.act(&house.kira, name("Too Soon"), house.start).await,
        Err(AtlasRefusal::NotFound)
    );
    house
        .act(&house.kira, launch(at), house.start)
        .await
        .expect("launch");

    assert_eq!(
        house.act(&house.ola, name("Mine Now"), later).await,
        Err(AtlasRefusal::NotTheFinder)
    );
    assert_eq!(house.map(later).await.finds[&at][0].name, None);
    house
        .act(&house.kira, name("Old Lantern"), later)
        .await
        .expect("the finder names it");
    assert_eq!(
        house.act(&house.kira, name("Changed"), later).await,
        Err(AtlasRefusal::AlreadyNamed)
    );
    let map = house.map(later).await;
    assert_eq!(
        map.finds[&at][0].name.as_ref().map(SiteName::as_str),
        Some("Old Lantern")
    );
}

#[tokio::test]
async fn a_player_reads_and_opens_only_their_own() {
    let house = house_with(&[]).await;
    let target = sector(2, Danger::Quiet);
    house
        .act(&house.kira, launch(target), house.start)
        .await
        .expect("launch");
    let new_ship = PlayerShip {
        points: ShipPoints::START,
        salvage: Salvage(0),
        aloft: None,
        landings: Vec::new(),
    };
    assert_eq!(house.ship(&house.ola, house.start).await, new_ship);

    let later = house.hour(6);
    let landing = only(&house.ship(&house.kira, later).await.landings);
    assert_eq!(house.ship(&house.ola, later).await, new_ship);
    let open = AtlasCommand::Open {
        trip_id: landing.trip_id,
    };
    assert_eq!(
        house.act(&house.ola, open, later).await,
        Err(AtlasRefusal::NothingToOpen)
    );
    assert_eq!(
        only(&house.ship(&house.kira, later).await.landings),
        landing
    );
}

#[tokio::test]
async fn an_outpost_stands_when_it_is_paid_for_and_names_every_giver() {
    let house = house_with(&[]).await;
    let (kira, ola) = (&house.kira, &house.ola);
    let at = sector(5, Danger::Quiet);
    let start = AtlasCommand::StartOutpost { at, gift: gift(10) };
    assert_eq!(
        house.act(kira, start.clone(), house.start).await,
        Err(AtlasRefusal::BadGround(BadGround::Dark))
    );
    house
        .act(ola, launch(at), house.start)
        .await
        .expect("ola lights it");
    let now = house.hour(24);
    assert_eq!(
        house.act(kira, start.clone(), now).await,
        Err(AtlasRefusal::NotEnoughSalvage {
            cost: Salvage(10),
            have: Salvage(0)
        })
    );
    assert!(house.map(now).await.outposts.is_empty(), "nothing was laid");

    house.fund(kira, 12).await;
    house.fund(ola, 100).await;
    let before = house.ship(ola, now).await.salvage;
    house.act(kira, start, now).await.expect("kira starts it");
    assert!(house.map(now).await.bases.outposts().is_empty());
    let deliver = AtlasCommand::Deliver { at, gift: gift(90) };
    house
        .act(ola, deliver.clone(), now)
        .await
        .expect("ola finishes it");
    assert_eq!(
        house.act(ola, deliver, now).await,
        Err(AtlasRefusal::AlreadyStanding)
    );

    let map = house.map(now).await;
    assert_eq!(map.bases.outposts(), [at]);
    let outpost = &map.outposts[0];
    assert_eq!(outpost.stood_at.is_some(), outpost.outpost.is_standing());
    let plate: Vec<_> = outpost
        .plate
        .iter()
        .map(|giver| (giver.player.username.as_str(), giver.salvage))
        .collect();
    let rest = OUTPOST_COST.0 - 10;
    assert_eq!(plate, [("ola", Salvage(rest)), ("kira", Salvage(10))]);
    assert_eq!(house.ship(kira, now).await.salvage, Salvage(2));
    assert_eq!(
        house.ship(ola, now).await.salvage,
        Salvage(before.0 - rest),
        "only what it still needed"
    );
}

#[tokio::test]
async fn only_a_runner_goes_past_the_wall() {
    let house = house_with(&["ola"]).await;
    let deep = Coord::all().find(|at| at.is_deep()).expect("a deep sector");
    assert_eq!(house.svc.reach(house.kira.id), Reach::Near);
    assert_eq!(house.svc.reach(house.ola.id), Reach::Deep);
    let command = AtlasCommand::Launch {
        target: deep,
        split: Split {
            fuel: 6,
            scanner: 0,
            hold: 0,
        },
    };
    assert_eq!(
        house.act(&house.kira, command.clone(), house.start).await,
        Err(AtlasRefusal::Route(Refusal::BeyondTheWall))
    );
    // No wall for a runner; the tank is another matter.
    let distance = deep.distance(HOME);
    assert!(distance > WALL_RADIUS);
    assert_eq!(
        house.act(&house.ola, command, house.start).await,
        Err(AtlasRefusal::Route(Refusal::OutOfRange {
            distance,
            tank: Fuel(6)
        }))
    );
}

#[tokio::test]
async fn an_account_that_is_deleted_leaves_the_map_as_it_was() {
    let house = house_with(&[]).await;
    let (landed, aloft) = (sector(2, Danger::Quiet), sector(3, Danger::Quiet));
    for (target, now) in [(landed, house.start), (aloft, house.hour(6))] {
        house
            .act(&house.kira, launch(target), now)
            .await
            .expect("launch");
    }
    let client = house.test_db.db.get().await.expect("db client");
    User::delete(&client, house.kira.id).await.expect("delete");

    let map = house.map(house.hour(12)).await;
    for target in [landed, aloft] {
        assert!(map.chart.is_lit(target));
        assert_eq!(map.finds[&target][0].finder, None);
    }
}

#[tokio::test]
async fn a_command_answers_its_player_with_their_ship_then_what_it_did() {
    let house = house_with(&[]).await;
    let kira = &house.kira;
    house.fund(kira, 6).await;
    let mut events = house.svc.subscribe_events();

    house
        .svc
        .act_task(kira.id, kira.username.clone(), AtlasCommand::Upgrade);
    let to = ShipPoints::new(7).expect("a ship that size");
    match events.recv().await.expect("their ship") {
        AtlasEvent::Ship { user_id, ship } => {
            assert_eq!(
                (user_id, ship.points, ship.salvage),
                (kira.id, to, Salvage(0))
            );
        }
        other => panic!("expected a ship, got {other:?}"),
    }
    match events.recv().await.expect("the answer") {
        AtlasEvent::Done { user_id, done } => {
            assert_eq!((user_id, done), (kira.id, AtlasDone::Upgraded { to }));
        }
        other => panic!("expected an answer, got {other:?}"),
    }
    assert_eq!(
        house.act(kira, AtlasCommand::Upgrade, house.start).await,
        Err(AtlasRefusal::NotEnoughSalvage {
            cost: Salvage(14),
            have: Salvage(0)
        })
    );
}
