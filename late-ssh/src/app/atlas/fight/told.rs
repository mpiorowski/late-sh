//! What a beat tells: the moments in order, each cut to what the captain's
//! scanner shows.

use super::model::{Moment, Side};
use super::sight;
use crate::app::atlas::ship::blueprint::RoomId;
use crate::app::atlas::unit::Level;

pub(super) struct Told {
    moments: Vec<Moment>,
    /// How far the captain sees on this beat.
    sight: Level,
}

impl Told {
    pub(super) fn new(sight: Level) -> Told {
        Told {
            moments: Vec::new(),
            sight,
        }
    }

    /// Something anybody would notice.
    pub(super) fn tell(&mut self, moment: Moment) {
        self.moments.push(moment);
    }

    /// Something in a room of `on`'s, told only by a scanner that shows it.
    pub(super) fn tell_inside(&mut self, on: Side, moment: Moment) {
        if self.sees_rooms(on) {
            self.moments.push(moment);
        }
    }

    /// The room, if the captain can tell which it was.
    pub(super) fn room(&self, on: Side, room: RoomId) -> Option<RoomId> {
        self.sees_rooms(on).then_some(room)
    }

    /// Whether the captain knows which gun of `side`'s went off.
    pub(super) fn sees_guns(&self, side: Side) -> bool {
        match side {
            Side::Captain => true,
            Side::Foe => self.sight >= sight::SEES_GUNS,
        }
    }

    fn sees_rooms(&self, on: Side) -> bool {
        match on {
            Side::Captain => true,
            Side::Foe => self.sight >= sight::SEES_PARTS,
        }
    }

    pub(super) fn into_moments(self) -> Vec<Moment> {
        self.moments
    }
}
