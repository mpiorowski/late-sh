//! The work of each command: one transaction that locks what it touches,
//! reads the captain and the map, asks one rule, and writes the captain and
//! the deeds. Returns data; logging, counting and answering are the
//! caller's (`svc.rs`).
//!
//! Private to `service/` and `svc.rs`.

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasDeed, AtlasFind, AtlasGift, AtlasReport, AtlasSiege, AtlasWorld,
};
use late_core::models::atlas_public::AtlasPublic;
use late_core::models::user::User;
use rand_core::{OsRng, RngCore};
use tokio::time::Instant;
use tokio_postgres::{Client, IsolationLevel, Transaction};
use uuid::Uuid;

use super::command::{CaptainCommand, CaptainDone, CaptainError, CaptainRefusal, CaptainState};
use super::lease::{self, LeaseId, Reached, TakeOver, UnderLease};
use super::ledger::{self, Closed, Ledger};
use super::rows::{self, HouseSnapshot, Unread, Unreadable};
use crate::app::atlas::base::{dock, outpost};
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::fight::model::Fight;
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::name::SiteName;
use crate::app::atlas::records::{self, spot};
use crate::app::atlas::unit::{CaptainId, ExpeditionId};
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{Clock, ExpeditionReport, HelmDone, HelmRefusal};
use crate::app::atlas::world::{Coord, SiteSlot};

/// Who asks, when, and from which helm.
#[derive(Clone, Copy, Debug)]
pub(in crate::app::atlas) struct Asked {
    pub me: CaptainId,
    /// `None` from a session with no helm, which moves no ship.
    pub under: Option<UnderLease>,
    /// Nobody counts on it from here on, and the player may have asked again.
    pub until: Instant,
    pub clock: Clock,
}

/// A command that went through, and every line it put in the log.
#[derive(Debug)]
pub(in crate::app::atlas) struct Acted {
    pub done: CaptainDone,
    pub log: Vec<LogLine>,
    /// Whoever it went by because they do not read back.
    pub unread: Vec<Unread>,
}

/// Write the player's captain if this world has none of theirs: a new one,
/// or the one of the last world they played, carried over.
async fn ensure_captain(
    tx: &Transaction<'_>,
    world: &AtlasWorld,
    me: CaptainId,
    now: DateTime<Utc>,
) -> Result<()> {
    if AtlasCaptain::find_by_user(tx, world.id, me.0)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let sky = records::world(world);
    let today = now.date_naive();
    let captain = match AtlasCaptain::find_previous_by_user(tx, world.id, me.0).await? {
        Some(old) => ending::carry_over(&rows::captain(old)?.captain, &sky, me, today),
        None => dock::new_captain(&sky, me, today),
    };
    // Another session of theirs may have been first, with the same captain.
    AtlasCaptain::create_in_tx(tx, &rows::captain_params(world.id, me, &captain)?).await?;
    Ok(())
}

/// [`ensure_captain`] for somebody who only looks.
pub(in crate::app::atlas) async fn meet_captain(
    client: &mut Client,
    world: &AtlasWorld,
    me: CaptainId,
    now: DateTime<Utc>,
) -> Result<()> {
    let tx = client.transaction().await?;
    ensure_captain(&tx, world, me, now).await?;
    tx.commit().await?;
    Ok(())
}

/// The player's captain, the reports they have not read and who is at the
/// helm, all of one moment.
pub(in crate::app::atlas) async fn read_captain(
    client: &mut Client,
    world: &AtlasWorld,
    me: CaptainId,
) -> Result<CaptainState> {
    find_captain(client, world, me)
        .await?
        .with_context(|| format!("{} has no atlas captain", me.0))
}

/// [`read_captain`] for somebody who may not be one.
pub(in crate::app::atlas) async fn find_captain(
    client: &mut Client,
    world: &AtlasWorld,
    me: CaptainId,
) -> Result<Option<CaptainState>> {
    let tx = client
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .await?;
    let Some(row) = AtlasCaptain::find_by_user(&tx, world.id, me.0).await? else {
        return Ok(None);
    };
    let reports = AtlasReport::list_unread_by_user(&tx, world.id, me.0).await?;
    tx.commit().await?;
    let helm = row.lease.map(rows::helm);
    Ok(Some(CaptainState {
        captain: rows::captain(row)?.captain,
        // One that does not read back is put away by [`take_helm`].
        reports: reports
            .iter()
            .filter_map(|report| rows::parsed(&report.report).ok())
            .collect(),
        helm,
    }))
}

/// Do what a captain asks. Everything it changes is one transaction, and a
/// refusal leaves nothing behind.
pub(in crate::app::atlas) async fn run(
    client: &mut Client,
    asked: Asked,
    command: CaptainCommand,
) -> Result<Acted, CaptainError> {
    let (me, now) = (asked.me, asked.clock.now);
    let tx = client.transaction().await?;
    let world = AtlasWorld::lock_open(&tx)
        .await?
        .context("no atlas world is open")?;
    // It may have opened a moment ago.
    ensure_captain(&tx, &world, me, now).await?;
    let mut ledger = Ledger::open(&tx, world, asked.clock).await?;
    let done = match command {
        CaptainCommand::Helm(order) => {
            in_time(asked)?;
            at_the_helm(&tx, world.id, asked, too_late()).await?;
            let luck = RollSeed(OsRng.next_u64());
            let (captain, map) = ledger.captain(me).await?;
            let HelmDone { deeds, told, heard } =
                flight::act(captain, me, map, order, asked.clock, luck)?;
            ledger.note_play(me).await?;
            ledger.write(Some(me), deeds, now).await?;
            CaptainDone::Helm { told, heard }
        }
        CaptainCommand::PassFuel { to, fuel } => {
            in_time(asked)?;
            at_the_helm(&tx, world.id, asked, too_late()).await?;
            let phase = ledger.map.phase;
            let HelmDone { deeds, told, heard } = match ledger.pair(me, to).await? {
                Some((captain, stranded)) => flight::pass_fuel(captain, stranded, phase, to, fuel)?,
                None => return Err(HelmRefusal::NobodyAdrift.into()),
            };
            ledger.note_play(me).await?;
            ledger.write(Some(me), deeds, now).await?;
            CaptainDone::Helm { told, heard }
        }
        CaptainCommand::FinishFight { fight } => {
            finish_fight(&tx, &mut ledger, world.id, asked, &fight).await?
        }
        CaptainCommand::Dock(order) => {
            in_time(asked)?;
            at_the_helm(&tx, world.id, asked, too_late()).await?;
            let (captain, map) = ledger.captain(me).await?;
            dock::act(captain, map, order, now.date_naive())?;
            CaptainDone::Dock(order)
        }
        CaptainCommand::StartOutpost { at, salvage } => {
            in_time(asked)?;
            let (captain, map) = ledger.captain(me).await?;
            let given = outpost::start(captain, map, at, salvage)?;
            ledger.note_play(me).await?;
            paid(&mut ledger, me, at, given).await?
        }
        CaptainCommand::GiveOutpost { at, salvage } => {
            in_time(asked)?;
            let (captain, map) = ledger.captain(me).await?;
            let given = outpost::give(captain, map, at, salvage)?;
            ledger.note_play(me).await?;
            paid(&mut ledger, me, at, given).await?
        }
        CaptainCommand::Name { at, slot, name } => {
            name_find(&tx, world.id, me, at, slot, &name).await?;
            ledger
                .write(Some(me), vec![Deed::Named { at, slot }], now)
                .await?;
            CaptainDone::Named { at, slot, name }
        }
        CaptainCommand::ReadReport { id } => read_report(&tx, world.id, me, id, now).await?,
    };
    let Closed { log, unread } = ledger.close().await?;
    tx.commit().await?;
    Ok(Acted { done, log, unread })
}

/// What came of reaching for the helm, and of what stood in the way there.
#[derive(Debug)]
pub(in crate::app::atlas) struct Boarded {
    pub reached: Reached,
    /// What of theirs did not read back, and does not any more.
    pub mended: Vec<Unread>,
    pub log: Vec<LogLine>,
}

/// Take the helm. With it goes whatever of theirs does not read back and
/// would be in their way for good: the ship slips away from what it was in
/// the middle of, and a report is put away. Not before they have the helm:
/// until then another version of the game may still be playing it.
pub(in crate::app::atlas) async fn take_helm(
    client: &mut Client,
    world: &AtlasWorld,
    me: CaptainId,
    lease: LeaseId,
    take_over: TakeOver,
    clock: Clock,
) -> Result<Boarded> {
    let now = clock.now;
    if reads_back(client, world, me).await? {
        let reached = lease::take(&*client, world.id, me, lease, take_over, now).await?;
        return Ok(Boarded {
            reached,
            mended: Vec::new(),
            log: Vec::new(),
        });
    }
    let tx = client.transaction().await?;
    let world = AtlasWorld::lock_open(&tx)
        .await?
        .context("no atlas world is open")?;
    let reached = lease::take(&tx, world.id, me, lease, take_over, now).await?;
    match reached {
        Reached::Taken { .. } => {}
        Reached::Held(_) => {
            return Ok(Boarded {
                reached,
                mended: Vec::new(),
                log: Vec::new(),
            });
        }
    }
    let mut mended = Vec::new();
    for report in AtlasReport::list_unread_by_user(&tx, world.id, me.0).await? {
        if let Err(error) = rows::parsed::<ExpeditionReport>(&report.report) {
            AtlasReport::read_by_user(&tx, world.id, me.0, report.id, now).await?;
            mended.push(Unread {
                what: Unreadable::Report,
                id: report.id,
                error,
            });
        }
    }
    let mut ledger = Ledger::open(&tx, world, clock).await?;
    if let Some(error) = ledger.slip_away(me).await? {
        mended.push(Unread {
            what: Unreadable::Encounter,
            id: me.0,
            error,
        });
    }
    // A captain of whom nothing reads back is told of by the read after it.
    let Closed { log, unread: _ } = ledger.close().await?;
    tx.commit().await?;
    Ok(Boarded {
        reached,
        mended,
        log,
    })
}

/// Whether there is nothing of theirs to mend, as nearly always.
async fn reads_back(client: &Client, world: &AtlasWorld, me: CaptainId) -> Result<bool> {
    let Some(row) = AtlasCaptain::find_by_user(client, world.id, me.0).await? else {
        return Ok(true);
    };
    let is_whole = match rows::captain(row) {
        Ok(read) => read.cut_off.is_none(),
        // Past mending.
        Err(_) => true,
    };
    let reports = AtlasReport::list_unread_by_user(client, world.id, me.0).await?;
    let mut reports = reports.iter();
    Ok(is_whole && reports.all(|one| rows::parsed::<ExpeditionReport>(&one.report).is_ok()))
}

/// Hold the captain for the session at the helm. `overtaken` is the answer
/// to a command that was sent before one that is already in: the player had
/// no answer to it, and may have asked for the same thing again.
async fn at_the_helm(
    tx: &Transaction<'_>,
    world_id: Uuid,
    asked: Asked,
    overtaken: CaptainError,
) -> Result<(), CaptainError> {
    let not_theirs = CaptainError::Refused(CaptainRefusal::NotAtTheHelm);
    let Some(under) = asked.under else {
        return Err(not_theirs);
    };
    let write = under.write(world_id, asked.me, asked.clock.now);
    match AtlasCaptain::write_under_lease_in_tx(tx, write).await? {
        Some(last_seq) if under.is_after(last_seq) => Ok(()),
        Some(_) => Err(overtaken),
        None => Err(not_theirs),
    }
}

/// Whether anybody still counts on what was asked. Its place in line stops
/// one that comes after the one sent in its stead, and not one that comes
/// just before it, and what spends the bank without the helm has no place in
/// line at all. Asked with the world locked: whatever the player sends once
/// nobody counts on this one comes after it, or finds it refused here. Not
/// asked of the end of a fight, which counts once however late it is.
fn in_time(asked: Asked) -> Result<(), CaptainError> {
    match Instant::now() < asked.until {
        true => Ok(()),
        false => Err(too_late()),
    }
}

fn too_late() -> CaptainError {
    CaptainError::Failed(anyhow!("the command came too late to be done"))
}

/// Apply the end of a fight, once: the ship is in no fight after it, and a
/// second one sent before the answer to the first came is behind it in
/// line, whatever the ship is in by then.
async fn finish_fight(
    tx: &Transaction<'_>,
    ledger: &mut Ledger<'_, '_>,
    world_id: Uuid,
    asked: Asked,
    fight: &Fight,
) -> Result<CaptainDone, CaptainError> {
    let (me, now) = (asked.me, asked.clock.now);
    let no_fight = CaptainRefusal::NoFight;
    at_the_helm(tx, world_id, asked, CaptainError::Refused(no_fight)).await?;
    let (captain, map) = ledger.captain(me).await?;
    let Some(HelmDone { deeds, told, heard }) =
        flight::fight_over(captain, me, map, fight, asked.clock)
    else {
        return Err(CaptainError::Refused(no_fight));
    };
    ledger.note_play(me).await?;
    ledger.write(Some(me), deeds, now).await?;
    Ok(CaptainDone::Helm { told, heard })
}

async fn paid(
    ledger: &mut Ledger<'_, '_>,
    me: CaptainId,
    at: Coord,
    given: outpost::Given,
) -> Result<CaptainDone, CaptainError> {
    let (taken, state) = (given.taken, given.state);
    ledger.pay_outpost(me, at, given).await?;
    Ok(CaptainDone::OutpostPaid { at, taken, state })
}

async fn name_find(
    tx: &Transaction<'_>,
    world_id: Uuid,
    me: CaptainId,
    at: Coord,
    slot: SiteSlot,
    name: &SiteName,
) -> Result<(), CaptainError> {
    let (sector, number) = (spot(at), i16::from(slot.number()));
    if AtlasFind::name_by_user(tx, world_id, me.0, sector, number, name.as_str()).await? {
        return Ok(());
    }
    let refusal = match AtlasFind::find_at(tx, world_id, sector, number).await? {
        None => CaptainRefusal::NotFound,
        Some(find) => match find.finder.is_some_and(|finder| finder.user_id == me.0) {
            true => CaptainRefusal::AlreadyNamed,
            false => CaptainRefusal::NotTheFinder,
        },
    };
    Err(CaptainError::Refused(refusal))
}

async fn read_report(
    tx: &Transaction<'_>,
    world_id: Uuid,
    me: CaptainId,
    id: ExpeditionId,
    now: DateTime<Utc>,
) -> Result<CaptainDone, CaptainError> {
    match AtlasReport::read_by_user(tx, world_id, me.0, id.0, now).await? {
        Some(report) => Ok(CaptainDone::ReportRead(Box::new(
            rows::parsed(&report).context("reading an atlas report")?,
        ))),
        None => Err(CaptainError::Refused(CaptainRefusal::NoReport)),
    }
}

/// The shared map with everything the screens draw beside it, of one
/// moment, and what is not in it because it does not read back.
pub(in crate::app::atlas) async fn read_house(
    client: &mut Client,
    world: AtlasWorld,
    now: DateTime<Utc>,
) -> Result<(HouseSnapshot, Vec<Unread>)> {
    let tx = client
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .await?;
    let map = ledger::read_map(&tx, world, now).await?;
    let whole_log = match map.state.rest {
        Some(_) => Some(AtlasDeed::list(&tx, world.id).await?),
        None => None,
    };
    let rows = rows::SnapshotRows {
        map,
        number: AtlasPublic::number_of(&tx, world.id).await?,
        gifts: AtlasGift::list(&tx, world.id).await?,
        defenders: AtlasSiege::list_defenders(&tx, world.id).await?,
        crew_lost: AtlasDeed::list_crew_lost(&tx, world.id).await?,
        kept: AtlasDeed::list_kept(&tx, world.id).await?,
        log: AtlasDeed::list_last(&tx, world.id, rows::LOG_PAGE).await?,
        whole_log,
    };
    tx.commit().await?;
    let (mut snapshot, unread) = HouseSnapshot::read(rows)?;
    let names = User::list_usernames_by_ids(client, &snapshot.everybody()).await?;
    snapshot.captains = names
        .into_iter()
        .map(|(id, name)| (CaptainId(id), name))
        .collect();
    Ok((snapshot, unread))
}
