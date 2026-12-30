//! Contract. A fight as its captain may see it. The screen is handed this
//! and never a [`super::model::Fight`], so what the scanner does not show
//! cannot be drawn: it is not there. `sight.rs` makes it.

use super::model::{Aim, FightEnd, GunSlot, Side, Vessel};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::Phase;
use crate::app::atlas::ship::blueprint::{Area, RoomId, Tile};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power};

pub struct FightView<'a> {
    pub beat: Beats,
    pub condition: Option<ConditionId>,
    /// The captain's own ship, all of it.
    pub ours: &'a Vessel,
    /// What the rules make of it on this beat.
    pub gauges: Gauges,
    pub foe: FoeSight,
    /// What a foe with a rhythm is at. `None` for a steady one.
    pub phase: Option<RhythmSight>,
    pub shots: Vec<ShotSight>,
    pub end: Option<FightEnd>,
}

/// The readouts of the captain's own ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gauges {
    /// Power nothing has asked for.
    pub free: Power,
    /// What each system really works at, after damage, jams and static.
    pub shields: Power,
    pub engines: Power,
    pub scanner: Power,
    pub medbay: Power,
    /// Levels of the guns still working.
    pub guns: Level,
    /// What the power holds up and the spare ones in front of it: with as
    /// many up, the shield is full.
    pub layers_max: Layers,
    /// Towards the next layer.
    pub layer: Percent,
    /// The chance a shot at the ship misses.
    pub dodge: Percent,
    pub helm: HelmState,
    pub drive: Percent,
    /// By [`GunSlot`].
    pub charges: Vec<GunCharge>,
}

/// Whether the ship can dodge and jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HelmState {
    Worked,
    Empty,
    /// Damaged, or full of static.
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GunCharge {
    /// Off, or on with no power to have.
    Dark,
    Charging(Percent),
    Ready,
}

/// The foe, by how far the scanner sees. Each step holds everything of the
/// one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoeSight {
    /// Scanner 0: a shape in the static.
    Shape(FoeShape),
    /// Scanner 1.
    Parts { shape: FoeShape, parts: FoeParts },
    /// Scanner 2.
    Guns {
        shape: FoeShape,
        parts: FoeParts,
        guns: Vec<FoeGun>,
    },
    /// Scanner 3 and over.
    Whole {
        shape: FoeShape,
        parts: FoeParts,
        guns: Vec<FoeGun>,
        inside: FoeInside,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoeShape {
    pub name: &'static str,
    pub art: &'static [&'static str],
    pub hull: HullPoints,
    pub hull_max: HullPoints,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoeParts {
    pub layers: Layers,
    pub layers_max: Layers,
    /// In the order of its blueprint.
    pub parts: Vec<PartSight>,
}

/// One part of the foe, or one room of a dead ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartSight {
    /// What to aim at.
    pub room: RoomId,
    pub name: &'static str,
    pub floor: Area,
    pub state: PartState,
    pub noisy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartState {
    Whole,
    Damaged,
    /// Nothing of it works.
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoeGun {
    pub gun: GunId,
    pub charge: GunCharge,
}

/// How much of a foe's rhythm the captain knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RhythmSight {
    /// What it is at, which anybody sees from outside.
    Now(&'static Phase),
    /// From scanner 2, with its guns: how long for, and what comes next.
    Timed(PhaseSight),
}

impl RhythmSight {
    pub fn now(self) -> &'static Phase {
        match self {
            RhythmSight::Now(now) => now,
            RhythmSight::Timed(sight) => sight.now,
        }
    }
}

/// Where a foe is in its rhythm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhaseSight {
    pub now: &'static Phase,
    /// Beats of it left, this one included.
    pub left: Beats,
    pub next: &'static Phase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoeInside {
    /// Where each charging gun is pointed on the captain's ship.
    pub aims: Vec<(GunSlot, Aim)>,
    /// Everybody aboard it.
    pub people: Vec<PersonSight>,
    /// Power it has on each part, by [`RoomId`].
    pub power: Vec<Power>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersonSight {
    pub at: Tile,
    pub health: Health,
}

/// A shot on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotSight {
    pub from: Side,
    /// `None` for one coming in, short of scanner 2.
    pub gun: Option<GunId>,
    /// `None` for one coming in, short of scanner 3.
    pub aim: Option<Aim>,
    /// 0 for one that hangs outside a shut shell.
    pub lands_in: Beats,
}
