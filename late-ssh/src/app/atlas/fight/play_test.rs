//! A person against the autopilot. What a captain can do that the routine
//! does not is written down in `pilots.rs` as two routines more, so that "a
//! fight is a small puzzle, and stays one" is something a test can hold the
//! rules to.

use std::fmt::Write as _;

use super::arena_test::{TIERS, first_ship, foes, kits, ship};
use super::engine;
use super::model::{FightEnd, FightSetup};
use super::pilots::{self, Hand};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{Rank, Tier};
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::model::Ship;
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::world::{Dice, Stream};

const PLAYS: [Hand; 3] = [Hand::Autopilot, Hand::Aim, Hand::Timing];

/// What a way to fly has brought home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Score {
    fights: u32,
    won: u32,
    lost: u32,
    /// Hull the won ones cost, in percent of whole, summed.
    cost: u32,
}

impl Score {
    pub(super) fn won_percent(&self) -> u32 {
        self.won * 100 / self.fights.max(1)
    }

    fn cost_each(&self) -> u32 {
        self.cost / self.won.max(1)
    }

    pub(super) fn plus(self, other: Score) -> Score {
        Score {
            fights: self.fights + other.fights,
            won: self.won + other.won,
            lost: self.lost + other.lost,
            cost: self.cost + other.cost,
        }
    }
}

/// Every fight of `ships` against a foe, each way: the luck is the same for
/// all of them.
fn flown(foe: FoeId, ships: &[Ship]) -> [Score; 3] {
    PLAYS.map(|how| flown_by(how, foe, ships, None))
}

pub(super) fn flown_by(
    how: Hand,
    foe: FoeId,
    ships: &[Ship],
    condition: Option<ConditionId>,
) -> Score {
    let mut score = Score::default();
    for (luck, ship) in ships.iter().enumerate() {
        let fight = engine::start(&FightSetup {
            ship: ship.clone(),
            foe,
            condition,
            luck: RollSeed(luck as u64),
        });
        let fight = pilots::fly(fight, how);
        score.fights += 1;
        match fight.end {
            Some(FightEnd::Won) => {
                let left = u32::from(fight.captain.hull.0) * 100;
                score.won += 1;
                score.cost += 100 - left / u32::from(ship.hull.0);
            }
            Some(FightEnd::HullLost | FightEnd::CrewLost) => score.lost += 1,
            Some(FightEnd::Left | FightEnd::FoeLeft) | None => {}
        }
    }
    score
}

/// So many ships of a tier, by luck.
fn tier_ships(tier: Tier, most: usize) -> Vec<Ship> {
    let all = kits(tier);
    let mut dice = Dice::new(5, Stream::Fight);
    (0..most).map(|_| ship(tier, dice.pick(&all))).collect()
}

fn summed(scores: impl IntoIterator<Item = [Score; 3]>) -> [Score; 3] {
    scores.into_iter().fold([Score::default(); 3], |sum, one| {
        [0, 1, 2].map(|place| sum[place].plus(one[place]))
    })
}

/// The first evening, near home: whoever does everything wrong wins all the
/// same, and has a ship to fly on with.
#[test]
fn nobody_loses_their_first_fights_by_being_careless() {
    let ships = vec![first_ship(); 200];
    let scores = encounter::gentle().into_iter().map(|foe| {
        let score = flown_by(
            Hand::Careless,
            foe,
            &ships,
            Some(ConditionId::ShelteredWater),
        );
        (
            foe,
            score.won_percent(),
            score.lost * 100 / score.fights,
            score.cost_each(),
        )
    });
    let hard: Vec<_> = scores
        .filter(|(_, won, lost, cost)| *won < 70 || *lost > 5 || *cost > 50)
        .collect();
    assert!(hard.is_empty(), "won, lost, hull a win cost: {hard:?}");
}

/// The step after: whoever still does everything wrong in the shallows gets
/// hurt, wins about half and seldom loses the ship, and whoever has learned
/// to aim wins. Held over all that lives there together, for the kinds are
/// not alike: a lurk is beaten by any fire at all, and a hiss is won or lost.
#[test]
fn the_shallows_hurt_the_careless_and_let_aim_win() {
    let ships = vec![first_ship(); 200];
    let there = encounter::foes(Tier::Near, Rank::Plain);
    let [careless, aim] = [Hand::Careless, Hand::Aim].map(|how| {
        there
            .iter()
            .map(|foe| flown_by(how, *foe, &ships, Some(ConditionId::Shallows)))
            .fold(Score::default(), Score::plus)
    });
    assert!((35..=65).contains(&careless.won_percent()), "{careless:?}");
    assert!(careless.lost * 100 <= careless.fights * 20, "{careless:?}");
    assert!(aim.won_percent() >= 85, "{aim:?}");
}

/// There is something to find out all the same: an aim at the weak point
/// wins more often than that, or keeps clearly more of the hull.
#[test]
fn aim_pays_on_the_first_evening_too() {
    let ships = vec![first_ship(); 200];
    let water = Some(ConditionId::ShelteredWater);
    for foe in encounter::gentle() {
        let [careless, aim] =
            [Hand::Careless, Hand::Aim].map(|how| flown_by(how, foe, &ships, water));
        let more = aim.won_percent() >= careless.won_percent() + 10;
        let cheaper = 3 * aim.cost_each() <= 2 * careless.cost_each();
        assert!(
            aim.won >= careless.won && (more || cheaper),
            "{foe:?}: {careless:?} {aim:?}"
        );
    }
}

#[test]
fn a_captain_who_reads_the_foe_beats_the_autopilot() {
    let ships = vec![first_ship(); 100];
    for foe in [FoeId::Hiss, FoeId::Burr, FoeId::Howler] {
        let [routine, aim, _] = flown(foe, &ships);
        assert!(
            aim.won >= routine.won + 15,
            "{foe:?} is no puzzle: {routine:?} {aim:?}"
        );
    }
}

/// Knowing where a foe is weak is not the end of it: against the ones with a
/// rhythm, whoever moves the power and the volley with it wins clearly more
/// than whoever set both once.
#[test]
fn a_captain_who_keeps_time_beats_one_who_only_aims() {
    let scores = TIERS.into_iter().flat_map(|tier| {
        let ships = tier_ships(tier, 24);
        foes(tier)
            .into_iter()
            .filter(|foe| !foe.spec().rhythm.is_empty())
            .map(move |foe| flown(foe, &ships))
    });
    let [routine, aim, timing] = summed(scores).map(|score| score.won_percent());
    assert!(aim >= routine + 4, "{routine} {aim} {timing}");
    assert!(timing >= aim + 10, "{routine} {aim} {timing}");
}

/// What each way to fly wins, and what a won fight costs it.
#[test]
#[ignore = "a report: make test ARGS=\"-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::fight::play_test)'\""]
fn play_report() {
    let mut out = String::from("won, lost and hull a won fight cost, in percent\n");
    let mut line = |name: &str, scores: &[Score; 3]| {
        write!(out, "{name:16}").expect("a string grows");
        for (how, score) in PLAYS.iter().zip(scores) {
            write!(
                out,
                "| {how:?} {:3} {:3} {:3} ",
                score.won_percent(),
                score.lost * 100 / score.fights,
                score.cost_each()
            )
            .expect("a string grows");
        }
        out.push('\n');
    };
    for tier in TIERS {
        let ships = tier_ships(tier, 200);
        let scores: Vec<(FoeId, [Score; 3])> = foes(tier)
            .into_iter()
            .map(|foe| (foe, flown(foe, &ships)))
            .collect();
        for (foe, score) in &scores {
            let mark = if foe.spec().rhythm.is_empty() {
                ""
            } else {
                " ~"
            };
            line(&format!("{foe:?}{mark}"), score);
        }
        let all = scores.iter().map(|(_, score)| *score);
        line(&format!("all of {tier:?}"), &summed(all));
        let keeping = scores
            .iter()
            .filter(|(foe, _)| !foe.spec().rhythm.is_empty());
        line("  with a rhythm", &summed(keeping.map(|(_, score)| *score)));
    }
    let ships = vec![first_ship(); 200];
    for foe in foes(Tier::Near) {
        line(&format!("first {foe:?}"), &flown(foe, &ships));
    }
    for foe in encounter::foes(Tier::Near, Rank::Plain) {
        for water in [
            Some(ConditionId::ShelteredWater),
            Some(ConditionId::Shallows),
            None,
        ] {
            for how in [Hand::Careless, Hand::Autopilot, Hand::Aim] {
                let score = flown_by(how, foe, &ships, water);
                writeln!(
                    out,
                    "{foe:?} {water:?} {how:?} {:3} {:3} {:3}",
                    score.won_percent(),
                    score.lost * 100 / score.fights,
                    score.cost_each()
                )
                .expect("a string grows");
            }
        }
    }
    println!("{out}");
}
