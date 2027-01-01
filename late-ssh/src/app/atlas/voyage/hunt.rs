//! Hunts: the wanderers a captain is offered in lit space, so there is a
//! fight worth flying to on every day of the atlas, whatever the dark in
//! reach has left. Pure.
//!
//! Nothing of them is stored but where one was won today
//! (`Today::hunted`). The rest is worked out from the world, the captain and
//! the day whenever somebody asks, so they are a captain's own and different
//! every day. A trip keeps the hunts of the day it left on, past midnight
//! too.
//!
//! Flying to one is `flight::act` with `HelmOrder::Jump`: the fight is on as
//! soon as the ship is there.

use std::collections::VecDeque;

use chrono::{Datelike, NaiveDate};

use super::encounter::{self, Belt};
use super::spoils;
use crate::app::atlas::base::{dock, outpost};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::Rank;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::model::{HouseMap, WorldPhase};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::Ship;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::world::{Coord, Dice, Distance, Stream};

/// How many there are in a day, the ones won included.
pub const A_DAY: usize = 3;
/// The farthest one is from the base nearest to it.
const REACH: Distance = Distance(4);

/// A glyph in a lit sector, there for one captain and for one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunt {
    pub at: Coord,
    pub foe: FoeId,
    /// What bends the fight: there is one for as long as they are gentle.
    pub condition: Option<ConditionId>,
    /// What beating it pays, beside the part it sometimes leaves.
    pub pays: Salvage,
    /// Won already.
    pub done: bool,
}

/// The captain's hunts of `today`, the ones they won first. Two are a match
/// for the ship as it is built and one is from a belt farther out, and until
/// there is anything built or bought all three are gentle and in sheltered water. Fewer than
/// [`A_DAY`] while there is little light to have them in, none in a finished
/// world.
pub fn today(map: &HouseMap, me: CaptainId, today: NaiveDate, captain: &Captain) -> Vec<Hunt> {
    match map.phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => return Vec::new(),
    }
    let (day, base, just_lit): (NaiveDate, Coord, &[Coord]) = match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => (captain.today.day, voyage.from, &voyage.lit),
        Whereabouts::Adrift(adrift) => {
            let voyage = &adrift.voyage;
            (captain.today.day, voyage.from, &voyage.lit)
        }
        Whereabouts::Docked { at } => (today, *at, &[]),
        Whereabouts::Expedition(flown) => (today, flown.from, &[]),
        Whereabouts::Homeward(homeward) => (today, homeward.to, &[]),
    };
    let is_first = dock::is_first_ship(&captain.ship);
    let seen = |at: Coord, done: bool| {
        let mut dice = tracks(map, me, day, at);
        let (foes, condition) = match is_first {
            true => (encounter::gentle(), Some(ConditionId::ShelteredWater)),
            false => (
                encounter::foes(encounter::tier(&map.world, at), Rank::Plain),
                None,
            ),
        };
        let foe = *dice.pick(&foes);
        Hunt {
            at,
            foe,
            condition,
            pays: pays(foe, &captain.ship),
            done,
        }
    };
    let mut hunts: Vec<Hunt> = dock::had(captain, day)
        .hunted
        .into_iter()
        .map(|at| seen(at, true))
        .collect();
    // Their order is luck too, and a sector keeps its place in it.
    let mut grounds: Vec<(u64, Coord)> = grounds(map, outpost::shelter(map, base), just_lit)
        .into_iter()
        .map(|at| (tracks(map, me, day, at).next(), at))
        .collect();
    grounds.sort_unstable();
    let fit = fit(&captain.ship);
    let mut fresh: Vec<Hunt> = Vec::new();
    let wanted = [fit, fit, beyond(fit)];
    // The only lit sector there is stays free: it is the lit way out.
    let room = match grounds.len() {
        0 | 1 => 0,
        lit => lit,
    };
    for wanted in wanted.into_iter().take(room) {
        let of = |belt: Belt| {
            grounds
                .iter()
                .filter(move |(_, at)| encounter::belt(*at) == belt)
                .map(|(_, at)| seen(*at, false))
                .filter(|hunt| fresh.iter().all(|other| other.at != hunt.at))
        };
        // Another kind than the ones before it, if there is one.
        let another = |belt: Belt| {
            of(belt)
                .find(|hunt| fresh.iter().all(|other| other.foe != hunt.foe))
                .or_else(|| of(belt).next())
        };
        let next = inward(wanted).iter().find_map(|belt| another(*belt));
        fresh.extend(next);
    }
    fresh.retain(|hunt| hunts.iter().all(|won| won.at != hunt.at));
    hunts.extend(fresh);
    hunts.truncate(A_DAY);
    hunts
}

/// The salvage that beating `foe` pays on a hunt, and the same on a sector
/// that is dim, to a ship built like this one. The hold may have no room for
/// all of it.
pub fn pays(foe: FoeId, ship: &Ship) -> Salvage {
    spoils::bounty(foe, ship)
}

/// The hunt that waits at `at`.
pub(super) fn waiting(map: &HouseMap, me: CaptainId, captain: &Captain, at: Coord) -> Option<Hunt> {
    if !map.chart.is_lit(at) {
        return None;
    }
    today(map, me, captain.today.day, captain)
        .into_iter()
        .find(|hunt| hunt.at == at && !hunt.done)
}

/// The luck of one sector for one captain on one day.
fn tracks(map: &HouseMap, me: CaptainId, day: NaiveDate, at: Coord) -> Dice {
    let stream = Stream::Hunt {
        day: day.num_days_from_ce().unsigned_abs(),
        at,
    };
    let (high, low) = me.0.as_u64_pair();
    Dice::new(map.world.dice(stream).next() ^ high ^ low, stream)
}

/// Where one can be: lit, joined through lit space to the captain's base at
/// `from`, so a cut road leaves them on this side of it, and not far from a
/// base. What this trip has lit is as dark as it was, for itself and for what
/// lies behind it, so a hunt does not move on under a captain who is on the
/// way to it.
fn grounds(map: &HouseMap, from: Coord, just_lit: &[Coord]) -> Vec<Coord> {
    let bases = outpost::bases(map);
    let was_lit = |at: &Coord| map.chart.is_lit(*at) && !just_lit.contains(at);
    let mut seen = vec![false; Coord::all().count()];
    seen[from.index()] = true;
    let mut open = VecDeque::from([from]);
    let mut grounds = Vec::new();
    while let Some(from) = open.pop_front() {
        for at in from.neighbours().filter(was_lit) {
            if std::mem::replace(&mut seen[at.index()], true) {
                continue;
            }
            open.push_back(at);
            let (_, away) = bases.nearest(at);
            if away <= REACH && !outpost::is_base(map, at) && !map.world.is_source(at) {
                grounds.push(at);
            }
        }
    }
    grounds
}

/// The belt whose plain glyphs a ship is a match for, by what all of it is
/// worth: power alone wins no fight, and neither does a gun with no power to
/// it. The steps are the ships of simulated captains, who build evenly, with
/// eight, twelve and sixteen points of power. At the last one the power is all
/// there and the first of the dear levels (`dock::level_price`) are being
/// bought.
pub(super) fn fit(ship: &Ship) -> Belt {
    match dock::worth(ship).0 {
        ..200 => Belt::Near,
        200..500 => Belt::Mid,
        500..1100 => Belt::Far,
        1100.. => Belt::Deep,
    }
}

fn beyond(belt: Belt) -> Belt {
    match belt {
        Belt::Near => Belt::Mid,
        Belt::Mid => Belt::Far,
        Belt::Far | Belt::Deep => Belt::Deep,
    }
}

/// A belt and the ones nearer home, itself first.
pub(super) fn inward(belt: Belt) -> &'static [Belt] {
    const INWARD: [Belt; 4] = [Belt::Deep, Belt::Far, Belt::Mid, Belt::Near];
    match belt {
        Belt::Deep => &INWARD,
        Belt::Far => &INWARD[1..],
        Belt::Mid => &INWARD[2..],
        Belt::Near => &INWARD[3..],
    }
}
