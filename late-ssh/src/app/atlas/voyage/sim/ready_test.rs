use super::chronicle::{Dark, Day, Flow};
use super::house::House;
use super::kit::{self, Rig};
use super::outfit::PUT_BY;
use super::ready::OnShelf;
use super::roster::house;
use super::source::NEXT_TO_NOTHING;
use super::trials::{Cap, Case, Flier, Proven, Score, Trials, Tried, brings};
use crate::app::atlas::base::model::{Good, OutpostLevel, OutpostState, Ware, WareSlot};
use crate::app::atlas::base::{store, stowage};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Salvage, ShipPoints};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::OutpostOnMap;
use crate::app::atlas::house::signal;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::{CrewMember, Item, Practice, Skill, SystemLevels};
use crate::app::atlas::unit::{Level, Spikes};
use crate::app::atlas::voyage::model::{Facing, SharedFight};
use crate::app::atlas::world::{Coord, Dice, HOME, Stream, WorldSeed};

const FULL_HOUSE: u32 = 8;
/// Of a barge, and of a knife.
const A_FULL_RACK: Spikes = Spikes(12);

/// Somebody alone at home in a barge with nothing left to build, a full crew and
/// a full rack, and `bearings` of the house's. Nothing is flown for them: they go by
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
    ship.spikes = A_FULL_RACK;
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

/// Of a hundred fights.
fn score(won: u32) -> Score {
    Score {
        fights: 100,
        won,
        worn: 5000,
    }
}

/// What the looks at a ship with these guns in this hull came to, the same against
/// every one of `foes`, by a hand that keeps time and with a full rack.
fn found(foes: &[FoeId], design: HullId, guns: &[GunId], won: u32) -> Vec<Tried> {
    let each = foes.iter().map(|foe| Tried {
        case: Case {
            flier: Flier::Times,
            foe: *foe,
            design,
        },
        rig: just(guns),
        spikes: match guns.iter().any(|gun| kit::takes_spikes(*gun)) {
            true => A_FULL_RACK,
            false => Spikes(0),
        },
        score: score(won),
    });
    each.collect()
}

fn just(guns: &[GunId]) -> Rig {
    Rig {
        guns: guns.to_vec(),
        parts: Vec::new(),
    }
}

/// What it was proven to win in the ship of the one captain there is.
fn proven(house: &House, foes: &[FoeId], design: HullId, guns: &[GunId], won: u32) -> Vec<Proven> {
    let boat = house.by_tonight(0, design);
    let each = foes.iter().map(|foe| Proven {
        flier: Flier::Times,
        foe: *foe,
        ship: brings(&boat, &just(guns)),
        score: score(won),
    });
    each.collect()
}

const PULSES: [GunId; 4] = [GunId::LightPulse; 4];

/// The table has the word on the guns, where the estimate would have all four of
/// them, and on the hull. A proof of both hulls goes before the looks, and with none
/// to be had the looks have it.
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
    assert_eq!(house.trials.tally().by_looks, 1);
    let theirs = proven(&house, &foes, barge, &PULSES[..2], 20);
    let with = |won: u32| {
        let knife = proven(&house, &foes, knife, &PULSES[..3], won);
        [&theirs[..], &knife].concat()
    };
    let (poor, good) = (with(25), with(50));
    house.trials.proven = poor;
    assert_eq!(house.pick_hull(0, &jobs, &[]), None);
    house.trials.proven = good;
    assert_eq!(house.pick_hull(0, &jobs, &[]), Some(knife));
    house.move_into(0, knife);
    assert_eq!(house.put_together(0, &jobs[0]).guns, PULSES[..3]);
    let told = house.trials.tally();
    assert_eq!((told.by_looks, told.by_estimate), (1, 0));
}

/// The crew that finds a berth, somebody new in every one that is empty, and as
/// many spikes as they can pay for and there is room for.
#[test]
fn a_ship_is_judged_by_what_they_will_have_in_it() {
    let mut house = in_a_barge("daily:timing", 40);
    let ship = &mut house.players[0].captain.ship;
    ship.crew.pop();
    ship.spikes = Spikes(4);
    let mut has = |design: HullId, bank: u32| {
        house.players[0].captain.bank = Salvage(bank);
        let boat = house.by_tonight(0, design);
        let is_new = |hand: &&CrewMember| hand.skills.repair == Practice::ABLE;
        let new = boat.crew.iter().filter(is_new).count();
        (boat.design, boat.crew.len(), new, boat.spikes)
    };
    let (barge, knife) = (HullId::Barge, HullId::Knife);
    assert_eq!(has(barge, PUT_BY.0), (barge, 4, 1, Spikes(4)));
    assert_eq!(has(barge, PUT_BY.0 + 6), (barge, 4, 1, Spikes(7)));
    assert_eq!(has(barge, 400), (barge, 4, 1, A_FULL_RACK));
    assert_eq!(has(knife, PUT_BY.0), (knife, 3, 0, Spikes(4)));
}

/// The guns for a voice are picked for the rack they can pay for, and it is filled
/// for those guns as soon as they are in.
#[test]
fn a_captain_goes_to_a_voice_with_a_full_rack() {
    let mut house = in_a_barge("daily:timing", 40);
    let captain = &mut house.players[0].captain;
    arm(captain);
    captain.ship.spikes = Spikes(3);
    captain.bank = Salvage(100);
    let job = house.ahead(0).swap_remove(0);
    let splinters = [GunId::Splinter; 2];
    house.trials.tried = found(&job.foes, HullId::Barge, &splinters, 60);
    house.trials.proven = proven(&house, &job.foes, HullId::Barge, &splinters, 50);
    house.fit(0, &job);
    let captain = &house.players[0].captain;
    assert_eq!(captain.ship.guns, splinters);
    assert_eq!(captain.ship.spikes, A_FULL_RACK);
    // The ship that was proven is the one that leaves.
    let known = house.trials.proof(Flier::Times, job.foes[0], &captain.ship);
    assert_eq!(known.map(|figure| figure.won), Some(50));
}

/// What a hand that keeps time does well with is no word on what one that only
/// aims should fly.
#[test]
fn everybody_goes_by_what_a_hand_like_theirs_did() {
    let picks = |seat: &str| {
        let mut house = in_a_barge(seat, 40);
        arm(&mut house.players[0].captain);
        let jobs = house.ahead(0);
        let job = &jobs[0];
        let tried = |flier: Flier, guns: [GunId; 2], won: u32| {
            let mut tried = found(&job.foes, HullId::Barge, &guns, won);
            for one in &mut tried {
                one.case.flier = flier;
            }
            tried
        };
        let (torch, splinters) = ([GunId::Stutter, GunId::Torch], [GunId::Splinter; 2]);
        house.trials.tried = [
            tried(Flier::Times, torch, 60),
            tried(Flier::Times, splinters, 20),
            tried(Flier::Aims, torch, 20),
            tried(Flier::Aims, splinters, 60),
        ]
        .concat();
        house.put_together(0, job).guns
    };
    assert_eq!(picks("daily:timing"), [GunId::Stutter, GunId::Torch]);
    assert_eq!(picks("daily:aim"), [GunId::Splinter; 2]);
}

/// The guns they have were never tried in the barge, and a poor pair off the shelf
/// was. That says nothing against theirs, so the estimate has the word on both
/// hulls, and by that the same two guns do no better in the knife.
#[test]
fn what_was_never_tried_is_not_taken_for_bad() {
    let mut house = in_a_barge("daily:timing", 40);
    let theirs = [GunId::Needle, GunId::PatientKnock];
    let captain = &mut house.players[0].captain;
    captain.designs.push(HullId::Knife);
    captain.bank = JUST_ENOUGH;
    captain.ship.guns = theirs.to_vec();
    captain.locker.clear();
    let jobs = house.ahead(0);
    let foes: Vec<FoeId> = jobs.iter().map(|job| job.foes[0]).collect();
    house.trials.tried = [
        found(&foes, HullId::Barge, &PULSES[..2], 5),
        found(&foes, HullId::Knife, &theirs, 20),
    ]
    .concat();
    let shelf = [0, 1].map(|slot| OnShelf {
        base: HOME,
        slot: WareSlot(slot),
        ware: Ware {
            good: Good::Item(Item::Gun(GunId::LightPulse)),
            price: Salvage(5),
        },
    });
    assert_eq!(house.pick_hull(0, &jobs, &shelf), None);
    assert_eq!(house.trials.tally().by_estimate, 1);
}

/// Whoever has the guns that a hand like theirs won with flies those, whatever the
/// estimate makes of them, though nobody has looked at any ship yet.
#[test]
fn a_winner_is_copied_before_anything_unknown() {
    let picks = |won_with: Option<[GunId; 2]>| {
        let mut house = in_a_barge("daily:timing", 40);
        arm(&mut house.players[0].captain);
        let job = house.ahead(0).swap_remove(0);
        if let Some(guns) = won_with {
            let by = Some(Flier::Times);
            house.trials.note_win(by, job.foes[0], &just(&guns));
        }
        let guns = house.put_together(0, &job).guns;
        (guns, house.trials.tally().by_estimate)
    };
    let (thought_best, by_estimate) = picks(None);
    assert_eq!(by_estimate, 1);
    let pairs = [[GunId::Stutter, GunId::Torch], [GunId::Splinter; 2]];
    let other = pairs.into_iter().find(|pair| thought_best != pair);
    let other = other.expect("it is one of them at most");
    assert_eq!(picks(Some(other)), (other.to_vec(), 0));
}

/// Whoever wins next to nothing against a voice with the best they have leaves it
/// alone, and that is written down. A ship that nobody has tried is worth a try.
#[test]
fn nobody_goes_at_a_voice_they_do_not_stand_a_chance_against() {
    let [hum, click, whisper, carrier] = VoiceId::ALL;
    let faces = |won: Option<u32>| {
        let mut house = in_a_barge("daily:timing", 40);
        house.map.bearings.fix();
        let captain = &mut house.players[0].captain;
        captain.bank = Salvage(0);
        arm_lightly(captain);
        // The hum and the whisper have had their fight today, and the carrier is
        // for later.
        let today = house.now.date_naive();
        let tried = [hum, whisper].map(|voice| (today, SharedFight::Voice { voice }));
        captain.today.tried.extend(tried);
        let others = [hum, whisper, carrier].map(VoiceId::foe);
        house.trials.tried = found(&others, HullId::Barge, &PULSES[..2], 50);
        if let Some(won) = won {
            // However good it looked.
            let click = [click.foe()];
            let looked = found(&click, HullId::Barge, &PULSES[..2], 50);
            house.trials.tried.extend(looked);
            house.trials.proven = proven(&house, &click, HullId::Barge, &PULSES[..2], won);
        }
        house.get_ready(0);
        (house.to_face(0), house.told.given_up)
    };
    let goes = (Some(Facing::Voice(click)), Vec::new());
    assert_eq!(faces(Some(NEXT_TO_NOTHING)), goes);
    assert_eq!(faces(None), goes);
    let stays = (None, vec![(Day(41), 0, click)]);
    assert_eq!(faces(Some(NEXT_TO_NOTHING - 1)), stays);
}

/// After a week they go at it once more with the ship they have, and if that is
/// still as bad they are away for another.
#[test]
fn nobody_stays_away_from_a_voice_for_ever() {
    let [hum, click, whisper, _] = VoiceId::ALL;
    let mut house = in_a_barge("daily:timing", 40);
    house.map.bearings.fix();
    let captain = &mut house.players[0].captain;
    captain.bank = Salvage(0);
    arm_lightly(captain);
    // It is the same noon all along, and the click is all that is left for it.
    let today = house.now.date_naive();
    let tried = [hum, whisper].map(|voice| (today, SharedFight::Voice { voice }));
    captain.today.tried.extend(tried);
    let foes = VoiceId::ALL.map(VoiceId::foe);
    house.trials.tried = found(&foes, HullId::Barge, &PULSES[..2], 50);
    house.trials.proven = proven(&house, &[click.foe()], HullId::Barge, &PULSES[..2], 0);
    let mut faces = |day: u32| {
        house.day = Day(day);
        house.get_ready(0);
        let faces = house.to_face(0);
        if faces.is_some() && day > 48 {
            house.judge_the_voice(0, click, FightEnd::Left);
        }
        faces
    };
    for day in 41..48 {
        assert_eq!(faces(day), None, "day {day}");
    }
    assert_eq!(faces(48), Some(Facing::Voice(click)));
    assert_eq!(
        faces(49),
        Some(Facing::Voice(click)),
        "it was not fought yet"
    );
    assert_eq!(faces(50), None);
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
        let hammer = [pulse, pulse, pulse, GunId::Hammer];
        let torch = [pulse, pulse, pulse, GunId::Torch];
        let ships = [
            (&foes[..], HullId::Barge, &PULSES[..2], 20),
            (&foes[..], HullId::Knife, &PULSES[..], 20),
            (&foes[..1], HullId::Knife, &hammer[..], 60),
            (&foes[1..2], HullId::Knife, &torch[..], 60),
        ];
        let looked = ships.map(|(foes, design, guns, won)| found(foes, design, guns, won));
        let proofs = ships.map(|(foes, design, guns, won)| proven(&house, foes, design, guns, won));
        house.trials.tried = looked.concat();
        house.trials.proven = proofs.concat();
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
