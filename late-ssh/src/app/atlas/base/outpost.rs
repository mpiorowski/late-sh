//! Outposts: where one may stand, what each level costs, what a gift of
//! salvage does, and what a standing one is good for. Pure.
//!
//! Where one may be started is `expedition::check_ground`: a lit sector far
//! enough from every other, the fallen and the rising ones included. Nor on a
//! station: its counter is a trip to fly, and not a thing to live beside.

use std::collections::{HashSet, VecDeque};

use super::model::{OutpostLevel, OutpostRefusal, OutpostState};
use crate::app::atlas::expedition::{Bases, Salvage, check_ground};
use crate::app::atlas::house::model::{Deed, HouseMap, OutpostOnMap, WorldPhase};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::voyage::encounter::{self, Belt};
use crate::app::atlas::voyage::model::Situation;
use crate::app::atlas::world::{Coord, Distance, HOME};

/// What a post asks of each active captain, around home, half way to the wall,
/// up to it, and past it: the same of each, however big the house. Salvage is
/// richer the farther out, and so is what a base costs: at every distance the
/// house saves for the next one.
const NEAR_POST: u32 = 7;
const MID_POST: u32 = 17;
const FAR_POST: u32 = 27;
const DEEP_POST: u32 = 38;
/// A house smaller than this pays as one of this many.
const FEWEST_SHARES: u32 = 3;
/// A yard, and a beacon, in posts.
const YARD_IN_POSTS: u32 = 1;
const BEACON_IN_POSTS: u32 = 2;

/// The least an outpost is started with. One that rises keeps everybody
/// else's off the ground around it, so it is not started for nothing.
pub const FIRST_STONE: Salvage = Salvage(10);

/// How far a beacon reaches.
pub const BEACON_REACH: Distance = Distance(6);

/// What a gift came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    pub taken: Salvage,
    /// The outpost after it, for the service to store.
    pub state: OutpostState,
    pub deeds: Vec<Deed>,
}

/// Home and every standing outpost, for `Bases::nearest`.
pub fn bases(map: &HouseMap) -> Bases {
    Bases::new(
        map.outposts
            .iter()
            .filter(|outpost| standing(outpost.state).is_some())
            .map(|outpost| outpost.at)
            .collect(),
    )
}

/// Whether ships dock at `at`.
pub fn is_base(map: &HouseMap, at: Coord) -> bool {
    at == HOME || level_at(map, at).is_some()
}

/// How far the outpost at `at` is built, if one stands there.
pub fn level_at(map: &HouseMap, at: Coord) -> Option<OutpostLevel> {
    map.outposts
        .iter()
        .find(|outpost| outpost.at == at)
        .and_then(|outpost| standing(outpost.state))
}

/// Where a ship that belongs at `at` is: there while it is a base, and home
/// once it has fallen.
pub fn shelter(map: &HouseMap, at: Coord) -> Coord {
    match is_base(map, at) {
        true => at,
        false => HOME,
    }
}

/// Whether a ship docked at `from` can be moved to the base at `to` at once
/// and for nothing: joined to it through lit space. With the road cut it is
/// flown over the gap or towed home, whatever shape it is in
/// (`HelmOrder::TowHome`). Home takes in one at a base that fell all the
/// same: there is no dock there to wait at.
pub fn can_move(map: &HouseMap, from: Coord, to: Coord) -> bool {
    reaches(map, from, to) || (to == HOME && !is_base(map, from))
}

/// Whether there is a road through the light from one base to the other. A
/// dim sector is still a road.
pub fn reaches(map: &HouseMap, from: Coord, to: Coord) -> bool {
    if from == to {
        return true;
    }
    let mut seen = HashSet::from([from]);
    let mut open = VecDeque::from([from]);
    while let Some(at) = open.pop_front() {
        for near in at.neighbours() {
            if near == to {
                return true;
            }
            if map.chart.is_lit(near) && seen.insert(near) {
                open.push_back(near);
            }
        }
    }
    false
}

/// Whether a beacon looks over `at`: forecasts are exact there and a scan
/// takes no fuel.
pub fn under_beacon(map: &HouseMap, at: Coord) -> bool {
    map.outposts.iter().any(|outpost| {
        standing(outpost.state) == Some(OutpostLevel::Beacon)
            && outpost.at.distance(at) <= BEACON_REACH
    })
}

/// What an outpost at `at` asks for its next step, whole, of a house as big
/// as this one is now: what is paid towards it already is in the state. A
/// fallen one asks for its post again. `None` for a beacon.
pub fn next_cost(map: &HouseMap, at: Coord, state: OutpostState) -> Option<Salvage> {
    let posts = match state {
        OutpostState::Rising { .. } | OutpostState::Fallen { .. } => 1,
        OutpostState::Standing { level, .. } => match level {
            OutpostLevel::Post => YARD_IN_POSTS,
            OutpostLevel::Yard => BEACON_IN_POSTS,
            OutpostLevel::Beacon => return None,
        },
    };
    let post = match encounter::belt(at) {
        Belt::Near => NEAR_POST,
        Belt::Mid => MID_POST,
        Belt::Far => FAR_POST,
        Belt::Deep => DEEP_POST,
    };
    Some(Salvage(posts * post * map.active.max(FEWEST_SHARES)))
}

/// What is still missing for its next step. Never nothing: a house that has
/// shrunk since may have paid enough already, and then one salvage more is
/// what it takes for somebody to see to it. `None` for a beacon.
pub fn to_go(map: &HouseMap, at: Coord, state: OutpostState) -> Option<Salvage> {
    let cost = next_cost(map, at, state)?;
    Some(Salvage(cost.0.saturating_sub(paid(state).0).max(1)))
}

fn paid(state: OutpostState) -> Salvage {
    match state {
        OutpostState::Rising { paid } | OutpostState::Fallen { paid } => paid,
        OutpostState::Standing { toward_next, .. } => toward_next,
    }
}

/// Start an outpost at `at`, where the ship is on a trip, with `salvage` from
/// the captain's bank. Whoever gives to it after that does so from anywhere.
pub fn start(
    captain: &mut Captain,
    map: &HouseMap,
    at: Coord,
    salvage: Salvage,
) -> Result<Given, OutpostRefusal> {
    open(map)?;
    let building: Vec<Coord> = map
        .outposts
        .iter()
        .filter(|outpost| standing(outpost.state).is_none())
        .map(|outpost| outpost.at)
        .collect();
    match check_ground(&map.chart, &bases(map), &building, at) {
        Ok(()) => {}
        Err(bad) => return Err(OutpostRefusal::BadGround(bad)),
    }
    if map.world.station(at).is_some() {
        return Err(OutpostRefusal::OnStation);
    }
    match &captain.whereabouts {
        Whereabouts::Voyage(voyage) if voyage.at == at && voyage.now == Situation::Clear => {}
        Whereabouts::Voyage(_)
        | Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => return Err(OutpostRefusal::NotThere),
    }
    let mut given = pay(
        captain,
        map,
        at,
        OutpostState::Rising { paid: Salvage(0) },
        salvage,
        FIRST_STONE,
    )?;
    given.deeds.insert(0, Deed::OutpostStarted { at });
    Ok(given)
}

/// Put `salvage` into one that rises, fell, or has a level to go. It takes
/// no more than it needs for the next step.
pub fn give(
    captain: &mut Captain,
    map: &HouseMap,
    at: Coord,
    salvage: Salvage,
) -> Result<Given, OutpostRefusal> {
    open(map)?;
    let state = match map.outposts.iter().find(|outpost| outpost.at == at) {
        Some(OutpostOnMap { state, .. }) => *state,
        None => return Err(OutpostRefusal::NoOutpost),
    };
    pay(captain, map, at, state, salvage, Salvage(1))
}

fn open(map: &HouseMap) -> Result<(), OutpostRefusal> {
    match map.phase {
        WorldPhase::Open => Ok(()),
        WorldPhase::Closed { .. } => Err(OutpostRefusal::WorldClosed),
    }
}

/// Move `offered` from the bank into an outpost. Less than `least` is no
/// gift.
fn pay(
    captain: &mut Captain,
    map: &HouseMap,
    at: Coord,
    state: OutpostState,
    offered: Salvage,
    least: Salvage,
) -> Result<Given, OutpostRefusal> {
    let Some(to_go) = to_go(map, at, state) else {
        return Err(OutpostRefusal::FullSize);
    };
    let wanted = offered.max(least);
    if captain.bank < wanted || offered < least {
        return Err(OutpostRefusal::NotEnoughSalvage {
            cost: wanted,
            have: captain.bank.min(offered),
        });
    }
    let taken = offered.min(to_go);
    captain.bank = Salvage(captain.bank.0 - taken.0);
    let total = Salvage(paid(state).0.saturating_add(taken.0));
    let mut deeds = vec![Deed::OutpostGiven { at, salvage: taken }];
    let state = match (state, taken == to_go) {
        (OutpostState::Rising { .. }, false) => OutpostState::Rising { paid: total },
        (OutpostState::Fallen { .. }, false) => OutpostState::Fallen { paid: total },
        (OutpostState::Standing { level, .. }, false) => OutpostState::Standing {
            level,
            toward_next: total,
        },
        (OutpostState::Rising { .. } | OutpostState::Fallen { .. }, true) => {
            deeds.push(Deed::OutpostStood { at });
            OutpostState::Standing {
                level: OutpostLevel::Post,
                toward_next: Salvage(0),
            }
        }
        (OutpostState::Standing { level, .. }, true) => {
            let to = match level {
                OutpostLevel::Post => OutpostLevel::Yard,
                OutpostLevel::Yard | OutpostLevel::Beacon => OutpostLevel::Beacon,
            };
            deeds.push(Deed::OutpostRaised { at, to });
            OutpostState::Standing {
                level: to,
                toward_next: Salvage(0),
            }
        }
    };
    Ok(Given {
        taken,
        state,
        deeds,
    })
}

fn standing(state: OutpostState) -> Option<OutpostLevel> {
    match state {
        OutpostState::Standing { level, .. } => Some(level),
        OutpostState::Rising { .. } | OutpostState::Fallen { .. } => None,
    }
}
