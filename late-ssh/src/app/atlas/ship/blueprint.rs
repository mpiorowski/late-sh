//! Contract. A drawn vessel: the picture and the rooms in it. Hulls, dead
//! ships and glyphs are all one of these; a glyph's rooms are the parts of
//! its body.
//!
//! One coordinate everywhere: a [`Tile`] is one character of the drawing,
//! from its top left. The screen draws by it, clicks map to it and crew
//! walk by it. A character is about twice as tall as it is wide, so a beat
//! of walking covers one row or [`WALK_COLUMNS`] columns.
//!
//! What a blueprint has to hold, for the tests of `content/`:
//! - it is no wider and no taller than its side of the screen
//!   ([`HULL_ART`], [`FOE_ART`]);
//! - rooms lie inside the drawing and do not overlap;
//! - a door touches both of its rooms, side to side or top to bottom, and
//!   every room can be walked to from every other one;
//! - no use but [`RoomUse::Plain`] appears twice;
//! - in a ship the inside of a room and a door are blank in the drawing:
//!   the walls are art, and what stands in a room is drawn by the screen.
//!   A glyph's body fills its parts.
//!
//! A ship's nose points at its enemy: hulls face right, foes face left.

use serde::{Deserialize, Serialize};

/// Columns of a drawing one beat of walking covers; a row is one beat.
pub const WALK_COLUMNS: u8 = 2;

/// The widest and tallest a drawing may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtSize {
    pub columns: u8,
    pub rows: u8,
}

/// The room a captain's ship has on the left of the fight. With
/// [`FOE_ART`] it fits the page of an 80 by 24 terminal.
pub const HULL_ART: ArtSize = ArtSize {
    columns: 42,
    rows: 13,
};
/// The room an enemy has on the right.
pub const FOE_ART: ArtSize = ArtSize {
    columns: 32,
    rows: 13,
};

/// One character of a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Tile {
    pub x: u8,
    pub y: u8,
}

/// The floor of a room, walls not included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: u8,
    pub y: u8,
    pub columns: u8,
    pub rows: u8,
}

impl Area {
    pub const fn new(x: u8, y: u8, columns: u8, rows: u8) -> Area {
        Area {
            x,
            y,
            columns,
            rows,
        }
    }

    pub fn contains(self, tile: Tile) -> bool {
        (self.x..self.x + self.columns).contains(&tile.x)
            && (self.y..self.y + self.rows).contains(&tile.y)
    }

    /// Every tile of the floor, a row at a time.
    pub fn tiles(self) -> impl Iterator<Item = Tile> {
        (self.y..self.y + self.rows)
            .flat_map(move |y| (self.x..self.x + self.columns).map(move |x| Tile { x, y }))
    }
}

/// A room's place in [`Blueprint::rooms`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RoomId(pub u8);

/// A system: something with a level that takes power. A vessel has at most
/// one room for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum System {
    /// Its level is the most power the fitted guns can take together.
    Guns,
    Shields,
    Engines,
    Scanner,
    Medbay,
}

/// What a room is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoomUse {
    System(System),
    /// Takes no power. With nobody at it, or with it damaged, the vessel
    /// neither dodges nor jumps. A body without a helm steers itself.
    Helm,
    /// Where a body's power comes from: each level of damage here takes one
    /// power off its reactor. No hull has one: a ship's reactor is not in a
    /// room.
    Heart,
    /// Nothing, and static has nothing to feed on in it.
    Plain,
}

/// A room, or a part of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomPlan {
    /// What the screen calls it: "guns", "throat".
    pub name: &'static str,
    pub floor: Area,
    pub holds: RoomUse,
}

/// The way between two rooms. Crew and motes walk through it and static
/// crawls through it; there is no other way from room to room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorPlan {
    pub at: Tile,
    pub joins: (RoomId, RoomId),
}

/// A drawn vessel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blueprint {
    /// The drawing, a row each, one column a character.
    pub art: &'static [&'static str],
    /// By [`RoomId`].
    pub rooms: &'static [RoomPlan],
    pub doors: &'static [DoorPlan],
}
