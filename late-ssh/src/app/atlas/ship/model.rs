//! Contract. A captain's ship: a hull design and what has been put into it.
//! It is the one place hull damage, hurt crew, fuel and spikes are kept: a
//! trip changes them here, and nothing keeps a second copy but a fight
//! while it runs (`fight::model::Fight`), which writes them back when it
//! ends.
//!
//! What a hull allows (slots, crew, tank, hold) is on its
//! `content::model::HullSpec`; the rules of `base/` never let a ship carry
//! more.

use serde::{Deserialize, Serialize};

use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Fuel, ShipPoints};
use crate::app::atlas::unit::{Health, HullPoints, Level, Spikes};

/// What flies, and all of the captain a fight needs to know.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ship {
    pub design: HullId,
    /// What is left of the design's strength.
    pub hull: HullPoints,
    pub reactor: ShipPoints,
    pub systems: SystemLevels,
    /// By gun slot, the first slot first.
    pub guns: Vec<GunId>,
    pub parts: Vec<PartId>,
    pub crew: Vec<CrewMember>,
    /// Jumps left in the tank.
    pub tank: Fuel,
    pub spikes: Spikes,
}

impl Ship {
    /// Whether one of `item` is in a slot.
    pub fn has_fitted(&self, item: Item) -> bool {
        match item {
            Item::Gun(gun) => self.guns.contains(&gun),
            Item::Part(part) => self.parts.contains(&part),
        }
    }
}

/// How far each system is built. The helm takes no power and has no level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemLevels {
    pub guns: Level,
    pub shields: Level,
    pub engines: Level,
    pub scanner: Level,
    pub medbay: Level,
}

/// Something that fits a slot, loose: in the locker, in the hold, in a
/// store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    Gun(GunId),
    Part(PartId),
}

/// One of a ship's crew, by a number of its own on that ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CrewId(pub u8);

/// A crew member's name, from `content::crew_names`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewName(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMember {
    pub id: CrewId,
    pub name: CrewName,
    pub skills: Skills,
    pub health: Health,
}

/// Somebody who could join: on offer at a base, or met in an event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recruit {
    pub name: CrewName,
    pub skills: Skills,
}

/// What crew get better at by doing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skill {
    Helm,
    Engines,
    Shields,
    Guns,
    Repair,
    Fighting,
}

/// How much somebody has done of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skills {
    pub helm: Practice,
    pub engines: Practice,
    pub shields: Practice,
    pub guns: Practice,
    pub repair: Practice,
    pub fighting: Practice,
}

impl Skills {
    pub fn practice(&self, skill: Skill) -> Practice {
        match skill {
            Skill::Helm => self.helm,
            Skill::Engines => self.engines,
            Skill::Shields => self.shields,
            Skill::Guns => self.guns,
            Skill::Repair => self.repair,
            Skill::Fighting => self.fighting,
        }
    }
}

/// How often something was done; what counts once is the fight's to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Practice(pub u16);

/// How good somebody is, worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mastery {
    Green,
    Able,
    Veteran,
}

impl Practice {
    /// Where [`Mastery::Able`] and [`Mastery::Veteran`] begin.
    pub const ABLE: Practice = Practice(30);
    pub const VETERAN: Practice = Practice(120);

    pub fn mastery(self) -> Mastery {
        if self >= Practice::VETERAN {
            Mastery::Veteran
        } else if self >= Practice::ABLE {
            Mastery::Able
        } else {
            Mastery::Green
        }
    }
}
