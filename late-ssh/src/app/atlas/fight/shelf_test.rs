//! What the stations keep, measured: every signature thing in the kits of the
//! arena, against every foe from where its station may stand on out, beside
//! the same kits without it. And the voices of the Old Signal with their
//! answers, for a captain who keeps time.

use std::fmt::Write as _;

use super::arena_test::{Kit, MOST_WON, TIERS, foes, kits, ship, with_gun};
use super::pilots::Hand;
use super::play_test::{Score, flown_by};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::Tier;
use crate::app::atlas::content::stations::{Ground, StationId};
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
/// What a voice is to a captain who keeps time: a fair fight with its answer,
/// one in two, and a brutal one without, one in five.
const FAIR: std::ops::RangeInclusive<u32> = 42..=62;
const BRUTAL: std::ops::RangeInclusive<u32> = 10..=27;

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
/// that for whoever flies well: the design's reason to look for a station.
#[test]
#[ignore = "the balance: make test ARGS=\"-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::fight::shelf_test)'\""]
fn arena_report_of_the_voices() {
    let answers: Vec<StationId> = StationId::ALL
        .into_iter()
        .filter(|station| station.spec().answers.is_some())
        .collect();
    measured(&answers, voice);
}

/// The voice a station answers, with each thing it keeps and without. The best
/// of them is the answer.
fn voice(station: StationId) -> (String, Vec<String>) {
    let spec = station.spec();
    let foe = spec.answers.expect("asked of those that do").foe();
    let mut told = Vec::new();
    let mut holds = false;
    for kept in spec.keeps {
        let ships = pairs(foe.spec().tier, kept.item, CLOSE, 11);
        let [routine, aim, timing] =
            [Hand::Autopilot, Hand::Aim, Hand::Timing].map(|hand| both(hand, foe, &ships));
        told.push(format!(
            "{foe:?} with the {}: autopilot {}, aim {}, timing {}",
            name(kept.item),
            from_to(routine),
            from_to(aim),
            from_to(timing)
        ));
        let [with, without] = timing.map(|score| score.won_percent());
        holds |= FAIR.contains(&with) && BRUTAL.contains(&without);
    }
    let out = told.join("\n");
    let broken = (!holds).then(|| out.clone());
    (out, broken.into_iter().collect())
}
