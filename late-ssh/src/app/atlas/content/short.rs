//! Shorthand for the big tables: constructors that are only a type's fields
//! in order, so a drawing's rooms and an event's choices read as lists.

use super::model::{Choice, Effect, EventOutcome, Requirement, SafeChoice};
use crate::app::atlas::ship::blueprint::{Area, DoorPlan, RoomId, RoomPlan, RoomUse, System, Tile};

pub(super) const fn room(name: &'static str, floor: Area, holds: RoomUse) -> RoomPlan {
    RoomPlan { name, floor, holds }
}

pub(super) const fn system(name: &'static str, floor: Area, holds: System) -> RoomPlan {
    room(name, floor, RoomUse::System(holds))
}

/// Between two rooms, by their places in the list.
pub(super) const fn door(at: Tile, one: u8, other: u8) -> DoorPlan {
    DoorPlan {
        at,
        joins: (RoomId(one), RoomId(other)),
    }
}

/// A choice every ship is shown.
pub(super) const fn open(label: &'static str, outcomes: &'static [EventOutcome]) -> Choice {
    Choice {
        label,
        needs: None,
        outcomes,
    }
}

/// A choice only a ship that has what it takes is shown.
pub(super) const fn needing(
    label: &'static str,
    needs: Requirement,
    outcomes: &'static [EventOutcome],
) -> Choice {
    Choice {
        label,
        needs: Some(needs),
        outcomes,
    }
}

pub(super) const fn safe(label: &'static str, outcomes: &'static [EventOutcome]) -> SafeChoice {
    SafeChoice { label, outcomes }
}

pub(super) const fn ends(
    weight: u8,
    text: &'static str,
    effects: &'static [Effect],
) -> EventOutcome {
    EventOutcome {
        weight,
        text,
        effects,
    }
}
