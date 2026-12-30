//! Contract. One captain in one world, whole: what is stored for a player
//! and what every rule of a trip or a base changes. A rule takes it
//! `&mut`, checks first and changes after, so a refusal changes nothing.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::model::{Item, Ship};
use crate::app::atlas::base::model::WareSlot;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::voyage::model::{Adrift, Expedition, Homeward, SharedFight, Voyage};
use crate::app::atlas::voyage::rumour::Rumour;
use crate::app::atlas::world::Coord;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Captain {
    /// Salvage that is home and theirs.
    pub bank: Salvage,
    pub ship: Ship,
    /// Spares, at every base alike.
    pub locker: Vec<Item>,
    /// The designs they may fly, the one they fly included. Kept from world
    /// to world.
    pub designs: Vec<HullId>,
    pub whereabouts: Whereabouts,
    pub today: Today,
    /// Atlases they were part of that were finished.
    pub marks: u16,
    /// The stations of this world their ship has stood at on a trip by hand,
    /// in that order: whose counters they know (`voyage::station::known`).
    #[serde(default)]
    pub been: Vec<StationId>,
    /// What they heard of stations nobody had found. Read by
    /// `voyage::rumour::rings`, which leaves out what was found since.
    #[serde(default)]
    pub rumours: Vec<Rumour>,
}

/// Where the ship is. The one answer to it, so a ship is never in two
/// places.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Whereabouts {
    /// At home or at a standing outpost. A wrecked ship is here too, its
    /// hull at zero until it is repaired. A captain whose outpost falls is
    /// moved home.
    Docked { at: Coord },
    /// Out, with the captain at the helm.
    Voyage(Box<Voyage>),
    /// Out on its own, to one sector and back.
    Expedition(Expedition),
    /// On its way back to a base on autopilot, from a trip handed over, or
    /// towed home from a base with no road.
    Homeward(Homeward),
    /// Out of fuel away from a base.
    Adrift(Adrift),
}

/// What a captain has had of the things there is one of a day. Counted for
/// `day` (UTC) alone: on any other day it reads as nothing had.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Today {
    pub day: NaiveDate,
    pub free_repair_used: bool,
    pub free_tank_used: bool,
    /// Wares bought, by base, but for spikes, which a store never runs out
    /// of. A store holds the same for everyone and one captain's buying takes
    /// nothing off another's shelf.
    pub bought: Vec<(Coord, WareSlot)>,
    /// Where they won one of the day's hunts (`voyage::hunt`).
    #[serde(default)]
    pub hunted: Vec<Coord>,
    /// The house's fights they were in and did not win, and on which day: a
    /// trip can go on past the end of `day`.
    #[serde(default)]
    pub tried: Vec<(NaiveDate, SharedFight)>,
}
