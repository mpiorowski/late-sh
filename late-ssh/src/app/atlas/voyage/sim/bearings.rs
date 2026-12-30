//! What a house does for its bearings. Past the wall there is one to take
//! every day until the fix, and one new sector is all it takes: so the first
//! captain of the day whose ship is up to it lights the calmest there is, and
//! that comes before their hunts. The others play as on any day. Before the fix
//! the source is a dark sector like any other to them, until a ship of theirs
//! has burnt fuel on it and heard static: then all of them keep away from it.

use super::captain::starts;
use super::chronicle::{Day, NoBearing, Place, Trouble, Wrong};
use super::house::House;
use super::ways::{Way, dark_ways};
use crate::app::atlas::base::outpost;
use crate::app::atlas::expedition::{Bases, Survey};
use crate::app::atlas::voyage::encounter::Belt;
use crate::app::atlas::voyage::hunt;
use crate::app::atlas::world::Coord;

/// How many ships a house has go for one bearing: when so many have come to
/// nothing, it is for tomorrow.
const TRIES: usize = 3;

/// What the captains at the helm made of a day with no bearing yet, each as
/// they looked in: how many looked, could have flown to new ground past the
/// wall, dared to, and left for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Lookout {
    pub looked: usize,
    pub reached_by: usize,
    pub dared_by: usize,
    pub tried_by: usize,
}

impl Lookout {
    /// Why such a day gave none.
    pub(super) fn why(self) -> NoBearing {
        match (self.looked, self.reached_by, self.dared_by, self.tried_by) {
            (.., tried_by @ 1..) => NoBearing::NotLit { tried_by },
            (0, ..) => NoBearing::NobodyLooked,
            (_, 0, ..) => NoBearing::NoGround,
            (_, reached_by, 0, _) => NoBearing::NobodyDared { reached_by },
            (_, _, dared_by, _) => NoBearing::NobodyWent { dared_by },
        }
    }
}

impl House {
    pub(super) fn knows_source(&self) -> bool {
        self.map.bearings.is_fix()
    }

    pub(super) fn source(&self) -> Coord {
        Coord::all()
            .find(|at| self.map.world.is_source(*at))
            .expect("a world has a source")
    }

    /// A ship of theirs was at `at`, or looked at it, for nothing but static. It
    /// is told around.
    pub(super) fn hear_static(&mut self, player: Place, at: Coord) {
        self.static_at = Some(at);
        self.trouble(Some(player), Wrong::OnlyStatic);
    }

    /// Whether they know of nothing but static at `at`, as it is until the fix.
    pub(super) fn is_known_static(&self, at: Coord) -> bool {
        self.static_at == Some(at) && !self.knows_source()
    }

    /// Whether the house is past the wall, short of its fix, and has no bearing
    /// of `day`.
    fn lacks_bearing(&self, day: Day) -> bool {
        let mut bearings = self.map.bearings;
        self.is_open()
            && bearings.taken() > 0
            && bearings.take(day.midnight().date_naive()).is_some()
    }

    /// Ground past the wall that nobody has lit yet, for all they know.
    fn is_new_ground(&self, at: Coord) -> bool {
        let is_new = match self.map.chart.survey(at) {
            Survey::Dark | Survey::Scouted => true,
            Survey::Lit { .. } | Survey::Taken { .. } => false,
        };
        is_new && at.is_deep() && !self.is_known_static(at)
    }

    /// The calmest of the new ground that they would go into: no more than a
    /// step past what the ship is a match for, as with the rings.
    fn new_ground(&self, player: Place, starts: &[Coord], bases: &Bases) -> Vec<Way> {
        let ship = &self.players[player].captain.ship;
        let is_up_to_it = hunt::fit(ship) as usize + 1 >= Belt::Deep as usize;
        if !is_up_to_it || !self.dared(player).contains(&Belt::Deep) {
            return Vec::new();
        }
        let mut open = dark_ways(&self.map.chart, bases, starts, ship.tank, |at| {
            self.is_new_ground(at) && self.dares(player, at)
        });
        let calmest = open.iter().map(|way| self.shown(way.to)).min();
        open.retain(|way| Some(self.shown(way.to)) == calmest);
        open
    }

    /// Where they would light the house's bearing of the day, from a base.
    /// Nowhere when it has it, or when enough ships have tried.
    pub(super) fn to_light(&self, player: Place) -> Vec<Way> {
        let Some(docked) = self.base(player) else {
            return Vec::new();
        };
        if !self.lacks_bearing(self.day) || self.lookout.tried_by >= TRIES {
            return Vec::new();
        }
        let bases = self.bases_from(docked);
        self.new_ground(player, &starts(&bases), &bases)
    }

    /// The same from where the ship is, on a trip that left for it.
    pub(super) fn next_to_light(&self, player: Place, at: Coord) -> Vec<Way> {
        match self.lacks_bearing(self.day) {
            true => self.new_ground(player, &[at], &outpost::bases(&self.map)),
            false => Vec::new(),
        }
    }

    /// A captain at the helm has looked in: what there is of it for them.
    pub(super) fn look_past_the_wall(&mut self, player: Place) {
        let Some(docked) = self.base(player) else {
            return;
        };
        if !self.lacks_bearing(self.day) {
            return;
        }
        let bases = self.bases_from(docked);
        let tank = self.players[player].captain.ship.tank;
        let reached = dark_ways(&self.map.chart, &bases, &starts(&bases), tank, |at| {
            self.is_new_ground(at)
        });
        let dared = self.to_light(player);
        self.lookout.looked += 1;
        self.lookout.reached_by += usize::from(!reached.is_empty());
        self.lookout.dared_by += usize::from(!dared.is_empty());
    }

    /// At midnight the day before is over: an expedition could bring its
    /// bearing until then. One with nobody at the helm is not held against
    /// anybody.
    pub(super) fn judge_the_bearing(&mut self) {
        let day = Day(self.day.0 - 1);
        let was_there = |by: Place| self.is_at_helm(by) && self.players[by].seat.plays_on(by, day);
        if self.lacks_bearing(day) && (0..self.players.len()).any(was_there) {
            self.told.wrongs.push(Trouble {
                day,
                by: None,
                what: Wrong::NoBearing(self.lookout.why()),
            });
        }
    }
}
