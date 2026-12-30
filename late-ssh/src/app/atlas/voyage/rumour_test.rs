use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use super::encounter::{Belt, belt};
use super::expedition::land;
use super::model::{Cargo, Expedition, Wreck};
use super::rumour::{Reach, Ring, hear, read_logs, rings};
use crate::app::atlas::base::dock;
use crate::app::atlas::expedition::{RollSeed, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, HouseMap, OwnedWreck};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, WreckId};
use crate::app::atlas::world::{Coord, Dice, HOME, Stream, World, WorldSeed};

fn id(number: u128) -> CaptainId {
    CaptainId(Uuid::from_u128(number))
}

fn captain(world: &World) -> Captain {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    dock::new_captain(world, id(1), today)
}

/// The world's stations, the nearest to home first.
fn stations(map: &HouseMap) -> Vec<Coord> {
    let mut at: Vec<Coord> = map.world.stations().iter().map(|one| one.at).collect();
    at.sort_by_key(|at| (at.distance(HOME), *at));
    at
}

/// Nine across, then five, then the sector, always with the station in it and
/// never in the middle of it. After that the next nearest is spoken of.
#[test]
fn every_rumour_of_a_station_makes_its_ring_smaller() {
    for seed in 0..40 {
        let map = ending::open(World::new(WorldSeed(seed)), 1);
        let mut captain = captain(&map.world);
        let mut dice = Dice::new(seed, Stream::Voyage);
        let [first, second, ..] = stations(&map)[..] else {
            panic!("a world has stations");
        };
        for (reach, across) in [(Reach::Vague, 9), (Reach::Close, 5), (Reach::Exact, 1)] {
            hear(&mut captain.rumours, &map, HOME, &mut dice);
            let [ring] = rings(&map, &captain)[..] else {
                panic!("one station, one ring");
            };
            assert_eq!((ring.reach, reach.across()), (reach, across));
            assert!(ring.holds(first), "seed {seed}: {ring:?}");
            assert_eq!(ring.middle == first, reach == Reach::Exact);
            let row = Coord::all().filter(|at| at.y() == ring.middle.y() && ring.holds(*at));
            assert!(row.count() <= usize::from(across));
        }
        hear(&mut captain.rumours, &map, HOME, &mut dice);
        let [exact, vague] = rings(&map, &captain)[..] else {
            panic!("two stations, two rings");
        };
        assert_eq!(exact.middle, first);
        assert!(vague.holds(second) && vague.reach == Reach::Vague);
    }
}

#[test]
fn a_ring_goes_when_the_station_is_found_and_stays_gone() {
    let mut map = ending::open(World::new(WorldSeed(1)), 1);
    let mut captain = captain(&map.world);
    let mut dice = Dice::new(1, Stream::Voyage);
    let all = stations(&map);
    hear(&mut captain.rumours, &map, HOME, &mut dice);
    map.chart.scout(all[0]);
    assert_eq!(rings(&map, &captain).len(), 1, "seen is not found");
    map.chart.light(all[0]);
    assert_eq!(rings(&map, &captain), []);
    map.chart.take(all[0]);
    assert_eq!(rings(&map, &captain), [], "it is on the map all the same");

    for at in &all[1..] {
        map.chart.light(*at);
    }
    hear(&mut captain.rumours, &map, HOME, &mut dice);
    assert_eq!(captain.rumours, [], "there is nothing left to hear of");
}

/// Where a rumour is heard there is no rumour of the place itself.
#[test]
fn nobody_hears_of_the_station_they_stand_at() {
    let map = ending::open(World::new(WorldSeed(1)), 1);
    let mut captain = captain(&map.world);
    let here = stations(&map)[0];
    for luck in 0..30 {
        let mut dice = Dice::new(luck, Stream::Voyage);
        hear(&mut captain.rumours, &map, here, &mut dice);
    }
    // Six others, and everything there is to say of each.
    let rings = rings(&map, &captain);
    assert_eq!(rings.len(), 6);
    assert!(rings.iter().all(|ring| ring.reach == Reach::Exact));
    assert!(!rings.iter().any(|ring| ring.middle == here));
}

#[test]
fn a_log_is_read_by_somebody_else() {
    let map = ending::open(World::new(WorldSeed(1)), 1);
    let heard = |owner| {
        let log = [Deed::WreckRecovered {
            wreck: WreckId(Uuid::from_u128(7)),
            at: HOME,
            owner,
            owed: Cargo::EMPTY,
        }];
        let tries = (0..100).filter(|luck| {
            let mut rumours = Vec::new();
            let mut dice = Dice::new(*luck, Stream::Voyage);
            read_logs(&mut rumours, &map, id(1), &log, HOME, &mut dice);
            !rumours.is_empty()
        });
        tries.count()
    };
    assert_eq!(heard(Some(id(1))), 0);
    assert!((15..=55).contains(&heard(Some(id(2)))));
    assert!((15..=55).contains(&heard(None)));
}

/// What `tries` expeditions to `at` heard, all told.
fn sent(map: &HouseMap, at: Coord, tries: u64) -> Vec<Ring> {
    let left_at = DateTime::<Utc>::UNIX_EPOCH;
    let lands_at = left_at + TimeDelta::hours(6);
    let mut all = Vec::new();
    for luck in 0..tries {
        let mut captain = captain(&map.world);
        captain.whereabouts = Whereabouts::Expedition(Expedition {
            id: ExpeditionId(Uuid::from_u128(1)),
            from: HOME,
            target: at,
            luck: RollSeed(luck),
            left_at,
            lands_at,
        });
        let (report, _) = land(&mut captain, id(1), map, lands_at).expect("it is due");
        assert_eq!(report.heard, rings(map, &captain));
        all.extend(report.heard);
    }
    all
}

#[test]
fn an_expedition_hears_something_far_out_or_in_a_wreck() {
    let mut map = ending::open(World::new(WorldSeed(1)), 1);
    // Lit, so nothing but the luck of it is asked about.
    let reach = |wanted| {
        let mut all = Coord::all().filter(|at| belt(*at) == wanted);
        all.next().expect("a map has every belt")
    };
    let (near, far) = (reach(Belt::Near), reach(Belt::Far));
    map.chart.light(near);
    map.chart.light(far);
    assert_eq!(sent(&map, near, 40), []);
    let heard = sent(&map, far, 100).len();
    assert!((8..=35).contains(&heard), "{heard} of a hundred");

    map.wrecks.push(OwnedWreck {
        wreck: Wreck {
            id: WreckId(Uuid::from_u128(7)),
            at: near,
            cargo: Cargo {
                salvage: Salvage(10),
                items: vec![],
            },
            fell_at: DateTime::<Utc>::UNIX_EPOCH,
        },
        owner: Some(id(2)),
    });
    assert!(!sent(&map, near, 40).is_empty());
}

/// It is far out, and no expedition gets past it.
#[test]
fn a_ship_that_was_turned_back_heard_nothing() {
    let map = ending::open(World::new(WorldSeed(1)), 1);
    let source = Coord::all().find(|at| map.world.is_source(*at));
    assert_eq!(sent(&map, source.expect("every world has one"), 40), []);
}
