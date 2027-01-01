//! Contract. A ship away from its base: a trip flown by hand, an
//! expedition, the way home on autopilot, a ship adrift. Each is a variant's
//! worth of [`Whereabouts`], so it is stored inside the captain and the ship
//! has one of them or none.
//!
//! The hull, the crew, the tank and the spikes are the ship's
//! (`ship/model.rs`), out here as at a base. What is only out here is where
//! the ship is and what is in its hold.
//!
//! [`Whereabouts`]: crate::app::atlas::ship::captain::Whereabouts

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage};
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::house::model::Deed;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{ExpeditionId, Level, SiegeId, WreckId};
use crate::app::atlas::voyage::rumour::Ring;
use crate::app::atlas::world::{Coord, Danger, Dice, Distance, SiteSlot};

/// A trip with the captain at the helm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voyage {
    /// The base it left, where a wrecked ship is towed.
    pub from: Coord,
    pub at: Coord,
    /// Where it jumped in from, and where it goes when it jumps away from a
    /// fight. That jump takes no fuel. The base, before the first jump.
    pub came_from: Coord,
    pub cargo: Cargo,
    pub now: Situation,
    /// The dark sectors this trip lit, in order. One that was lit when the
    /// ship came is none, whatever the night did to it in the meantime.
    pub lit: Vec<Coord>,
    pub launched_at: DateTime<Utc>,
    pub(in crate::app::atlas) dice: Dice,
}

/// What is in the hold. Not the captain's until the ship docks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cargo {
    pub salvage: Salvage,
    pub items: Vec<Item>,
}

/// What a ship on a trip is in the middle of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Situation {
    /// Nothing: it can jump, scan, open a lock, dock.
    Clear,
    /// The choice is not made yet.
    Event {
        event: EventId,
    },
    Fight {
        fight: Box<Fight>,
        stakes: Stakes,
    },
}

/// What winning a fight is worth, and what losing it means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stakes {
    /// The sector's own nest.
    Nest,
    /// An event turned into it.
    Event {
        event: EventId,
    },
    /// A wave of a siege. Winning lights nothing and counts once a captain.
    Siege {
        siege: SiegeId,
    },
    /// One of the captain's hunts of the day (`voyage::hunt`), in a lit
    /// sector. Winning lights nothing.
    Hunt,
    /// The shade on a dim sector, for the pay of a hunt. The first to win
    /// holds it, or takes it back if the night fell in the middle of the
    /// fight. It took no jump to begin, so none is given back.
    Hold,
    /// The shade in a sector the dark took. It pays as a nest does, also when
    /// somebody else takes the sector back first.
    TakeBack,
    /// One of the Old Signal's voices.
    Voice {
        voice: VoiceId,
    },
    Heart,
}

/// A fight that is the whole house's. A captain who did not win theirs has
/// no other go at the same one that day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedFight {
    Siege { siege: SiegeId },
    Voice { voice: VoiceId },
    Heart,
}

/// How a trip ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoyageEnd {
    /// At a base with what it carried, now in the bank and the locker.
    Docked { at: Coord, banked: Cargo },
    /// Out of fuel, cargo still aboard ([`Adrift`]).
    Adrift { at: Coord },
    /// A fight lost. The ship is at the base it left with its hull patched
    /// to a third; the cargo is a wreck on the map, unless there was none.
    Wrecked { at: Coord, by: FoeId },
}

/// A ship with no fuel, away from a base. Another captain's fuel turns it
/// back into a [`Voyage`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adrift {
    pub voyage: Voyage,
    pub since: DateTime<Utc>,
    /// When a tow brings it to its base for half the cargo.
    pub tow_at: DateTime<Utc>,
}

/// A trip handed to the autopilot, which meets nothing and keeps the cargo,
/// or a ship on its tow from a base with no road home.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Homeward {
    pub to: Coord,
    pub from: Coord,
    pub cargo: Cargo,
    pub left_at: DateTime<Utc>,
    pub lands_at: DateTime<Utc>,
}

/// A ship out on its own, to one sector and back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expedition {
    pub id: ExpeditionId,
    pub from: Coord,
    pub target: Coord,
    /// All of its luck, drawn at launch.
    pub luck: RollSeed,
    pub left_at: DateTime<Utc>,
    pub lands_at: DateTime<Utc>,
}

/// What an expedition came back with, kept until its captain reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpeditionReport {
    pub flown: Expedition,
    pub end: ExpeditionEnd,
    /// Banked already.
    pub brought: Cargo,
    /// The sites it is the finder of.
    pub finds: Vec<SiteSlot>,
    /// The rumours it came back with, as they were told.
    #[serde(default)]
    pub heard: Vec<Ring>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpeditionEnd {
    /// It beat what was there, and the sector is lit.
    Won { foe: FoeId },
    /// It beat the shade on a dim sector, which is lit as before.
    Held { foe: FoeId },
    /// It beat the shade in one the dark had taken, which is lit again.
    TookBack { foe: FoeId },
    /// An event, by its safe choice the first time a ship comes to it. The
    /// sector is scouted: it takes a captain to settle it.
    Event { event: EventId },
    /// Nothing was there. The sector is lit.
    Still,
    /// It lost or fled, and came home hurt. A dark sector is scouted; one the
    /// dark is on, or took, is as it was.
    TurnedBack { foe: FoeId },
    /// Somebody else had lit the sector by the time it came.
    AlreadyLit,
    /// There was only static: it is the source, and the house had not taken
    /// its bearings. The ship is as it left and nothing is known.
    Static,
}

/// What a dark sector holds, the same for whoever comes
/// (`encounter::holds`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holds {
    pub encounter: Encounter,
    /// Every storm sector has one but the source, and so has the doorstep.
    pub condition: Option<ConditionId>,
    /// Stays when the sector is lit, until somebody opens it.
    pub lock: Option<LockId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encounter {
    Nest(FoeId),
    Event(EventId),
    /// Nothing but the site.
    Still,
    /// The source. The ship arrives [`Situation::Clear`] and picks what it
    /// faces ([`HelmOrder::Face`]); the sector is lit when the heart falls.
    OldSignal,
}

/// What came with the dark to a sector it is on or took, the same for
/// whoever comes (`encounter::shade`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shade {
    pub foe: FoeId,
    pub condition: Option<ConditionId>,
}

/// What a captain may be shown of a sector (`encounter::known`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// A danger that may be a step out, unless it is `exact`.
    Dark {
        forecast: Danger,
        exact: bool,
    },
    Scouted(Holds),
    /// `lock` is one nobody has opened yet, and `shade` what is on a dim
    /// one.
    Lit {
        lock: Option<LockId>,
        shade: Option<Shade>,
    },
    /// The dark took it back. What was found there is still on the map.
    Taken(Shade),
}

/// The cargo of a lost ship, where it fell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wreck {
    pub id: WreckId,
    pub at: Coord,
    pub cargo: Cargo,
    pub fell_at: DateTime<Utc>,
}

/// What a captain asks of a ship that is out, or about to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelmOrder {
    /// Leave `from`, a base joined through lit space to the one the ship is
    /// docked at, with the captain at the helm.
    Launch {
        from: Coord,
    },
    /// To a sector beside this one, for a jump of fuel.
    Jump {
        to: Coord,
    },
    /// Spend a jump of fuel to look. At a dark sector beside this one: it is
    /// scouted, for everyone. At the lit one the ship is in: a chance at the
    /// next hidden site.
    Scan {
        at: Coord,
    },
    Choose(ChoiceId),
    OpenLock,
    /// At the base the ship is at.
    Dock,
    /// Let the autopilot bring the ship to its nearest base.
    HandOver,
    /// Adrift: lose the cargo and be home at once.
    AbandonCargo,
    /// Send the docked ship to one sector on its own. The service draws the
    /// id.
    SendOut {
        id: ExpeditionId,
        target: Coord,
    },
    /// Fight a wave of the siege here, or at the base the ship is docked at.
    Defend {
        siege: SiegeId,
    },
    /// Fight the shade on the dim sector the ship is in.
    Hold,
    Face(Facing),
    /// From the counter of the station the ship is at, for its price in the
    /// bank. It goes in the hold.
    Buy {
        item: Item,
    },
    /// Have the docked ship towed home from a base with no road to it. It
    /// costs nothing but the time.
    TowHome,
}

/// Which part of the Old Signal to fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    Voice(VoiceId),
    Heart,
}

/// One of an event's choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChoiceId {
    Safe,
    /// By its place in `EventSpec::bold`.
    Bold(u8),
}

/// What an order at the helm came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelmDone {
    /// For the service to write and log, in order.
    pub deeds: Vec<Deed>,
    pub told: Told,
    /// The rumours that came with it, for the captain alone.
    pub heard: Vec<Ring>,
}

/// What the captain is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Launched,
    /// The ship is in a new sector; `Voyage::now` says what it met.
    Arrived {
        met: Option<Encounter>,
    },
    Scanned(Holds),
    /// The sector the ship has jumped to, or scanned, is static: it is the
    /// source, and the house has not taken its bearings (`house::bearing`).
    /// Nothing is found or known, and a ship that is in it can go on or home.
    Static,
    /// A scan of a lit sector, and the site it turned up.
    Searched {
        site: Option<SiteSlot>,
    },
    /// The words of the outcome and what came of it, as much as there was
    /// room for.
    Chosen {
        text: &'static str,
        gained: Cargo,
    },
    /// Somebody else settled the event first, or the world is finished. The
    /// ship is free to go on, with nothing for it.
    EventGone,
    Unlocked {
        lock: LockId,
        gained: Cargo,
    },
    /// A fight is over. `ended` is how the trip did, if the fight ended it.
    Fought {
        end: FightEnd,
        gained: Cargo,
        ended: Option<VoyageEnd>,
    },
    Ended(VoyageEnd),
    /// Past a nest without waking it. The sector is as dark as it was, and
    /// the ship is in it.
    SlippedPast {
        foe: FoeId,
    },
    FuelPassed {
        fuel: Fuel,
    },
    /// A wave of a siege, a part of the Old Signal, or a hunt or a shade the
    /// ship has come to: the fight is on.
    Faced {
        foe: FoeId,
    },
    HandedOver {
        lands_at: DateTime<Utc>,
    },
    SentOut {
        lands_at: DateTime<Utc>,
    },
    Bought {
        item: Item,
        price: Salvage,
    },
    /// On the way home from a base with no road.
    Towed {
        lands_at: DateTime<Utc>,
    },
}

/// Why an order at the helm was not taken. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelmRefusal {
    /// No launches: the atlas is finished.
    WorldClosed,
    NotDocked,
    NotOut,
    NotAdrift,
    /// A fight or an event comes first.
    Busy,
    NotABase {
        at: Coord,
    },
    /// No way to that base through lit space.
    NoLitWay {
        to: Coord,
    },
    /// The hull is at zero.
    NeedsRepair,
    /// Nobody aboard.
    NoCrew,
    NoFuel,
    NotBeside {
        to: Coord,
    },
    /// The scanner is not built up to it.
    WeakScanner {
        needs: Level,
    },
    NothingToScan,
    /// The event does not have it, or the ship has not what it takes or costs
    /// (`event::lack`).
    NoSuchChoice,
    NoLock,
    LockWants(LockId),
    /// An expedition is farther than the tank reaches one way; the way home
    /// is on the house.
    OutOfRange {
        distance: Distance,
        tank: Fuel,
    },
    /// Home, or a base.
    NothingThere,
    NoSiege,
    /// The dark is not on this sector, or not any more.
    NotDim,
    /// They have won their fight in this one.
    AlreadyWon,
    /// They have fought this one today and did not win it.
    TriedToday,
    /// They are at the source, and all they hear is static until the house has
    /// taken its bearings.
    NoFix,
    /// That voice is silent, or the heart is shut.
    NotSinging,
    /// Nobody is adrift there.
    NobodyAdrift,
    /// No counter is open where the ship is: no station, or none that is lit.
    NoStation,
    /// This station does not keep it.
    NotKept,
    /// They have one already: fitted, in the hold, in the locker or in a
    /// wreck of theirs that nobody has recovered.
    HaveOne,
    NotEnoughSalvage {
        cost: Salvage,
        have: Salvage,
    },
    /// No room for a gun or a part.
    HoldFull,
    /// The ship is home, or can be moved there at once.
    RoadHome,
}

/// The clock a rule goes by.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub now: DateTime<Utc>,
    /// How long an hour of flight takes (`Config::atlas_hour`).
    pub hour: Duration,
}
