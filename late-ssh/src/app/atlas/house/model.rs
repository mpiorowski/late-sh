//! Contract. What the whole house shares: the map as every rule reads it,
//! the fights that need many captains, the log, and the end of a world.
//!
//! A rule never writes the map. It answers with [`Deed`]s, the service
//! writes each to its rows in the same transaction as the captain, and each
//! is a line in the log.

use std::ops::Deref;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::bearing::{Bearing, Bearings};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Chart, Fuel, Salvage};
use crate::app::atlas::ship::model::CrewName;
use crate::app::atlas::unit::{CaptainId, SiegeId, Wins, WreckId};
use crate::app::atlas::voyage::model::{Cargo, Wreck};
use crate::app::atlas::world::{Coord, SiteSlot, World};

/// The shared map: what the rules are given and the snapshot holds. Read
/// from the rows by the service.
#[derive(Clone, Debug)]
pub struct HouseMap {
    pub world: World,
    /// How many captains played in the last week: the size of the house.
    pub active: u32,
    pub phase: WorldPhase,
    pub chart: Chart,
    /// Every outpost, whatever its state.
    pub outposts: Vec<OutpostOnMap>,
    /// Lit sectors whose lock has been opened.
    pub opened: Vec<Coord>,
    /// Not recovered yet, and whose each is.
    pub wrecks: Vec<OwnedWreck>,
    /// Ships that wait for fuel or a tow.
    pub adrift: Vec<AdriftOnMap>,
    /// The ones going on.
    pub sieges: Vec<Siege>,
    /// Toward the fix on the source.
    pub bearings: Bearings,
    pub signal: OldSignal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutpostOnMap {
    pub at: Coord,
    pub state: OutpostState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedWreck {
    pub wreck: Wreck,
    /// `None` once the account is gone: then all of it is the finder's.
    pub owner: Option<CaptainId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdriftOnMap {
    pub captain: CaptainId,
    pub at: Coord,
}

/// The dark at an outpost. Over at `closes_at`, or as soon as `won_by` is
/// as long as `needs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Siege {
    pub id: SiegeId,
    pub at: Coord,
    /// What a wave is.
    pub foe: FoeId,
    /// Set when it opens, by how many captains were active.
    pub needs: Wins,
    /// A captain counts once.
    pub won_by: Vec<CaptainId>,
    pub opened_at: DateTime<Utc>,
    pub closes_at: DateTime<Utc>,
}

/// The fight at the source. Stored on the world, one value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OldSignal {
    /// By `VoiceId::ALL`. At least one of them sings.
    Singing { voices: [Voice; 4] },
    /// Every voice is silent at once. Shut again at `until`, with every
    /// voice back.
    Open {
        until: DateTime<Utc>,
        needs: Wins,
        won_by: Vec<CaptainId>,
    },
    /// The atlas is done.
    Fallen { at: DateTime<Utc> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voice {
    /// `won_by` empties when nobody has won against it for two weeks:
    /// `last_win` is `None` for a voice nobody has touched since.
    Sings {
        needs: Wins,
        won_by: Vec<CaptainId>,
        last_win: Option<DateTime<Utc>>,
    },
    /// Until it comes back whole, a week after it fell silent.
    Silent { until: DateTime<Utc> },
}

/// Whether a world is being played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldPhase {
    Open,
    /// The heart fell: no launches, and nothing on the map moves.
    Closed {
        at: DateTime<Utc>,
        /// When the next world opens.
        next_at: DateTime<Utc>,
    },
}

/// Something that happened to the shared map. Both what the service writes
/// to the map's rows and a line of the log, stored as it is.
///
/// Whose deed it is stands beside it ([`LogLine::captain`]); only the other
/// captain in it is named here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    // A captain's.
    /// What is there is known, and it is still dark.
    Scouted {
        at: Coord,
    },
    Lit {
        at: Coord,
    },
    /// They are the finder.
    Found {
        at: Coord,
        slot: SiteSlot,
    },
    Named {
        at: Coord,
        slot: SiteSlot,
    },
    LockOpened {
        at: Coord,
        lock: LockId,
    },
    CrewLost {
        at: Coord,
        name: CrewName,
    },
    /// The service makes the wreck.
    Wrecked {
        at: Coord,
        by: FoeId,
        cargo: Cargo,
    },
    /// `owed` goes to the owner's bank and locker.
    WreckRecovered {
        wreck: WreckId,
        at: Coord,
        owner: Option<CaptainId>,
        owed: Cargo,
    },
    WentAdrift {
        at: Coord,
    },
    FuelPassed {
        at: Coord,
        to: CaptainId,
        fuel: Fuel,
    },
    OutpostStarted {
        at: Coord,
    },
    OutpostGiven {
        at: Coord,
        salvage: Salvage,
    },
    /// The gift that finished it.
    OutpostStood {
        at: Coord,
    },
    OutpostRaised {
        at: Coord,
        to: OutpostLevel,
    },
    WaveBeaten {
        siege: SiegeId,
        at: Coord,
    },
    /// They beat the shade on a dim sector: it is lit as before.
    Held {
        at: Coord,
    },
    /// They beat the shade in a sector the dark had taken: it is lit again.
    TakenBack {
        at: Coord,
    },
    /// They lit `at`, the first new ground of the day past the wall
    /// (`house::bearing`).
    BearingTaken {
        at: Coord,
        nth: Bearing,
    },
    /// They took the last bearing it needs, or lit the last ground there was
    /// to take one on: from here on the source can be found. Where it is this
    /// does not say: the `Scouted` after it does, unless the house knew.
    FixMade,
    VoiceBeaten {
        voice: VoiceId,
    },
    HeartBeaten,

    // The house's, by the clock or by the last win that was needed.
    WorldOpened,
    /// The dark is on these for a night, all of them nearer to the base at
    /// `past` than to any other. The farthest out first.
    WentDim {
        past: Coord,
        sectors: Sectors,
    },
    /// Nobody held these: they are dark again. As in `WentDim`.
    Lost {
        past: Coord,
        sectors: Sectors,
    },
    SiegeOpened {
        siege: SiegeId,
        at: Coord,
        needs: Wins,
        closes_at: DateTime<Utc>,
    },
    SiegeHeld {
        siege: SiegeId,
        at: Coord,
    },
    SiegeLost {
        siege: SiegeId,
        at: Coord,
    },
    VoiceSilenced {
        voice: VoiceId,
    },
    VoiceReturned {
        voice: VoiceId,
    },
    HeartOpened {
        until: DateTime<Utc>,
    },
    HeartShut,
    HeartFell,
}

/// Some sectors, in order, and never none. Stored as a plain list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Coord>", into = "Vec<Coord>")]
pub struct Sectors(Vec<Coord>);

impl Sectors {
    pub(super) fn one(at: Coord) -> Sectors {
        Sectors(vec![at])
    }

    pub(super) fn push(&mut self, at: Coord) {
        self.0.push(at);
    }
}

impl TryFrom<Vec<Coord>> for Sectors {
    type Error = &'static str;

    fn try_from(sectors: Vec<Coord>) -> Result<Sectors, &'static str> {
        match sectors.is_empty() {
            true => Err("the dark was at no atlas sector"),
            false => Ok(Sectors(sectors)),
        }
    }
}

impl From<Sectors> for Vec<Coord> {
    fn from(sectors: Sectors) -> Vec<Coord> {
        sectors.0
    }
}

impl Deref for Sectors {
    type Target = [Coord];

    fn deref(&self) -> &[Coord] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Sectors {
    type Item = &'a Coord;
    type IntoIter = std::slice::Iter<'a, Coord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// A line of the house's news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub at: DateTime<Utc>,
    /// `None` for the house's own deeds, and once the account is gone.
    pub captain: Option<CaptainId>,
    pub deed: Deed,
}

/// One captain on the last page of a finished atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    pub captain: CaptainId,
    pub lit: u32,
    pub named: u32,
    pub given: Salvage,
    pub defended: u32,
}
