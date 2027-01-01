use std::time::Duration;

use chrono::{DateTime, Days, NaiveDate, Utc};
use uuid::Uuid;

use super::encounter::{self, Belt};
use super::hunt::{A_DAY, Hunt, today};
use super::model::{Clock, HelmOrder};
use super::{flight, spoils};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::base::{dock, outpost};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::model::{Habit, Rank, Tier};
use crate::app::atlas::expedition::{RollSeed, Salvage, ShipPoints};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{HouseMap, OutpostOnMap};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::{CaptainId, Level};
use crate::app::atlas::voyage::model::Cargo;
use crate::app::atlas::world::{Coord, Distance, HOME, Stream, World, WorldSeed};

fn day(n: u64) -> NaiveDate {
    DateTime::<Utc>::UNIX_EPOCH.date_naive() + Days::new(n)
}

fn me(n: u128) -> CaptainId {
    CaptainId(Uuid::from_u128(n))
}

/// A house with everything lit within `away` of home.
fn lit(seed: u64, away: u8) -> HouseMap {
    let mut map = ending::open(World::new(WorldSeed(seed)), 30);
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(away)) {
        map.chart.light(at);
    }
    map
}

fn captain(map: &HouseMap) -> Captain {
    dock::new_captain(&map.world, me(1), day(0))
}

/// Build the ship up to so much power, and the three systems a fight is won
/// with to `each`.
fn build(captain: &mut Captain, power: u8, each: u8) {
    let ship = &mut captain.ship;
    ship.reactor = ShipPoints::new(power).expect("a reactor");
    ship.systems.guns = Level(each);
    ship.systems.shields = Level(each);
    ship.systems.engines = Level(each);
}

/// Three a day for everybody, in lit sectors near a base that is none
/// itself, each captain their own and other ones the next day.
#[test]
fn there_are_three_every_day_and_they_are_the_captains_own() {
    let map = lit(1, 6);
    let captain = captain(&map);
    for n in 0..30 {
        let hunts = today(&map, me(1), day(n), &captain);
        assert_eq!(hunts.len(), A_DAY, "day {n}");
        assert_eq!(hunts, today(&map, me(1), day(n), &captain));
        for (place, hunt) in hunts.iter().enumerate() {
            assert!(map.chart.is_lit(hunt.at) && !outpost::is_base(&map, hunt.at));
            assert!(hunt.at.distance(HOME) <= Distance(4), "{hunt:?}");
            let foes = encounter::foes(encounter::tier(&map.world, hunt.at), Rank::Plain);
            assert!(foes.contains(&hunt.foe) && !hunt.done);
            assert!(hunts[..place].iter().all(|other| other.at != hunt.at));
        }
    }
    let of = |who: u128, n: u64| today(&map, me(who), day(n), &captain);
    assert_ne!(of(1, 0), of(2, 0));
    assert_ne!(of(1, 0), of(1, 1));
}

/// The first sectors lit around home stay a way out.
#[test]
fn a_little_light_has_no_room_for_them() {
    let count = |away| {
        let map = lit(1, away);
        today(&map, me(1), day(0), &captain(&map)).len()
    };
    assert_eq!([0, 1, 2, 3].map(count), [0, 3, 3, 3]);
}

/// Two in the belt the ship is a match for and one past it, or as near to
/// that as there is light.
#[test]
fn they_are_as_far_out_as_the_ship_can_take() {
    let mut map = lit(1, 20);
    for x in [40, 46, 50] {
        let at = Coord::new(x, 16).expect("on the map");
        map.outposts.push(OutpostOnMap {
            at,
            state: OutpostState::Standing {
                level: OutpostLevel::Post,
                toward_next: Salvage(0),
            },
        });
    }
    let mut captain = captain(&map);
    let mut belts = |power: u8, each: u8| {
        build(&mut captain, power, each);
        let hunts = today(&map, me(1), day(3), &captain);
        hunts
            .iter()
            .map(|hunt| encounter::belt(hunt.at))
            .collect::<Vec<Belt>>()
    };
    let mid = [Belt::Mid, Belt::Mid, Belt::Far];
    assert_eq!(belts(6, 2), [Belt::Near, Belt::Near, Belt::Mid]);
    assert_eq!(belts(9, 2), belts(6, 2), "power alone is no match for them");
    assert_eq!(belts(16, 2), mid, "nor all the power there is");
    assert_eq!(belts(9, 3), mid);
    assert_eq!(belts(13, 5), [Belt::Far, Belt::Far, Belt::Deep]);
    assert_eq!(
        belts(16, 4),
        belts(13, 5),
        "a ship is not done before its dear levels"
    );
    assert_eq!(belts(16, 6), [Belt::Deep; 3]);
    map = lit(1, 5);
    let hunts = today(&map, me(1), day(3), &captain);
    assert_eq!(hunts.len(), A_DAY, "all of it is near home: {hunts:?}");
}

/// More than any lit sector of the belt gives an expedition, and less than
/// the same glyph leaves in the dark.
#[test]
fn a_hunt_pays_between_an_expedition_and_the_dark() {
    let map = lit(1, 0);
    let ship = captain(&map).ship;
    for at in Coord::all().filter(|at| *at != HOME && !map.world.is_source(*at)) {
        let glean = spoils::glean(&map, at, &ship, &mut Cargo::EMPTY.clone()).salvage;
        for foe in encounter::foes(encounter::tier(&map.world, at), Rank::Plain) {
            let hunt = spoils::bounty(foe, &ship);
            let mut dice = map.world.dice(Stream::Voyage);
            let mut hold = Cargo::EMPTY.clone();
            let dark = spoils::loot(&map, at, foe, &ship, &mut hold, &mut dice).salvage;
            assert!(
                glean < hunt && hunt < dark,
                "{at:?} {foe:?}: {glean:?} {hunt:?} {dark:?}"
            );
        }
    }
}

/// One that was won stays on the list of its day, first, and is gone the day
/// after.
#[test]
fn a_hunt_that_was_won_is_done_for_the_day() {
    let map = lit(1, 6);
    let mut captain = captain(&map);
    let before = today(&map, me(1), day(0), &captain);
    let won = before[1];
    captain.today.hunted.push(won.at);
    let after = today(&map, me(1), day(0), &captain);
    assert_eq!(
        after,
        [Hunt { done: true, ..won }, before[0], before[2]],
        "the others are where they were"
    );
    assert!(
        today(&map, me(1), day(1), &captain)
            .iter()
            .all(|hunt| !hunt.done)
    );
}

#[test]
fn a_finished_world_has_none() {
    let mut map = lit(1, 6);
    let captain = captain(&map);
    map.phase = ending::close(DateTime::<Utc>::UNIX_EPOCH);
    assert_eq!(today(&map, me(1), day(0), &captain), []);
}

#[test]
fn there_is_never_one_at_a_base() {
    let mut map = lit(1, 8);
    let post = Coord::new(i32::from(HOME.x()) + 5, HOME.y().into()).expect("on the map");
    map.outposts.push(OutpostOnMap {
        at: post,
        state: OutpostState::Standing {
            level: OutpostLevel::Post,
            toward_next: Salvage(0),
        },
    });
    let captain = captain(&map);
    let hunts = (0..60).flat_map(|n| (0..20).map(move |who| (n, who)));
    for (n, who) in hunts {
        let offered = today(&map, me(who), day(n), &captain);
        assert!(offered.iter().all(|hunt| hunt.at != post), "day {n}");
    }
}

/// As on the doorstep, and until the ship is more than the one it began as.
#[test]
fn the_hunts_of_a_first_ship_are_gentle() {
    let map = lit(1, 12);
    let mut captain = captain(&map);
    let smothers = |captain: &Captain| {
        (0..60)
            .flat_map(|n| today(&map, me(1), day(n), captain))
            .filter(|hunt| {
                let spec = hunt.foe.spec();
                spec.habit == Habit::Smothers || spec.tier != Tier::Near
            })
            .count()
    };
    let sheltered = |captain: &Captain| {
        let hunts = today(&map, me(1), day(0), captain);
        hunts
            .iter()
            .all(|hunt| hunt.condition == Some(ConditionId::ShelteredWater))
    };
    assert_eq!(smothers(&captain), 0);
    assert!(sheltered(&captain));
    captain.ship.guns.pop();
    assert_eq!(smothers(&captain), 0, "less is no more");
    captain.ship.systems.shields = Level(3);
    assert!(smothers(&captain) > 0);
    assert!(!sheltered(&captain));
}

/// A captain is offered what they can fly to: with the road cut, a base out
/// there has its own.
#[test]
fn hunts_are_on_the_captains_side_of_a_cut_road() {
    let mut map = lit(1, 0);
    let post = Coord::new(i32::from(HOME.x()) + 12, HOME.y().into()).expect("on the map");
    let near = |at: Coord, base: Coord| at.distance(base) <= Distance(3);
    for at in Coord::all().filter(|at| near(*at, HOME) || near(*at, post)) {
        map.chart.light(at);
    }
    map.outposts.push(OutpostOnMap {
        at: post,
        state: OutpostState::Standing {
            level: OutpostLevel::Post,
            toward_next: Salvage(0),
        },
    });
    let mut captain = captain(&map);
    build(&mut captain, 13, 5);
    for base in [HOME, post] {
        captain.whereabouts = Whereabouts::Docked { at: base };
        let hunts = today(&map, me(1), day(0), &captain);
        assert_eq!(hunts.len(), A_DAY);
        assert!(hunts.iter().all(|hunt| near(hunt.at, base)), "{hunts:?}");
    }
}

/// Lighting a gap opens the ground behind it, for the next trip.
#[test]
fn hunts_stay_where_they_are_when_the_trip_lights_the_way_to_more() {
    let mut map = lit(1, 4);
    let gap = Coord::new(i32::from(HOME.x()) + 2, HOME.y().into()).expect("on the map");
    for at in Coord::all().filter(|at| at.x() == gap.x()) {
        map.chart.take(at);
    }
    let mut captain = captain(&map);
    let clock = Clock {
        now: DateTime::<Utc>::UNIX_EPOCH,
        hour: Duration::from_secs(3600),
    };
    let launch = HelmOrder::Launch { from: HOME };
    flight::act(&mut captain, me(1), &map, launch, clock, RollSeed(1)).expect("it flies");
    let offered = |map: &HouseMap, captain: &Captain| -> Vec<Vec<Hunt>> {
        let days = (0..30).map(|n| {
            let mut captain = captain.clone();
            captain.today.day = day(n);
            today(map, me(1), day(n), &captain)
        });
        days.collect()
    };
    let before = offered(&map, &captain);
    map.chart.light(gap);
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        panic!("not out: {:?}", captain.whereabouts);
    };
    voyage.lit.push(gap);
    assert_eq!(offered(&map, &captain), before);

    captain.whereabouts = Whereabouts::Docked { at: HOME };
    let next = offered(&map, &captain);
    let behind = |hunt: &Hunt| hunt.at.x() > gap.x();
    assert!(next.iter().flatten().any(behind));
}
