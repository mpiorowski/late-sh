//! What the stations keep, measured: every signature thing in the kits of the
//! arena, against every foe from where its station may stand on out, beside
//! the same kits without it. And the voices of the Old Signal with their
//! answers: the finished ships that go there, with the best guns and parts of
//! the stores, flown by a captain who keeps time in the still air of the source.

use std::fmt::Write as _;

use super::arena_test::{Kit, MOST_WON, TIERS, finished, foes, kits, sets, ship, with_gun};
use super::engine;
use super::model::{FightEnd, FightSetup};
use super::pilots::{self, Hand};
use super::play_test::{Score, flown_by};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::Tier;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::content::stations::{Ground, StationId};
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::world::{Dice, Stream};

/// Kits of a tier each thing is looked over in, against every foe.
const KITS: usize = 24;
/// Kits it is measured in where the answer matters: one share of them won is
/// true to about four in a hundred.
const CLOSE: usize = 150;
/// The fights a thing did best in and the ones it did worst in, to be measured
/// closer: the luck of the first look is not in the second.
const EXTREMES: usize = 4;
/// Fights in a hundred more that make a thing the answer to a foe, and as
/// many as leave it no use against one.
const ANSWERS: i32 = 10;
const NO_USE: i32 = 2;
/// Every hull a captain can fly to the source in by then.
const BROUGHT: [HullId; 6] = [
    HullId::Barge,
    HullId::Bell,
    HullId::Lantern,
    HullId::Outrigger,
    HullId::Afterglow,
    HullId::Knife,
];
/// What a voice is to the best ship there is for it: brutal without its answer
/// and a fair fight and a bit more with it. And what it is with it to the best
/// barge, which every captain can have; the click is held to every hull below.
const BRUTAL: std::ops::RangeInclusive<u32> = 13..=32;
const FAIR: std::ops::RangeInclusive<u32> = 53..=77;
const BARGE: std::ops::RangeInclusive<u32> = 33..=57;
/// What the click is to the best ship of each hull, without its answer and with
/// it: no hull is shut out, and none is sure of it.
const NO_WALL: std::ops::RangeInclusive<u32> = 8..=30;
const EVERY_HULL: std::ops::RangeInclusive<u32> = 35..=77;
/// The parts of the stores that are of use against a voice, the first to be
/// fitted first.
const STORES: [PartId; 5] = [
    PartId::LoadingRail,
    PartId::LongEar,
    PartId::SparePlates,
    PartId::WetBlanket,
    PartId::PatchKit,
];
/// Sets of guns of one hull that are looked over, evenly out of all there are.
const LOOKED_OVER: usize = 400;
/// Fights of each set in a look, and how many of the sets go on from it.
const LOOKS: [(u64, usize); 2] = [(2, 24), (10, 6)];
/// Fights of each of those with every choice of parts, and the ships that are
/// measured of them, by a luck no look has seen.
const FITTED: u64 = 10;
const LAST: usize = 3;
const MEASURED: std::ops::Range<u64> = 1000..1160;

fn from(ground: Ground) -> Tier {
    match ground {
        Ground::Shallows => Tier::Near,
        Ground::BeforeWall => Tier::Mid,
        Ground::Deep => Tier::Far,
        Ground::NearSource => Tier::Deep,
    }
}

/// `most` kits of a tier with a thing, and the same without it, but for those
/// it does not fit. Other `luck`, other kits.
fn pairs(tier: Tier, item: Item, most: usize, luck: u64) -> [Vec<Ship>; 2] {
    let all = kits(tier);
    let mut dice = Dice::new(luck, Stream::Fight);
    let (with, without): (Vec<Kit>, Vec<Kit>) = std::iter::repeat_with(|| dice.pick(&all))
        .filter_map(|kit| match item {
            Item::Gun(gun) => Some((with_gun(tier, kit, gun)?, kit.clone())),
            Item::Part(part) => {
                let fitted = |part| Kit {
                    part,
                    ..kit.clone()
                };
                Some((fitted(Some(part)), fitted(None)))
            }
        })
        .take(most)
        .unzip();
    [with, without].map(|kits| kits.iter().map(|kit| ship(tier, kit)).collect())
}

fn name(item: Item) -> &'static str {
    match item {
        Item::Gun(gun) => gun.spec().name,
        Item::Part(part) => part.spec().name,
    }
}

/// With a thing and without it.
type Both = [Score; 2];

fn both(hand: Hand, foe: FoeId, ships: &[Vec<Ship>; 2]) -> Both {
    [0, 1].map(|place| flown_by(hand, foe, &ships[place], None))
}

fn gain([with, without]: Both) -> i32 {
    with.won_percent() as i32 - without.won_percent() as i32
}

fn from_to([with, without]: Both) -> String {
    format!("{} to {}", without.won_percent(), with.won_percent())
}

/// What was measured of one thing, to print, and what of it is out of the
/// bands.
fn report(item: Item, nearest: Tier) -> (String, Vec<String>) {
    let name = name(item);
    let mut out = format!("## {name}\n\n");
    let mut broken = Vec::new();
    let mut gains: Vec<(Hand, FoeId, i32)> = Vec::new();
    for tier in TIERS.into_iter().filter(|tier| *tier >= nearest) {
        let ships = pairs(tier, item, KITS, 9);
        let mut whole = [Score::default(); 2];
        for foe in foes(tier) {
            let routine = both(Hand::Autopilot, foe, &ships);
            let timed = both(Hand::Timing, foe, &ships);
            writeln!(
                out,
                "  {:14} autopilot {:10} timing {}",
                format!("{foe:?}"),
                from_to(routine),
                from_to(timed)
            )
            .expect("a string grows");
            whole = [0, 1].map(|place| whole[place].plus(routine[place]));
            gains.push((Hand::Autopilot, foe, gain(routine)));
            gains.push((Hand::Timing, foe, gain(timed)));
        }
        writeln!(out, "all of {tier:?} on the autopilot: {}", from_to(whole))
            .expect("a string grows");
        let won = whole[0].won_percent();
        if won > MOST_WON {
            broken.push(format!("{name} wins {won} in {tier:?}"));
        }
    }
    gains.sort_by_key(|(_, _, gain)| -gain);
    let closer = |(hand, foe, _): &(Hand, FoeId, i32)| {
        let ships = pairs(foe.spec().tier, item, CLOSE, 10);
        (*hand, *foe, both(*hand, *foe, &ships))
    };
    let first = gains.iter().take(EXTREMES).map(closer);
    let best = first.max_by_key(|(_, _, both)| gain(*both));
    let last = gains.iter().rev().take(EXTREMES).map(closer);
    let worst = last.min_by_key(|(_, _, both)| gain(*both));
    for (what, closer) in [("best", &best), ("worst", &worst)] {
        let (hand, foe, both) = closer.expect("there are foes");
        writeln!(
            out,
            "{what} against {foe:?}, {hand:?}, closer: {}",
            from_to(both)
        )
        .expect("a string grows");
    }
    if best.is_none_or(|(_, _, both)| gain(both) < ANSWERS) {
        broken.push(format!("{name} is the answer to nothing"));
    }
    if worst.is_none_or(|(_, _, both)| gain(both) > NO_USE) {
        broken.push(format!("{name} is of use against everything"));
    }
    (out, broken)
}

/// Every one of `each` through `measure`, a few at a time, told in order.
fn measured<T: Copy + Sync + Send>(each: &[T], measure: fn(T) -> (String, Vec<String>)) {
    const AT_ONCE: usize = 5;
    let mut broken = Vec::new();
    for some in each.chunks(AT_ONCE) {
        std::thread::scope(|scope| {
            let running: Vec<_> = some
                .iter()
                .map(|one| scope.spawn(move || measure(*one)))
                .collect();
            for one in running {
                let (out, wrong) = one.join().expect("it was measured");
                println!("{out}");
                broken.extend(wrong);
            }
        });
    }
    assert!(
        broken.is_empty(),
        "out of the bands:\n{}",
        broken.join("\n")
    );
}

/// The rules of a signature thing: no more than two fights in three on the
/// autopilot, and the answer to a foe and no use against another, for the
/// autopilot or a captain who keeps time. Named, as the next, for the time the
/// runner gives an `arena_report`.
#[test]
#[ignore = "the balance: make test ARGS=\"-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::fight::shelf_test)'\""]
fn arena_report_of_the_stations() {
    let kept: Vec<(Item, Tier)> = StationId::ALL
        .into_iter()
        .flat_map(|station| {
            let spec = station.spec();
            let nearest = spec.stands.iter().map(|ground| from(*ground)).min();
            let nearest = nearest.expect("it stands somewhere");
            spec.keeps.iter().map(move |kept| (kept.item, nearest))
        })
        .collect();
    measured(&kept, |(item, nearest)| report(item, nearest));
}

/// A voice is a fair fight with what answers it and a brutal one without, and
/// that for whoever flies well in a finished ship: the design's reason to look
/// for a station.
#[test]
#[ignore = "the balance: make test ARGS=\"-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::fight::shelf_test)'\""]
fn arena_report_of_the_voices() {
    let answers: Vec<StationId> = StationId::ALL
        .into_iter()
        .filter(|station| station.spec().answers.is_some())
        .collect();
    measured(&answers, voice);
}

/// The voice a station answers, for each hull with the best guns and parts for
/// it: without what the station keeps, and with each thing of that. The best
/// of them is the answer.
fn voice(station: StationId) -> (String, Vec<String>) {
    let spec = station.spec();
    let voice = spec.answers.expect("asked of those that do");
    let foe = voice.foe();
    let mut told = vec![format!("## {foe:?}")];
    let shares = BROUGHT.map(|hull| {
        let plain = best(foe, hull, None);
        told.push(format!("{hull:?} without: {}", listed(&plain)));
        let mut with = 0;
        for kept in spec.keeps {
            let answered = best(foe, hull, Some(kept.item));
            told.push(format!(
                "  with the {}: {}",
                name(kept.item),
                listed(&answered)
            ));
            with = with.max(answered[0].0);
        }
        Shares {
            hull,
            without: plain[0].0,
            with,
        }
    });
    let broken = (!holds(voice, &shares)).then(|| format!("{foe:?}: {shares:?}"));
    (told.join("\n"), broken.into_iter().collect())
}

/// Fights in 100 that the best ship of a hull wins of a voice, without what
/// answers it and with it.
#[derive(Debug)]
struct Shares {
    hull: HullId,
    without: u32,
    with: u32,
}

/// Every voice is held to the best hull and to the barge. The click is held
/// to every hull as well: few guns get through to it, so a hull without room
/// for them would never win.
fn holds(voice: VoiceId, shares: &[Shares; BROUGHT.len()]) -> bool {
    let most = |of: fn(&Shares) -> u32| shares.iter().map(of).max().expect("there are hulls");
    let best = BRUTAL.contains(&most(|won| won.without)) && FAIR.contains(&most(|won| won.with));
    let barge = shares
        .iter()
        .find(|won| won.hull == HullId::Barge)
        .expect("a barge is brought");
    match voice {
        VoiceId::Click => {
            best && shares
                .iter()
                .all(|won| NO_WALL.contains(&won.without) && EVERY_HULL.contains(&won.with))
        }
        VoiceId::Hum | VoiceId::Whisper | VoiceId::Carrier => best && BARGE.contains(&barge.with),
    }
}

/// Fights won in 100, and the ship they were won with.
type Won = (u32, Ship);

/// The ships of a hull that win most of a foe, the best first, with a thing
/// aboard: every set of guns in a quick look, and the best of those with every
/// choice of parts.
fn best(foe: FoeId, hull: HullId, thing: Option<Item>) -> Vec<Won> {
    let (gun, part) = match thing {
        Some(Item::Gun(gun)) => (Some(gun), None),
        Some(Item::Part(part)) => (None, Some(part)),
        None => (None, None),
    };
    let slots = usize::from(hull.spec().part_slots) - usize::from(part.is_some());
    let choices: Vec<Vec<PartId>> = choices(slots)
        .into_iter()
        .map(|stores| part.into_iter().chain(stores).collect())
        .collect();
    let all = sets(hull, gun);
    let every = all.len().div_ceil(LOOKED_OVER);
    let mut left: Vec<Ship> = all
        .iter()
        .step_by(every)
        .map(|guns| finished(hull, guns, &choices[0]))
        .collect();
    for (fights, most) in LOOKS {
        left = first(foe, left, fights, most);
    }
    let fitted = left.iter().flat_map(|ship| {
        let guns = &ship.guns;
        choices.iter().map(|parts| finished(hull, guns, parts))
    });
    let mut won: Vec<Won> = first(foe, fitted.collect(), FITTED, LAST)
        .into_iter()
        .map(|ship| (shares(foe, &ship, MEASURED).0, ship))
        .collect();
    won.sort_by_key(|(won, _)| std::cmp::Reverse(*won));
    won
}

/// Every choice of so many parts of the stores, the ones to be fitted first
/// before the others.
fn choices(slots: usize) -> Vec<Vec<PartId>> {
    (0..1_u32 << STORES.len())
        .filter(|chosen| chosen.count_ones() as usize == slots)
        .map(|chosen| {
            let each = STORES.iter().enumerate();
            each.filter(|(place, _)| (chosen >> place) & 1 == 1)
                .map(|(_, part)| *part)
                .collect()
        })
        .collect()
}

/// The `most` ships that do best against a foe in so many fights each.
fn first(foe: FoeId, mut ships: Vec<Ship>, fights: u64, most: usize) -> Vec<Ship> {
    ships.sort_by_cached_key(|ship| {
        let (won, worn) = shares(foe, ship, 0..fights);
        std::cmp::Reverse(won + worn)
    });
    ships.truncate(most);
    ships
}

/// Fights won, and how much of the foe's hull was gone at the end of all of
/// them, both in 100.
fn shares(foe: FoeId, ship: &Ship, lucks: std::ops::Range<u64>) -> (u32, u32) {
    let fights = (lucks.end - lucks.start) as u32;
    let (mut won, mut worn) = (0, 0);
    for luck in lucks {
        let fight = engine::start(&FightSetup {
            ship: ship.clone(),
            foe,
            condition: None,
            luck: RollSeed(luck),
        });
        let fight = pilots::fly(fight, Hand::Timing);
        won += u32::from(fight.end == Some(FightEnd::Won));
        let [left, whole] = [fight.foe.hull, fight.foe.hull_max].map(|hull| u32::from(hull.0));
        worn += 100 - left * 100 / whole;
    }
    (won * 100 / fights, worn / fights)
}

fn listed(best: &[Won]) -> String {
    let each = best.iter().map(|(won, ship)| {
        let guns = ship.guns.iter().map(|gun| gun.spec().name);
        let parts = ship.parts.iter().map(|part| part.spec().name);
        let aboard: Vec<&str> = guns.chain(parts).collect();
        format!("{won} {}", aboard.join(", "))
    });
    each.collect::<Vec<String>>().join("; ")
}
