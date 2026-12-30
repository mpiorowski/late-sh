//! Stations: what a captain may know of one, who has been to it, and its
//! counter. Pure.
//!
//! Which stations a world has and where is the world's
//! (`World::stations`), and what each keeps is `content::stations`. A station
//! is the main site of its sector, so it is found, named and drawn like any
//! other find. What is only for those who have been there is what [`known`]
//! says is.

use std::collections::HashMap;

use crate::app::atlas::content::stations::{Kept, StationId};
use crate::app::atlas::expedition::Survey;
use crate::app::atlas::house::model::HouseMap;
use crate::app::atlas::records::FindRecord;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::world::{Coord, SiteSlot};

/// All that may be shown of a station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownStation<'a> {
    pub at: Coord,
    /// Its name and its finder. `None` for one put where the house had been
    /// already, so nobody is its finder.
    pub find: Option<&'a FindRecord>,
    /// `None` for whoever has not been there.
    pub counter: Option<Counter>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    /// What kind of place it is: "salt house".
    pub kind: &'static str,
    /// What the keeper says, a line each.
    pub keeper: &'static [&'static str],
    pub keeps: &'static [Kept],
}

/// The one way to show stations: every one that is found, and the counter of
/// each this captain has stood at. `captain` is `None` for whoever is none: a
/// page on the web, somebody looking at the map.
pub fn known<'a>(
    map: &HouseMap,
    finds: &'a HashMap<Coord, Vec<FindRecord>>,
    captain: Option<&Captain>,
) -> Vec<KnownStation<'a>> {
    let been = captain.map_or(&[][..], |captain| &captain.been);
    map.world
        .stations()
        .iter()
        .filter(|station| match map.chart.survey(station.at) {
            Survey::Dark | Survey::Scouted => false,
            Survey::Lit { .. } | Survey::Taken { .. } => true,
        })
        .map(|station| KnownStation {
            at: station.at,
            find: finds
                .get(&station.at)
                .into_iter()
                .flatten()
                .find(|find| find.slot == SiteSlot::Main),
            counter: been.contains(&station.kind).then(|| counter(station.kind)),
        })
        .collect()
}

fn counter(kind: StationId) -> Counter {
    let spec = kind.spec();
    Counter {
        kind: spec.kind,
        keeper: spec.keeper,
        keeps: spec.keeps,
    }
}

/// The station a ship in `at` can go to: its sector is lit. One the dark took
/// back is shut until somebody lights it again.
pub(super) fn open_at(map: &HouseMap, at: Coord) -> Option<StationId> {
    map.world.station(at).filter(|_| map.chart.is_lit(at))
}
