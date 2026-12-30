//! What a ship has room for: fuel, cargo and crew, and what its parts do
//! for it outside a fight. Pure.
//!
//! What a hull allows is on its `HullSpec`; every rule that puts something
//! aboard goes through here.

use crate::app::atlas::content::crew_names::CREW_NAMES;
use crate::app::atlas::content::model::{Hold, PartEffect};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::model::{
    CrewId, CrewMember, CrewName, Practice, Recruit, Ship, Skill, Skills,
};
use crate::app::atlas::unit::{Health, Level, Percent, Spikes};
use crate::app::atlas::voyage::model::Cargo;
use crate::app::atlas::world::Dice;

/// What the fitted parts do on the map. Two that do the same do not add up:
/// the better one counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapParts {
    pub free_scanner: Level,
    pub carries_wrecks: bool,
    pub more_salvage: Percent,
    pub slips_past: Percent,
    pub bigger_tank: Fuel,
}

pub fn map_parts(ship: &Ship) -> MapParts {
    let mut parts = MapParts {
        free_scanner: Level(0),
        carries_wrecks: false,
        more_salvage: Percent(0),
        slips_past: Percent(0),
        bigger_tank: Fuel(0),
    };
    for part in &ship.parts {
        match part.spec().effect {
            PartEffect::FreeScanner(level) => parts.free_scanner = parts.free_scanner.max(level),
            PartEffect::CarriesWrecks => parts.carries_wrecks = true,
            PartEffect::MoreSalvage(share) => parts.more_salvage = parts.more_salvage.max(share),
            PartEffect::SlipsPast(odds) => parts.slips_past = parts.slips_past.max(odds),
            PartEffect::BiggerTank(fuel) => parts.bigger_tank = parts.bigger_tank.max(fuel),
            PartEffect::HalvesCondition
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
            | PartEffect::ChokesBoarders(_)
            | PartEffect::Key => {}
        }
    }
    parts
}

/// How far the ship looks on the map: its scanner as built, and what a part
/// adds for nothing.
pub fn scanner(ship: &Ship) -> Level {
    Level(ship.systems.scanner.0 + map_parts(ship).free_scanner.0)
}

/// A full tank.
pub fn tank_size(ship: &Ship) -> Fuel {
    Fuel(ship.design.spec().tank.0 + map_parts(ship).bigger_tank.0)
}

/// Put fuel in, as much as fits.
pub fn fill_tank(ship: &mut Ship, fuel: Fuel) {
    ship.tank = Fuel(ship.tank.0.saturating_add(fuel.0)).min(tank_size(ship));
}

/// Put spikes in, as many as fit.
pub fn add_spikes(ship: &mut Ship, spikes: Spikes) {
    ship.spikes = Spikes(ship.spikes.0.saturating_add(spikes.0)).min(ship.design.spec().spikes);
}

pub fn has_berth(ship: &Ship) -> bool {
    ship.crew.len() < usize::from(ship.design.spec().crew_limit)
}

/// Bring somebody aboard, healthy. The caller has seen to the berth. Nobody
/// answers to a name that is taken while there is another to give.
pub fn take_aboard(ship: &mut Ship, recruit: Recruit) {
    let taken = |name: &str| ship.crew.iter().any(|member| member.name.0 == name);
    let name = match taken(&recruit.name.0) {
        true => CREW_NAMES
            .iter()
            .find(|name| !taken(name))
            .map_or(recruit.name, |name| CrewName((*name).to_string())),
        false => recruit.name,
    };
    let id = (0..=u8::MAX)
        .map(CrewId)
        .find(|id| ship.crew.iter().all(|member| member.id != *id))
        .expect("no hull has a berth for 256");
    ship.crew.push(CrewMember {
        id,
        name,
        skills: recruit.skills,
        health: Health::FULL,
    });
}

/// Somebody who has done this much of one thing and nothing of the rest.
pub(in crate::app::atlas) fn recruit(skill: Skill, practice: Practice, dice: &mut Dice) -> Recruit {
    let mut skills = Skills {
        helm: Practice(0),
        engines: Practice(0),
        shields: Practice(0),
        guns: Practice(0),
        repair: Practice(0),
        fighting: Practice(0),
    };
    *practised(&mut skills, skill) = practice;
    Recruit {
        name: CrewName((*dice.pick(CREW_NAMES)).to_string()),
        skills,
    }
}

pub fn practised(skills: &mut Skills, skill: Skill) -> &mut Practice {
    match skill {
        Skill::Helm => &mut skills.helm,
        Skill::Engines => &mut skills.engines,
        Skill::Shields => &mut skills.shields,
        Skill::Guns => &mut skills.guns,
        Skill::Repair => &mut skills.repair,
        Skill::Fighting => &mut skills.fighting,
    }
}

impl Cargo {
    pub const EMPTY: Cargo = Cargo {
        salvage: Salvage(0),
        items: Vec::new(),
    };

    pub fn is_empty(&self) -> bool {
        self.salvage == Salvage(0) && self.items.is_empty()
    }

    /// Everything of `other` on top of this.
    pub fn add(&mut self, other: Cargo) {
        self.salvage = Salvage(self.salvage.0.saturating_add(other.salvage.0));
        self.items.extend(other.items);
    }

    /// Stow `more` in a hold this big. What went in is the answer; what did
    /// not is left behind.
    pub fn stow(&mut self, more: Cargo, hold: Hold) -> Cargo {
        let salvage = Salvage(
            more.salvage
                .0
                .min(hold.salvage.0.saturating_sub(self.salvage.0)),
        );
        let room = usize::from(hold.items).saturating_sub(self.items.len());
        let stowed = Cargo {
            salvage,
            items: more.items.into_iter().take(room).collect(),
        };
        self.add(stowed.clone());
        stowed
    }
}
