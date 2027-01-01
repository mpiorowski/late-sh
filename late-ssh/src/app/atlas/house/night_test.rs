use chrono::{DateTime, Days, NaiveDate, TimeDelta, Utc};

use super::ending;
use super::model::{Deed, HouseMap, OutpostOnMap};
use super::night::{day_before, fall, is_kept};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::world::{Coord, Distance, HOME, World, WorldSeed};

const POST: OutpostState = standing(OutpostLevel::Post);

const fn standing(level: OutpostLevel) -> OutpostState {
    OutpostState::Standing {
        level,
        toward_next: Salvage(0),
    }
}

fn on(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

fn day(n: u64) -> NaiveDate {
    DateTime::<Utc>::UNIX_EPOCH.date_naive() + Days::new(n)
}

/// Everything lit within `away` of home.
fn lit(seed: u64, away: u8) -> HouseMap {
    let mut map = ending::open(World::new(WorldSeed(seed)), 30);
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(away)) {
        map.chart.light(at);
    }
    map
}

fn with(mut map: HouseMap, at: Coord, state: OutpostState) -> HouseMap {
    map.outposts.push(OutpostOnMap { at, state });
    map
}

/// The sectors that were lost and the ones that went dim.
fn told(deeds: &[Deed]) -> (Vec<Coord>, Vec<Coord>) {
    let (mut lost, mut dim) = (Vec::new(), Vec::new());
    for deed in deeds {
        if let Deed::Lost { sectors, .. } = deed {
            lost.extend(sectors.iter());
        } else if let Deed::WentDim { sectors, .. } = deed {
            dim.extend(sectors.iter());
        } else {
            panic!("not the dark's: {deed:?}");
        }
    }
    (lost, dim)
}

/// Do what a night did to the map.
fn after(map: &mut HouseMap, deeds: &[Deed]) {
    let (lost, dim) = told(deeds);
    lost.into_iter().for_each(|at| map.chart.take(at));
    dim.into_iter().for_each(|at| map.chart.dim(at));
}

#[test]
fn it_marks_one_sector_for_two_captains_rounded_up() {
    let map = lit(1, 8);
    let marked = |played| told(&fall(&map, played, day(3))).1.len();
    assert_eq!([0, 1, 2, 3, 8, 30].map(marked), [0, 1, 1, 2, 4, 15]);
}

/// However many play: what little lies open late in a world is not gone in a
/// few nights, and the last of it is not safe for that. One that is lost
/// tonight is not open any more.
#[test]
fn it_marks_no_more_than_one_in_six_of_what_lies_open() {
    let open = |count: i32| {
        let mut map = lit(1, 0);
        (40..40 + count).for_each(|x| map.chart.light(on(x, 16)));
        map
    };
    let marked = |map: &HouseMap, played| told(&fall(map, played, day(3))).1.len();
    let of_thirty = [0, 1, 11, 12, 17, 18].map(|count| marked(&open(count), 30));
    assert_eq!(of_thirty, [0, 1, 1, 2, 2, 3]);
    assert_eq!([0, 2, 3].map(|played| marked(&open(18), played)), [0, 1, 2]);

    let mut map = open(12);
    map.chart.dim(on(40, 16));
    let (lost, dim) = told(&fall(&map, 30, day(3)));
    assert_eq!((lost, dim.len()), (vec![on(40, 16)], 1));
}

/// Not even with more to mark than there is edge.
#[test]
fn what_has_light_all_around_it_is_never_marked() {
    let hole = on(10, 10);
    let mut map = lit(1, 0);
    for at in Coord::all().filter(|at| *at != hole) {
        map.chart.light(at);
    }
    let (lost, mut dim) = told(&fall(&map, 60, day(0)));
    dim.sort_unstable();
    let mut edge: Vec<Coord> = hole.neighbours().collect();
    edge.sort_unstable();
    assert_eq!((lost, dim), (vec![], edge));
}

/// The farthest first, at the edge, and other ones with other luck.
#[test]
fn it_comes_for_the_edge_farthest_from_a_base() {
    let map = lit(1, 8);
    let marks = |map: &HouseMap, n| told(&fall(map, 8, day(n))).1;
    let first = marks(&map, 0);
    assert_eq!(first, marks(&map, 0), "the same for whoever asks");
    assert!(first.iter().all(|at| at.distance(HOME) == Distance(8)));
    assert_ne!(first, marks(&map, 1));
    assert_ne!(first, marks(&lit(2, 8), 0));

    let mut far = lit(1, 5);
    let spur: Vec<Coord> = (38..=42).map(|x| on(x, 16)).collect();
    spur.iter().for_each(|at| far.chart.light(*at));
    assert_eq!(marks(&far, 0), [42, 41, 40, 39].map(|x| on(x, 16)));

    let post = on(44, 16);
    let edge = marks(&with(lit(1, 12), post, POST), 0);
    assert!(edge.iter().all(|at| at.distance(post) >= Distance(12)));
}

/// Two nights: dim, then dark, unless somebody held it. The second night
/// marks at the edge the first one left.
#[test]
fn a_dim_sector_is_lost_the_next_night_unless_it_is_held() {
    let mut map = lit(1, 8);
    let first = fall(&map, 4, day(0));
    let (lost, dim) = told(&first);
    assert_eq!((lost.len(), dim.len()), (0, 2));
    after(&mut map, &first);
    assert!(dim.iter().all(|at| map.chart.is_dim(*at)));

    map.chart.light(dim[0]);
    let second = fall(&map, 4, day(1));
    let (lost, next) = told(&second);
    assert_eq!(lost, [dim[1]]);
    assert_eq!(next.len(), 2);
    assert!(!next.contains(&dim[1]));
    after(&mut map, &second);
    assert!(!map.chart.is_lit(dim[1]) && map.chart.is_lit(dim[0]));
}

/// A house that stops loses what was dim and no more.
#[test]
fn an_empty_house_loses_what_was_dim_and_no_more() {
    let mut map = lit(1, 8);
    let last = fall(&map, 9, day(0));
    after(&mut map, &last);
    let quiet = fall(&map, 0, day(1));
    // Two nights have not the same luck, so not the same order.
    let sorted = |mut sectors: Vec<Coord>| {
        sectors.sort_unstable();
        sectors
    };
    let ((lost, dim), (_, was_dim)) = (told(&quiet), told(&last));
    assert_eq!((sorted(lost), dim), (sorted(was_dim), vec![]));
    after(&mut map, &quiet);
    for n in 2..30 {
        assert_eq!(fall(&map, 0, day(n)), []);
    }
}

#[test]
fn a_base_shelters_the_ground_around_it() {
    let at = on(44, 16);
    let shelters = |state| {
        let map = with(lit(1, 0), at, state);
        let far = (0..8).take_while(|out| is_kept(&map, on(44 + out, 16)));
        far.count() - 1
    };
    assert_eq!(shelters(POST), 2);
    assert_eq!(shelters(standing(OutpostLevel::Yard)), 3);
    assert_eq!(shelters(standing(OutpostLevel::Beacon)), 4);
    let paid = Salvage(0);
    assert_eq!(shelters(OutpostState::Rising { paid }), 0);
    assert_eq!(shelters(OutpostState::Fallen { paid }), 0);
    let bare = lit(1, 0);
    assert!(is_kept(&bare, on(36, 16)) && !is_kept(&bare, on(37, 16)));
}

/// However many come out, the dark stops at what is sheltered and at the
/// sector of every outpost. One that was dim when its shelter came is not
/// lost.
#[test]
fn it_takes_nothing_that_is_sheltered() {
    let post = on(44, 16);
    let (fallen, rising) = (on(20, 16), on(32, 27));
    let mut map = with(lit(1, 14), post, POST);
    map.outposts.push(OutpostOnMap {
        at: fallen,
        state: OutpostState::Fallen { paid: Salvage(0) },
    });
    map.outposts.push(OutpostOnMap {
        at: rising,
        state: OutpostState::Rising { paid: Salvage(0) },
    });
    let spared = on(46, 16);
    map.chart.dim(spared);
    for n in 0..60 {
        let deeds = fall(&map, 60, day(n));
        after(&mut map, &deeds);
    }
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(14)) {
        assert_eq!(map.chart.is_lit(at), is_kept(&map, at), "{at:?}");
    }
    assert!(map.chart.is_dim(spared));
    assert!(map.chart.is_lit(fallen) && map.chart.is_lit(rising));
}

/// A line of the log says how many sectors, and past which base.
#[test]
fn it_is_told_by_the_base_it_is_near() {
    let post = on(44, 16);
    let mut map = with(lit(1, 0), post, POST);
    let (east, west) = ([on(49, 16), on(48, 16)], on(26, 16));
    // Nearer than these, so that there is ground enough for three to go.
    let ring = Coord::all().filter(|at| at.distance(post) == Distance(3));
    for at in ring.chain([post, east[0], east[1], west]) {
        map.chart.light(at);
    }
    let dim = |past, sectors: &[Coord]| Deed::WentDim {
        past,
        sectors: sectors.to_vec().try_into().expect("some of them"),
    };
    assert_eq!(
        fall(&map, 6, day(0)),
        [dim(HOME, &[west]), dim(post, &east)]
    );
}

#[test]
fn a_finished_world_has_no_nights() {
    let mut map = lit(1, 8);
    map.chart.dim(on(40, 16));
    map.phase = ending::close(DateTime::<Utc>::UNIX_EPOCH);
    assert_eq!(fall(&map, 30, day(0)), []);
}

#[test]
fn yesterday_is_from_midnight_to_midnight() {
    let midnight = |days| DateTime::<Utc>::UNIX_EPOCH + TimeDelta::days(days);
    assert_eq!(day_before(day(5)), midnight(4)..midnight(5));
}
