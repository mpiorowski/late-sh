//! The night: the dark takes ground back at the edge of the light, as much of
//! it as the house was out there the day before, and never more than a part
//! of what lies open. Pure.
//!
//! There is one night a day, at midnight UTC. [`fall`] says what the one that
//! begins a day does, the same for whoever asks, and whoever calls it once
//! for every day writes its deeds to the map. Nights nobody was there to call
//! are caught up on in order, each with its own day: with nobody playing the
//! dark finishes what it was at and marks nothing new.
//!
//! Winning a sector back is a fight at the helm (`voyage::flight::act` with
//! `HelmOrder::Hold` for a dim one, `HelmOrder::Jump` for one that is dark
//! again) or an expedition's.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveTime, Utc};

use super::model::{Deed, HouseMap, Sectors, WorldPhase};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::base::outpost;
use crate::app::atlas::world::{Coord, Distance, HOME, Stream};

/// One sector goes dim for so many captains who played the day before.
const CAPTAINS_A_SECTOR: u32 = 2;
/// And never more of them than one in so many of the lit sectors no base
/// shelters, rounded down, or a big house with little open ground would lose
/// all of it. One at least while there is any, or the last few were safe.
const OPEN_A_SECTOR: usize = 6;
/// How far around itself each base keeps the dark away: home the doorstep and
/// the shallows, an outpost more the further it is built.
const HOME_SHELTERS: Distance = Distance(4);
const POST_SHELTERS: Distance = Distance(2);
const YARD_SHELTERS: Distance = Distance(3);
const BEACON_SHELTERS: Distance = Distance(4);

/// The day before `day`, midnight to midnight: `played` of [`fall`] is every
/// captain whose last order is in it. An order is one at the helm, a fight
/// flown to its end or salvage given to an outpost. A ship that lands by
/// itself is none: its captain may be long gone. Only the last order of each
/// is known, so in nights caught up on late whoever played on several of the
/// days counts for the last of them alone, and the dark takes less.
pub fn day_before(day: NaiveDate) -> Range<DateTime<Utc>> {
    let midnight = |day: NaiveDate| day.and_time(NaiveTime::MIN).and_utc();
    midnight(day - Days::new(1))..midnight(day)
}

/// What the night that begins `day` does, after `played` captains played the
/// day before: the dim sectors nobody held are lost, and then others at the
/// edge there is left go dim, the farthest from a base first. Nothing in a
/// finished world.
pub fn fall(map: &HouseMap, played: u32, day: NaiveDate) -> Vec<Deed> {
    match map.phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => return Vec::new(),
    }
    let mut chart = map.chart.clone();
    let mut open: Vec<Reach> = Coord::all()
        .filter(|at| chart.is_lit(*at) && !is_kept(map, *at))
        .map(|at| Reach::of(map, day, at))
        .collect();
    open.sort_by_key(|reach| (Reverse(reach.away), reach.luck));
    let (lost, steady): (Vec<Reach>, Vec<Reach>) =
        open.into_iter().partition(|reach| chart.is_dim(reach.at));
    for reach in &lost {
        chart.take(reach.at);
    }
    let most = (steady.len() / OPEN_A_SECTOR).max(1);
    let marks = (played.div_ceil(CAPTAINS_A_SECTOR) as usize).min(most);
    let dim: Vec<Reach> = steady
        .into_iter()
        .filter(|reach| reach.at.neighbours().any(|near| !chart.is_lit(near)))
        .take(marks)
        .collect();
    let lost = by_base(lost).map(|(past, sectors)| Deed::Lost { past, sectors });
    let dim = by_base(dim).map(|(past, sectors)| Deed::WentDim { past, sectors });
    lost.chain(dim).collect()
}

/// Whether the dark leaves the sector at `at` alone: it is in the shelter of
/// home or of a standing outpost, or an outpost is on it, whatever its state.
/// One that was dim when its shelter came stays dim, and is not lost.
pub fn is_kept(map: &HouseMap, at: Coord) -> bool {
    at.distance(HOME) <= HOME_SHELTERS
        || map.outposts.iter().any(|outpost| {
            let shelters = match outpost.state {
                OutpostState::Standing { level, .. } => match level {
                    OutpostLevel::Post => POST_SHELTERS,
                    OutpostLevel::Yard => YARD_SHELTERS,
                    OutpostLevel::Beacon => BEACON_SHELTERS,
                },
                OutpostState::Rising { .. } | OutpostState::Fallen { .. } => Distance(0),
            };
            outpost.at.distance(at) <= shelters
        })
}

/// A lit sector the dark can come for.
struct Reach {
    at: Coord,
    /// The standing base nearest to it, and how far that is.
    past: Coord,
    away: Distance,
    luck: u64,
}

impl Reach {
    fn of(map: &HouseMap, day: NaiveDate, at: Coord) -> Reach {
        let (past, away) = outpost::bases(map).nearest(at);
        let day = day.num_days_from_ce().unsigned_abs();
        let luck = map.world.dice(Stream::Night { day, at }).next();
        Reach {
            at,
            past,
            away,
            luck,
        }
    }
}

/// In one lot for every base, each in the order they came.
fn by_base(reached: Vec<Reach>) -> impl Iterator<Item = (Coord, Sectors)> {
    let mut lots: BTreeMap<Coord, Sectors> = BTreeMap::new();
    for reach in reached {
        lots.entry(reach.past)
            .and_modify(|sectors| sectors.push(reach.at))
            .or_insert_with(|| Sectors::one(reach.at));
    }
    lots.into_iter()
}
