//! Bearings: what the house has to take past the wall before it can find the
//! source. Pure.
//!
//! One a day at most, on a day somebody lights ground past the wall that
//! nobody had lit before ([`taken`]). [`Bearing::FIX`] of them are a fix, and
//! until then the source is static to every ship (`voyage::event::scouted`).
//! A house that has lit all there is past the wall has its fix without the
//! rest ([`has_ground`]). With the fix the source's sector is scouted, and so
//! on everybody's chart. What the dark takes back leaves them as they are, and
//! taking it back gives none.
//!
//! How many there are, the day of the last one and whether there is a fix are
//! stored with the world ([`Bearings::read`], [`Bearings::fix`]).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::model::{Deed, HouseMap};
use crate::app::atlas::expedition::{Chart, Survey};
use crate::app::atlas::world::{Coord, World};

/// One of them by its number, from 1 to [`Bearing::FIX`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Bearing(u8);

impl Bearing {
    const FIRST: Bearing = Bearing(1);
    /// The one that makes the fix, so how many it takes.
    pub const FIX: Bearing = Bearing(50);

    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Bearing {
    type Error = &'static str;

    fn try_from(nth: u8) -> Result<Bearing, &'static str> {
        match (Bearing::FIRST.0..=Bearing::FIX.0).contains(&nth) {
            true => Ok(Bearing(nth)),
            false => Err("no atlas bearing has that number"),
        }
    }
}

impl From<Bearing> for u8 {
    fn from(bearing: Bearing) -> u8 {
        bearing.0
    }
}

/// How far a house is with its bearings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bearings(Toward);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Toward {
    /// The last one it took and its day, or none yet.
    Taking(Option<(Bearing, NaiveDate)>),
    /// It has its fix, after so many.
    Fix { taken: u8 },
}

impl Bearings {
    /// As a world opens.
    pub const NONE: Bearings = Bearings(Toward::Taking(None));

    /// The ones a stored world has: how many, and the day of the last one.
    /// `None` for what there cannot be: a day and no bearing, a bearing and no
    /// day, or more than make a fix. A fix with fewer is for the caller to add
    /// ([`Bearings::fix`]).
    pub fn read(taken: u8, last: Option<NaiveDate>) -> Option<Bearings> {
        match (taken, last) {
            (0, None) => Some(Bearings::NONE),
            (0, Some(_)) | (1.., None) => None,
            (1.., Some(day)) => match Bearing::try_from(taken) {
                Ok(nth) => Some(Bearings::after(nth, day)),
                Err(_) => None,
            },
        }
    }

    fn after(nth: Bearing, day: NaiveDate) -> Bearings {
        Bearings(match nth == Bearing::FIX {
            true => Toward::Fix { taken: nth.0 },
            false => Toward::Taking(Some((nth, day))),
        })
    }

    /// Take the one of `day`. `None` when that day has had its own or is
    /// before the last one, and once there is a fix. A bearing is of the day
    /// its deed is written under, by the clock of the house, and the count
    /// only moves forward: ground lit under a day before the last one, by a
    /// ship brought in late or just as the day turned, gives none.
    pub fn take(&mut self, day: NaiveDate) -> Option<Bearing> {
        let nth = match self.0 {
            Toward::Taking(None) => Bearing::FIRST,
            Toward::Taking(Some((last, on))) if on < day => Bearing(last.0 + 1),
            Toward::Taking(Some(_)) | Toward::Fix { .. } => return None,
        };
        *self = Bearings::after(nth, day);
        Some(nth)
    }

    /// The house has its fix, however many it took.
    pub fn fix(&mut self) {
        self.0 = Toward::Fix {
            taken: self.taken(),
        };
    }

    /// How many there are, of [`Bearing::FIX`]. A fix can have fewer.
    pub fn taken(self) -> u8 {
        match self.0 {
            Toward::Taking(None) => 0,
            Toward::Taking(Some((last, _))) => last.0,
            Toward::Fix { taken } => taken,
        }
    }

    /// Whether the source can be found.
    pub fn is_fix(self) -> bool {
        match self.0 {
            Toward::Taking(_) => false,
            Toward::Fix { .. } => true,
        }
    }
}

/// Whether there is a sector past the wall that nobody ever lit, so that
/// another bearing can be taken. The source is not one: until the fix nobody
/// can light it. What the dark took was lit.
pub(super) fn has_ground(world: &World, chart: &Chart) -> bool {
    Coord::all()
        .filter(|at| at.is_deep() && !world.is_source(*at))
        .any(|at| match chart.survey(at) {
            Survey::Dark | Survey::Scouted => true,
            Survey::Lit { .. } | Survey::Taken { .. } => false,
        })
}

/// What comes of `deeds` done on `day`: a bearing if one of them lit the
/// day's first new ground past the wall, and if that was the last one it took
/// or the last ground there was, the fix, and the source's sector scouted
/// unless the house knew it.
pub(in crate::app::atlas) fn taken(map: &HouseMap, deeds: &[Deed], day: NaiveDate) -> Vec<Deed> {
    let new_ground = deeds
        .iter()
        .filter_map(|deed| {
            if let Deed::Lit { at } = deed {
                at.is_deep().then_some(*at)
            } else {
                None
            }
        })
        .collect::<Vec<Coord>>();
    let mut bearings = map.bearings;
    let (Some(at), false) = (new_ground.first().copied(), bearings.is_fix()) else {
        return Vec::new();
    };
    let mut chart = map.chart.clone();
    for lit in new_ground {
        chart.light(lit);
    }
    let mut told = Vec::new();
    if let Some(nth) = bearings.take(day) {
        told.push(Deed::BearingTaken { at, nth });
    }
    if !has_ground(&map.world, &chart) {
        bearings.fix();
    }
    if bearings.is_fix() {
        told.push(Deed::FixMade);
        let source = Coord::all().find(|at| map.world.is_source(*at));
        told.extend(source.and_then(|at| match chart.survey(at) {
            Survey::Dark => Some(Deed::Scouted { at }),
            Survey::Scouted | Survey::Lit { .. } | Survey::Taken { .. } => None,
        }));
    }
    told
}
