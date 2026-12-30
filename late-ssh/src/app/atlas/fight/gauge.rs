//! What a vessel comes to on this beat: who gets how much of the reactor's
//! power, what each system really works at, how far it sees, how well it
//! dodges. Everything here is worked out from the [`Vessel`] and the
//! condition and stored nowhere, so the rules, the foe, the autopilot and
//! the captain's gauges cannot disagree.

use super::model::{Design, Person, Who};
use super::model::{Dial, Fed, Fight, GunSlot, GunState, Side, Vessel};
use super::numbers;
use super::view::HelmState;
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::model::{ConditionRule, FoeSpec, Habit, Nature, PartEffect};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::ship::model::{Mastery, Skill};
use crate::app::atlas::unit::{Beats, Level};

/// How much of something that runs at `percent` of a unit a beat falls on
/// this one, in whole units and never drifting.
pub(super) fn share(beat: Beats, percent: u32) -> u32 {
    share_of(beat, percent, 100)
}

/// The same, for `part` of `whole` units a beat.
pub(super) fn share_of(beat: Beats, part: u32, whole: u32) -> u32 {
    let upto = |beats: u64| beats * u64::from(part) / u64::from(whole);
    (upto(u64::from(beat.0) + 1) - upto(u64::from(beat.0))) as u32
}

/// What the parts fitted in a vessel bend in a fight. The best of a kind
/// counts and the others add nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bends {
    pub halves_condition: bool,
    pub free_scanner: u8,
    pub spare_layers: u8,
    /// In percent, each.
    pub faster_guns: u32,
    pub faster_drive: u32,
    pub slower_static: u32,
    pub faster_repair: u32,
    /// The system whose room static never takes.
    pub keeps_static_out: Option<System>,
    pub guns_keep_charge: bool,
    pub engines_at_once: bool,
    pub layers_for_crew: bool,
    pub stops_lines: bool,
    /// The most power rooms full of static give.
    pub static_powers: u8,
    /// Health a boarder loses a beat in a dark room.
    pub chokes_boarders: u32,
}

impl Bends {
    fn of(vessel: &Vessel) -> Bends {
        let mut bends = Bends::default();
        for part in &vessel.parts {
            match part.spec().effect {
                PartEffect::HalvesCondition => bends.halves_condition = true,
                PartEffect::FreeScanner(level) => {
                    bends.free_scanner = bends.free_scanner.max(level.0);
                }
                PartEffect::SpareLayers(layers) => {
                    bends.spare_layers = bends.spare_layers.max(layers.0);
                }
                PartEffect::FasterGuns(by) => {
                    bends.faster_guns = bends.faster_guns.max(u32::from(by.0));
                }
                PartEffect::FasterDrive(by) => {
                    bends.faster_drive = bends.faster_drive.max(u32::from(by.0));
                }
                PartEffect::SlowerStatic(by) => {
                    bends.slower_static = bends.slower_static.max(u32::from(by.0));
                }
                PartEffect::FasterRepair(by) => {
                    bends.faster_repair = bends.faster_repair.max(u32::from(by.0));
                }
                PartEffect::KeepsStaticOut(system) => bends.keeps_static_out = Some(system),
                PartEffect::GunsKeepCharge => bends.guns_keep_charge = true,
                PartEffect::EnginesAtOnce => bends.engines_at_once = true,
                PartEffect::LayersForCrew => bends.layers_for_crew = true,
                PartEffect::StopsLines => bends.stops_lines = true,
                PartEffect::StaticPowers(most) => {
                    bends.static_powers = bends.static_powers.max(most.0);
                }
                PartEffect::ChokesBoarders(health) => {
                    bends.chokes_boarders = bends.chokes_boarders.max(u32::from(health.0));
                }
                PartEffect::Key
                | PartEffect::CarriesWrecks
                | PartEffect::MoreSalvage(_)
                | PartEffect::SlipsPast(_)
                | PartEffect::BiggerTank(_) => {}
            }
        }
        bends
    }
}

/// How the sector's condition bears on one vessel, each at what it comes to
/// after the vessel's own parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Weather {
    /// What is left of sight and of dodging, in percent.
    pub sight: u32,
    pub dodge: u32,
    pub more_power: u8,
    /// In percent.
    pub slower_shields: u32,
    pub faster_static: u32,
    pub faster_guns: u32,
    pub slower_guns: u32,
    pub slower_drive: u32,
    pub slower_mending: u32,
    /// Beats between two falls of static.
    pub static_falls: Option<u32>,
}

impl Weather {
    fn over(condition: Option<ConditionId>, halved: bool, side: Side) -> Weather {
        let calm = Weather {
            sight: 100,
            dodge: 100,
            more_power: 0,
            slower_shields: 0,
            faster_static: 0,
            faster_guns: 0,
            slower_guns: 0,
            slower_drive: 0,
            slower_mending: 0,
            static_falls: None,
        };
        let Some(condition) = condition else {
            return calm;
        };
        let bent = |full: u32| if halved { full.div_ceil(2) } else { full };
        match condition.spec().rule {
            ConditionRule::HalfSight => Weather {
                sight: 100 - bent(50),
                ..calm
            },
            ConditionRule::NoDodging => Weather {
                dodge: 100 - bent(100),
                ..calm
            },
            ConditionRule::MorePower(power) => Weather {
                more_power: bent(u32::from(power.0)) as u8,
                ..calm
            },
            ConditionRule::SlowerShields(by) => Weather {
                slower_shields: bent(u32::from(by.0)),
                ..calm
            },
            ConditionRule::FasterStatic(by) => Weather {
                faster_static: bent(u32::from(by.0)),
                ..calm
            },
            ConditionRule::FasterGuns(by) => Weather {
                faster_guns: bent(u32::from(by.0)),
                ..calm
            },
            ConditionRule::SlowerMending(by) => Weather {
                slower_mending: bent(u32::from(by.0)),
                ..calm
            },
            ConditionRule::FallingStatic(every) => Weather {
                static_falls: Some(if halved { every.0 * 2 } else { every.0 }),
                ..calm
            },
            ConditionRule::DrowsyFoe {
                slower,
                slower_away,
            } => match side {
                Side::Captain => calm,
                Side::Foe => Weather {
                    slower_guns: bent(u32::from(slower.0)),
                    slower_shields: bent(u32::from(slower.0)),
                    slower_mending: bent(u32::from(slower.0)),
                    slower_drive: bent(u32::from(slower_away.0)),
                    ..calm
                },
            },
        }
    }
}

/// A number for each system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PerSystem {
    pub guns: u8,
    pub shields: u8,
    pub engines: u8,
    pub scanner: u8,
    pub medbay: u8,
}

impl PerSystem {
    pub(super) fn get(&self, system: System) -> u8 {
        match system {
            System::Guns => self.guns,
            System::Shields => self.shields,
            System::Engines => self.engines,
            System::Scanner => self.scanner,
            System::Medbay => self.medbay,
        }
    }

    fn get_mut(&mut self, system: System) -> &mut u8 {
        match system {
            System::Guns => &mut self.guns,
            System::Shields => &mut self.shields,
            System::Engines => &mut self.engines,
            System::Scanner => &mut self.scanner,
            System::Medbay => &mut self.medbay,
        }
    }

    const ONES: PerSystem = PerSystem {
        guns: 1,
        shields: 1,
        engines: 1,
        scanner: 1,
        medbay: 1,
    };

    fn times(self, by: PerSystem) -> PerSystem {
        PerSystem {
            guns: self.guns * by.guns,
            shields: self.shields * by.shields,
            engines: self.engines * by.engines,
            scanner: self.scanner * by.scanner,
            medbay: self.medbay * by.medbay,
        }
    }
}

/// One vessel's readouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reading {
    /// Power the reactor gives.
    pub gives: u8,
    /// Power nothing has asked for.
    pub free: u8,
    /// Levels that would work if they had the power: damage, jams and static
    /// taken off.
    pub sound: PerSystem,
    /// Power each really takes, static or not.
    pub takes: PerSystem,
    /// What each really works at.
    pub works: PerSystem,
    /// A bit for each gun that has its power and can charge.
    fed: u32,
    pub bends: Bends,
    pub weather: Weather,
}

impl Reading {
    pub(super) fn feeds(&self, gun: usize) -> bool {
        self.fed & bit(gun) != 0
    }

    pub(super) fn layers_most(&self) -> u8 {
        layers_of(self.works.shields)
    }
}

/// The bit of a gun in [`Reading`]. No vessel of the tables has more guns than
/// there are bits.
fn bit(gun: usize) -> u32 {
    1u32.checked_shl(gun as u32).unwrap_or(0)
}

/// The layers this much shield power holds up.
pub(super) fn layers_of(power: u8) -> u8 {
    power.div_ceil(numbers::POWER_PER_LAYER)
}

pub(super) fn read(vessel: &Vessel, condition: Option<ConditionId>) -> Reading {
    let bends = Bends::of(vessel);
    let weather = Weather::over(condition, bends.halves_condition, owner(vessel));
    // What is broken or jammed takes no power. Static does not stop a room
    // from taking it: that is what it feeds on.
    let mut holds = PerSystem {
        guns: vessel.systems.guns.0,
        shields: vessel.systems.shields.level.0,
        engines: vessel.systems.engines.level.0,
        scanner: vessel.systems.scanner.level.0,
        medbay: vessel.systems.medbay.level.0,
    };
    let mut quiet = PerSystem::ONES;
    let burning = vessel.rooms.iter().filter(|room| room.noise.is_some());
    let stoked = burning.fold(0u8, |sum, _| sum.saturating_add(numbers::STATIC_STOKES));
    let mut gives = vessel
        .reactor
        .0
        .saturating_add(weather.more_power)
        .saturating_add(stoked.min(bends.static_powers));
    let rooms = vessel.design.blueprint().rooms;
    for (plan, room) in rooms.iter().zip(&vessel.rooms) {
        let jammed = room.jam.map_or(0, |jam| jam.power.0);
        let lost = room.damage.0.saturating_add(jammed);
        match plan.holds {
            RoomUse::System(system) => {
                let hold = holds.get_mut(system);
                *hold = hold.saturating_sub(lost);
                *quiet.get_mut(system) = u8::from(room.noise.is_none());
            }
            // A heart jammed or full of static gives less, as a hurt one does.
            RoomUse::Heart => {
                gives = gives
                    .saturating_sub(lost)
                    .saturating_sub(u8::from(room.noise.is_some()));
            }
            RoomUse::Helm | RoomUse::Plain => {}
        }
    }

    // Short of what is asked for, the last to be fed goes without first:
    // the medbay, the scanner, the engines, the guns from the last slot, and
    // the shields at the very end.
    let mut left = gives;
    let take = |left: &mut u8, fed: Fed, most: u8| {
        let takes = fed.asked.0.min(most).min(*left);
        *left -= takes;
        takes
    };
    let shields = take(&mut left, vessel.systems.shields, holds.shields);
    let mut fed = 0;
    let mut guns = 0;
    for (slot, gun) in vessel.guns.iter().enumerate() {
        let wants = gun.gun.spec().power.0;
        if gun.on && wants <= holds.guns - guns && wants <= left {
            guns += wants;
            left -= wants;
            fed |= bit(slot);
        }
    }
    let takes = PerSystem {
        guns,
        shields,
        engines: take(&mut left, vessel.systems.engines, holds.engines),
        scanner: take(&mut left, vessel.systems.scanner, holds.scanner),
        medbay: take(&mut left, vessel.systems.medbay, holds.medbay),
    };
    let mut works = takes.times(quiet);
    works.engines = works.engines.min(vessel.turning.0);
    Reading {
        gives,
        free: gives.saturating_sub(asked(vessel)),
        sound: holds.times(quiet),
        takes,
        works,
        fed: if quiet.guns > 0 { fed } else { 0 },
        bends,
        weather,
    }
}

/// All the power the settings of a vessel ask for.
fn asked(vessel: &Vessel) -> u8 {
    let systems = &vessel.systems;
    [
        systems.shields,
        systems.engines,
        systems.scanner,
        systems.medbay,
    ]
    .iter()
    .fold(guns_asked(&vessel.guns), |sum, fed| {
        sum.saturating_add(fed.asked.0)
    })
}

/// What the guns that are switched on take together.
pub(super) fn guns_asked(guns: &[GunState]) -> u8 {
    guns.iter()
        .filter(|gun| gun.on)
        .fold(0, |sum, gun| sum.saturating_add(gun.gun.spec().power.0))
}

/// How far a system is built.
pub(super) fn level(vessel: &Vessel, system: System) -> u8 {
    let systems = &vessel.systems;
    match system {
        System::Guns => systems.guns.0,
        System::Shields => systems.shields.level.0,
        System::Engines => systems.engines.level.0,
        System::Scanner => systems.scanner.level.0,
        System::Medbay => systems.medbay.level.0,
    }
}

pub(super) fn dial_mut(vessel: &mut Vessel, dial: Dial) -> &mut Fed {
    match dial {
        Dial::Shields => &mut vessel.systems.shields,
        Dial::Engines => &mut vessel.systems.engines,
        Dial::Scanner => &mut vessel.systems.scanner,
        Dial::Medbay => &mut vessel.systems.medbay,
    }
}

/// The most levels a room can lose.
pub(super) fn damage_most(vessel: &Vessel, room: RoomId) -> u8 {
    match vessel.design.blueprint().rooms[usize::from(room.0)].holds {
        RoomUse::System(system) => level(vessel, system),
        RoomUse::Heart => {
            let share = u16::from(vessel.reactor.0) * u16::from(numbers::HEART_DAMAGE_MOST.0);
            (share / 100).max(1) as u8
        }
        RoomUse::Helm | RoomUse::Plain => numbers::ROOM_DAMAGE_MOST,
    }
}

/// The room of a vessel that is for `holds`, if it has one.
pub(super) fn room_of(vessel: &Vessel, holds: RoomUse) -> Option<RoomId> {
    let rooms = vessel.design.blueprint().rooms;
    let place = rooms.iter().position(|room| room.holds == holds)?;
    Some(RoomId(place as u8))
}

/// Whose vessel it is.
pub(super) fn owner(vessel: &Vessel) -> Side {
    match vessel.design {
        Design::Hull(_) => Side::Captain,
        Design::Foe(_) => Side::Foe,
    }
}

/// What a foe is by the table; `None` for a captain's ship.
pub(super) fn foe_spec(vessel: &Vessel) -> Option<&'static FoeSpec> {
    match vessel.design {
        Design::Hull(_) => None,
        Design::Foe(id) => Some(id.spec()),
    }
}

/// Whether a vessel is a body, which has a tail for engines and no crew.
pub(super) fn grown(vessel: &Vessel) -> bool {
    match foe_spec(vessel).map(|spec| spec.nature) {
        Some(Nature::Glyph) => true,
        Some(Nature::DeadShip { .. }) | None => false,
    }
}

/// The part a body looks after: the one its habit cannot do without. It
/// grows back many times as fast as the rest, so it is seldom the one to go
/// for. A dead ship has hands for that, and what hunts without eyes looks
/// after nothing.
pub(super) fn tended(vessel: &Vessel) -> Option<RoomId> {
    let spec = foe_spec(vessel)?;
    let system = match (spec.nature, spec.habit) {
        (Nature::DeadShip { .. }, _) => return None,
        (Nature::Glyph, Habit::Hunts(_)) => System::Scanner,
        (Nature::Glyph, Habit::Smothers) => System::Shields,
        (Nature::Glyph, Habit::Boards | Habit::Runs { .. } | Habit::Hungry) => System::Guns,
    };
    room_of(vessel, RoomUse::System(system))
}

/// Whether nothing of a room works any more: a hit on it goes deeper. A
/// plain room has nothing in it to break.
pub(super) fn broken_down(vessel: &Vessel, room: RoomId) -> bool {
    let place = usize::from(room.0);
    match vessel.design.blueprint().rooms[place].holds {
        RoomUse::System(_) | RoomUse::Heart | RoomUse::Helm => {
            vessel.rooms[place].damage.0 >= damage_most(vessel, room)
        }
        RoomUse::Plain => false,
    }
}

/// The room somebody is in; `None` in a doorway.
pub(super) fn room_with(vessel: &Vessel, person: &Person) -> Option<RoomId> {
    let rooms = vessel.design.blueprint().rooms;
    let place = rooms
        .iter()
        .position(|room| room.floor.contains(person.at))?;
    Some(RoomId(place as u8))
}

/// Whether the system of a room takes no power. `None` in a room with none.
pub(super) fn is_dark(vessel: &Vessel, reading: &Reading, room: RoomId) -> Option<bool> {
    match vessel.design.blueprint().rooms[usize::from(room.0)].holds {
        RoomUse::System(system) => Some(reading.takes.get(system) == 0),
        RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => None,
    }
}

pub(super) fn mastery(person: &Person, skill: Skill) -> Mastery {
    match &person.who {
        Who::Crew { skills, .. } => skills.practice(skill).mastery(),
        Who::Mote => Mastery::Green,
    }
}

/// Which of those aboard works `room`: whoever is best at `skill` there.
/// Nobody works a room that has boarders, static or damage in it.
pub(super) fn worker_at(vessel: &Vessel, room: RoomId, skill: Skill) -> Option<usize> {
    let state = &vessel.rooms[usize::from(room.0)];
    if state.noise.is_some() || state.damage.0 > 0 {
        return None;
    }
    let home = owner(vessel);
    let floor = vessel.design.blueprint().rooms[usize::from(room.0)].floor;
    let mut best: Option<(Mastery, usize)> = None;
    for (place, person) in vessel.people.iter().enumerate() {
        if !floor.contains(person.at) {
            continue;
        }
        if person.side != home {
            return None;
        }
        let better = best.is_none_or(|(best, _)| mastery(person, skill) > best);
        if person.going.is_none() && better {
            best = Some((mastery(person, skill), place));
        }
    }
    best.map(|(_, place)| place)
}

/// How good whoever works `room` is.
pub(super) fn hand_at(vessel: &Vessel, room: RoomId, skill: Skill) -> Option<Mastery> {
    let worker = worker_at(vessel, room, skill)?;
    Some(mastery(&vessel.people[worker], skill))
}

/// The best hand at a system.
fn hand_on(vessel: &Vessel, system: System, skill: Skill) -> Option<Mastery> {
    hand_at(vessel, room_of(vessel, RoomUse::System(system))?, skill)
}

/// How fast the guns and the shields of a vessel are, in percent of what
/// they would be with its heart whole. A captain's ship has none to hurt.
pub(super) fn pulse(vessel: &Vessel) -> u32 {
    let Some(room) = room_of(vessel, RoomUse::Heart) else {
        return 100;
    };
    let most = damage_most(vessel, room);
    let hurt = vessel.rooms[usize::from(room.0)].damage.0.min(most);
    100 - numbers::FAINT_MOST * u32::from(hurt) / u32::from(most)
}

/// How much faster layers come back for somebody working the shields, in
/// percent.
pub(super) fn shield_help(vessel: &Vessel) -> u32 {
    help(vessel, System::Shields, Skill::Shields, numbers::BODY_SHELL)
}

/// How much faster guns charge for somebody working them, in percent.
pub(super) fn gun_help(vessel: &Vessel) -> u32 {
    help(vessel, System::Guns, Skill::Guns, numbers::BODY_GUNS)
}

/// How much faster guns charge on power nothing else has asked for, in
/// percent. A body has no wires to send it down.
pub(super) fn spare(vessel: &Vessel, reading: &Reading) -> u32 {
    match grown(vessel) {
        true => 0,
        false => numbers::SPARE * u32::from(reading.free.min(numbers::SPARE_MOST)),
    }
}

fn help(vessel: &Vessel, system: System, skill: Skill, body: u32) -> u32 {
    match foe_spec(vessel).map(|spec| spec.nature) {
        Some(Nature::Glyph) => body,
        Some(Nature::DeadShip { .. }) | None => {
            hand_on(vessel, system, skill).map_or(0, numbers::work_bonus)
        }
    }
}

/// How the vessel is steered.
pub(super) fn helm(vessel: &Vessel) -> HelmState {
    // A body without a helm steers itself.
    let Some(room) = room_of(vessel, RoomUse::Helm) else {
        return HelmState::Worked;
    };
    let state = &vessel.rooms[usize::from(room.0)];
    if state.damage.0 > 0 || state.noise.is_some() {
        return HelmState::Down;
    }
    match hand_at(vessel, room, Skill::Helm) {
        Some(_) => HelmState::Worked,
        None => HelmState::Empty,
    }
}

/// The chance in a hundred that the vessel is not where a shot lands.
pub(super) fn dodge(vessel: &Vessel, reading: &Reading) -> u16 {
    let engines = u16::from(reading.works.engines);
    match helm(vessel) {
        HelmState::Worked if engines > 0 => {
            let helm = room_of(vessel, RoomUse::Helm)
                .and_then(|room| hand_at(vessel, room, Skill::Helm))
                .map_or(0, numbers::dodge_bonus);
            let hand =
                hand_on(vessel, System::Engines, Skill::Engines).map_or(0, numbers::dodge_bonus);
            let level = match grown(vessel) {
                true => numbers::DODGE_PER_TAIL,
                false => numbers::DODGE_PER_ENGINE,
            };
            let whole = u32::from(engines * level + helm + hand);
            (whole * reading.weather.dodge / 100) as u16
        }
        HelmState::Worked | HelmState::Empty | HelmState::Down => 0,
    }
}

/// What the state of a vessel's eyes adds to the chance its shots miss. A
/// scanner that is only short of power aims as well as ever.
pub(super) fn wild(vessel: &Vessel) -> u16 {
    let Some(room) = room_of(vessel, RoomUse::System(System::Scanner)) else {
        return 0;
    };
    let eyes = &vessel.rooms[usize::from(room.0)];
    match eyes.noise {
        Some(_) => numbers::WILD_MOST,
        None => {
            let most = u16::from(level(vessel, System::Scanner)).max(1);
            numbers::WILD_MOST * u16::from(eyes.damage.0) / most
        }
    }
}

/// How far the scanner of a vessel sees.
pub(super) fn sight(reading: &Reading) -> Level {
    sees(reading, reading.works.scanner)
}

/// How far a vessel sees with no power in its scanner.
pub(super) fn sight_for_nothing(reading: &Reading) -> Level {
    sees(reading, 0)
}

/// How far `scanner` levels see, with what the parts add and the condition
/// takes away.
fn sees(reading: &Reading, scanner: u8) -> Level {
    let whole = u32::from(scanner) + u32::from(reading.bends.free_scanner);
    // Half as far is rounded down; half of that is given the doubt.
    let bent = whole * reading.weather.sight;
    let seen = match reading.weather.sight {
        0..=50 => bent / 100,
        _ => bent.div_ceil(100),
    };
    Level(seen as u8)
}

/// Whether a side can point a gun at one part of the other. A captain has to
/// have seen the part on the last beat played; a foe aims for as long as its
/// eyes work at all, fed or not.
pub(super) fn can_aim(fight: &Fight, side: Side) -> bool {
    match side {
        Side::Captain => fight.sight > Level(0),
        Side::Foe => {
            let reading = read(&fight.foe, fight.condition);
            sees(&reading, reading.sound.scanner) > Level(0)
        }
    }
}

/// A gun's place as a number.
pub(super) fn slot(gun: usize) -> GunSlot {
    GunSlot(gun as u8)
}

/// Beats a layer takes to come back, before anybody helps.
pub(super) fn regrow(reading: &Reading) -> u32 {
    let base = numbers::regrow(reading.works.shields);
    base + base * reading.weather.slower_shields / 100
}
