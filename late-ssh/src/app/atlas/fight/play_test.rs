//! A person against the autopilot. What a captain can do that the routine
//! does not is written down here as two routines more, so that "a fight is a
//! small puzzle, and stays one" is something a test can hold the rules to.

use std::fmt::Write as _;

use super::arena_test::{TIERS, first_ship, foes, kits, ship};
use super::autopilot::{fly, fly_at};
use super::model::{
    Aim, Dial, Fight, FightEnd, FightSetup, Moment, Order, PersonId, Side, Trigger,
};
use super::{engine, gauge, rhythm, strike};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{Air, Fire, Guard, Phase, Rank, Tier};
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::blueprint::{RoomUse, System};
use crate::app::atlas::ship::model::Ship;
use crate::app::atlas::unit::{Beats, Health, Layers, Percent, Power};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::world::{Dice, Stream};

/// How a fight is flown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Play {
    /// Somebody's first evening: some power for the scanner, both guns left to
    /// themselves on one part, the gunner sent into whatever goes down, and
    /// nothing else.
    Careless,
    /// The routine as it is.
    Autopilot,
    /// The same power, every gun at the weak point, a volley held for the
    /// shell, and the power out of a room for as long as there is static in
    /// it. What it does is decided once.
    Aim,
    /// The same aim, and the volley and the power go with the foe's rhythm.
    Timing,
}

const PLAYS: [Play; 3] = [Play::Autopilot, Play::Aim, Play::Timing];

/// Where each foe is weak: the best aim of the arena's report.
fn weak(foe: FoeId) -> RoomUse {
    let system = match foe {
        FoeId::Lurk
        | FoeId::BurnIn
        | FoeId::Reel
        | FoeId::Operators
        | FoeId::Carrier
        | FoeId::Leech => System::Guns,
        FoeId::Flicker
        | FoeId::TestCard
        | FoeId::Moth
        | FoeId::Snow
        | FoeId::Tangle
        | FoeId::Afterimage
        | FoeId::Click
        | FoeId::Whisper => System::Engines,
        FoeId::Burr
        | FoeId::Hive
        | FoeId::Ferry
        | FoeId::Chorus
        | FoeId::Gunboat
        | FoeId::Hum
        | FoeId::SignalHeart => System::Scanner,
        FoeId::Maw => System::Shields,
        FoeId::Hiss | FoeId::Howler | FoeId::GhostFrame | FoeId::Interference | FoeId::Tear => {
            return RoomUse::Heart;
        }
        FoeId::Liner => return RoomUse::Helm,
    };
    RoomUse::System(system)
}

/// The captain's orders for one beat, by what the one before it told.
fn play(fight: &mut Fight, how: Play, told: &[Moment]) {
    let weak = weak(fight.against);
    match how {
        Play::Careless => learn_the_hard_way(fight, told),
        Play::Autopilot => fly(fight),
        Play::Aim => {
            fly_at(fight, weak);
            starve_static(fight);
        }
        Play::Timing => {
            fly_at(fight, weak);
            move_power(fight);
            starve_static(fight);
            time_guns(fight);
        }
    }
}

/// What a new player did on their first evening, order for order, and not to
/// be improved on. Every alarm is a pause and a press of space.
fn learn_the_hard_way(fight: &mut Fight, told: &[Moment]) {
    match fight.beat {
        Beats(0) => {
            set(fight, Dial::Engines, 1);
            set(fight, Dial::Scanner, 1);
        }
        // The scanner shows a throat to shoot at.
        Beats(1) => {
            let throat = gauge::room_of(&fight.foe, RoomUse::System(System::Guns));
            let at = Aim::Room(throat.expect("it fires with something"));
            for slot in 0..fight.captain.guns.len() {
                let gun = gauge::slot(slot);
                let trigger = Trigger::Free;
                engine::order(fight, Order::Aim { gun, at }).expect("it is seen");
                engine::order(fight, Order::SetTrigger { gun, trigger }).expect("a gun it has");
            }
        }
        Beats(_) => {}
    }
    for moment in told {
        if let Moment::Down {
            on: Side::Captain,
            system,
        } = moment
        {
            let to = gauge::room_of(&fight.captain, RoomUse::System(*system));
            let to = to.expect("a ship has all of them");
            // Nobody is sent once the gunner is dead.
            let _ = engine::order(fight, Order::Send { person: GUNNER, to });
        }
    }
}

/// The second name on the list of the crew.
const GUNNER: PersonId = PersonId(1);

fn starve_static(fight: &mut Fight) {
    let rooms = fight.captain.design.blueprint().rooms;
    for (dial, system) in [
        (Dial::Shields, System::Shields),
        (Dial::Engines, System::Engines),
        (Dial::Scanner, System::Scanner),
        (Dial::Medbay, System::Medbay),
    ] {
        let mut rooms = rooms.iter().zip(&fight.captain.rooms);
        if rooms.any(|(plan, room)| plan.holds == RoomUse::System(system) && room.noise.is_some()) {
            set(fight, dial, 0);
        }
    }
}

/// The phase the foe will be in so many beats from now. It is counted along
/// by heart, by a captain who has met the kind before.
fn ahead(fight: &Fight, beats: u32) -> Option<&'static Phase> {
    rhythm::now(&fight.foe, Beats(fight.beat.0 + beats)).map(|sight| sight.now)
}

/// Beats to have the engines turning before the foe lets go.
const LEAD: u32 = 14;

/// Whether the foe holds its fire, and still will when the engines are up.
fn is_quiet(fight: &Fight) -> bool {
    (0..=LEAD).all(|beats| ahead(fight, beats).is_some_and(|phase| phase.fire == Fire::Holds))
}

/// Hull under which the way out is worth more than anything, in percent.
const HURT: u32 = 50;

/// While the foe holds its fire, all there is to spare goes to the guns; in
/// time for what it was holding, it is in the engines again. What is not
/// needed is dark while static comes down.
fn move_power(fight: &mut Fight) {
    let Some(now) = ahead(fight, 0) else {
        return;
    };
    let ours = &fight.captain;
    let trapped = u32::from(ours.hull.0) * 100 < u32::from(ours.hull_max.0) * HURT
        && ours.drive.charge < Percent(100);
    // Spare power is nothing to guns that are full already.
    let charging = ours
        .guns
        .iter()
        .any(|gun| gun.on && gun.charge < gun.gun.spec().charge);
    let hurt = ours
        .people
        .iter()
        .any(|one| one.side == Side::Captain && one.health < Health(50));
    let thick = now.air == Air::Thick;
    if is_quiet(fight) && charging && !trapped {
        set(fight, Dial::Engines, 0);
        most(fight, Dial::Scanner, 1);
        most(fight, Dial::Medbay, 1);
    } else {
        raise(fight, Dial::Engines);
        if hurt && !thick {
            raise(fight, Dial::Medbay);
        }
    }
    if thick {
        most(fight, Dial::Scanner, 1);
        set(fight, Dial::Medbay, 0);
    }
}

/// A gun that would be ready again before the shell opens waits for it, and
/// is let go so that its shot lands on an open foe.
fn time_guns(fight: &mut Fight) {
    for slot in 0..fight.captain.guns.len() {
        let spec = fight.captain.guns[slot].gun.spec();
        let (_, flight, _) = strike::flight(spec.action);
        let lands = |shut: bool| {
            (0..300).find(|beats| {
                ahead(fight, beats + flight - 1).is_some_and(|phase| match phase.guard {
                    Guard::Shut => shut,
                    Guard::Sound | Guard::Open => !shut,
                })
            })
        };
        let (Some(opens), Some(shuts)) = (lands(false), lands(true)) else {
            return;
        };
        let trigger = if opens > 0 && opens < spec.charge.0 * 100 / 120 {
            Trigger::Held
        } else if opens == 0 && (shuts <= 3 || fight.foe.shields.up <= Layers(1)) {
            Trigger::Free
        } else {
            continue;
        };
        let gun = gauge::slot(slot);
        engine::order(fight, Order::SetTrigger { gun, trigger }).expect("a gun it has");
    }
}

fn asked(fight: &Fight, dial: Dial) -> u8 {
    let systems = &fight.captain.systems;
    let fed = match dial {
        Dial::Shields => systems.shields,
        Dial::Engines => systems.engines,
        Dial::Scanner => systems.scanner,
        Dial::Medbay => systems.medbay,
    };
    fed.asked.0
}

fn set(fight: &mut Fight, dial: Dial, to: u8) {
    let to = Power(to);
    engine::order(fight, Order::SetPower { dial, to }).expect("it is there to be had");
}

fn most(fight: &mut Fight, dial: Dial, most: u8) {
    set(fight, dial, asked(fight, dial).min(most));
}

/// All there is to spare, as far as the system still works.
fn raise(fight: &mut Fight, dial: Dial) {
    let reading = gauge::read(&fight.captain, fight.condition);
    let sound = match dial {
        Dial::Shields => reading.sound.shields,
        Dial::Engines => reading.sound.engines,
        Dial::Scanner => reading.sound.scanner,
        Dial::Medbay => reading.sound.medbay,
    };
    let has = asked(fight, dial);
    set(fight, dial, (has + reading.free).min(sound.max(has)));
}

/// What a way to fly has brought home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Score {
    fights: u32,
    won: u32,
    lost: u32,
    /// Hull the won ones cost, in percent of whole, summed.
    cost: u32,
}

impl Score {
    fn won_percent(&self) -> u32 {
        self.won * 100 / self.fights.max(1)
    }

    fn cost_each(&self) -> u32 {
        self.cost / self.won.max(1)
    }

    fn plus(self, other: Score) -> Score {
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

fn flown_by(how: Play, foe: FoeId, ships: &[Ship], condition: Option<ConditionId>) -> Score {
    let mut score = Score::default();
    for (luck, ship) in ships.iter().enumerate() {
        let mut fight = engine::start(&FightSetup {
            ship: ship.clone(),
            foe,
            condition,
            luck: RollSeed(luck as u64),
        });
        let mut told = Vec::new();
        while fight.end.is_none() && fight.beat < Beats(1000) {
            play(&mut fight, how, &told);
            told = engine::beat(&mut fight);
        }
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
            Play::Careless,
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
    let [careless, aim] = [Play::Careless, Play::Aim].map(|how| {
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
            [Play::Careless, Play::Aim].map(|how| flown_by(how, foe, &ships, water));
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
            for how in [Play::Careless, Play::Autopilot, Play::Aim] {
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
