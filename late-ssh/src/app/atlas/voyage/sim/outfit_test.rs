use super::chronicle::{Dark, Day};
use super::house::House;
use super::roster::house;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::world::{Coord, Distance, HOME, WorldSeed};

/// Noon of the first day of somebody alone, with everything lit up to `reach`
/// from home.
fn at_noon(reach: u8) -> House {
    let seats = house("daily:aim").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.now = Day(1).noon();
    house.join();
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(reach)) {
        house.map.chart.light(at);
    }
    house
}

/// Nobody is locked out: home crews a ship up to two for nothing.
#[test]
fn a_ship_short_of_hands_is_crewed_at_home_for_nothing() {
    let mut house = at_noon(2);
    let captain = &mut house.players[0].captain;
    captain.bank = Salvage(0);
    captain.ship.crew.truncate(1);
    house.make_ready(0);
    assert_eq!(house.players[0].captain.ship.crew.len(), 2);

    house.players[0].captain.bank = Salvage(100);
    house.make_ready(0);
    let captain = &house.players[0].captain;
    assert_eq!((captain.ship.crew.len(), captain.bank), (2, Salvage(100)));
}

/// Nobody flies out to found an outpost without the salvage for its first
/// stone. The day's hunts are won, so nothing is met on the way.
#[test]
fn an_outpost_is_started_by_whoever_can_pay_for_it() {
    let mut house = at_noon(8);
    let near = Coord::all().filter(|at| at.distance(HOME) == Distance(1));
    let captain = &mut house.players[0].captain;
    captain.today.hunted = near.take(3).collect();
    captain.bank = Salvage(0);
    house.found_outpost(0);
    assert_eq!(house.players[0].flown_today, 0);
    assert!(house.map.outposts.is_empty());

    house.players[0].captain.bank = Salvage(40);
    house.found_outpost(0);
    assert_eq!(house.players[0].flown_today, 1);
    assert_eq!(house.map.outposts.len(), 1);
    assert_eq!(house.docked_at(0), Some(HOME));
}
