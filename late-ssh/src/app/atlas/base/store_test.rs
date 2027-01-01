use std::collections::HashSet;

use chrono::{DateTime, Days, NaiveDate, Utc};

use super::model::{Good, OutpostLevel, OutpostState};
use super::store::stock;
use crate::app::atlas::content::model::{HullFrom, Market, PartFrom, Tier};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{HouseMap, OutpostOnMap};
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::world::{Coord, HOME, World, WorldSeed};

fn day(n: u64) -> NaiveDate {
    DateTime::<Utc>::UNIX_EPOCH.date_naive() + Days::new(n)
}

fn house(at: Coord, level: OutpostLevel) -> HouseMap {
    let mut map = ending::open(World::new(WorldSeed(1)), 1);
    map.outposts.push(OutpostOnMap {
        at,
        state: OutpostState::Standing {
            level,
            toward_next: Salvage(0),
        },
    });
    map
}

/// How far out the best thing on the shelf is from, over a month.
fn best(map: &HouseMap, base: Coord) -> Option<Tier> {
    (0..30)
        .flat_map(|n| stock(map, base, day(n)).expect("a store").wares)
        .filter_map(|ware| match ware.good {
            Good::Item(Item::Gun(gun)) => match gun.spec().market {
                Market::Ships { tier, .. } => Some(tier),
                Market::Stations => panic!("{gun:?} is a station's"),
                Market::Bodies => panic!("{gun:?} is part of a body"),
            },
            Good::Item(Item::Part(part)) => match part.spec().from {
                PartFrom::Stores { tier, .. } => Some(tier),
                PartFrom::Stations => panic!("{part:?} is a station's"),
            },
            Good::Design(design) => match design.spec().from {
                HullFrom::Sold { tier, .. } => Some(tier),
                HullFrom::Start | HullFrom::Found => panic!("{design:?} is never sold"),
            },
            Good::Spikes(_) | Good::Crew(_) => None,
        })
        .max()
}

#[test]
fn a_shelf_is_the_same_all_day_and_another_one_tomorrow() {
    let map = house(HOME, OutpostLevel::Post);
    assert_eq!(stock(&map, HOME, day(3)), stock(&map, HOME, day(3)));
    let month: HashSet<String> = (0..30)
        .map(|n| format!("{:?}", stock(&map, HOME, day(n)).expect("home sells").wares))
        .collect();
    assert!(month.len() >= 28, "{} different days", month.len());
}

#[test]
fn a_store_needs_a_yard_and_a_beacon_has_a_better_one() {
    let far = Coord::new(43, 16).expect("on the map");
    assert_eq!(stock(&house(far, OutpostLevel::Post), far, day(0)), None);
    let yard = house(far, OutpostLevel::Yard);
    let beacon = house(far, OutpostLevel::Beacon);
    assert!(best(&yard, far) <= Some(Tier::Far));
    assert!(best(&yard, far) <= best(&beacon, far));
    assert!(best(&yard, HOME) <= Some(Tier::Mid));
    let wares = |map| stock(map, far, day(0)).expect("a store").wares.len();
    assert!(wares(&beacon) >= wares(&yard));
}

#[test]
fn home_has_crew_every_day() {
    let map = house(HOME, OutpostLevel::Post);
    for n in 0..60 {
        let wares = stock(&map, HOME, day(n)).expect("home sells").wares;
        assert!(
            wares.iter().any(|ware| match ware.good {
                Good::Crew(_) => true,
                Good::Item(_) | Good::Spikes(_) | Good::Design(_) => false,
            }),
            "day {n}"
        );
    }
}
