//! The way from the rows of `late_core::models::atlas` to the contract
//! types and back: the captain, the `HouseMap`, the log. No I/O. A row that
//! does not add up is an error, not a guess.
//!
//! A captain's bank is a column, for the database to hold above zero, and
//! is taken out of the JSON of the rest, so there is one of it. The columns
//! that say where the ship is are written from `Captain::whereabouts` here
//! and nowhere else.
//!
//! Private to `service/` and `svc.rs`, but for what a session is handed.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasCaptainParams, AtlasDeed, AtlasDefender, AtlasFind, AtlasGift, AtlasLease,
    AtlasOut, AtlasOutpost, AtlasOutpostLevel, AtlasPlace, AtlasRest, AtlasSector, AtlasSiege,
    AtlasWorld, AtlasWorldState, AtlasWreck,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use uuid::Uuid;

use super::lease::{Helm, LeaseId};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::expedition::{Chart, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{
    AdriftOnMap, Deed, HouseMap, LogLine, OldSignal, OutpostOnMap, OwnedWreck, Siege, Tally, Voice,
    WorldPhase,
};
use crate::app::atlas::records::{
    self, FindRecord, Giver, coord, salvage, site_slot, small, spot, stored_salvage,
};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::CrewName;
use crate::app::atlas::unit::{CaptainId, SiegeId, Wins, WreckId};
use crate::app::atlas::voyage::model::Wreck;
use crate::app::atlas::world::Coord;

/// Where the running fight is in a stored captain, for the checkpoint that
/// writes nothing else.
pub(super) const FIGHT_PATH: &[&str] = &["whereabouts", "voyage", "now", "fight", "fight"];

/// Where the bank would be in a stored captain, if it were stored there.
const BANK: &str = "bank";

/// Lines of the log a session is shown.
pub(in crate::app::atlas) const LOG_PAGE: i64 = 200;

/// The shared map as every session draws it, the same for all of them.
#[derive(Clone, Debug)]
pub struct HouseSnapshot {
    pub map: HouseMap,
    pub opened_at: DateTime<Utc>,
    /// By sector, the main find first.
    pub finds: HashMap<Coord, Vec<FindRecord>>,
    /// Who built an outpost, whoever gave the most first.
    pub plates: HashMap<Coord, Vec<Giver>>,
    /// Who held one against a siege, the first to win first.
    pub defenders: HashMap<Coord, Vec<CaptainId>>,
    /// Where somebody of a crew died.
    pub memorials: HashMap<Coord, Vec<Memorial>>,
    /// Every ship that is out, the longest out first.
    pub out: Vec<ShipOut>,
    /// The last lines, the newest first.
    pub log: Vec<LogLine>,
    /// Every captain and what they did, once the atlas is finished. Empty
    /// until then.
    pub last_page: Vec<Tally>,
    /// By name, everybody in the above. An account that is gone is not here.
    pub captains: HashMap<CaptainId, String>,
}

/// A crew member the dark kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Memorial {
    pub name: CrewName,
    /// Whose crew they were; `None` once the account is gone.
    pub captain: Option<CaptainId>,
    pub died_at: DateTime<Utc>,
}

/// A ship that is out, as anybody may see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShipOut {
    pub captain: CaptainId,
    pub trip: Trip,
}

/// What a ship that is out is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trip {
    ByHand {
        from: Coord,
        at: Coord,
        left_at: DateTime<Utc>,
    },
    Expedition {
        from: Coord,
        target: Coord,
        left_at: DateTime<Utc>,
        lands_at: DateTime<Utc>,
    },
    Homeward {
        from: Coord,
        to: Coord,
        left_at: DateTime<Utc>,
        lands_at: DateTime<Utc>,
    },
    Adrift {
        at: Coord,
        since: DateTime<Utc>,
        tow_at: DateTime<Utc>,
    },
}

/// Everything the map the rules are given is read from.
pub(super) struct MapRows {
    /// How many captains flew in the last week.
    pub active: u32,
    pub world: AtlasWorld,
    pub state: AtlasWorldState,
    pub sectors: Vec<AtlasSector>,
    pub finds: Vec<AtlasFind>,
    pub outposts: Vec<AtlasOutpost>,
    pub wrecks: Vec<AtlasWreck>,
    pub out: Vec<AtlasOut>,
    pub sieges: Vec<AtlasSiege>,
}

/// And what the snapshot has beside it.
pub(super) struct SnapshotRows {
    pub map: MapRows,
    /// Which atlas this is (`AtlasPublic::number`).
    pub number: i64,
    pub gifts: Vec<AtlasGift>,
    pub defenders: Vec<AtlasDefender>,
    pub crew_lost: Vec<AtlasDeed>,
    pub log: Vec<AtlasDeed>,
    /// The whole log, of a world that is finished.
    pub whole_log: Option<Vec<AtlasDeed>>,
}

pub(super) fn house_map(rows: &MapRows) -> Result<HouseMap> {
    let signal = rows
        .state
        .signal
        .as_ref()
        .context("the atlas world has not begun")?;
    let mut chart = Chart::dark();
    let mut opened = Vec::new();
    for sector in &rows.sectors {
        let at = coord(sector.at)?;
        match sector.lit {
            true => chart.light(at),
            false => chart.scout(at),
        }
        if sector.lock_opened {
            opened.push(at);
        }
    }
    for find in &rows.finds {
        chart.find(coord(find.at)?, site_slot(find.slot)?);
    }
    let mut outposts = Vec::with_capacity(rows.outposts.len());
    for row in &rows.outposts {
        outposts.push(OutpostOnMap {
            at: coord(row.at)?,
            state: outpost_state(row)?,
        });
    }
    let mut wrecks = Vec::with_capacity(rows.wrecks.len());
    for row in &rows.wrecks {
        wrecks.push(OwnedWreck {
            wreck: Wreck {
                id: WreckId(row.id),
                at: coord(row.at)?,
                cargo: parsed(&row.cargo).with_context(|| format!("reading wreck {}", row.id))?,
                fell_at: row.fell_at,
            },
            owner: row.owner_id.map(CaptainId),
        });
    }
    let mut adrift = Vec::new();
    for row in &rows.out {
        let ship = ship_out(row)?;
        match ship.trip {
            Trip::Adrift { at, .. } => adrift.push(AdriftOnMap {
                captain: ship.captain,
                at,
            }),
            Trip::ByHand { .. } | Trip::Expedition { .. } | Trip::Homeward { .. } => {}
        }
    }
    let mut sieges = Vec::with_capacity(rows.sieges.len());
    for row in &rows.sieges {
        sieges.push(siege(row)?);
    }
    Ok(HouseMap {
        world: records::world(&rows.world),
        active: rows.active,
        phase: phase(rows.state.rest),
        chart,
        outposts,
        opened,
        wrecks,
        adrift,
        sieges,
        signal: old_signal(signal)?,
    })
}

impl HouseSnapshot {
    /// Without the names, which are read once it is known whose are needed
    /// ([`Self::everybody`]).
    pub(super) fn read(rows: SnapshotRows) -> Result<HouseSnapshot> {
        let map = house_map(&rows.map)?;
        let places: HashMap<Uuid, Coord> = rows
            .map
            .outposts
            .iter()
            .map(|row| Ok((row.id, coord(row.at)?)))
            .collect::<Result<_>>()?;
        let mut plates: HashMap<Coord, Vec<Giver>> = HashMap::new();
        for gift in rows.gifts {
            let at = places
                .get(&gift.outpost_id)
                .with_context(|| format!("no atlas outpost {}", gift.outpost_id))?;
            plates.entry(*at).or_default().push(Giver {
                salvage: salvage(gift.salvage)?,
                player: gift.giver,
            });
        }
        let mut defenders: HashMap<Coord, Vec<CaptainId>> = HashMap::new();
        for row in rows.defenders {
            defenders
                .entry(coord(row.at)?)
                .or_default()
                .push(CaptainId(row.user_id));
        }
        let mut memorials: HashMap<Coord, Vec<Memorial>> = HashMap::new();
        for line in log(&rows.crew_lost)? {
            if let Deed::CrewLost { at, name } = line.deed {
                memorials.entry(at).or_default().push(Memorial {
                    name,
                    captain: line.captain,
                    died_at: line.at,
                });
            }
        }
        let out = rows
            .map
            .out
            .iter()
            .map(ship_out)
            .collect::<Result<Vec<_>>>()?;
        let last_page = match &rows.whole_log {
            Some(whole) => ending::tallies(&log(whole)?),
            None => Vec::new(),
        };
        Ok(HouseSnapshot {
            finds: records::finds(&map.world, rows.number, rows.map.finds)?,
            map,
            opened_at: rows.map.world.opened_at,
            plates,
            defenders,
            memorials,
            out,
            log: log(&rows.log)?,
            last_page,
            captains: HashMap::new(),
        })
    }

    /// Everybody it speaks of by id alone.
    pub(super) fn everybody(&self) -> Vec<Uuid> {
        let mut all: HashSet<CaptainId> = HashSet::new();
        all.extend(self.map.wrecks.iter().filter_map(|wreck| wreck.owner));
        all.extend(self.map.sieges.iter().flat_map(|siege| &siege.won_by));
        match &self.map.signal {
            OldSignal::Singing { voices } => {
                for voice in voices {
                    match voice {
                        Voice::Sings { won_by, .. } => all.extend(won_by),
                        Voice::Silent { .. } => {}
                    }
                }
            }
            OldSignal::Open { won_by, .. } => all.extend(won_by),
            OldSignal::Fallen { .. } => {}
        }
        all.extend(self.defenders.values().flatten());
        all.extend(self.memorials.values().flatten().filter_map(|m| m.captain));
        all.extend(self.out.iter().map(|ship| ship.captain));
        all.extend(self.last_page.iter().map(|tally| tally.captain));
        for line in &self.log {
            all.extend(line.captain);
            all.extend(other_captain(&line.deed));
        }
        all.into_iter().map(|captain| captain.0).collect()
    }
}

/// The captain a deed names beside whose it is.
fn other_captain(deed: &Deed) -> Option<CaptainId> {
    match deed {
        Deed::WreckRecovered { owner, .. } => *owner,
        Deed::FuelPassed { to, .. } => Some(*to),
        Deed::Scouted { .. }
        | Deed::Lit { .. }
        | Deed::Found { .. }
        | Deed::Named { .. }
        | Deed::LockOpened { .. }
        | Deed::CrewLost { .. }
        | Deed::Wrecked { .. }
        | Deed::WentAdrift { .. }
        | Deed::OutpostStarted { .. }
        | Deed::OutpostGiven { .. }
        | Deed::OutpostStood { .. }
        | Deed::OutpostRaised { .. }
        | Deed::WaveBeaten { .. }
        | Deed::VoiceBeaten { .. }
        | Deed::HeartBeaten
        | Deed::WorldOpened
        | Deed::SiegeOpened { .. }
        | Deed::SiegeHeld { .. }
        | Deed::SiegeLost { .. }
        | Deed::VoiceSilenced { .. }
        | Deed::VoiceReturned { .. }
        | Deed::HeartOpened { .. }
        | Deed::HeartShut
        | Deed::HeartFell => None,
    }
}

/// A captain as stored, or an error that says whose will not be read.
pub(super) fn captain(row: AtlasCaptain) -> Result<Captain> {
    let mut state = row.state;
    let whose = || format!("reading the atlas captain of {}", row.user_id);
    state
        .as_object_mut()
        .context("it is not an object")
        .with_context(whose)?
        .insert(BANK.to_string(), Value::from(row.bank));
    serde_json::from_value(state).with_context(whose)
}

pub(super) fn captain_params(
    world_id: Uuid,
    me: CaptainId,
    captain: &Captain,
) -> Result<AtlasCaptainParams> {
    let mut state = stored(captain)?;
    state
        .as_object_mut()
        .context("an atlas captain is not stored as an object")?
        .remove(BANK);
    Ok(AtlasCaptainParams {
        world_id,
        user_id: me.0,
        bank: stored_salvage(captain.bank)?,
        state,
        place: place(&captain.whereabouts),
    })
}

fn place(whereabouts: &Whereabouts) -> AtlasPlace {
    match whereabouts {
        Whereabouts::Docked { at } => AtlasPlace::Docked { at: spot(*at) },
        Whereabouts::Voyage(voyage) => AtlasPlace::Voyage {
            from: spot(voyage.from),
            at: spot(voyage.at),
            left_at: voyage.launched_at,
        },
        Whereabouts::Expedition(flown) => AtlasPlace::Expedition {
            from: spot(flown.from),
            target: spot(flown.target),
            left_at: flown.left_at,
            lands_at: flown.lands_at,
        },
        Whereabouts::Homeward(homeward) => AtlasPlace::Homeward {
            from: spot(homeward.from),
            to: spot(homeward.to),
            left_at: homeward.left_at,
            lands_at: homeward.lands_at,
        },
        Whereabouts::Adrift(adrift) => AtlasPlace::Adrift {
            from: spot(adrift.voyage.from),
            at: spot(adrift.voyage.at),
            since: adrift.since,
            tow_at: adrift.tow_at,
        },
    }
}

fn ship_out(row: &AtlasOut) -> Result<ShipOut> {
    let trip = match row.place {
        AtlasPlace::Voyage { from, at, left_at } => Trip::ByHand {
            from: coord(from)?,
            at: coord(at)?,
            left_at,
        },
        AtlasPlace::Expedition {
            from,
            target,
            left_at,
            lands_at,
        } => Trip::Expedition {
            from: coord(from)?,
            target: coord(target)?,
            left_at,
            lands_at,
        },
        AtlasPlace::Homeward {
            from,
            to,
            left_at,
            lands_at,
        } => Trip::Homeward {
            from: coord(from)?,
            to: coord(to)?,
            left_at,
            lands_at,
        },
        AtlasPlace::Adrift {
            from: _,
            at,
            since,
            tow_at,
        } => Trip::Adrift {
            at: coord(at)?,
            since,
            tow_at,
        },
        AtlasPlace::Docked { .. } => {
            anyhow::bail!("the atlas ship of {} is out and docked", row.user_id)
        }
    };
    Ok(ShipOut {
        captain: CaptainId(row.user_id),
        trip,
    })
}

pub(super) fn helm(lease: AtlasLease) -> Helm {
    Helm {
        lease: LeaseId::stored(lease.id),
        since: lease.since,
        until: lease.until,
    }
}

fn phase(rest: Option<AtlasRest>) -> WorldPhase {
    match rest {
        None => WorldPhase::Open,
        Some(rest) => WorldPhase::Closed {
            at: rest.finished_at,
            next_at: rest.next_at,
        },
    }
}

fn outpost_state(row: &AtlasOutpost) -> Result<OutpostState> {
    Ok(match (row.stood_at, row.fell_at) {
        (Some(_), _) => OutpostState::Standing {
            level: match row.level {
                AtlasOutpostLevel::Post => OutpostLevel::Post,
                AtlasOutpostLevel::Yard => OutpostLevel::Yard,
                AtlasOutpostLevel::Beacon => OutpostLevel::Beacon,
            },
            toward_next: salvage(row.toward_next)?,
        },
        (None, None) => OutpostState::Rising {
            paid: salvage(row.paid)?,
        },
        (None, Some(_)) => OutpostState::Fallen {
            paid: salvage(row.paid)?,
        },
    })
}

/// `row` once `taken` more has gone in and it has become `state`.
pub(super) fn outpost_row(
    row: &AtlasOutpost,
    state: OutpostState,
    taken: Salvage,
    now: DateTime<Utc>,
) -> Result<AtlasOutpost> {
    let down = |paid: Salvage, fell_at| -> Result<AtlasOutpost> {
        Ok(AtlasOutpost {
            paid: stored_salvage(paid)?,
            stood_at: None,
            level: AtlasOutpostLevel::Post,
            toward_next: 0,
            fell_at,
            ..*row
        })
    };
    match state {
        OutpostState::Rising { paid } => down(paid, None),
        OutpostState::Fallen { paid } => down(paid, Some(row.fell_at.unwrap_or(now))),
        OutpostState::Standing { level, toward_next } => Ok(AtlasOutpost {
            // What it stood up for is kept; what goes in after that is
            // `toward_next`.
            paid: match row.stood_at {
                Some(_) => row.paid,
                None => stored_salvage(Salvage(salvage(row.paid)?.0 + taken.0))?,
            },
            stood_at: Some(row.stood_at.unwrap_or(now)),
            level: match level {
                OutpostLevel::Post => AtlasOutpostLevel::Post,
                OutpostLevel::Yard => AtlasOutpostLevel::Yard,
                OutpostLevel::Beacon => AtlasOutpostLevel::Beacon,
            },
            toward_next: stored_salvage(toward_next)?,
            fell_at: None,
            ..*row
        }),
    }
}

pub(super) fn siege(row: &AtlasSiege) -> Result<Siege> {
    Ok(Siege {
        id: SiegeId(row.id),
        at: coord(row.at)?,
        foe: parsed(&row.foe).with_context(|| format!("reading siege {}", row.id))?,
        needs: Wins(small(row.needs)?),
        won_by: row.won_by.iter().copied().map(CaptainId).collect(),
        opened_at: row.opened_at,
        closes_at: row.closes_at,
    })
}

pub(super) fn old_signal(row: &Value) -> Result<OldSignal> {
    parsed(row).context("reading the old signal")
}

fn log(rows: &[AtlasDeed]) -> Result<Vec<LogLine>> {
    rows.iter()
        .map(|row| {
            Ok(LogLine {
                at: row.happened_at,
                captain: row.captain_id.map(CaptainId),
                deed: parsed(&row.deed).context("reading the atlas log")?,
            })
        })
        .collect()
}

pub(super) fn parsed<T: DeserializeOwned>(value: &Value) -> Result<T> {
    T::deserialize(value).context("it is not what it was stored as")
}

pub(super) fn stored<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).context("storing a part of the atlas")
}
