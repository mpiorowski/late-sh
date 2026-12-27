//! What one player is shown of the shared map. The snapshot holds
//! everything; [`Sight::of`] and [`sector_cards`] are where what is past the
//! wall is left out for a player who may not go there, and nothing else on
//! the page reads another player's find or ship from the snapshot.

use std::collections::HashMap;

use late_core::models::atlas::AtlasPlayer;
use uuid::Uuid;

use super::expedition::Reach;
use super::records::{AtlasSnapshot, FindRecord, Landing, Voyage};
use super::state::{CardFind, FindName};
use super::ui::{Find, Rising, Trip};
use super::world::Coord;

/// The finds, the building sites and the other ships a player may see.
pub(super) struct Sight {
    pub finds: HashMap<Coord, Vec<Find>>,
    pub rising: Vec<Rising>,
    pub others: Vec<Trip>,
}

impl Sight {
    pub(super) fn of(map: &AtlasSnapshot, player: Uuid, reach: Reach) -> Sight {
        Sight {
            finds: map
                .finds
                .iter()
                .filter(|(at, _)| reach.covers(**at))
                .map(|(at, finds)| (*at, finds.iter().map(find).collect()))
                .collect(),
            rising: map
                .outposts
                .iter()
                .filter(|record| !record.outpost.is_standing() && reach.covers(record.at))
                .map(|record| Rising {
                    at: record.at,
                    outpost: record.outpost,
                })
                .collect(),
            others: map
                .aloft
                .iter()
                .filter(|ship| !is(&ship.captain, player) && reach.covers(ship.voyage.target))
                .map(|ship| trip(username(&ship.captain), &ship.voyage))
                .collect(),
        }
    }
}

/// A ship in flight as the map draws it.
pub(super) fn trip(captain: Option<String>, voyage: &Voyage) -> Trip {
    Trip {
        captain,
        from: voyage.from,
        target: voyage.target,
        launched_at: voyage.launched_at,
        lands_at: voyage.lands_at,
    }
}

/// The cards of what was found at `at`, the player's own unnamed finds ready
/// to be named. None for a sector the player may not see.
pub(super) fn sector_cards(
    map: &AtlasSnapshot,
    player: Uuid,
    reach: Reach,
    at: Coord,
) -> Vec<CardFind> {
    match (reach.covers(at), map.finds.get(&at)) {
        (true, Some(finds)) => finds
            .iter()
            .map(|record| CardFind {
                at,
                site: record.site,
                finder: username(&record.finder),
                found_on: record.found_at.date_naive(),
                name: match (&record.name, is(&record.finder, player)) {
                    (Some(name), _) => FindName::Named(name.as_str().to_string()),
                    (None, true) => FindName::Yours(record.slot),
                    (None, false) => FindName::Unnamed,
                },
            })
            .collect(),
        (true, None) | (false, _) => Vec::new(),
    }
}

/// The cards of what a trip of `captain`'s own found. They named it already
/// if they came to it over the map first.
pub(super) fn landing_cards(
    map: &AtlasSnapshot,
    captain: &str,
    landing: &Landing,
) -> Vec<CardFind> {
    let at = landing.voyage.target;
    let known: &[FindRecord] = match map.finds.get(&at) {
        Some(finds) => finds,
        None => &[],
    };
    landing
        .outcome
        .finds()
        .into_iter()
        .map(|(slot, site)| CardFind {
            at,
            site,
            finder: Some(captain.to_string()),
            found_on: landing.voyage.lands_at.date_naive(),
            name: match known
                .iter()
                .find(|record| record.slot == slot)
                .and_then(|record| record.name.as_ref())
            {
                Some(name) => FindName::Named(name.as_str().to_string()),
                None => FindName::Yours(slot),
            },
        })
        .collect()
}

fn find(record: &FindRecord) -> Find {
    Find {
        site: record.site,
        name: record.name.as_ref().map(|name| name.as_str().to_string()),
        finder: username(&record.finder),
        found_on: record.found_at.date_naive(),
    }
}

fn is(who: &Option<AtlasPlayer>, player: Uuid) -> bool {
    who.as_ref().is_some_and(|who| who.user_id == player)
}

fn username(who: &Option<AtlasPlayer>) -> Option<String> {
    who.as_ref().map(|who| who.username.clone())
}
