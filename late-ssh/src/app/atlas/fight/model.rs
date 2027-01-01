//! Contract. A fight, whole, as one plain value: what is stored on the
//! captain's row, what a beat moves on, and what [`super::view::FightView`]
//! is cut from. The same value and the same orders always come to the same
//! end, because its luck is in it.
//!
//! Two vessels under one set of rules. Whatever is true of a [`Vessel`] is
//! true of both; the only difference is who gives the orders
//! (`engine::order` for the captain, `habit` for the foe).
//!
//! Settings and effects are apart. An order changes a setting at once
//! (where power is asked for, where a gun is aimed, where somebody is sent),
//! so a paused screen shows it; the next beat is when anything comes of it.
//! A gun switched off and on again under one pause has lost nothing.
//!
//! The clock being stopped is not here: a stored fight has no clock, and
//! pausing is the screen's (`screen/state.rs`).

use serde::{Deserialize, Serialize};

use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::blueprint::{Blueprint, RoomId, System, Tile};
use crate::app::atlas::ship::model::{CrewId, CrewName, Practice, Ship, Skills};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power, Spikes};
use crate::app::atlas::world::Dice;

/// Everything a fight is made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FightSetup {
    pub ship: Ship,
    pub foe: FoeId,
    /// The sector's, if it has one.
    pub condition: Option<ConditionId>,
    pub luck: RollSeed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fight {
    /// Beats played.
    pub beat: Beats,
    pub condition: Option<ConditionId>,
    pub captain: Vessel,
    pub foe: Vessel,
    /// What the captain is up against.
    pub against: FoeId,
    /// How far the captain's scanner saw on the last beat played. What is
    /// shown and what can be aimed at go by this and not by the power the
    /// scanner is set to, so looking costs the beat it takes.
    pub sight: Level,
    /// On their way, the next to land first.
    pub shots: Vec<Shot>,
    /// Once set nothing moves any more.
    pub end: Option<FightEnd>,
    pub(in crate::app::atlas) dice: Dice,
}

/// One of the two in a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Captain,
    Foe,
}

impl Fight {
    pub fn vessel(&self, side: Side) -> &Vessel {
        match side {
            Side::Captain => &self.captain,
            Side::Foe => &self.foe,
        }
    }
}

/// How a fight ended, from the captain's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FightEnd {
    /// The foe's hull is at zero, or it is a dead ship with nothing left
    /// alive aboard.
    Won,
    /// The captain jumped away. Nothing is won.
    Left,
    /// The foe got away. Nothing is won, and it is back in its nest for
    /// whoever comes next.
    FoeLeft,
    /// The captain's hull is at zero.
    HullLost,
    /// Nobody of the crew is alive. When both sides fall on one beat, the
    /// captain has lost.
    CrewLost,
}

/// A ship or a body, and everybody aboard it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vessel {
    pub design: Design,
    pub hull: HullPoints,
    /// Whole.
    pub hull_max: HullPoints,
    /// What the reactor gives, before the condition and a hurt heart.
    pub reactor: Power,
    pub shields: Shields,
    pub systems: Systems,
    /// By [`RoomId`].
    pub rooms: Vec<RoomState>,
    /// By [`GunSlot`].
    pub guns: Vec<GunState>,
    pub parts: Vec<PartId>,
    pub spikes: Spikes,
    pub drive: Drive,
    /// Levels of the engines that have come up to speed. More power than this
    /// is in them, and does nothing yet.
    pub turning: Level,
    /// Beats under power towards the next level of it.
    pub coming_up: Beats,
    /// Everybody aboard, boarders included. The dead are not.
    pub people: Vec<Person>,
    /// Crew who died in this fight.
    pub lost: Vec<CrewId>,
}

/// What a vessel is drawn and laid out by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Design {
    Hull(HullId),
    Foe(FoeId),
}

impl Design {
    pub fn blueprint(self) -> &'static Blueprint {
        match self {
            Design::Hull(id) => &id.spec().blueprint,
            Design::Foe(id) => &id.spec().body,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shields {
    pub up: Layers,
    /// How many of those a part put there and no power holds. The first to be
    /// shot off, and they never come back.
    pub spare: Layers,
    /// Towards the next layer.
    pub charge: Beats,
}

/// The systems of a vessel. Damage, a jam and static are the room's
/// ([`RoomState`]) and take away from what is asked for here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Systems {
    /// The guns take their power one by one ([`GunState::on`]), up to this
    /// between them. Short of it, the last slots go without first.
    pub guns: Level,
    pub shields: Fed,
    pub engines: Fed,
    pub scanner: Fed,
    pub medbay: Fed,
}

/// A system that takes power in steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fed {
    pub level: Level,
    /// What it is set to take: never over its level, and with every other
    /// setting never over what the reactor gave when it was set. When the
    /// reactor gives less than is asked for, `engine` says who goes short.
    pub asked: Power,
}

/// The systems a captain sets power for. The guns are switched on and off
/// one at a time instead ([`Order::SwitchGun`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dial {
    Shields,
    Engines,
    Scanner,
    Medbay,
}

/// What a fight has done to a room.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    /// Levels lost, never more than the system in it has. A helm, a heart
    /// and a plain room take damage too: the helm fails at any, the heart
    /// costs power, a plain room only wants repair.
    pub damage: Level,
    /// Work done on the next level of repair.
    pub mending: Beats,
    pub jam: Option<Jam>,
    pub noise: Option<Static>,
}

/// Power knocked out of a room by a jammer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jam {
    pub power: Power,
    /// Beats left.
    pub left: Beats,
}

/// Static in a room. While it is there the system does nothing and
/// everybody in the room is hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Static {
    /// Falls while crew clear it, and while the room takes no power. Gone
    /// at zero.
    pub strength: Percent,
    /// Until it next crawls through a door into a room that takes power.
    pub crawls_in: Beats,
}

/// A gun's place in [`Vessel::guns`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GunSlot(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GunState {
    pub gun: GunId,
    /// Set to take its power. A beat without it takes the charge away, unless
    /// a part keeps it charging.
    pub on: bool,
    /// Ready at `GunSpec::charge`, and no more than that but in a gun that
    /// saves up.
    pub charge: Beats,
    pub aim: Aim,
    pub trigger: Trigger,
}

/// Where a gun points on the other vessel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
    /// Anywhere: each shot finds a room by luck. The only aim there is
    /// while the captain's scanner shows no parts, and the only one of a
    /// scatter gun.
    Body,
    Room(RoomId),
    /// Across the rooms from the middle of one to the middle of another.
    /// For cutters alone, and theirs alone.
    Line {
        from: RoomId,
        to: RoomId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// Fires whenever it is ready.
    Free,
    /// Waits, ready.
    Held,
    /// Fires once when it is ready, then is held again.
    Once,
}

/// The jump drive. It charges by itself while the engines have power and
/// somebody works the helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drive {
    pub charge: Percent,
    /// Leaves on the next beat it can.
    pub leaving: bool,
}

/// Somebody's number in one fight, on whichever vessel they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PersonId(pub u8);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    /// Whom they fight for, which is not always the vessel they are on.
    pub side: Side,
    pub who: Who,
    pub health: Health,
    pub at: Tile,
    /// Where they were sent; `None` once they are there.
    pub going: Option<RoomId>,
    /// What they did on the last beat.
    pub doing: Doing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    Crew {
        id: CrewId,
        name: CrewName,
        /// Grows as they work.
        skills: Skills,
        /// What this fight has taught them so far, over all of their skills.
        learned: Practice,
    },
    /// A speck of static with a will: a boarder, or the crew of a dead
    /// ship. Works a room as a green hand does.
    Mote,
}

/// What somebody in a room does, first come first: boarders, then static,
/// then damage, then the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doing {
    Walking,
    Fighting,
    Clearing,
    Repairing,
    /// At the system or the helm of the room.
    Working,
    /// Hurt, in a medbay with power.
    Healing,
    Idle,
    /// A boarder with nobody to fight, taking the room apart.
    Wrecking,
}

/// Fired and not landed yet. Whether it is dodged or stopped is decided
/// when it lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shot {
    pub from: Side,
    pub gun: GunId,
    pub aim: Aim,
    /// 0 for one that hangs outside a shut shell.
    pub lands_in: Beats,
    /// It hung outside a shut shell: no layer of the shield is in its way. A
    /// lead curtain is another thing, and gives one for the crew all the same.
    /// Only a gun that waits outside has such a shot.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_waited: bool,
}

/// What a side can ask of its vessel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// What no system asks for is not lost: it drives the guns.
    SetPower {
        dial: Dial,
        to: Power,
    },
    SwitchGun {
        gun: GunSlot,
        on: bool,
    },
    Aim {
        gun: GunSlot,
        at: Aim,
    },
    SetTrigger {
        gun: GunSlot,
        trigger: Trigger,
    },
    /// Every held gun that is ready fires on the next beat, and stays held.
    Volley,
    Send {
        person: PersonId,
        to: RoomId,
    },
    /// Jump away on the next beat. The drive has to be full.
    Leave,
    /// Take [`Order::Leave`] back, before a beat has run.
    Stay,
}

/// Why an order was not taken. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderRefusal {
    Over,
    NoSuchGun,
    /// The reactor has only this much not asked for.
    NotEnoughPower {
        free: Power,
    },
    /// The system, or the guns together, take no more than this.
    OverLevel {
        level: Level,
    },
    /// The gun cannot be aimed that way.
    WrongAim,
    /// The scanner does not show that part.
    PartNotSeen,
    NoSuchRoom,
    /// Not one of theirs, or not alive.
    NoSuchPerson,
    DriveNotReady,
    /// Nobody works the helm, or it is damaged.
    NoHelm,
    /// A spike gun with no spikes left.
    NoSpikes,
}

/// Something that happened on a beat, for the lines under the fight, the
/// alarms and the flashes. Told as the captain could see it: what the
/// scanner does not show is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moment {
    Fired {
        side: Side,
        gun: Option<GunId>,
    },
    /// `at` is the side that was shot at, here and below.
    Dodged {
        at: Side,
    },
    /// A layer stopped it, or went down to it.
    Stopped {
        at: Side,
    },
    Hit {
        at: Side,
        room: Option<RoomId>,
        hull: HullPoints,
    },
    /// A system lost its last working level.
    Down {
        on: Side,
        system: System,
    },
    /// And has one again.
    Up {
        on: Side,
        system: System,
    },
    Jammed {
        on: Side,
        room: Option<RoomId>,
    },
    StaticTook {
        on: Side,
        room: Option<RoomId>,
    },
    StaticCrawled {
        on: Side,
        from: RoomId,
        to: RoomId,
    },
    StaticGone {
        on: Side,
        room: RoomId,
    },
    Boarded {
        on: Side,
        room: RoomId,
        motes: u8,
    },
    BoardersGone {
        on: Side,
    },
    /// Under a third of their health, once each time they fall there.
    BadlyHurt {
        person: PersonId,
    },
    Died {
        name: CrewName,
        room: RoomId,
    },
    Learned {
        person: PersonId,
    },
    DriveReady {
        side: Side,
    },
    /// A shot of `from`'s hangs outside a shut shell until it opens.
    Waits {
        from: Side,
    },
    /// `by` sent back a shot that was coming at it, `shot` where the captain
    /// can tell which.
    Turned {
        by: Side,
        shot: Option<GunId>,
    },
    /// What a gun took out of the hull it was fired from.
    Burned {
        on: Side,
        room: Option<RoomId>,
        hull: HullPoints,
    },
    /// The layer that just stopped a shot is on the shield of `by` now.
    LayerKept {
        by: Side,
    },
    /// A layer went down for whoever a hit would have hurt.
    LayerForCrew {
        on: Side,
    },
    /// A line went no further than the first room.
    LineStopped {
        on: Side,
    },
    StaticKeptOut {
        on: Side,
        room: RoomId,
    },
    Ended(FightEnd),
}

/// A fight played to its end with nobody watching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FightReport {
    pub end: FightEnd,
    pub beats: Beats,
    /// The ship as it came out: hull, crew, skills and spikes. The dead are
    /// not aboard.
    pub ship: Ship,
    /// Who of the crew died.
    pub lost: Vec<CrewId>,
}
