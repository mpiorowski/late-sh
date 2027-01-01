use super::chronicle::{Dark, Day};
use super::house::House;
use super::outfit::PUT_BY;
use super::roster::house;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::unit::Spikes;
use crate::app::atlas::world::{Coord, Distance, HOME, WorldSeed};

/// Noon of the first day of somebody alone, with a full rack and everything lit up
/// to `reach` from home.
fn at_noon(reach: u8) -> House {
    let seats = house("daily:aim").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.now = Day(1).noon();
    house.join();
    let ship = &mut house.players[0].captain.ship;
    ship.spikes = ship.design.spec().spikes;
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

/// Bundle after bundle until it is full, as far as what they keep for a trip allows,
/// and nothing for a ship whose guns take none.
#[test]
fn a_rack_is_filled_at_the_store() {
    let buys = |guns: &[GunId], bank: u32| {
        let mut house = at_noon(2);
        let captain = &mut house.players[0].captain;
        captain.bank = Salvage(bank);
        captain.ship.guns = guns.to_vec();
        captain.ship.spikes = Spikes(1);
        house.make_ready(0);
        let captain = &house.players[0].captain;
        (captain.ship.spikes, captain.bank)
    };
    let needle = [GunId::LightPulse, GunId::Needle];
    assert_eq!(buys(&needle, 100), (Spikes(8), Salvage(100 - 18)));
    assert_eq!(buys(&needle, PUT_BY.0 + 13), (Spikes(7), Salvage(26)));
    assert_eq!(buys(&needle, PUT_BY.0), (Spikes(1), PUT_BY));
    assert_eq!(buys(&needle[..1], 100), (Spikes(1), Salvage(100)));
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
