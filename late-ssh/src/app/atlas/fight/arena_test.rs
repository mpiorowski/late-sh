//! The balance of the fights, measured: every kit there is against every foe
//! of its tier on the autopilot, straight from the tables, so what is added
//! to them is measured too. The bands are GAMEPLAY.md's ("Every enemy is a
//! lock" and "Pace").

use std::fmt::Write;

use super::autopilot::{autoplay, fly_at};
use super::engine;
use super::gauge;
use super::model::{FightEnd, FightSetup, Order, Trigger};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::{FIRST_SHIP, HullId};
use crate::app::atlas::content::model::{
    GunAction, HullFrom, Market, PartEffect, PartFrom, Rank, Tier,
};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Fuel, RollSeed, ShipPoints};
use crate::app::atlas::ship::blueprint::{RoomUse, System};
use crate::app::atlas::ship::model::{
    CrewId, CrewMember, CrewName, Practice, Ship, Skill, Skills, SystemLevels,
};
use crate::app::atlas::unit::{Health, Level};
use crate::app::atlas::world::{Dice, Stream};

pub(super) const TIERS: [Tier; 5] = [Tier::Near, Tier::Mid, Tier::Far, Tier::Deep, Tier::Source];

/// What a captain has built by the time they fly in a tier.
struct Outfit {
    reactor: u8,
    /// Guns, shields, engines, scanner, medbay.
    levels: [u8; 5],
    /// As far as the hull has berths.
    crew: usize,
    practice: Practice,
}

fn outfit(tier: Tier) -> Outfit {
    let (reactor, levels, crew, practice) = match tier {
        Tier::Near => (6, [2, 2, 2, 1, 1], 2, Practice::ABLE),
        Tier::Mid => (8, [3, 2, 2, 1, 1], 3, Practice::ABLE),
        Tier::Far => (12, [5, 4, 4, 2, 2], 4, Practice::ABLE),
        Tier::Deep => (15, [7, 5, 5, 3, 2], 5, Practice::VETERAN),
        Tier::Source => (16, [8, 6, 6, 3, 3], 6, Practice::VETERAN),
    };
    Outfit {
        reactor,
        levels,
        crew,
        practice,
    }
}

/// The levels of a ship with nothing left to build.
const FINISHED: [u8; 5] = [8, 8, 6, 4, 3];

/// Two guns, repeated over the slots for as far as the levels feed them, a
/// hull and one part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Kit {
    pub(super) hull: HullId,
    pub(super) guns: Vec<GunId>,
    pub(super) part: Option<PartId>,
}

fn sold_by(gun: GunId, tier: Tier) -> bool {
    match gun.spec().market {
        Market::Ships { tier: from, .. } => from <= tier,
        Market::Stations | Market::Bodies => false,
    }
}

fn hulls(tier: Tier) -> impl Iterator<Item = HullId> {
    HullId::ALL.into_iter().filter(move |hull| {
        match hull.spec().from {
            HullFrom::Start => true,
            HullFrom::Sold { tier: from, .. } => from <= tier,
            // An event's gift, some way out.
            HullFrom::Found => tier >= Tier::Far,
        }
    })
}

/// The parts of the stores that do something in a fight.
fn parts(tier: Tier) -> impl Iterator<Item = PartId> {
    PartId::ALL.into_iter().filter(move |part| {
        let fights = match part.spec().effect {
            PartEffect::HalvesCondition
            | PartEffect::FreeScanner(_)
            | PartEffect::SpareLayers(_)
            | PartEffect::FasterGuns(_)
            | PartEffect::FasterDrive(_)
            | PartEffect::SlowerStatic(_)
            | PartEffect::FasterRepair(_)
            | PartEffect::KeepsStaticOut(_)
            | PartEffect::GunsKeepCharge
            | PartEffect::EnginesAtOnce
            | PartEffect::LayersForCrew
            | PartEffect::StopsLines
            | PartEffect::StaticPowers(_)
            | PartEffect::ChokesBoarders(_) => true,
            PartEffect::Key
            | PartEffect::CarriesWrecks
            | PartEffect::MoreSalvage(_)
            | PartEffect::SlipsPast(_)
            | PartEffect::BiggerTank(_) => false,
        };
        let sold = match part.spec().from {
            PartFrom::Stores { tier: from, .. } => from <= tier,
            PartFrom::Stations => false,
        };
        fights && sold
    })
}

/// Whether a gun can bring a hull down. A pair where neither does is not a
/// kit.
fn hurts_hulls(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Pulse { hit, .. }
        | GunAction::Spike { hit }
        | GunAction::Cutter { hit, .. }
        | GunAction::Scatter { hit, .. } => hit.hull.0 > 0,
        GunAction::Jammer { .. } | GunAction::Brood { .. } => false,
    }
}

/// Two guns over the slots of a hull, as far as this many levels feed them.
/// `None` where they do not feed one of each.
fn fitted(hull: HullId, pair: [GunId; 2], levels: u8) -> Option<Vec<GunId>> {
    let mut left = levels;
    let mut fitted = Vec::new();
    let slots = usize::from(hull.spec().gun_slots);
    for gun in pair.into_iter().cycle().take(slots) {
        let takes = gun.spec().power.0;
        if takes <= left {
            left -= takes;
            fitted.push(gun);
        }
    }
    pair.iter()
        .all(|gun| fitted.contains(gun))
        .then_some(fitted)
}

/// The kit with a station's gun for the second of its two.
pub(super) fn with_gun(tier: Tier, kit: &Kit, gun: GunId) -> Option<Kit> {
    let guns = fitted(kit.hull, [kit.guns[0], gun], outfit(tier).levels[0])?;
    Some(Kit {
        guns,
        ..kit.clone()
    })
}

pub(super) fn kits(tier: Tier) -> Vec<Kit> {
    let level = outfit(tier).levels[0];
    let guns: Vec<GunId> = GunId::ALL
        .into_iter()
        .filter(|gun| sold_by(*gun, tier))
        .collect();
    let mut kits = Vec::new();
    for hull in hulls(tier) {
        for (place, one) in guns.iter().enumerate() {
            for other in &guns[place..] {
                if !hurts_hulls(*one) && !hurts_hulls(*other) {
                    continue;
                }
                let Some(fitted) = fitted(hull, [*one, *other], level) else {
                    continue;
                };
                for part in std::iter::once(None).chain(parts(tier).map(Some)) {
                    kits.push(Kit {
                        hull,
                        guns: fitted.clone(),
                        part,
                    });
                }
            }
        }
    }
    kits
}

/// Every set of guns off the shelves that a finished ship of a hull can feed,
/// with `first` in it if there is one. A slot is empty only where nothing more
/// can be fed.
pub(super) fn sets(hull: HullId, first: Option<GunId>) -> Vec<Vec<GunId>> {
    let shelf: Vec<GunId> = GunId::ALL
        .into_iter()
        .filter(|gun| sold_by(*gun, Tier::Source))
        .collect();
    let slots = usize::from(hull.spec().gun_slots);
    let takes = |set: &[GunId]| -> u8 { set.iter().map(|gun| gun.spec().power.0).sum() };
    let feeds = |set: &[GunId], gun: GunId| takes(set) + gun.spec().power.0 <= FINISHED[0];
    let mut open: Vec<(Vec<GunId>, usize)> = vec![(first.into_iter().collect(), 0)];
    let mut whole = Vec::new();
    while let Some((set, from)) = open.pop() {
        let is_full = set.len() == slots || !shelf.iter().any(|gun| feeds(&set, *gun));
        if is_full {
            whole.push(set);
            continue;
        }
        // In the order of the shelf, so that no set comes twice.
        for (place, gun) in shelf.iter().enumerate().skip(from) {
            if feeds(&set, *gun) {
                let more = set.iter().copied().chain([*gun]).collect();
                open.push((more, place));
            }
        }
    }
    whole.retain(|set| set.iter().any(|gun| hurts_hulls(*gun)));
    whole
}

fn crew(size: usize, practice: Practice) -> Vec<CrewMember> {
    const TRADES: [Skill; 6] = [
        Skill::Helm,
        Skill::Guns,
        Skill::Shields,
        Skill::Repair,
        Skill::Engines,
        Skill::Fighting,
    ];
    let good_at = |trade: Skill| {
        let at = |skill: Skill| {
            if skill == trade {
                practice
            } else {
                Practice(0)
            }
        };
        Skills {
            helm: at(Skill::Helm),
            engines: at(Skill::Engines),
            shields: at(Skill::Shields),
            guns: at(Skill::Guns),
            repair: at(Skill::Repair),
            fighting: at(Skill::Fighting),
        }
    };
    TRADES
        .into_iter()
        .take(size)
        .enumerate()
        .map(|(place, trade)| CrewMember {
            id: CrewId(place as u8),
            name: CrewName(format!("hand {place}")),
            skills: good_at(trade),
            health: Health::FULL,
        })
        .collect()
}

pub(super) fn ship(tier: Tier, kit: &Kit) -> Ship {
    built(outfit(tier), kit)
}

/// The ship of a captain with nothing left to build, who goes to the source
/// with these parts.
pub(super) fn finished(hull: HullId, guns: &[GunId], parts: &[PartId]) -> Ship {
    let whole = Outfit {
        reactor: 16,
        levels: FINISHED,
        crew: 6,
        practice: Practice::VETERAN,
    };
    let bare = Kit {
        hull,
        guns: guns.to_vec(),
        part: None,
    };
    Ship {
        parts: parts.to_vec(),
        ..built(whole, &bare)
    }
}

fn built(outfit: Outfit, kit: &Kit) -> Ship {
    let hull = kit.hull.spec();
    let [guns, shields, engines, scanner, medbay] = outfit.levels.map(Level);
    Ship {
        design: kit.hull,
        hull: hull.hull,
        reactor: ShipPoints::new(outfit.reactor).expect("a reactor there is"),
        systems: SystemLevels {
            guns,
            shields,
            engines,
            scanner,
            medbay,
        },
        guns: kit.guns.clone(),
        parts: kit.part.into_iter().collect(),
        crew: crew(
            outfit.crew.min(usize::from(hull.crew_limit)),
            outfit.practice,
        ),
        tank: Fuel(5),
        spikes: hull.spikes,
    }
}

/// The ship everyone starts with.
pub(super) fn first_ship() -> Ship {
    let kit = Kit {
        hull: FIRST_SHIP.design,
        guns: FIRST_SHIP.guns.to_vec(),
        part: None,
    };
    Ship {
        systems: FIRST_SHIP.systems,
        spikes: FIRST_SHIP.spikes,
        ..ship(Tier::Near, &kit)
    }
}

pub(super) fn foes(tier: Tier) -> Vec<FoeId> {
    FoeId::ALL
        .into_iter()
        .filter(|foe| foe.spec().tier == tier)
        .collect()
}

/// Fights won, and what they were like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    fights: u32,
    won: u32,
    lost: u32,
    foe_left: u32,
    /// Beats of the won ones, summed: a kit that cannot hurt a foe runs until
    /// it gives up, and says nothing about the pace.
    beats: u32,
    /// Hull left after the won ones, in percent of whole, summed.
    hull: u32,
}

impl Tally {
    fn add(&mut self, end: FightEnd, beats: u32, hull: u32) {
        self.fights += 1;
        match end {
            FightEnd::Won => {
                self.won += 1;
                self.beats += beats;
                self.hull += hull;
            }
            FightEnd::HullLost | FightEnd::CrewLost => self.lost += 1,
            FightEnd::FoeLeft => self.foe_left += 1,
            FightEnd::Left => {}
        }
    }

    fn won_percent(&self) -> u32 {
        self.won * 100 / self.fights.max(1)
    }

    fn beats_each(&self) -> u32 {
        self.beats / self.won.max(1)
    }

    /// What a line is worth: a win counts whole, and up to half again for
    /// the hull that comes home from it. Getting away with nothing is worth a
    /// quarter of one, because the loser is towed home without the cargo.
    fn worth(&self) -> u32 {
        let away = self.fights - self.won - self.lost;
        (self.won * 100 + self.hull / 2 + away * 25) / self.fights.max(1)
    }
}

/// `most` kits against every foe of a tier, all of them if there are no more.
struct TierReading {
    by_foe: Vec<(FoeId, Tally)>,
    /// Every gun, hull and part of a kit is one of these.
    by_thing: Vec<(String, Tally)>,
}

fn read_tier(tier: Tier, most: usize) -> TierReading {
    let all = kits(tier);
    let mut dice = Dice::new(1, Stream::Fight);
    let picked: Vec<Kit> = match all.len() <= most {
        true => all,
        false => (0..most).map(|_| dice.pick(&all).clone()).collect(),
    };
    let mut by_thing: Vec<(String, Tally)> = Vec::new();
    let mut by_foe = Vec::new();
    for foe in foes(tier) {
        let mut whole = Tally::default();
        for kit in &picked {
            let ship = ship(tier, kit);
            let full = u32::from(ship.hull.0);
            let report = autoplay(&FightSetup {
                ship,
                foe,
                condition: None,
                luck: RollSeed(dice.next()),
            });
            let hull = u32::from(report.ship.hull.0) * 100 / full;
            whole.add(report.end, report.beats.0, hull);
            let mut things = vec![format!("hull {:?}", kit.hull)];
            for gun in &kit.guns {
                let gun = format!("gun {gun:?}");
                if !things.contains(&gun) {
                    things.push(gun);
                }
            }
            things.push(match kit.part {
                Some(part) => format!("part {part:?}"),
                None => "no part".to_string(),
            });
            for thing in things {
                let place = match by_thing.iter().position(|(name, _)| *name == thing) {
                    Some(place) => place,
                    None => {
                        by_thing.push((thing, Tally::default()));
                        by_thing.len() - 1
                    }
                };
                by_thing[place].1.add(report.end, report.beats.0, hull);
            }
        }
        by_foe.push((foe, whole));
    }
    by_thing.sort_by(|one, other| one.0.cmp(&other.0));
    TierReading { by_foe, by_thing }
}

/// A way to fly a whole fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// Power everything, fire at the hull whenever a gun is ready, and never
    /// touch anything again.
    Plain,
    /// The autopilot's crew, power and volleys, at one part.
    At(RoomUse),
}

const LINES: [Line; 7] = [
    Line::Plain,
    Line::At(RoomUse::System(System::Guns)),
    Line::At(RoomUse::System(System::Shields)),
    Line::At(RoomUse::System(System::Engines)),
    Line::At(RoomUse::System(System::Scanner)),
    Line::At(RoomUse::Heart),
    Line::At(RoomUse::Helm),
];

fn fly_line(setup: &FightSetup, line: Line, tally: &mut Tally) {
    let mut fight = engine::start(setup);
    if line == Line::Plain {
        for gun in 0..fight.captain.guns.len() {
            let gun = gauge::slot(gun);
            let trigger = Trigger::Free;
            engine::order(&mut fight, Order::SetTrigger { gun, trigger }).expect("a gun it has");
        }
    }
    while fight.end.is_none() && fight.beat.0 < 600 {
        match line {
            Line::Plain => {}
            Line::At(part) => fly_at(&mut fight, part),
        }
        engine::beat(&mut fight);
    }
    let hull = u32::from(fight.captain.hull.0) * 100 / u32::from(setup.ship.hull.0);
    tally.add(fight.end.unwrap_or(FightEnd::Left), fight.beat.0, hull);
}

/// Every line against a foe, by `most` kits of its tier.
fn read_lines(foe: FoeId, most: usize) -> Vec<(Line, Tally)> {
    let tier = foe.spec().tier;
    let all = kits(tier);
    let mut dice = Dice::new(2, Stream::Fight);
    let setups: Vec<FightSetup> = (0..most)
        .map(|_| FightSetup {
            ship: ship(tier, dice.pick(&all)),
            foe,
            condition: None,
            luck: RollSeed(dice.next()),
        })
        .collect();
    LINES
        .into_iter()
        .map(|line| {
            let mut tally = Tally::default();
            for setup in &setups {
                fly_line(setup, line, &mut tally);
            }
            (line, tally)
        })
        .collect()
}

fn print_tier(tier: Tier, reading: &TierReading, lines: &[Vec<(Line, Tally)>]) -> String {
    let mut out = format!("\n## {tier:?} ({} kits)\n\n", kits(tier).len());
    for ((foe, tally), lines) in reading.by_foe.iter().zip(lines) {
        let lines: Vec<String> = lines
            .iter()
            .map(|(line, tally)| match line {
                Line::Plain => format!("plain {}", tally.worth()),
                Line::At(RoomUse::System(system)) => format!("{system:?} {}", tally.worth()),
                Line::At(part) => format!("{part:?} {}", tally.worth()),
            })
            .collect();
        writeln!(
            out,
            "{:14} won {:3} lost {:3} got away {:3} beats {:4} hull {:3} | {}",
            format!("{foe:?}"),
            tally.won_percent(),
            tally.lost * 100 / tally.fights,
            tally.foe_left * 100 / tally.fights,
            tally.beats_each(),
            tally.hull / tally.won.max(1),
            lines.join(", ")
        )
        .expect("a string grows");
    }
    for (thing, tally) in &reading.by_thing {
        write!(out, "{thing} {}; ", tally.won_percent()).expect("a string grows");
    }
    out
}

/// The first ship on the autopilot against everything near home: a fair fight
/// with the plain ones, and an uphill one with the strong one.
#[test]
fn the_first_ship_has_a_fair_fight_near_home() {
    let mut dice = Dice::new(3, Stream::Fight);
    for foe in foes(Tier::Near) {
        let mut tally = Tally::default();
        for _ in 0..150 {
            let ship = first_ship();
            let full = u32::from(ship.hull.0);
            let report = autoplay(&FightSetup {
                ship,
                foe,
                condition: None,
                luck: RollSeed(dice.next()),
            });
            let hull = u32::from(report.ship.hull.0) * 100 / full;
            tally.add(report.end, report.beats.0, hull);
        }
        let fair = match foe.spec().rank {
            Rank::Plain => 45..=85,
            Rank::Strong => 22..=48,
        };
        assert!(fair.contains(&tally.won_percent()), "{foe:?}: {tally:?}");
    }
}

/// The most of its fights a gun, a part or a hull may win across a tier: two
/// in three.
pub(super) const MOST_WON: u32 = 67;
/// About what a fight of its tier runs.
const PACE: std::ops::RangeInclusive<u32> = 150..=375;

/// The most foes one aim may be the best against: about a third of them.
const MOST_BEST: usize = 10;

/// Whether a foe has the part a line aims at.
fn is_there(foe: FoeId, line: Line) -> bool {
    match line {
        Line::Plain => true,
        Line::At(part) => foe.spec().body.rooms.iter().any(|room| room.holds == part),
    }
}

/// Every kit against every foe, and what each part of a kit wins, held
/// against the design's bands.
#[test]
#[ignore = "the balance: make test ARGS=\"-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::fight::arena_test)'\""]
fn arena_report() {
    let mut broken = Vec::new();
    let mut best: Vec<Line> = Vec::new();
    for tier in TIERS {
        let reading = read_tier(tier, 400);
        let lines: Vec<_> = foes(tier)
            .into_iter()
            .map(|foe| read_lines(foe, 100))
            .collect();
        println!("{}", print_tier(tier, &reading, &lines));
        for (thing, tally) in &reading.by_thing {
            if tally.won_percent() > MOST_WON {
                broken.push(format!("{tier:?}: {thing} wins {}", tally.won_percent()));
            }
        }
        for ((foe, tally), lines) in reading.by_foe.iter().zip(&lines) {
            if !PACE.contains(&tally.beats_each()) {
                broken.push(format!(
                    "{tier:?}: {foe:?} runs {} beats",
                    tally.beats_each()
                ));
            }
            let (line, _) = lines
                .iter()
                .filter(|(line, _)| is_there(*foe, *line))
                .max_by_key(|(line, tally)| (tally.worth(), *line != Line::Plain))
                .expect("plain fire is always there");
            if *line == Line::Plain {
                broken.push(format!("{tier:?}: {foe:?} falls best to plain fire"));
            }
            best.push(*line);
        }
    }
    for line in LINES {
        let foes = best.iter().filter(|other| **other == line).count();
        println!("{line:?} is best against {foes}");
        if foes > MOST_BEST {
            broken.push(format!("{line:?} is the best line against {foes} foes"));
        }
    }
    assert!(
        broken.is_empty(),
        "out of the bands:\n{}",
        broken.join("\n")
    );
}
