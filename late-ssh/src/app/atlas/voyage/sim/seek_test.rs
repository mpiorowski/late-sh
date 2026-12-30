use super::chronicle::{Dark, Day};
use super::house::House;
use super::roster::{Days, house};
use super::seek::{has_time, into_ring};
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::model::OwnedWreck;
use crate::app::atlas::unit::WreckId;
use crate::app::atlas::voyage::model::{Cargo, Wreck};
use crate::app::atlas::voyage::rumour::{Reach, Ring};
use crate::app::atlas::world::{Coord, HOME, WorldSeed};

fn at(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("it is on the map")
}

#[test]
fn whoever_is_there_every_day_looks_twice_as_often() {
    let looks = |days| (1..=10).filter(|visit| has_time(days, *visit)).count();
    assert_eq!(looks(Days::Every), 10);
    assert_eq!(looks(Days::Few), 5);
    assert_eq!(looks(Days::Weekends), 5);
}

/// The smallest ring first, and in it from the middle out.
#[test]
fn a_trip_goes_into_the_smallest_ring() {
    let ring = |x, y, reach| Ring {
        middle: at(x, y),
        reach,
    };
    let vague = ring(10, 10, Reach::Vague);
    let close = ring(20, 10, Reach::Close);
    let open = [at(1, 1), at(10, 11), at(22, 10), at(21, 10)];
    assert_eq!(into_ring(&open, &[vague]), Some(1));
    assert_eq!(into_ring(&open, &[vague, close]), Some(3));
    assert_eq!(into_ring(&open[..1], &[vague, close]), None);
    assert_eq!(into_ring(&open, &[]), None);
}

/// A station is there for everybody once it is found, and its counter for
/// those who have stood at it.
#[test]
fn a_captain_knows_no_counter_they_have_not_stood_at() {
    let seats = house("daily:aim").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.join();
    let nearest = *house
        .map
        .world
        .stations()
        .iter()
        .min_by_key(|station| station.at.distance(HOME))
        .expect("a world has stations");
    assert!(house.found_stations().is_empty());

    for at in Coord::all() {
        if at.distance(HOME) <= nearest.at.distance(HOME) {
            house.map.chart.light(at);
        }
    }
    assert!(house.found_stations().contains(&nearest.at));
    assert!(house.counters(0).is_empty());

    house.players[0].captain.been.push(nearest.kind);
    assert_eq!(house.counters(0), [(nearest.at, nearest.kind.spec().keeps)]);
}

/// It went down with the ship and is theirs until it is gone, so no station has
/// another for them.
#[test]
fn nobody_buys_again_what_lies_in_a_wreck_of_theirs() {
    let seats = house("2x daily:aim").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.join();
    let keeps = StationId::SaltHouse.spec().keeps;
    for player in &mut house.players {
        player.captain.bank = Salvage(9_000);
    }
    let first = Some(keeps[0]);
    assert_eq!(house.buys(0, keeps), first);

    let wreck = Wreck {
        id: WreckId(house.id()),
        at: HOME,
        cargo: Cargo {
            salvage: Salvage(0),
            items: keeps.iter().map(|kept| kept.item).collect(),
        },
        fell_at: house.now,
    };
    let owner = Some(house.players[0].me);
    house.map.wrecks.push(OwnedWreck { wreck, owner });
    assert_eq!(house.buys(0, keeps), None);
    assert_eq!(house.buys(1, keeps), first);
}
