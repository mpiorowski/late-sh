//! The end of a world and the start of the next one. Pure.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};

use super::bearing::Bearings;
use super::model::{Deed, HouseMap, LogLine, Tally, WorldPhase};
use super::signal;
use crate::app::atlas::base::dock;
use crate::app::atlas::expedition::{Chart, Salvage};
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::world::World;

/// How long a finished atlas hangs before the next one opens.
const BETWEEN_WORLDS: Duration = Duration::days(3);

/// The phase a world goes into when its heart falls.
pub fn close(now: DateTime<Utc>) -> WorldPhase {
    WorldPhase::Closed {
        at: now,
        next_at: now + BETWEEN_WORLDS,
    }
}

/// A world as it opens: dark but for home. `active` is how many captains
/// played in the last week.
pub fn open(world: World, active: u32) -> HouseMap {
    HouseMap {
        world,
        active,
        phase: WorldPhase::Open,
        chart: Chart::dark(),
        outposts: Vec::new(),
        opened: Vec::new(),
        wrecks: Vec::new(),
        adrift: Vec::new(),
        sieges: Vec::new(),
        bearings: Bearings::NONE,
        signal: signal::untouched(active),
    }
}

/// The captain as they start in the next world: a new one, with the designs
/// they own and a mark for the one that is done.
pub fn carry_over(old: &Captain, world: &World, me: CaptainId, today: NaiveDate) -> Captain {
    Captain {
        designs: old.designs.clone(),
        marks: old.marks.saturating_add(1),
        ..dock::new_captain(world, me, today)
    }
}

/// The last page, most lit first, from the whole log of the world: everybody
/// with a line in it.
pub fn tallies(log: &[LogLine]) -> Vec<Tally> {
    let mut by_captain: BTreeMap<CaptainId, Tally> = BTreeMap::new();
    for line in log {
        let Some(captain) = line.captain else {
            continue;
        };
        let tally = by_captain.entry(captain).or_insert(Tally {
            captain,
            lit: 0,
            named: 0,
            given: Salvage(0),
            defended: 0,
        });
        match &line.deed {
            Deed::Lit { .. } => tally.lit += 1,
            Deed::Named { .. } => tally.named += 1,
            Deed::OutpostGiven { salvage, .. } => {
                tally.given = Salvage(tally.given.0.saturating_add(salvage.0));
            }
            // Whoever lit a sector first is who lit it: what the dark was on or
            // had is defended ground.
            Deed::WaveBeaten { .. } | Deed::Held { .. } | Deed::TakenBack { .. } => {
                tally.defended += 1;
            }
            Deed::Scouted { .. }
            | Deed::Found { .. }
            | Deed::LockOpened { .. }
            | Deed::CrewLost { .. }
            | Deed::Wrecked { .. }
            | Deed::WreckRecovered { .. }
            | Deed::WentAdrift { .. }
            | Deed::FuelPassed { .. }
            | Deed::OutpostStarted { .. }
            | Deed::OutpostStood { .. }
            | Deed::OutpostRaised { .. }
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
            | Deed::HeartFell => {}
        }
    }
    let mut tallies: Vec<Tally> = by_captain.into_values().collect();
    tallies.sort_by_key(|tally| {
        std::cmp::Reverse((tally.lit, tally.named, tally.given, tally.defended))
    });
    tallies
}
