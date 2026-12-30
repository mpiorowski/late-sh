//! What the whole house has of a find and of an outpost's plate, and how the
//! small columns of `late_core::models::atlas` are read back and stored: a
//! sector, a slot, salvage. No I/O here; a row that does not add up is an
//! error, not a guess.

use std::collections::HashMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::models::atlas::{AtlasFind, AtlasPlayer, AtlasSpot, AtlasWorld};
use late_core::models::atlas_public::{AtlasPublicPlace, AtlasPublicSite};

use super::expedition::Salvage;
use super::house::model::{Deed, LogLine};
use super::name::SiteName;
use super::unit::CaptainId;
use super::world::{Coord, Site, SiteSlot, World, WorldSeed};

/// A site somebody found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindRecord {
    pub slot: SiteSlot,
    pub site: Site,
    /// `None` until its finder names it; `Site::suggested_name` until then.
    pub name: Option<SiteName>,
    /// `None` once the account is gone.
    pub finder: Option<AtlasPlayer>,
    pub found_at: DateTime<Utc>,
    /// The path of its page on the web, which is there once it has a name.
    pub web_path: String,
}

/// Somebody on an outpost's plate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Giver {
    pub player: AtlasPlayer,
    pub salvage: Salvage,
}

/// Somebody who won a sector from the dark, for its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keeper {
    pub how: Kept,
    /// `None` once the account is gone.
    pub captain: Option<CaptainId>,
    pub at: DateTime<Utc>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It was dim, and was not lost.
    Held,
    /// The dark had it.
    TookBack,
}

/// Everybody who kept a sector, by sector, in the order of `log`. A line of
/// the log is all that is stored of it.
pub fn keepers(log: &[LogLine]) -> HashMap<Coord, Vec<Keeper>> {
    let mut keepers: HashMap<Coord, Vec<Keeper>> = HashMap::new();
    for line in log {
        let (at, how) = match &line.deed {
            Deed::Held { at } => (*at, Kept::Held),
            Deed::TakenBack { at } => (*at, Kept::TookBack),
            Deed::Scouted { .. }
            | Deed::Lit { .. }
            | Deed::Found { .. }
            | Deed::Named { .. }
            | Deed::LockOpened { .. }
            | Deed::CrewLost { .. }
            | Deed::Wrecked { .. }
            | Deed::WreckRecovered { .. }
            | Deed::WentAdrift { .. }
            | Deed::FuelPassed { .. }
            | Deed::OutpostStarted { .. }
            | Deed::OutpostGiven { .. }
            | Deed::OutpostStood { .. }
            | Deed::OutpostRaised { .. }
            | Deed::WaveBeaten { .. }
            | Deed::BearingTaken { .. }
            | Deed::FixMade
            | Deed::VoiceBeaten { .. }
            | Deed::HeartBeaten
            | Deed::WorldOpened
            | Deed::WentDim { .. }
            | Deed::Lost { .. }
            | Deed::SiegeOpened { .. }
            | Deed::SiegeHeld { .. }
            | Deed::SiegeLost { .. }
            | Deed::VoiceSilenced { .. }
            | Deed::VoiceReturned { .. }
            | Deed::HeartOpened { .. }
            | Deed::HeartShut
            | Deed::HeartFell => continue,
        };
        keepers.entry(at).or_default().push(Keeper {
            how,
            captain: line.captain,
            at: line.at,
        });
    }
    keepers
}

/// Every find, by sector. `number` is which atlas this is
/// (`AtlasPublic::number`).
pub(super) fn finds(
    world: &World,
    number: i64,
    rows: Vec<AtlasFind>,
) -> Result<HashMap<Coord, Vec<FindRecord>>> {
    let mut finds: HashMap<Coord, Vec<FindRecord>> = HashMap::new();
    for row in rows {
        let at = coord(row.at)?;
        let slot = site_slot(row.slot)?;
        finds.entry(at).or_default().push(FindRecord {
            slot,
            site: site(world, at, slot)?,
            name: row.name.map(SiteName::stored),
            finder: row.finder,
            found_at: row.found_at,
            web_path: public_site(at, slot).path(number),
        });
    }
    Ok(finds)
}

pub(super) fn world(row: &AtlasWorld) -> World {
    World::new(WorldSeed(row.seed as u64))
}

pub(super) fn spot(at: Coord) -> AtlasSpot {
    AtlasSpot {
        x: i16::from(at.x()),
        y: i16::from(at.y()),
    }
}

pub(super) fn public_place(at: Coord) -> AtlasPublicPlace {
    AtlasPublicPlace {
        x: at.x(),
        y: at.y(),
    }
}

pub(super) fn public_site(at: Coord, slot: SiteSlot) -> AtlasPublicSite {
    AtlasPublicSite {
        at: public_place(at),
        slot: slot.number(),
    }
}

pub(super) fn coord(at: AtlasSpot) -> Result<Coord> {
    Coord::new(i32::from(at.x), i32::from(at.y))
        .with_context(|| format!("atlas sector {},{} is off the map", at.x, at.y))
}

pub(super) fn salvage(stored: i32) -> Result<Salvage> {
    Ok(Salvage(
        u32::try_from(stored).context("reading atlas salvage")?,
    ))
}

pub(super) fn stored_salvage(salvage: Salvage) -> Result<i32> {
    i32::try_from(salvage.0).context("storing atlas salvage")
}

fn site(world: &World, at: Coord, slot: SiteSlot) -> Result<Site> {
    world.sector(at).site(slot).with_context(|| {
        format!(
            "atlas sector {},{} has no such site: {slot:?}",
            at.x(),
            at.y()
        )
    })
}

pub(super) fn site_slot(stored: i16) -> Result<SiteSlot> {
    SiteSlot::from_number(small(stored)?).with_context(|| format!("no atlas site slot {stored}"))
}

pub(super) fn small(stored: i16) -> Result<u8> {
    u8::try_from(stored).with_context(|| format!("atlas number {stored} is out of range"))
}
