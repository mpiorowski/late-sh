//! What happens by the clock, whoever is watching: expeditions land, ships
//! on autopilot come home, tows arrive, sieges open and end, voices grow
//! back, the heart shuts, a finished world is put away and the next one
//! opens.
//!
//! One step, [`settle`], called by `AtlasService::settle_house_at`:
//! idempotent, so every replica runs it on the same timer and a second
//! caller finds nothing due. It looks without the atlas's lock, and nearly
//! every time that is all. What is due is a transaction of its own under
//! the lock, where it is looked at again: ships first, in the order they
//! fell due, each against the map as the one before it left it, then the
//! sieges, the signal, and a siege to open.
//!
//! A ship that cannot be brought in (a captain that does not parse) is an
//! error of its own and holds up nobody else. Nor does one who has a part in
//! what the house did and does not read back: it goes by without them.
//!
//! Private to `svc.rs`.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasDeed, AtlasReport, AtlasReportParams, AtlasSiege, AtlasWorld,
    AtlasWorldState,
};
use rand_core::{OsRng, RngCore};
use tokio_postgres::{Client, Transaction};
use uuid::Uuid;

use super::ledger::{self, Closed, Ledger};
use super::rows::{self, Unread};
use crate::app::atlas::base::outpost;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::house::model::{Deed, HouseMap, LogLine, WorldPhase};
use crate::app::atlas::house::{siege, signal};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::{CaptainId, SiegeId};
use crate::app::atlas::voyage::model::{Clock, ExpeditionReport, VoyageEnd};
use crate::app::atlas::voyage::{expedition, flight};

/// What the clock did, for the caller to log and count.
#[derive(Debug)]
pub(in crate::app::atlas) struct Settled {
    /// The one that is played now.
    pub world: AtlasWorld,
    pub ships: Vec<BroughtIn>,
    /// Every line it put in the log.
    pub log: Vec<LogLine>,
    /// Whoever it went by because they do not read back.
    pub unread: Vec<Unread>,
    /// The ships that could not be brought in, each on its own.
    pub failures: Vec<Stuck>,
    /// The house's own business. Whoever goes on to read or move the house
    /// has to look at it: with an error in here, what is over by the clock
    /// may still stand.
    pub house: Result<()>,
}

/// A ship the clock brought in.
#[derive(Debug)]
pub(in crate::app::atlas) struct BroughtIn {
    pub captain: CaptainId,
    pub how: Homecoming,
}

#[derive(Debug)]
pub(in crate::app::atlas) enum Homecoming {
    Expedition(ExpeditionReport),
    /// On autopilot, from a trip handed over.
    Autopilot(VoyageEnd),
    Tow(VoyageEnd),
}

/// A ship that was due and could not be brought in. The next step tries
/// again.
#[derive(Debug)]
pub(in crate::app::atlas) struct Stuck {
    pub captain: CaptainId,
    pub error: anyhow::Error,
}

/// Do everything that is due by `now`. `glimpse` is the map as this replica
/// last read it, which is enough to see that a siege may be due: whether it
/// is, is decided under the lock.
pub(in crate::app::atlas) async fn settle(
    client: &mut Client,
    glimpse: Option<&HouseMap>,
    clock: Clock,
) -> Result<Settled> {
    let now = clock.now;
    let mut log = Vec::new();
    let (world, state) = match read_world(client).await? {
        Some((world, state)) if !is_retiring(&state, now) && state.signal.is_some() => {
            (world, state)
        }
        Some(_) | None => {
            log.extend(open_world(client, now).await?);
            read_world(client)
                .await?
                .context("the atlas world just opened is gone")?
        }
    };
    let mut settled = Settled {
        world,
        ships: Vec::new(),
        log,
        unread: Vec::new(),
        failures: Vec::new(),
        house: Ok(()),
    };
    for due in AtlasCaptain::list_due(&*client, world.id, now).await? {
        let captain = CaptainId(due);
        match bring_in(client, world.id, captain, clock).await {
            Ok(Some((how, closed))) => {
                settled.log.extend(closed.log);
                settled.unread.extend(closed.unread);
                settled.ships.push(BroughtIn { captain, how });
            }
            // Another replica was first.
            Ok(None) => {}
            Err(error) => settled.failures.push(Stuck { captain, error }),
        }
    }
    // A ship still comes home to a finished world (its rules see to it that
    // it changes nothing there), but the world itself stands still.
    if state.rest.is_some() {
        return Ok(settled);
    }
    match settle_house(client, &world, &state, glimpse, clock).await {
        Ok(None) => {}
        Ok(Some(closed)) => {
            settled.log.extend(closed.log);
            settled.unread.extend(closed.unread);
        }
        Err(error) => settled.house = Err(error),
    }
    Ok(settled)
}

async fn read_world(client: &Client) -> Result<Option<(AtlasWorld, AtlasWorldState)>> {
    match AtlasWorld::find_open(client).await? {
        Some(world) => {
            let state = AtlasWorldState::find(client, world.id).await?;
            Ok(Some((world, state)))
        }
        None => Ok(None),
    }
}

/// Whether the world is over and the next one may open.
fn is_retiring(state: &AtlasWorldState, now: DateTime<Utc>) -> bool {
    state.rest.is_some_and(|rest| rest.next_at <= now)
}

/// Put a world away whose rest is over, open one if none is, and begin it.
async fn open_world(client: &mut Client, now: DateTime<Utc>) -> Result<Vec<LogLine>> {
    let tx = client.transaction().await?;
    let standing = match AtlasWorld::lock_open(&tx).await? {
        Some(world) => match AtlasWorldState::retire_in_tx(&tx, world.id, now).await? {
            true => None,
            false => Some(world),
        },
        None => None,
    };
    let world = match standing {
        Some(world) => world,
        None => AtlasWorld::raise_in_tx(&tx, OsRng.next_u64() as i64, now).await?,
    };
    let log = begin(&tx, &world, now).await?;
    tx.commit().await?;
    Ok(log)
}

/// Give a world its Old Signal, once.
async fn begin(
    tx: &Transaction<'_>,
    world: &AtlasWorld,
    now: DateTime<Utc>,
) -> Result<Vec<LogLine>> {
    let signal = signal::untouched(ledger::active(tx, now).await?);
    let begun =
        AtlasWorldState::move_signal_in_tx(tx, world.id, None, &rows::stored(&signal)?).await?;
    if !begun {
        return Ok(Vec::new());
    }
    let deed = Deed::WorldOpened;
    AtlasDeed::write_in_tx(tx, world.id, None, &rows::stored(&deed)?, now).await?;
    Ok(vec![LogLine {
        at: now,
        captain: None,
        deed,
    }])
}

/// Bring in one ship, if it is still due.
async fn bring_in(
    client: &mut Client,
    world_id: Uuid,
    me: CaptainId,
    clock: Clock,
) -> Result<Option<(Homecoming, Closed)>> {
    let now = clock.now;
    let tx = client.transaction().await?;
    let Some(mut ledger) = open_ledger(&tx, world_id, clock).await? else {
        return Ok(None);
    };
    let Some((captain, map)) = ledger.find(me).await? else {
        return Ok(None);
    };
    let towed = matches!(captain.whereabouts, Whereabouts::Adrift(_));
    let how = match expedition::land(captain, me, map, now) {
        Some((report, deeds)) => {
            let landed_at = report.flown.lands_at;
            let params = AtlasReportParams {
                id: report.flown.id.0,
                world_id,
                user_id: me.0,
                report: rows::stored(&report)?,
                landed_at,
            };
            if !AtlasReport::write_in_tx(&tx, &params).await? {
                anyhow::bail!("atlas expedition {} landed twice", report.flown.id.0);
            }
            ledger.write(Some(me), deeds, landed_at).await?;
            AtlasCaptain::note_flown_in_tx(&tx, world_id, me.0, now).await?;
            Homecoming::Expedition(report)
        }
        None => {
            let Some(end) = flight::come_home(captain, now) else {
                return Ok(None);
            };
            // Its base may have fallen while it was out.
            if let Whereabouts::Docked { at } = &mut captain.whereabouts {
                *at = outpost::shelter(map, *at);
            }
            match towed {
                true => Homecoming::Tow(end),
                false => Homecoming::Autopilot(end),
            }
        }
    };
    let closed = ledger.close().await?;
    tx.commit().await?;
    Ok(Some((how, closed)))
}

/// The sieges that are over, what time has done to the signal, and a siege
/// to open. `None` when nothing was due.
async fn settle_house(
    client: &mut Client,
    world: &AtlasWorld,
    state: &AtlasWorldState,
    glimpse: Option<&HouseMap>,
    clock: Clock,
) -> Result<Option<Closed>> {
    let now = clock.now;
    let mut over = false;
    // By a foe that does not read back: it is on no map, so nobody can fight
    // it, and when its window closes it is taken for held.
    let mut lapsed = Vec::new();
    for row in AtlasSiege::list_open(&*client, world.id).await? {
        match rows::siege(&row) {
            Ok(siege) => over |= !siege::goes_on(&siege, now),
            Err(_) if row.closes_at <= now => lapsed.push(row.id),
            Err(_) => {}
        }
    }
    let before = rows::old_signal(state.signal.as_ref().context("the world has not begun")?)?;
    let active = ledger::active(&*client, now).await?;
    let moved = signal::settle(&before, active, now).0 != before;
    let (id, luck) = (SiegeId(Uuid::now_v7()), RollSeed(OsRng.next_u64()));
    let opens = glimpse.is_some_and(|map| siege::due(map, id, active, now, luck).is_some());
    if !over && lapsed.is_empty() && !moved && !opens {
        return Ok(None);
    }
    let tx = client.transaction().await?;
    let Some(mut ledger) = open_ledger(&tx, world.id, clock).await? else {
        return Ok(None);
    };
    match ledger.map.phase {
        WorldPhase::Open => {}
        // The heart fell since.
        WorldPhase::Closed { .. } => return Ok(None),
    }
    for siege in lapsed {
        AtlasSiege::end_in_tx(&tx, world.id, siege, true, now).await?;
    }
    ledger.end_sieges(now).await?;
    ledger.settle_signal().await?;
    if let Some((siege, deed)) = siege::due(&ledger.map, id, active, now, luck) {
        ledger.open_siege(siege, deed).await?;
    }
    let closed = ledger.close().await?;
    tx.commit().await?;
    Ok(Some(closed))
}

/// The ledger of the world that was looked at, under the atlas's lock.
/// `None` when it is gone since.
async fn open_ledger<'a, 't>(
    tx: &'a Transaction<'t>,
    world_id: Uuid,
    clock: Clock,
) -> Result<Option<Ledger<'a, 't>>> {
    let world = match AtlasWorld::lock_open(tx).await? {
        Some(world) if world.id == world_id => world,
        Some(_) | None => return Ok(None),
    };
    Ok(Some(Ledger::open(tx, world, clock).await?))
}
