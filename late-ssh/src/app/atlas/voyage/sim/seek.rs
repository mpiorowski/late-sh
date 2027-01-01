//! Stations and rumours as a captain has them: the rings on their own chart
//! and the counters they have stood at, and nothing that the map knows and
//! they do not (`rumour::rings`, `station::known`).
//!
//! A ring is a place to fly the trip of the day to until the station in it is
//! found. A station is worth a trip through lit space the first time, to see
//! what it keeps, and again for a thing they want and can pay for. Whoever
//! plays every day has the time for that every day, and the others for every
//! other one they are there.

use std::collections::HashMap;

use super::chronicle::{Bought, Called, Heard, Place, RingEnd, Wrong};
use super::house::House;
use super::kit;
use super::outfit::PUT_BY;
use super::roster::{Days, Habit};
use super::ways::{Way, lit_path};
use crate::app::atlas::base::stowage;
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::{Bases, Fuel, Salvage, Survey};
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::hunt;
use crate::app::atlas::voyage::model::HelmOrder;
use crate::app::atlas::voyage::rumour::{self, Ring};
use crate::app::atlas::voyage::{spoils, station};
use crate::app::atlas::world::{Coord, HOME};

/// Days with no ship in a ring after which nobody follows it, and again after
/// as many more.
const LEFT_ALONE: u32 = 14;

/// Whether somebody who comes this often looks for a station on the day they
/// look in for the `visit`th time.
pub(super) fn has_time(days: Days, visit: u32) -> bool {
    match days {
        Days::Every => true,
        Days::Few | Days::Weekends | Days::FirstWeek => visit % 2 == 1,
    }
}

/// Of the sectors `open` to them, the place of the one to look in first: in
/// the smallest ring there is, and there the nearest to its middle.
pub(super) fn into_ring(open: &[Coord], rings: &[Ring]) -> Option<usize> {
    open.iter()
        .enumerate()
        .flat_map(|(place, at)| {
            let around = rings.iter().filter(|ring| ring.holds(*at));
            around.map(move |ring| (ring.reach.across(), at.distance(ring.middle), place))
        })
        .min()
        .map(|(_, _, place)| place)
}

/// A flight to a station and back.
struct Call {
    from: Coord,
    path: Vec<Coord>,
    /// What it is for: something to buy there, or a look at the place.
    buys: Option<Kept>,
}

// What they know.
impl House {
    fn rings(&self, player: Place) -> Vec<Ring> {
        rumour::rings(&self.map, &self.players[player].captain)
    }

    /// Every station anybody has found, for whoever founds an outpost.
    pub(super) fn found_stations(&self) -> Vec<Coord> {
        station::known(&self.map, &HashMap::new(), None)
            .into_iter()
            .map(|station| station.at)
            .collect()
    }

    /// The counters they have stood at and can get to with a full tank.
    pub(super) fn counters(&self, player: Place) -> Vec<(Coord, &'static [Kept])> {
        let captain = &self.players[player].captain;
        let tank = stowage::tank_size(&captain.ship);
        let bases = self.bases_from(HOME);
        station::known(&self.map, &HashMap::new(), Some(captain))
            .into_iter()
            .filter_map(|station| Some((station.at, station.counter?.keeps)))
            .filter(|(at, _)| self.lit_way_from(&bases, *at, tank).is_some())
            .collect()
    }

    /// The way to a sector through lit space from the base nearest to it, if
    /// `tank` is enough for it. The way back is the autopilot's if it has to
    /// be.
    pub(super) fn lit_way(&self, at: Coord, tank: Fuel) -> Option<(Coord, Vec<Coord>)> {
        self.lit_way_from(&self.bases_from(HOME), at, tank)
    }

    /// [`House::lit_way`] from bases found already: finding them is a search
    /// of the whole lit map for each outpost.
    fn lit_way_from(&self, bases: &Bases, at: Coord, tank: Fuel) -> Option<(Coord, Vec<Coord>)> {
        let (from, home) = bases.nearest(at);
        let path = lit_path(&self.map.chart, from, at)?;
        let takes = path.len() + usize::from(home.0.div_ceil(2));
        (!path.is_empty() && takes <= usize::from(tank.0)).then_some((from, path))
    }

    /// Whether they have the time today, or an answer to look for.
    fn seeks(&self, player: Place) -> bool {
        match self.players[player].seat.habit {
            Habit::Helm { days, .. } => {
                has_time(days, self.players[player].record.days) || !self.after(player).is_empty()
            }
            Habit::Sends => false,
        }
    }

    /// The one of `open` that is in a ring of theirs, if they look for a
    /// station today: no farther out than a step past what the ship is a
    /// match for.
    pub(super) fn in_ring(&self, player: Place, open: &[Way]) -> Option<usize> {
        if !self.seeks(player) {
            return None;
        }
        let fit = hunt::fit(&self.players[player].captain.ship);
        let rings: Vec<Ring> = self
            .rings(player)
            .into_iter()
            .filter(|ring| encounter::belt(ring.middle) as usize <= fit as usize + 1)
            .collect();
        let open: Vec<Coord> = open.iter().map(|way| way.to).collect();
        into_ring(&open, &rings)
    }
}

// What they buy.
impl House {
    /// What they keep in the bank: for a bad day, and for an answer they are
    /// after that is for sale.
    pub(super) fn put_by(&self, player: Place) -> Salvage {
        let after = self.after(player);
        if after.is_empty() {
            return PUT_BY;
        }
        let answers = self
            .counters(player)
            .into_iter()
            .flat_map(|(_, keeps)| keeps)
            .filter(|kept| after.contains(&kept.item))
            .map(|kept| kept.price.0);
        Salvage(PUT_BY.0 + answers.min().unwrap_or(0))
    }

    /// Whether one lies in a wreck of theirs that nobody has recovered: it is
    /// theirs still, and no station sells them another.
    pub(super) fn went_down(&self, player: Place, item: Item) -> bool {
        let owner = Some(self.players[player].me);
        let mut theirs = self.map.wrecks.iter().filter(|lost| lost.owner == owner);
        theirs.any(|lost| lost.wreck.cargo.items.contains(&item))
    }

    pub(super) fn buys(&self, player: Place, keeps: &[Kept]) -> Option<Kept> {
        let mut keeps = keeps.to_vec();
        keeps.retain(|kept| !self.went_down(player, kept.item));
        let hand = self.hand(player);
        let put_by = match hand {
            Hand::Careless | Hand::Autopilot => Salvage(0),
            Hand::Aim | Hand::Timing => self.put_by(player),
        };
        let job = self.job(player);
        let captain = &self.players[player].captain;
        kit::to_buy(captain, &keeps, &self.after(player), put_by, hand, &job)
    }

    /// To a station and back, if there is one worth it today.
    pub(super) fn shop(&mut self, player: Place) {
        if self.base(player).is_none() || !self.is_open() || !self.can_go_on(player) {
            return;
        }
        let Some(Call { from, path, .. }) = self.pick_call(player) else {
            return;
        };
        if self.helm(player, HelmOrder::Launch { from }).is_none() {
            return;
        }
        if self.follow(player, &path) {
            self.buy_here(player);
        }
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
        self.make_ready(player);
        if self.base(player).is_some() {
            let job = self.job(player);
            self.fit(player, &job);
        }
    }

    /// An answer they can pay for comes before anything else, and then
    /// whatever is nearest.
    fn pick_call(&self, player: Place) -> Option<Call> {
        let captain = &self.players[player].captain;
        let (after, looks) = (self.after(player), self.seeks(player));
        station::known(&self.map, &HashMap::new(), Some(captain))
            .into_iter()
            .filter_map(|station| {
                let buys = match station.counter {
                    Some(counter) => Some(self.buys(player, counter.keeps)?),
                    None if looks => None,
                    None => return None,
                };
                let (from, path) = self.lit_way(station.at, captain.ship.tank)?;
                Some(Call { from, path, buys })
            })
            .min_by_key(|call| {
                let is_answer = call.buys.is_some_and(|kept| after.contains(&kept.item));
                (!is_answer, call.path.len())
            })
    }

    /// Every answer they can pay for, and one other thing.
    fn buy_here(&mut self, player: Place) {
        let Some(at) = self.free_at(player) else {
            return;
        };
        let counters = self.counters(player);
        let Some((_, keeps)) = counters.into_iter().find(|(station, _)| *station == at) else {
            return;
        };
        while let Some(Kept { item, .. }) = self.buys(player, keeps) {
            let is_answer = self.after(player).contains(&item);
            let room = spoils::hold(&self.players[player].captain.ship).items;
            let aboard = self.voyage(player).map(|voyage| voyage.cargo.items.len());
            if aboard >= Some(usize::from(room))
                || self.helm(player, HelmOrder::Buy { item }).is_none()
                || !is_answer
            {
                return;
            }
        }
    }

    /// Write down what they paid for. What a voice did to them before they had
    /// its answer counts for nothing now.
    pub(super) fn note_bought(&mut self, player: Place, item: Item) {
        self.told.bought.push(Bought {
            day: self.day,
            item,
        });
        let one = &mut self.players[player];
        one.built_on = self.day;
        if let Some(voice) = kit::answers(item) {
            one.outsung[voice as usize] = 0;
        }
    }
}

// What is written down of it.
impl House {
    /// The stations and the rings that are new to them. It is asked after an
    /// order and before what it did to the map is written, so a ring that is
    /// gone has made room for a smaller one.
    pub(super) fn note_news(&mut self, player: Place) {
        let opened = self.told.worlds.last().expect("a world is played").opened;
        for station in self.players[player].captain.been.clone() {
            let is_known = self
                .told
                .called
                .iter()
                .any(|one| (one.by, one.station) == (player, station) && one.day >= opened);
            if !is_known {
                self.told.called.push(Called {
                    day: self.day,
                    by: player,
                    station,
                });
            }
        }
        self.end_rings(player, RingEnd::Narrowed);
        for ring in self.rings(player) {
            let is_known = self
                .told
                .heard
                .iter()
                .any(|one| one.by == player && one.ring == ring && one.end.is_none());
            if !is_known {
                self.told.heard.push(Heard {
                    day: self.day,
                    by: player,
                    ring,
                    followed: self.day,
                    end: None,
                });
            }
        }
    }

    /// Light has come to a sector: the rings around a station in it go.
    pub(super) fn found_in_rings(&mut self) {
        for player in 0..self.players.len() {
            self.end_rings(player, RingEnd::Found(self.day));
        }
    }

    fn end_rings(&mut self, player: Place, end: RingEnd) {
        let rings = self.rings(player);
        for one in &mut self.told.heard {
            if one.by == player && one.end.is_none() && !rings.contains(&one.ring) {
                one.end = Some(end);
            }
        }
    }

    /// A ship has gone into a dark sector, whoever has heard of what may be
    /// there.
    pub(super) fn follow_rings(&mut self, at: Coord) {
        for one in &mut self.told.heard {
            if one.end.is_none() && one.ring.holds(at) {
                one.followed = self.day;
            }
        }
    }

    pub(super) fn judge_the_rings(&mut self) {
        let alone: Vec<(Place, Wrong)> = self
            .told
            .heard
            .iter()
            .filter(|one| one.end.is_none())
            .map(|one| (one.by, one.ring, self.day.0 - one.followed.0))
            .filter(|(_, _, days)| *days > 0 && days.is_multiple_of(LEFT_ALONE))
            .map(|(by, ring, days)| (by, Wrong::RingLeftAlone { ring, days }))
            .collect();
        for (by, what) in alone {
            self.trouble(Some(by), what);
        }
    }

    /// The stations nobody has found by the end of a world or of the run.
    pub(super) fn list_unfound(&mut self) {
        let unfound: Vec<Wrong> = self
            .map
            .world
            .stations()
            .iter()
            .filter(|station| match self.map.chart.survey(station.at) {
                Survey::Dark | Survey::Scouted => true,
                Survey::Lit { .. } | Survey::Taken { .. } => false,
            })
            .map(|station| Wrong::StationNeverFound {
                station: station.kind,
                at: station.at,
            })
            .collect();
        for what in unfound {
            self.trouble(None, what);
        }
    }
}
