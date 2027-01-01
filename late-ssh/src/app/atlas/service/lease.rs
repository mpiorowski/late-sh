//! The helm: one session flies a ship at a time, and a fight outlives the
//! session that was in it.
//!
//! A lease is columns on the captain's row, taken and renewed by one
//! conditional `UPDATE` each, so two sessions on two replicas cannot both
//! hold it. Whoever's id is on the row flies the ship. The session at the
//! helm renews it every [`HEARTBEAT`]; [`LEASE`] after the last time, any
//! other session of the same player may take it, and at any time one may
//! that says so ([`TakeOver::Always`]). A lease that has run out and that
//! nobody took is still its session's: a slow database costs nobody a
//! fight.
//!
//! A checkpoint writes the fight as it stands and renews the lease in the
//! same statement; one from a session that has lost the helm writes
//! nothing. What a session sends runs in tasks of its own and may arrive
//! out of order, so each write takes a [`Ticket`] as it is sent and the row
//! keeps the number of the last one: a checkpoint overtaken by a later one,
//! or by the end of its fight, writes nothing. The last command has a number
//! of its own, so the end of a fight is only overtaken by another command,
//! never by a checkpoint. Leaving takes the fight with it in the same
//! statement, so no checkpoint is left on its way behind a helm that is
//! free. No word moves the end of a lease back, however late it comes.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasLastWrite, AtlasLeaseClaim, AtlasLeaseTaken, AtlasLeaseWrite, AtlasWorld,
};
use tokio_postgres::GenericClient;
use uuid::Uuid;

use super::rows;
use crate::app::atlas::fight::model::Fight;
use crate::app::atlas::unit::CaptainId;

/// How long a helm is held after the last word of the session at it.
pub const LEASE: Duration = Duration::from_secs(45);
/// How often a session at a helm says it is still there.
pub const HEARTBEAT: Duration = Duration::from_secs(10);

/// One session at one helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LeaseId(Uuid);

impl LeaseId {
    pub(in crate::app::atlas) fn draw() -> LeaseId {
        LeaseId(Uuid::now_v7())
    }

    pub(super) fn stored(id: Uuid) -> LeaseId {
        LeaseId(id)
    }
}

/// Whether to take the helm from another session of the same player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeOver {
    IfFree,
    Always,
}

/// Who has the helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Helm {
    pub lease: LeaseId,
    pub since: DateTime<Utc>,
    /// Free for the taking from here on, unless they renew it.
    pub until: DateTime<Utc>,
}

/// The place of a write among everything this process sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::app::atlas) struct Ticket(i64);

/// Hands out tickets. A counter of this process alone is enough: it orders
/// what is written under one lease, a lease is one session's, and a session
/// lives in one process.
#[derive(Clone, Debug, Default)]
pub(in crate::app::atlas) struct Tickets(Arc<AtomicI64>);

impl Tickets {
    pub(in crate::app::atlas) fn draw(&self) -> Ticket {
        Ticket(self.0.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// The lease a write is made under, and its place among the others.
#[derive(Clone, Copy, Debug)]
pub(in crate::app::atlas) struct UnderLease {
    pub lease: LeaseId,
    pub ticket: Ticket,
}

impl UnderLease {
    pub(super) fn write(
        self,
        world_id: Uuid,
        me: CaptainId,
        now: DateTime<Utc>,
    ) -> AtlasLeaseWrite {
        AtlasLeaseWrite {
            world_id,
            user_id: me.0,
            lease_id: self.lease.0,
            seq: self.ticket.0,
            until: now + LEASE,
        }
    }

    pub(super) fn last_write(self, world_id: Uuid, me: CaptainId) -> AtlasLastWrite {
        AtlasLastWrite {
            world_id,
            user_id: me.0,
            lease_id: self.lease.0,
            seq: self.ticket.0,
        }
    }

    /// Whether no command that was sent after it went in before it.
    pub(super) fn is_after(self, last_seq: i64) -> bool {
        self.ticket.0 > last_seq
    }
}

/// What came of reaching for the helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::atlas) enum Reached {
    /// Theirs now. `from` is the session that had it, if one did.
    Taken {
        from: Option<LeaseId>,
    },
    Held(Helm),
}

/// Take the helm of a captain there is.
pub(in crate::app::atlas) async fn take(
    client: &impl GenericClient,
    world_id: Uuid,
    me: CaptainId,
    lease: LeaseId,
    take_over: TakeOver,
    now: DateTime<Utc>,
) -> Result<Reached> {
    let claim = AtlasLeaseClaim {
        world_id,
        user_id: me.0,
        lease_id: lease.0,
        by_force: match take_over {
            TakeOver::IfFree => false,
            TakeOver::Always => true,
        },
        now,
        until: now + LEASE,
    };
    // The other session may leave between the claim and the look at who has
    // it, and then the helm is free after all.
    loop {
        match AtlasCaptain::take_lease(client, claim).await? {
            Some(AtlasLeaseTaken { from }) => {
                return Ok(Reached::Taken {
                    from: from.map(LeaseId),
                });
            }
            None => {}
        }
        let captain = AtlasCaptain::find_by_user(client, world_id, me.0)
            .await?
            .context("no atlas captain to take the helm of")?;
        match captain.lease {
            Some(lease) => return Ok(Reached::Held(rows::helm(lease))),
            None => {}
        }
    }
}

/// Whether the helm is still theirs after a word from the session at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::atlas) enum Grip {
    Kept,
    /// Another session's, or the captain's world is over.
    Lost,
}

pub(in crate::app::atlas) async fn keep(
    client: &impl GenericClient,
    me: CaptainId,
    lease: LeaseId,
    now: DateTime<Utc>,
) -> Result<Grip> {
    let Some(world) = AtlasWorld::find_open(client).await? else {
        return Ok(Grip::Lost);
    };
    match AtlasCaptain::keep_lease(client, world.id, me.0, lease.0, now + LEASE).await? {
        true => Ok(Grip::Kept),
        false => Ok(Grip::Lost),
    }
}

/// Give the helm up, with the fight as it stands if one is running.
pub(in crate::app::atlas) async fn leave(
    client: &impl GenericClient,
    me: CaptainId,
    under: UnderLease,
    running: Option<&Fight>,
) -> Result<()> {
    let Some(world) = AtlasWorld::find_open(client).await? else {
        return Ok(());
    };
    match running {
        Some(fight) => {
            let (write, fight) = (under.last_write(world.id, me), rows::stored(fight)?);
            AtlasCaptain::leave_lease_with(client, write, rows::FIGHT_PATH, &fight).await
        }
        None => AtlasCaptain::leave_lease(client, world.id, me.0, under.lease.0).await,
    }
}

/// What became of a checkpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::atlas) enum Checkpoint {
    Stored,
    /// A later write came first, or the fight is over: nothing is lost.
    Overtaken,
    HelmLost,
}

pub(in crate::app::atlas) async fn checkpoint(
    client: &impl GenericClient,
    me: CaptainId,
    under: UnderLease,
    fight: &Fight,
    now: DateTime<Utc>,
) -> Result<Checkpoint> {
    let Some(world) = AtlasWorld::find_open(client).await? else {
        return Ok(Checkpoint::HelmLost);
    };
    let fight = rows::stored(fight)?;
    let write = under.write(world.id, me, now);
    if AtlasCaptain::checkpoint(client, write, rows::FIGHT_PATH, &fight).await? {
        return Ok(Checkpoint::Stored);
    }
    let captain = AtlasCaptain::find_by_user(client, world.id, me.0).await?;
    match captain.and_then(|captain| captain.lease) {
        Some(lease) if lease.id == under.lease.0 => Ok(Checkpoint::Overtaken),
        Some(_) | None => Ok(Checkpoint::HelmLost),
    }
}
