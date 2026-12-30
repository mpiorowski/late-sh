use super::chronicle::{Dark, Day, Flow};
use super::house::House;
use super::kit::{self, Rig};
use super::ready::OnShelf;
use super::roster::house;
use super::trials::{Cap, Trials, Tried};
use crate::app::atlas::base::model::{Good, OutpostLevel, OutpostState, Ware, WareSlot};
use crate::app::atlas::base::{store, stowage};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Salvage, ShipPoints};
use crate::app::atlas::house::model::OutpostOnMap;
use crate::app::atlas::house::signal;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::{Item, Practice, Skill, SystemLevels};
use crate::app::atlas::unit::Level;
use crate::app::atlas::world::{Coord, Dice, HOME, Stream, WorldSeed};

const FULL_HOUSE: u32 = 8;

/// Somebody alone at home in a barge with nothing left to build and a full
/// crew, and `bearings` of the house's. Nothing is flown for them: they go by
/// what a test puts into the table, and by the estimate without it.
fn in_a_barge(seat: &str, bearings: u32) -> House {
    let seats = house(seat).expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.trials = Trials::new(Cap::NOTHING);
    house.day = Day(1);
    house.join();
    house.map.active = FULL_HOUSE;
    house.map.signal = signal::untouched(FULL_HOUSE);
    for day in 1..=bearings {
        let date = Day(day).midnight().date_naive();
        house.map.bearings.take(date).expect("one a day");
    }
    house.day = Day(bearings + 1);
    house.now = house.day.noon();
    // Any hull gets to where they think the source is.
    let is_dark = |at: &Coord| !house.map.chart.is_lit(*at) && *at != HOME;
    let near = Coord::all().filter(is_dark);
    let nearest = near.min_by_key(|at| at.distance(HOME));
    house.guess = nearest.expect("the map is dark");
    let captain = &mut house.players[0].captain;
    let ship = &mut captain.ship;
    captain.designs.push(HullId::Barge);
    ship.design = HullId::Barge;
    ship.hull = HullId::Barge.spec().hull;
    ship.reactor = ShipPoints::CAP;
    ship.systems = SystemLevels {
        guns: Level(8),
        shields: Level(8),
        engines: Level(6),
        scanner: Level(4),
        medbay: Level(3),
    };
    let mut dice = Dice::new(1, Stream::Muster);
    while stowage::has_berth(ship) {
        let hand = stowage::recruit(Skill::Repair, Practice::VETERAN, &mut dice);
        stowage::take_aboard(ship, hand);
    }
    house
}

/// Enough guns for four slots.
fn arm(captain: &mut Captain) {
    captain.ship.guns = vec![GunId::Stutter, GunId::Torch];
    captain.locker = vec![Item::Gun(GunId::Splinter); 2];
}

/// As many, and none that does much by itself.
fn arm_lightly(captain: &mut Captain) {
    captain.ship.guns = vec![GunId::LightPulse; 2];
    captain.locker = vec![Item::Gun(GunId::LightPulse); 2];
}

/// What they put by, and a hand's wage, for the one who goes ashore.
const JUST_ENOUGH: Salvage = Salvage(40);

#[test]
fn the_source_is_got_ready_for_when_ship_and_house_are_near_it() {
    assert!(!in_a_barge("daily:timing", 30).is_getting_ready(0));
    assert!(!in_a_barge("daily:careless", 40).is_getting_ready(0));
    let mut house = in_a_barge("daily:timing", 40);
    assert!(house.is_getting_ready(0));
    house.players[0].captain.ship.systems.shields = Level(4);
    house.players[0].captain.ship.systems.engines = Level(1);
    assert!(!house.is_getting_ready(0));
}

/// The small hull with four slots is worth it for whoever has four guns that
/// are little use in twos. Until the source is near nobody looks.
#[test]
fn a_captain_moves_to_the_hull_that_does_best_at_the_source() {
    let flown = |bearings: u32, bank: Salvage, arm: fn(&mut Captain)| {
        let mut house = in_a_barge("daily:timing", bearings);
        let captain = &mut house.players[0].captain;
        captain.designs.push(HullId::Knife);
        captain.bank = bank;
        arm(captain);
        house.get_ready(0);
        let ship = &house.players[0].captain.ship;
        (ship.design, ship.crew.len())
    };
    let pair_only = |captain: &mut Captain| {
        arm_lightly(captain);
        captain.locker.clear();
    };
    assert_eq!(flown(40, JUST_ENOUGH, arm_lightly), (HullId::Knife, 3));
    assert_eq!(flown(40, JUST_ENOUGH, pair_only), (HullId::Barge, 4));
    assert_eq!(flown(30, JUST_ENOUGH, arm_lightly), (HullId::Barge, 4));
    // Somebody has to go ashore, and that is not to be had for nothing.
    assert_eq!(flown(40, Salvage(30), arm_lightly), (HullId::Barge, 4));
}

/// A hull on a shelf is as good as one of theirs if the bank has its price and
/// the wage of a hand on top of what they put by.
#[test]
fn a_hull_for_the_source_is_bought_when_it_is_for_sale() {
    let price = Salvage(170);
    let picks = |bank: Salvage, is_for_sale: bool| {
        let mut house = in_a_barge("daily:timing", 40);
        let captain = &mut house.players[0].captain;
        captain.bank = bank;
        arm_lightly(captain);
        let knife = OnShelf {
            base: HOME,
            slot: WareSlot(0),
            ware: Ware {
                good: Good::Design(HullId::Knife),
                price,
            },
        };
        let shelves: Vec<OnShelf> = is_for_sale.then_some(knife).into_iter().collect();
        let jobs = house.ahead(0);
        house.pick_hull(0, &jobs, &shelves)
    };
    let enough = Salvage(JUST_ENOUGH.0 + price.0);
    assert_eq!(picks(enough, true), Some(HullId::Knife));
    assert_eq!(picks(enough, false), None);
    assert_eq!(picks(price, true), None);
}

/// It is paid for and flown the same day, with nobody aboard whom it has no
/// berth for, and the hull it was bought in place of is still theirs.
#[test]
fn a_hull_off_the_shelf_is_moved_into_at_once() {
    let mut house = in_a_barge("daily:timing", 40);
    house.players[0].captain.bank = Salvage(400);
    // Any hull will do, on the first day that home has one.
    let design = (house.day.0..)
        .find_map(|day| {
            house.now = Day(day).noon();
            let stock = store::stock(&house.map, HOME, house.now.date_naive());
            let wares = stock.expect("home has a store every day").wares;
            wares.into_iter().find_map(|ware| match ware.good {
                Good::Design(design) => (design != HullId::Barge).then_some(design),
                Good::Item(_) | Good::Spikes(_) | Good::Crew(_) => None,
            })
        })
        .expect("days do not run out");
    house.move_into(0, design);
    let captain = &house.players[0].captain;
    assert_eq!(captain.ship.design, design);
    assert!(captain.designs.contains(&HullId::Barge));
    assert!(captain.bank < Salvage(400));
    let berths = usize::from(design.spec().crew_limit);
    assert!(captain.ship.crew.len() <= berths);
}

/// What the trials found of a ship with these guns in this hull, the same against
/// every one of `foes`.
fn found(foes: &[FoeId], design: HullId, guns: &[GunId], won: u32) -> Vec<Tried> {
    let each = foes.iter().map(|foe| Tried {
        foe: *foe,
        design,
        rig: Rig {
            guns: guns.to_vec(),
            parts: Vec::new(),
        },
        like: Vec::new(),
        fights: 100,
        won,
        worn: 5000,
    });
    each.collect()
}

const PULSES: [GunId; 4] = [GunId::LightPulse; 4];

/// The table has the last word on the guns, where the estimate would have all
/// four of them, and on the hull.
#[test]
fn the_table_is_believed_before_the_estimate() {
    let mut house = in_a_barge("daily:timing", 40);
    let captain = &mut house.players[0].captain;
    captain.designs.push(HullId::Knife);
    captain.bank = JUST_ENOUGH;
    arm_lightly(captain);
    let jobs = house.ahead(0);
    let foes: Vec<FoeId> = jobs.iter().map(|job| job.foes[0]).collect();
    let (barge, knife) = (HullId::Barge, HullId::Knife);

    house.trials.tried = [
        found(&foes, barge, &PULSES[..2], 50),
        found(&foes, knife, &PULSES[..3], 55),
        found(&foes, knife, &PULSES, 20),
    ]
    .concat();
    // Five in a hundred are not worth moving for, and thirty are.
    assert_eq!(house.pick_hull(0, &jobs, &[]), None);
    house.trials.tried = [
        found(&foes, barge, &PULSES[..2], 20),
        found(&foes, knife, &PULSES[..3], 50),
        found(&foes, knife, &PULSES, 20),
    ]
    .concat();
    assert_eq!(house.pick_hull(0, &jobs, &[]), Some(knife));
    house.move_into(0, knife);
    assert_eq!(house.put_together(0, &jobs[0]).guns, PULSES[..3]);
    assert_eq!(house.trials.tally().by_estimate, 0);
}

/// What one voice was shopped for is spent when they come to the next: the hammer
/// for the hum and the torch for the click are no reason to move for somebody who
/// can pay for one of them.
#[test]
fn a_hull_is_not_bought_for_twice_with_one_purse() {
    let picks = |bank: u32| {
        let mut house = in_a_barge("daily:timing", 40);
        let captain = &mut house.players[0].captain;
        captain.designs.push(HullId::Knife);
        captain.bank = Salvage(bank);
        arm_lightly(captain);
        let jobs = house.ahead(0);
        let foes: Vec<FoeId> = jobs.iter().map(|job| job.foes[0]).collect();
        let pulse = GunId::LightPulse;
        house.trials.tried = [
            found(&foes, HullId::Barge, &PULSES[..2], 20),
            found(&foes, HullId::Knife, &PULSES, 20),
            found(
                &foes[..1],
                HullId::Knife,
                &[pulse, pulse, pulse, GunId::Hammer],
                60,
            ),
            found(
                &foes[1..2],
                HullId::Knife,
                &[pulse, pulse, pulse, GunId::Torch],
                60,
            ),
        ]
        .concat();
        let shelf = [GunId::Hammer, GunId::Torch].map(|gun| OnShelf {
            base: HOME,
            slot: WareSlot(0),
            ware: Ware {
                good: Good::Item(Item::Gun(gun)),
                price: Salvage(50),
            },
        });
        house.pick_hull(0, &jobs, &shelf)
    };
    assert_eq!(picks(JUST_ENOUGH.0 + 50), None);
    assert_eq!(picks(JUST_ENOUGH.0 + 100), Some(HullId::Knife));
}

/// The wage of a hand for an empty berth is not there for guns.
#[test]
fn a_hand_is_kept_for_before_a_gun_is_bought() {
    let mut house = in_a_barge("daily:timing", 40);
    house.players[0].captain.bank = JUST_ENOUGH;
    assert_eq!(house.to_spend(0, HullId::Barge), Some(15));
    house.players[0].captain.ship.crew.pop();
    assert_eq!(house.to_spend(0, HullId::Barge), Some(0));
}

/// So many jumps from a sector, straight to one side or the other.
fn beside(at: Coord, jumps: i32) -> Coord {
    let (x, y) = (i32::from(at.x()), i32::from(at.y()));
    [x + jumps, x - jumps]
        .into_iter()
        .find_map(|x| Coord::new(x, y))
        .expect("the map is wider than that")
}

/// The knife does better with four light guns, and has fuel for four jumps there
/// and four back.
#[test]
fn nobody_moves_to_a_hull_that_does_not_get_there() {
    let picks = |away: i32| {
        let mut house = in_a_barge("daily:timing", 40);
        let captain = &mut house.players[0].captain;
        captain.designs.push(HullId::Knife);
        captain.bank = JUST_ENOUGH;
        arm_lightly(captain);
        house.guess = beside(HOME, away);
        for at in Coord::all().filter(|at| *at != house.guess) {
            house.map.chart.light(at);
        }
        let jobs = house.ahead(0);
        house.pick_hull(0, &jobs, &[])
    };
    assert_eq!(picks(4), Some(HullId::Knife));
    assert_eq!(picks(5), None);
}

/// Once they know where it is, a hull that does not get there is left for one
/// that does, however well it fights.
#[test]
fn a_hull_that_does_not_get_there_is_left() {
    let mut house = in_a_barge("daily:timing", 40);
    house.map.bearings.fix();
    let source = house.source();
    for at in Coord::all().filter(|at| *at != source) {
        house.map.chart.light(at);
    }
    house.map.outposts.push(OutpostOnMap {
        at: beside(source, 5),
        state: OutpostState::Standing {
            level: OutpostLevel::Post,
            toward_next: Salvage(0),
        },
    });
    let captain = &mut house.players[0].captain;
    captain.designs.push(HullId::Knife);
    captain.ship.design = HullId::Knife;
    captain.ship.crew.pop();
    captain.bank = JUST_ENOUGH;
    arm_lightly(captain);
    let jobs = house.ahead(0);
    assert_eq!(house.pick_hull(0, &jobs, &[]), Some(HullId::Barge));
}

/// Four guns are of use to whoever has a hull with four slots, whatever they fly
/// today.
#[test]
fn guns_for_another_hull_of_theirs_are_kept() {
    let left = |has_knife: bool| {
        let mut house = in_a_barge("daily:timing", 40);
        let captain = &mut house.players[0].captain;
        captain.ship.guns = vec![GunId::Splinter; 2];
        captain.locker = vec![Item::Gun(GunId::Splinter); 2];
        if has_knife {
            captain.designs.push(HullId::Knife);
        }
        let job = house.job(0);
        house.fit(0, &job);
        kit::owned(&house.players[0].captain).len()
    };
    assert_eq!(left(true), 4);
    assert_eq!(left(false), 2);
}

/// With no fight at the source for them that day either: what they get ready with
/// is all they buy of guns and parts.
#[test]
fn nothing_is_bought_that_was_turned_down() {
    let spent = |day: u32, is_whole_day: bool| {
        let mut house = in_a_barge("daily:timing", 40);
        house.day = Day(day);
        house.now = house.day.noon();
        house.players[0].captain.bank = Salvage(400);
        match is_whole_day {
            true => house.spend(0),
            false => house.get_ready(0),
        }
        let books = house.told.books.iter();
        let bought = books.filter(|entry| matches!(entry.flow, Flow::Guns | Flow::Parts));
        bought.map(|entry| entry.change).sum::<i64>()
    };
    for day in 41..61 {
        assert_eq!(spent(day, true), spent(day, false), "day {day}");
    }
}

/// What may do for one of the voices is kept, whatever the ship is fitted out
/// for meanwhile. What only earns is not, nor a second one of a part.
#[test]
fn what_is_for_the_source_is_not_sold() {
    let left = |bearings: u32| {
        let mut house = in_a_barge("daily:timing", bearings);
        let captain = &mut house.players[0].captain;
        arm(captain);
        let ship = &mut captain.ship;
        ship.parts = vec![PartId::LongEar, PartId::SparePlates, PartId::LoadingRail];
        captain.locker = vec![
            Item::Gun(GunId::SmallJammer),
            Item::Part(PartId::HotStart),
            Item::Part(PartId::HotStart),
            Item::Part(PartId::DiggingClaw),
        ];
        let job = house.job(0);
        house.fit(0, &job);
        house.players[0].captain.locker.clone()
    };
    let kept = [Item::Gun(GunId::SmallJammer), Item::Part(PartId::HotStart)];
    assert_eq!(left(40), kept);
    assert!(left(10).is_empty());
}
