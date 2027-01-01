use chrono::TimeDelta;

use super::chronicle::{Chose, Dark, Day, Offer};
use super::house::{BELTS, House};
use super::roster::house;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::HullPoints;
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::model::{Adrift, ChoiceId, HelmOrder, Situation, Stakes};
use crate::app::atlas::world::{Coord, Distance, HOME, WorldSeed};

/// Noon of the first day, with everything lit up to `reach` from home.
fn at_noon(seats: &str, reach: u8) -> House {
    let seats = house(seats).expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.now = Day(1).noon();
    house.join();
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(reach)) {
        house.map.chart.light(at);
    }
    house
}

fn away(from_home: u8) -> Coord {
    Coord::all()
        .find(|at| at.distance(HOME) == Distance(from_home))
        .expect("the map is wider than that")
}

/// A captain out at `at`, with `now` in front of them.
fn is_out(house: &mut House, player: usize, at: Coord, now: Situation) {
    house.helm(player, HelmOrder::Launch { from: HOME });
    let Whereabouts::Voyage(voyage) = &mut house.players[player].captain.whereabouts else {
        panic!("the ship has left");
    };
    voyage.at = at;
    voyage.now = now;
}

/// The light puts a jump back into the tank and brings the sector's find
/// aboard, and none of it is what the choice came to.
#[test]
fn a_choice_is_not_booked_with_what_the_light_brings() {
    let mut house = at_noon("daily:aim", 0);
    let event = EventId::TappingHull;
    is_out(&mut house, 0, away(1), Situation::Event { event });
    let ship = &mut house.players[0].captain.ship;
    ship.hull = HullPoints(1);
    ship.tank = Fuel(3);
    house.deal(0);

    assert_eq!(house.players[0].captain.ship.tank, Fuel(4));
    let chose = Chose {
        event,
        choice: ChoiceId::Safe,
        salvage: 4,
        items: 0,
        fuel: 0,
        hull: 0,
        crew: 0,
        hurt: false,
        scouted: 0,
        fight: None,
    };
    assert_eq!(house.told.choices, [chose]);
}

/// Fuel from another ship gets somebody going again who is not there to say
/// so: they fly home when they look in, and until then nobody has played.
#[test]
fn a_captain_who_is_given_fuel_has_not_played() {
    let mut house = at_noon("daily:aim, daily:aim@1-1", 4);
    let at = away(2);
    is_out(&mut house, 1, at, Situation::Clear);
    let gone = &mut house.players[1].captain;
    let Whereabouts::Voyage(voyage) = &gone.whereabouts else {
        panic!("the ship has left");
    };
    gone.whereabouts = Whereabouts::Adrift(Adrift {
        voyage: (**voyage).clone(),
        since: house.now,
        tow_at: house.now + TimeDelta::days(2),
    });
    gone.ship.tank = Fuel(0);

    house.day = Day(2);
    house.now = Day(2).noon();
    is_out(&mut house, 0, at, Situation::Clear);
    house.pass_fuel(0);

    let gone = &house.players[1];
    assert_eq!(gone.captain.ship.tank, Fuel(2));
    assert_eq!(gone.played, Some(Day(1).noon()));
    match &gone.captain.whereabouts {
        Whereabouts::Voyage(voyage) => assert_eq!(voyage.at, at),
        other => panic!("they are where they were, and not {other:?}"),
    }
}

/// A full tank gets to that dim sector and back, and what is left in this one
/// does not.
#[test]
fn nobody_flies_to_hold_a_sector_the_tank_does_not_reach() {
    let mut house = at_noon("daily:aim", 7);
    house.map.chart.dim(away(5));
    assert!(house.pick_hold(0, Fuel(10)).is_some());
    house.players[0].captain.ship.tank = Fuel(9);
    house.hold(0);
    assert_eq!(house.docked_at(0), Some(HOME));
    assert_eq!(house.players[0].flown_today, 0);
}

#[test]
fn nobody_flies_to_a_hunt_the_tank_does_not_reach() {
    let mut house = at_noon("daily:aim", 4);
    assert_eq!(house.offer(0).hunts, 3);
    let captain = &mut house.players[0].captain;
    captain.today.free_tank_used = true;
    captain.bank = Salvage(0);
    captain.ship.tank = Fuel(1);
    assert_eq!(house.offer(0).hunts, 0);
    house.hunt(0);
    assert_eq!(house.docked_at(0), Some(HOME));
    assert_eq!(house.players[0].flown_today, 0);
}

/// What they have won already or have not the fuel for is no fight they were
/// offered, and what a trip gets to through the dark it lights is one.
#[test]
fn an_offer_is_what_they_could_fly_to() {
    let mut house = at_noon("daily:aim", 4);
    let all = house.offer(0);
    house.players[0].captain.today.hunted = vec![away(1), away(2), away(3)];
    let none_left = house.offer(0);
    assert_eq!(none_left.hunts, 0);
    assert_eq!(none_left.nests, all.nests);

    // Home alone is lit, and only what is right beside it can be flown to.
    // Nothing lives there, and a trip goes on to where something does.
    let mut house = at_noon("daily:aim", 0);
    let dark = house.offer(0);
    assert_eq!((dark.hunts, dark.in_reach), (0, 8));
    assert!(dark.nests >= 3, "{dark:?}");
    assert_eq!(dark.past_dark, dark.nests);

    house.players[0].captain.ship.tank = Fuel(2);
    let near = house.offer(0);
    assert_eq!((near.nests, near.in_reach), (0, 8));
}

/// One sector in every belt, from home outward.
fn in_every_belt() -> [Coord; 4] {
    let all = [1, 6, 10, 15].map(away);
    assert_eq!(all.map(encounter::belt), BELTS);
    all
}

/// The nerve of the captain is no part of what the game offers them.
#[test]
fn a_beaten_captain_is_offered_as_much() {
    let mut house = at_noon("daily:autopilot", 4);
    let fresh = house.offer(0);
    assert!(fresh.dared >= 3, "{fresh:?}");
    for at in in_every_belt() {
        house.take_to_heart(0, at, Stakes::Nest);
        house.take_to_heart(0, at, Stakes::Hunt);
    }
    assert_eq!(house.offer(0), Offer { dared: 0, ..fresh });
}

#[test]
fn a_nest_that_beat_them_does_not_keep_them_from_a_hunt() {
    let mut house = at_noon("daily:autopilot", 4);
    for at in in_every_belt() {
        house.take_to_heart(0, at, Stakes::Nest);
    }
    let offer = house.offer(0);
    assert_eq!((offer.hunts, offer.dared), (3, 3));
}

/// The ship beaten on its own is not sent there again until it wins there, and
/// its captain dares what they dared before.
#[test]
fn an_expedition_that_turned_back_is_no_loss_at_the_helm() {
    let mut house = at_noon("daily:autopilot", 4);
    let (offer, belts) = (house.offer(0), house.sends_to(0));
    for at in in_every_belt() {
        house.turned_back(0, at);
    }
    assert_eq!(house.offer(0), offer);
    assert!(house.sends_to(0).is_empty());
    for at in in_every_belt() {
        house.came_through(0, at);
    }
    assert_eq!(house.sends_to(0), belts);
    assert_eq!(belts.len(), 4);
}

/// Beaten everywhere, and they fight all the same. There is always a station to
/// look at in a light this wide, and a flight there is not what is asked.
#[test]
fn nobody_sits_out_a_day_over_a_loss() {
    let mut house = at_noon("daily:autopilot", 4);
    house.players[0].captain.bank = Salvage(0);
    for at in in_every_belt() {
        house.take_to_heart(0, at, Stakes::Nest);
        house.take_to_heart(0, at, Stakes::Hunt);
    }
    house.look_in(0);
    assert!(!house.told.fights.is_empty());
}
