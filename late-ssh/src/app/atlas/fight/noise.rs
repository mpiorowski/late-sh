//! Static in the rooms of a vessel, on one beat: it burns whoever stands in
//! it, eats the hull of a room that takes power, starves where none is taken,
//! and crawls through the doors to where some is.

use super::crew;
use super::gauge::{self, Reading};
use super::model::{Moment, Static, Vessel};
use super::numbers;
use super::told::Told;
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse};
use crate::app::atlas::unit::{Beats, HullPoints};
use crate::app::atlas::world::Dice;

pub(super) fn spread(
    vessel: &mut Vessel,
    reading: &Reading,
    beat: Beats,
    dice: &mut Dice,
    told: &mut Told,
) {
    fall(vessel, reading, beat, dice, told);
    if vessel.rooms.iter().all(|room| room.noise.is_none()) {
        return;
    }
    let on = gauge::owner(vessel);
    let noisy: Vec<RoomId> = (0..vessel.rooms.len())
        .filter(|place| vessel.rooms[*place].noise.is_some())
        .map(|place| RoomId(place as u8))
        .collect();
    for from in noisy {
        burn(vessel, from, beat, told);
        if !feeds(vessel, reading, from) {
            let starved = gauge::share(beat, numbers::STATIC_STARVED);
            crew::quieten(vessel, from, starved, told);
            continue;
        }
        let Some(noise) = &mut vessel.rooms[usize::from(from.0)].noise else {
            continue;
        };
        noise.crawls_in.0 = noise.crawls_in.0.saturating_sub(1);
        if noise.crawls_in > Beats(0) {
            continue;
        }
        noise.crawls_in = crawls_in(reading);
        let strength = noise.strength;
        vessel.hull.0 = vessel.hull.0.saturating_sub(numbers::STATIC_EATS);
        told.tell(Moment::Hit {
            at: on,
            room: told.room(on, from),
            hull: HullPoints(numbers::STATIC_EATS),
        });
        let open: Vec<RoomId> = vessel
            .design
            .blueprint()
            .doors
            .iter()
            .filter_map(|door| match door.joins {
                (one, other) if one == from => Some(other),
                (one, other) if other == from => Some(one),
                _ => None,
            })
            .filter(|room| {
                vessel.rooms[usize::from(room.0)].noise.is_none()
                    && feeds(vessel, reading, *room)
                    && !kept_out(vessel, reading, *room)
            })
            .collect();
        if open.is_empty() {
            continue;
        }
        let to = *dice.pick(&open);
        vessel.rooms[usize::from(to.0)].noise = Some(Static {
            strength,
            crawls_in: crawls_in(reading),
        });
        told.tell_inside(on, Moment::StaticCrawled { on, from, to });
    }
}

/// Static out of the air, where the condition of the sector makes it fall.
fn fall(vessel: &mut Vessel, reading: &Reading, beat: Beats, dice: &mut Dice, told: &mut Told) {
    let Some(every) = reading.weather.static_falls else {
        return;
    };
    if beat.0.saturating_add(1).is_multiple_of(every) {
        let room = dice.below(vessel.rooms.len() as u64);
        settle(vessel, reading, RoomId(room as u8), told);
    }
}

/// Static out of the air about a foe: it comes down on one of the ship's
/// systems, and finds nothing on one that is dark.
pub(super) fn drift(vessel: &mut Vessel, reading: &Reading, dice: &mut Dice, told: &mut Told) {
    let systems: Vec<RoomId> = (0..vessel.rooms.len())
        .map(|place| RoomId(place as u8))
        .filter(
            |room| match vessel.design.blueprint().rooms[usize::from(room.0)].holds {
                RoomUse::System(_) => true,
                RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => false,
            },
        )
        .collect();
    let room = *dice.pick(&systems);
    if feeds(vessel, reading, room) {
        settle(vessel, reading, room, told);
    }
}

/// Static takes a room, or what is there is as strong as new. A room it is
/// kept out of it leaves alone.
pub(super) fn settle(vessel: &mut Vessel, reading: &Reading, room: RoomId, told: &mut Told) {
    let on = gauge::owner(vessel);
    if kept_out(vessel, reading, room) {
        told.tell_inside(on, Moment::StaticKeptOut { on, room });
        return;
    }
    let state = &mut vessel.rooms[usize::from(room.0)];
    match &mut state.noise {
        Some(noise) => noise.strength = numbers::STATIC_WHOLE,
        None => {
            state.noise = Some(Static {
                strength: numbers::STATIC_WHOLE,
                crawls_in: crawls_in(reading),
            });
            told.tell(Moment::StaticTook {
                on,
                room: told.room(on, room),
            });
        }
    }
}

/// Beats between two crawls aboard this vessel.
pub(super) fn crawls_in(reading: &Reading) -> Beats {
    let slower = numbers::STATIC_CRAWLS * (100 + reading.bends.slower_static) / 100;
    Beats((slower * 100 / (100 + reading.weather.faster_static)).max(1))
}

/// Whether static has something to feed on in a room.
fn feeds(vessel: &Vessel, reading: &Reading, room: RoomId) -> bool {
    match vessel.design.blueprint().rooms[usize::from(room.0)].holds {
        RoomUse::System(system) => reading.takes.get(system) > 0,
        RoomUse::Heart => true,
        RoomUse::Helm | RoomUse::Plain => false,
    }
}

/// Whether a part keeps static out of a room.
fn kept_out(vessel: &Vessel, reading: &Reading, room: RoomId) -> bool {
    match vessel.design.blueprint().rooms[usize::from(room.0)].holds {
        RoomUse::System(system) => reading.bends.keeps_static_out == Some(system),
        RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => false,
    }
}

/// Static burns whoever stands in it, motes as well as crew.
fn burn(vessel: &mut Vessel, room: RoomId, beat: Beats, told: &mut Told) {
    let burns = gauge::share(beat, numbers::STATIC_BURNS);
    if burns == 0 {
        return;
    }
    let floor = vessel.design.blueprint().rooms[usize::from(room.0)].floor;
    for one in 0..vessel.people.len() {
        if floor.contains(vessel.people[one].at) {
            crew::hurt(vessel, one, burns, told);
        }
    }
    crew::bury(vessel, room, told);
}
