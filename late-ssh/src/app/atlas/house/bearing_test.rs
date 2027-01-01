use chrono::{DateTime, Days, NaiveDate, Utc};
use serde_json::json;

use super::bearing::{Bearing, Bearings, has_ground, taken};
use super::ending;
use super::model::{Deed, HouseMap};
use crate::app::atlas::world::{Coord, Distance, HOME, World, WorldSeed};

fn day(n: u64) -> NaiveDate {
    DateTime::<Utc>::UNIX_EPOCH.date_naive() + Days::new(n)
}

fn house() -> HouseMap {
    ending::open(World::new(WorldSeed(1)), 8)
}

/// The nearest sector past the wall, and the farthest on this side of it.
fn at_the_wall() -> (Coord, Coord) {
    let out = |at: &Coord| at.distance(HOME);
    let past = Coord::all().filter(|at| at.is_deep()).min_by_key(out);
    let before = Coord::all().filter(|at| !at.is_deep()).max_by_key(out);
    (past.expect("a deep"), before.expect("a near side"))
}

#[test]
fn a_day_gives_one_bearing_and_fifty_are_a_fix() {
    let mut bearings = Bearings::NONE;
    assert_eq!(bearings.taken(), 0);
    for n in 1..=50 {
        assert!(!bearings.is_fix(), "{} are none", bearings.taken());
        // Whole days may go by without one.
        let today = day(3 * n);
        let nth = bearings.take(today).expect("the first of the day");
        assert_eq!(u64::from(nth.get()), n);
        let had = bearings;
        assert_eq!(bearings.take(today), None, "one a day");
        assert_eq!(bearings.take(day(3 * n - 1)), None, "that day is over");
        assert_eq!(bearings, had);
    }
    assert!(bearings.is_fix());
    assert_eq!(bearings.take(day(1_000)), None, "there is no more to take");
    assert_eq!(bearings.taken(), 50);
}

/// The first new ground of the day past the wall, and no other: not what is on
/// this side of it, and not what the house had before.
#[test]
fn only_new_ground_past_the_wall_gives_one() {
    let mut map = house();
    let (past, before) = at_the_wall();
    assert!(past.distance(HOME) > Distance(14) && before.distance(HOME) <= Distance(14));
    for deed in [
        Deed::Lit { at: before },
        Deed::TakenBack { at: past },
        Deed::Held { at: past },
        Deed::Scouted { at: past },
    ] {
        assert_eq!(taken(&map, &[deed], day(1)), []);
    }
    let lit = [Deed::Lit { at: before }, Deed::Lit { at: past }];
    let [Deed::BearingTaken { at, nth }] = taken(&map, &lit, day(1))[..] else {
        panic!("one bearing, and no fix yet");
    };
    assert_eq!((at, nth.get()), (past, 1));

    map.bearings.take(day(1));
    assert_eq!(taken(&map, &lit, day(1)), [], "somebody was first today");
    assert_eq!(taken(&map, &lit, day(2)).len(), 1);
}

/// With it the source is on the chart, as if a ship had stood there.
#[test]
fn the_last_bearing_makes_the_fix() {
    let mut map = house();
    let (past, _) = at_the_wall();
    for n in 1..50 {
        map.bearings.take(day(n));
    }
    let source = Coord::all()
        .find(|at| map.world.is_source(*at))
        .expect("a world has a source");
    let deeds = taken(&map, &[Deed::Lit { at: past }], day(50));
    let [
        Deed::BearingTaken { nth, .. },
        Deed::FixMade,
        Deed::Scouted { at },
    ] = deeds[..]
    else {
        panic!("the bearing, the fix, then the source: {deeds:?}");
    };
    assert_eq!((nth.get(), at), (50, source));

    // A house that had been there before it needed a fix is told nothing new.
    let without = &deeds[..2];
    map.chart.scout(source);
    assert_eq!(taken(&map, &[Deed::Lit { at: past }], day(50)), without);
    map.chart.light(source);
    assert_eq!(taken(&map, &[Deed::Lit { at: past }], day(50)), without);
    map.chart.take(source);
    assert_eq!(taken(&map, &[Deed::Lit { at: past }], day(50)), without);

    map.bearings.take(day(50));
    let more = taken(&map, &[Deed::Lit { at: past }], day(51));
    assert_eq!(more, []);
}

/// The count is what was written with the last bearing, and it only moves
/// forward: ground lit under a day that is over gives none.
#[test]
fn what_a_house_has_is_read_as_it_was_written() {
    let mut bearings = Bearings::NONE;
    assert_eq!(Bearings::read(0, None), Some(bearings));
    for n in 1..=50 {
        let nth = bearings.take(day(2 * n)).expect("the first of the day");
        assert_eq!(Bearings::read(nth.get(), Some(day(2 * n))), Some(bearings));
    }
    for (taken, last) in [(0, Some(day(1))), (1, None), (50, None), (51, Some(day(1)))] {
        assert_eq!(Bearings::read(taken, last), None, "{taken} on {last:?}");
    }

    let mut map = house();
    let (past, _) = at_the_wall();
    map.bearings = Bearings::read(11, Some(day(20))).expect("there can be");
    let lit = [Deed::Lit { at: past }];
    assert_eq!(taken(&map, &lit, day(19)), [], "over before the last one");
    let [Deed::BearingTaken { nth, .. }] = taken(&map, &lit, day(21))[..] else {
        panic!("the next one");
    };
    assert_eq!(nth.get(), 12);
}

/// A house that is faster than its days. The dark gives no ground back: what
/// it took was lit once.
#[test]
fn a_house_with_no_ground_left_has_its_fix_at_once() {
    let mut map = house();
    for n in 1..=48 {
        map.bearings.take(day(n));
    }
    let (sources, ground): (Vec<Coord>, Vec<Coord>) = Coord::all()
        .filter(|at| at.is_deep())
        .partition(|at| map.world.is_source(*at));
    let [first, last, had @ ..] = &ground[..] else {
        panic!("a deep");
    };
    for at in had {
        map.chart.light(*at);
    }
    map.chart.take(had[0]);
    // Known is not lit.
    map.chart.scout(*last);
    let lit = |at: &Coord| [Deed::Lit { at: *at }];
    assert_eq!(taken(&map, &lit(first), day(48)), [], "one is left");
    map.chart.light(*first);
    assert!(has_ground(&map.world, &map.chart));

    let fix = [Deed::FixMade, Deed::Scouted { at: sources[0] }];
    assert_eq!(taken(&map, &lit(last), day(48)), fix, "today's was taken");
    let deeds = taken(&map, &lit(last), day(49));
    let [Deed::BearingTaken { at, nth }, rest @ ..] = &deeds[..] else {
        panic!("the one of the day first: {deeds:?}");
    };
    assert_eq!((at, nth.get(), rest), (last, 49, &fix[..]));

    map.chart.light(*last);
    assert!(!has_ground(&map.world, &map.chart));
    map.bearings.fix();
    assert_eq!((map.bearings.taken(), map.bearings.is_fix()), (48, true));
    let fixed = map.bearings;
    assert_eq!(map.bearings.take(day(49)), None);
    assert_eq!(map.bearings, fixed);
    assert_eq!(taken(&map, &lit(last), day(49)), [], "it has it");
}

/// A stored deed holds a number there can be, or it does not read back.
#[test]
fn a_bearing_is_one_of_fifty() {
    let mut bearings = Bearings::NONE;
    let nth = bearings.take(day(1)).expect("the first");
    let deed = Deed::BearingTaken { at: HOME, nth };
    let row = |nth: u8| json!({ "bearing_taken": { "at": [32, 16], "nth": nth } });
    assert_eq!(serde_json::to_value(&deed).expect("a row"), row(1));
    let read = serde_json::from_value::<Deed>(row(1));
    assert_eq!(read.expect("a deed"), deed);
    for none in [0, 51] {
        assert!(serde_json::from_value::<Deed>(row(none)).is_err());
        assert!(Bearing::try_from(none).is_err());
    }
}
