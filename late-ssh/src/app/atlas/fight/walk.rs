//! Getting about inside a vessel: a step a beat, through the doors, the
//! shortest way. A step is one row or [`WALK_COLUMNS`] columns.

use crate::app::atlas::ship::blueprint::{Area, Blueprint, RoomId, Tile, WALK_COLUMNS};

/// Farther than any walk there is.
const NO_WAY: u32 = u32::MAX / 2;

/// Beats to walk from one tile to another with nothing between them.
fn beats(from: Tile, to: Tile) -> u32 {
    u32::from(from.y.abs_diff(to.y))
        + u32::from(from.x.abs_diff(to.x)).div_ceil(u32::from(WALK_COLUMNS))
}

/// The place to stand in a room: the free tile nearest its middle, or the
/// middle when it is full.
pub(super) fn post(floor: Area, taken: impl Fn(Tile) -> bool) -> Tile {
    let middle = middle(floor);
    floor
        .tiles()
        .filter(|tile| !taken(*tile))
        .min_by_key(|tile| (beats(middle, *tile), tile.x.abs_diff(middle.x)))
        .unwrap_or(middle)
}

pub(super) fn middle(floor: Area) -> Tile {
    Tile {
        x: floor.x + (floor.columns - 1) / 2,
        y: floor.y + (floor.rows - 1) / 2,
    }
}

/// Whether a door or the floor of a room is right here.
fn touches(drawn: &Blueprint, at: Tile, room: RoomId) -> bool {
    if drawn.rooms[usize::from(room.0)].floor.contains(at) {
        return true;
    }
    drawn
        .doors
        .iter()
        .any(|door| door.at == at && (door.joins.0 == room || door.joins.1 == room))
}

/// The way to one tile of one room from everywhere else aboard.
pub(super) struct Way {
    drawn: &'static Blueprint,
    to: Tile,
    room: RoomId,
    /// Beats from each door on, by the doors' order in the blueprint.
    from_doors: Vec<u32>,
}

impl Way {
    pub(super) fn new(drawn: &'static Blueprint, room: RoomId, to: Tile) -> Way {
        let mut cost: Vec<u32> = drawn
            .doors
            .iter()
            .map(|door| match touches(drawn, door.at, room) {
                true => beats(door.at, to),
                false => NO_WAY,
            })
            .collect();
        loop {
            let mut settled = true;
            for (here, door) in drawn.doors.iter().enumerate() {
                for (next, other) in drawn.doors.iter().enumerate() {
                    let shared = [door.joins.0, door.joins.1]
                        .iter()
                        .any(|room| *room == other.joins.0 || *room == other.joins.1);
                    let through = beats(door.at, other.at) + cost[next];
                    if here != next && shared && through < cost[here] {
                        cost[here] = through;
                        settled = false;
                    }
                }
            }
            if settled {
                break;
            }
        }
        Way {
            drawn,
            to,
            room,
            from_doors: cost,
        }
    }

    /// The way to the middle of a room.
    pub(super) fn into_room(drawn: &'static Blueprint, room: RoomId) -> Way {
        Way::new(drawn, room, middle(drawn.rooms[usize::from(room.0)].floor))
    }

    /// Beats it takes from `at`.
    pub(super) fn beats(&self, at: Tile) -> u32 {
        if touches(self.drawn, at, self.room) {
            return beats(at, self.to);
        }
        ways(self.drawn, at)
            .map(|(door, _)| self.past(at, door))
            .min()
            .unwrap_or(NO_WAY)
    }

    /// Where somebody at `at` is a beat later.
    pub(super) fn step(&self, at: Tile) -> Tile {
        if touches(self.drawn, at, self.room) {
            return stride(
                self.drawn.rooms[usize::from(self.room.0)].floor,
                at,
                self.to,
            );
        }
        // Of two ways as long, on through the door nearer to the end: back out
        // of the one just come in by looks no longer.
        let nearest = ways(self.drawn, at)
            .min_by_key(|(door, _)| (self.past(at, *door), self.from_doors[*door]));
        match nearest {
            Some((door, floor)) => stride(floor, at, self.drawn.doors[door].at),
            // Every room of a blueprint can be walked to.
            None => at,
        }
    }

    fn past(&self, at: Tile, door: usize) -> u32 {
        beats(at, self.drawn.doors[door].at) + self.from_doors[door]
    }
}

/// The doors of the room somebody at `at` is in, each with the floor that
/// leads to it. In a doorway that is both of its rooms.
fn ways(drawn: &Blueprint, at: Tile) -> impl Iterator<Item = (usize, Area)> {
    drawn
        .rooms
        .iter()
        .enumerate()
        .filter(move |(room, _)| touches(drawn, at, RoomId(*room as u8)))
        .flat_map(move |(room, plan)| {
            let here = RoomId(room as u8);
            drawn
                .doors
                .iter()
                .enumerate()
                .filter(move |(_, door)| {
                    door.at != at && (door.joins.0 == here || door.joins.1 == here)
                })
                .map(move |(door, _)| (door, plan.floor))
        })
}

/// One beat's worth towards a tile of a floor or a door of it.
fn stride(floor: Area, at: Tile, to: Tile) -> Tile {
    let first = pace(floor, at, to);
    if first.y != at.y {
        return first;
    }
    let mut here = first;
    for _ in 1..WALK_COLUMNS {
        // A stride ends in the doorway it was for.
        if here == to {
            break;
        }
        let next = pace(floor, here, to);
        if next.y != here.y {
            break;
        }
        here = next;
    }
    here
}

/// One tile towards `to` without going through a wall.
fn pace(floor: Area, at: Tile, to: Tile) -> Tile {
    let columns = floor.x..floor.x + floor.columns;
    let rows = floor.y..floor.y + floor.rows;
    let across = Tile {
        x: nearer(at.x, to.x),
        y: at.y,
    };
    let down = Tile {
        x: at.x,
        y: nearer(at.y, to.y),
    };
    if !floor.contains(at) {
        // In a doorway: onto the floor first.
        return if columns.contains(&at.x) {
            Tile {
                x: at.x,
                y: nearer(at.y, rows.start.max(at.y.min(rows.end - 1))),
            }
        } else {
            Tile {
                x: nearer(at.x, columns.start.max(at.x.min(columns.end - 1))),
                y: at.y,
            }
        };
    }
    // A door in a side wall is walked into along its row, one in the floor
    // or the ceiling along its column.
    let side_door = !columns.contains(&to.x);
    match (side_door, at.x == to.x, at.y == to.y) {
        (true, _, false) => down,
        (true, _, true) | (false, false, _) => across,
        (false, true, _) => down,
    }
}

/// `from`, one closer to `to`.
fn nearer(from: u8, to: u8) -> u8 {
    match from.cmp(&to) {
        std::cmp::Ordering::Less => from + 1,
        std::cmp::Ordering::Equal => from,
        std::cmp::Ordering::Greater => from - 1,
    }
}
