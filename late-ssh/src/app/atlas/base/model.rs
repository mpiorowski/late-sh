//! Contract. Where ships leave from: how far an outpost is built, and what a
//! base has to sell.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::expedition::{BadGround, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{CrewId, Item, Recruit};
use crate::app::atlas::unit::Spikes;
use crate::app::atlas::world::Coord;

/// How far a standing outpost is built. Each does all the one before it
/// does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutpostLevel {
    /// A base: launch, repair, refuel, fit, bank.
    Post,
    /// Cheaper repairs, and a store.
    Yard,
    /// Exact forecasts and free scans around it.
    Beacon,
}

/// An outpost on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutpostState {
    /// Started, and not a base yet.
    Rising { paid: Salvage },
    /// A base. `toward_next` is nothing at [`OutpostLevel::Beacon`].
    Standing {
        level: OutpostLevel,
        toward_next: Salvage,
    },
    /// Lost to a siege: no base until it is paid for again, as a post.
    Fallen { paid: Salvage },
}

/// A ware's place on the shelf of one base on one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WareSlot(pub u8);

/// What one base sells on one day (UTC), the same for everyone who comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stock {
    pub base: Coord,
    pub day: NaiveDate,
    /// By [`WareSlot`].
    pub wares: Vec<Ware>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ware {
    pub good: Good,
    pub price: Salvage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Good {
    Item(Item),
    Spikes(Spikes),
    Crew(Recruit),
    Design(HullId),
}

/// What a captain asks for at the base their ship is docked at. Places in
/// the ship and the locker are counted from zero.
///
/// [`Fit`](DockOrder::Fit) and the two that take out also work on a trip while
/// nothing is going on. The loose things are the ones in the hold then, and
/// `locker` is a place in there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockOrder {
    /// Move to another base through lit space, for nothing.
    MoveTo {
        base: Coord,
    },
    /// The whole hull. The first of the day is free.
    Repair,
    /// The whole tank. The first of the day is free.
    Refuel,
    /// The whole crew back to health.
    Heal,
    /// From the locker into the first free slot of its kind.
    Fit {
        locker: u8,
    },
    /// Back into the locker.
    TakeOutGun {
        slot: u8,
    },
    TakeOutPart {
        slot: u8,
    },
    SellSpare {
        locker: u8,
    },
    Buy {
        ware: WareSlot,
    },
    /// The next level.
    UpgradeSystem(System),
    /// The next point of power.
    UpgradeReactor,
    /// Fly another design of theirs. What does not fit goes to the locker.
    SwitchDesign(HullId),
    LetGo {
        crew: CrewId,
    },
}

/// Why it was not done. Nothing changed and nothing was spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockRefusal {
    /// Or, for what can be done on a trip, in a fight or an event.
    NotDocked,
    NotABase,
    NoLitWay,
    /// Whole, full or healthy already.
    NothingToDo,
    NotEnoughSalvage {
        cost: Salvage,
        have: Salvage,
    },
    /// No such slot, spare, ware or crew member.
    NoSuchThing,
    /// Every slot of that kind is taken, or on a trip every place in the hold.
    NoFreeSlot,
    /// A ship fits one of each signature thing, and this one has it.
    FittedAlready,
    /// The base has no store.
    NoStore,
    BoughtAlready,
    CrewFull,
    /// The last of the crew does not leave.
    LastCrew,
    FullSize,
    /// They have not got that design, or have it already.
    Design,
}

/// Why salvage did not go into an outpost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutpostRefusal {
    BadGround(BadGround),
    /// A station is there, and its keeper wants no base on the doorstep.
    OnStation,
    /// The ship is not there on a trip, with nothing else going on.
    NotThere,
    NoOutpost,
    /// A beacon takes no more.
    FullSize,
    /// The atlas is finished.
    WorldClosed,
    NotEnoughSalvage {
        cost: Salvage,
        have: Salvage,
    },
}
