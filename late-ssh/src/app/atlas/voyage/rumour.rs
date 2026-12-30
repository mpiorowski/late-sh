//! What a captain has heard of the stations nobody has found: a ring on their
//! own chart for each, with the station somewhere inside it. Pure.
//!
//! A rumour is the captain's alone: no deed, no line in the log, nothing on
//! the web. Which station it is of is kept to the rules, so a screen has the
//! ring and no more ([`rings`]).
//!
//! Where one comes from: the keeper of a station, the first time a captain
//! comes to it (`flight::act`), a choice of an event (`Effect::Rumour`), the
//! log of somebody else's wreck ([`read_logs`]), and an expedition that
//! was far out and not turned back ([`HEARD_FAR_OUT`]).

use serde::{Deserialize, Serialize};

use crate::app::atlas::expedition::Survey;
use crate::app::atlas::house::model::{Deed, HouseMap};
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::unit::{CaptainId, Percent};
use crate::app::atlas::world::{Coord, Dice, Distance};

/// How often the log of a wreck that was somebody else's says something.
const LOG_HOLDS_ONE: Percent = Percent(35);
/// How often an expedition past half way to the wall hears something.
pub(super) const HEARD_FAR_OUT: Percent = Percent(20);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rumour {
    /// The station's sector: what the ring is there to hide.
    of: Coord,
    ring: Ring,
}

/// Where a station is, as far as it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ring {
    /// The station itself only when the ring is exact.
    pub middle: Coord,
    pub reach: Reach,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    Vague,
    Close,
    /// The sector.
    Exact,
}

impl Reach {
    /// Sectors from one side of the ring to the other.
    pub fn across(self) -> u8 {
        match self {
            Reach::Vague => 9,
            Reach::Close => 5,
            Reach::Exact => 1,
        }
    }

    fn radius(self) -> Distance {
        Distance(self.across() / 2)
    }
}

impl Ring {
    /// Whether the station may be at `at`, for all this ring says.
    pub fn holds(self, at: Coord) -> bool {
        at.distance(self.middle) <= self.reach.radius()
    }

    /// A ring around `station` that is not centred on it, unless it is exact.
    fn around(station: Coord, reach: Reach, dice: &mut Dice) -> Ring {
        let middles: Vec<Coord> = match reach {
            Reach::Vague | Reach::Close => Coord::all()
                .filter(|at| *at != station && at.distance(station) <= reach.radius())
                .collect(),
            Reach::Exact => vec![station],
        };
        Ring {
            middle: *dice.pick(&middles),
            reach,
        }
    }
}

/// The rings on a captain's chart. One goes when the station is found,
/// whoever found it.
pub fn rings(map: &HouseMap, captain: &Captain) -> Vec<Ring> {
    captain
        .rumours
        .iter()
        .filter(|rumour| is_hidden(map, rumour.of))
        .map(|rumour| rumour.ring)
        .collect()
}

/// One rumour more, heard in `near`: of the nearest other station that nobody
/// has found and `rumours` does not say everything of. The first of a station
/// is vague, and each after it makes the ring smaller. Nothing when there is
/// nothing left to say.
pub(super) fn hear(rumours: &mut Vec<Rumour>, map: &HouseMap, near: Coord, dice: &mut Dice) {
    rumours.retain(|rumour| is_hidden(map, rumour.of));
    let next = |of: Coord| match rumours.iter().find(|rumour| rumour.of == of) {
        None => Some(Reach::Vague),
        Some(rumour) => match rumour.ring.reach {
            Reach::Vague => Some(Reach::Close),
            Reach::Close => Some(Reach::Exact),
            Reach::Exact => None,
        },
    };
    let nearest = map
        .world
        .stations()
        .iter()
        .map(|station| station.at)
        .filter(|at| *at != near && is_hidden(map, *at))
        .filter_map(|at| Some((at, next(at)?)))
        .min_by_key(|(at, _)| (at.distance(near), *at));
    if let Some((of, reach)) = nearest {
        rumours.retain(|rumour| rumour.of != of);
        rumours.push(Rumour {
            of,
            ring: Ring::around(of, reach, dice),
        });
    }
}

/// Read the log of every wreck taken in at `at` among `deeds`. There is
/// nothing in one's own that one did not know.
pub(super) fn read_logs(
    rumours: &mut Vec<Rumour>,
    map: &HouseMap,
    me: CaptainId,
    deeds: &[Deed],
    at: Coord,
    dice: &mut Dice,
) {
    for deed in deeds {
        if let Deed::WreckRecovered { owner, .. } = deed
            && *owner != Some(me)
            && dice.chance(LOG_HOLDS_ONE)
        {
            hear(rumours, map, at, dice);
        }
    }
}

/// The rings that are in `now` and were not in `before`: what was heard.
pub(super) fn news(before: &[Rumour], now: &[Rumour]) -> Vec<Ring> {
    now.iter()
        .filter(|rumour| !before.contains(rumour))
        .map(|rumour| rumour.ring)
        .collect()
}

/// Whether there is a station at `at` that nobody has found: whoever clears
/// its sector finds it, and what the dark takes back stays found.
fn is_hidden(map: &HouseMap, at: Coord) -> bool {
    map.world.station(at).is_some()
        && match map.chart.survey(at) {
            Survey::Dark | Survey::Scouted => true,
            Survey::Lit { .. } | Survey::Taken { .. } => false,
        }
}
