//! What a session asks and what it is told back. The task
//! that runs a command, logs it, counts it and answers is on
//! [`AtlasService`].
//!
//! What a session does for its part is `cockpit/`: it takes the helm before
//! it moves the ship, knows its own answers by the [`AskId`] or the lease it
//! was handed, waits for one before it asks for the next thing, and plays
//! the fight.
//!
//! [`AtlasService`]: crate::app::atlas::svc::AtlasService

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::lease::{Helm, LeaseId};
use crate::app::atlas::base::model::{DockOrder, DockRefusal, OutpostRefusal, OutpostState};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::fight::model::Fight;
use crate::app::atlas::name::SiteName;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::unit::{CaptainId, ExpeditionId};
use crate::app::atlas::voyage::model::{ExpeditionReport, HelmOrder, HelmRefusal, Told};
use crate::app::atlas::voyage::rumour::Ring;
use crate::app::atlas::world::{Coord, SiteSlot};

/// What a captain asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptainCommand {
    Helm(HelmOrder),
    /// To the ship adrift where theirs is.
    PassFuel {
        to: CaptainId,
        fuel: Fuel,
    },
    /// The fight as the session played it to its end.
    FinishFight {
        fight: Box<Fight>,
    },
    Dock(DockOrder),
    StartOutpost {
        at: Coord,
        salvage: Salvage,
    },
    GiveOutpost {
        at: Coord,
        salvage: Salvage,
    },
    Name {
        at: Coord,
        slot: SiteSlot,
        name: SiteName,
    },
    ReadReport {
        id: ExpeditionId,
    },
}

impl CaptainCommand {
    /// Whether it takes the helm: whatever moves the ship or changes it.
    pub fn takes_the_helm(&self) -> bool {
        match self {
            CaptainCommand::Helm(_)
            | CaptainCommand::PassFuel { .. }
            | CaptainCommand::FinishFight { .. }
            | CaptainCommand::Dock(_) => true,
            CaptainCommand::StartOutpost { .. }
            | CaptainCommand::GiveOutpost { .. }
            | CaptainCommand::Name { .. }
            | CaptainCommand::ReadReport { .. } => false,
        }
    }
}

/// What a command that went through did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptainDone {
    /// An order at the helm, fuel passed or a fight finished.
    Helm {
        told: Told,
        /// The rumours that came with it, for nobody but this captain.
        heard: Vec<Ring>,
    },
    Dock(DockOrder),
    OutpostPaid {
        at: Coord,
        /// No more than it needed.
        taken: Salvage,
        state: OutpostState,
    },
    Named {
        at: Coord,
        slot: SiteSlot,
        name: SiteName,
    },
    ReportRead(Box<ExpeditionReport>),
}

/// Why a command did not happen. A refusal writes nothing and spends
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptainRefusal {
    Helm(HelmRefusal),
    Dock(DockRefusal),
    Outpost(OutpostRefusal),
    /// Another session of theirs has the helm, or none has.
    NotAtTheHelm,
    /// The ship is in no fight, or this one is not over.
    NoFight,
    /// Nobody has found that site.
    NotFound,
    /// Somebody else found it.
    NotTheFinder,
    /// They named it before.
    AlreadyNamed,
    /// No report of theirs by that id is waiting to be read.
    NoReport,
}

/// A command that did not land: a rule said no, or the database did. Only
/// the first is the player's business.
#[derive(Debug)]
pub enum CaptainError {
    Refused(CaptainRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for CaptainError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

impl From<tokio_postgres::Error> for CaptainError {
    fn from(error: tokio_postgres::Error) -> Self {
        Self::Failed(error.into())
    }
}

impl From<HelmRefusal> for CaptainError {
    fn from(refusal: HelmRefusal) -> Self {
        Self::Refused(CaptainRefusal::Helm(refusal))
    }
}

impl From<DockRefusal> for CaptainError {
    fn from(refusal: DockRefusal) -> Self {
        Self::Refused(CaptainRefusal::Dock(refusal))
    }
}

impl From<OutpostRefusal> for CaptainError {
    fn from(refusal: OutpostRefusal) -> Self {
        Self::Refused(CaptainRefusal::Outpost(refusal))
    }
}

/// One player's side of the atlas, read just now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptainState {
    pub captain: Captain,
    /// Expeditions that landed and were not read, the oldest first.
    pub reports: Vec<ExpeditionReport>,
    /// The session at the helm, whichever it is.
    pub helm: Option<Helm>,
}

/// One thing a session asked for. Every session of a player hears every
/// answer, and knows its own by this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AskId(Uuid);

impl AskId {
    pub(in crate::app::atlas) fn draw() -> AskId {
        AskId(Uuid::now_v7())
    }
}

/// How a command went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptainAnswer {
    Done(CaptainDone),
    Refused(CaptainRefusal),
    /// The database failed. Nothing was spent, unless the word that it was
    /// is what got lost.
    Failed,
}

/// What one player is told. Broadcast to every session in this process;
/// each picks out what is addressed to it. A `state` is the captain as read
/// after the thing was done, `None` when that read failed.
#[derive(Clone, Debug)]
pub enum CaptainEvent {
    /// To `load_captain_task`.
    Captain {
        user_id: Uuid,
        ask: AskId,
        state: Option<Box<CaptainState>>,
    },
    /// To `command_task`.
    Answer {
        user_id: Uuid,
        ask: AskId,
        answer: CaptainAnswer,
        state: Option<Box<CaptainState>>,
    },
    /// To `take_helm_task`: the session that asked with `lease` has it.
    HelmTaken {
        user_id: Uuid,
        lease: LeaseId,
        /// What the ship was in the middle of did not read back, and it has
        /// slipped away from it.
        was_cut_off: bool,
        state: Option<Box<CaptainState>>,
    },
    /// The session that asked with `lease` has not: `by` has.
    HelmHeld {
        user_id: Uuid,
        lease: LeaseId,
        by: Helm,
        state: Option<Box<CaptainState>>,
    },
    /// Nobody knows: the database failed.
    HelmUnreached { user_id: Uuid, lease: LeaseId },
    /// The session at the helm said at `since` that it is there, and that is
    /// stored: nobody takes the helm as a free one for a
    /// [`LEASE`](super::lease::LEASE) after it.
    HelmKept {
        user_id: Uuid,
        lease: LeaseId,
        since: DateTime<Utc>,
    },
    /// The session that had it with `lease` has it no more. Nothing it
    /// sends moves the ship.
    HelmLost { user_id: Uuid, lease: LeaseId },
    /// Something was done with the captain that the map does not show, on
    /// this replica or another one. Whoever holds the captain reads it
    /// again.
    Changed { user_id: Uuid },
}

impl CaptainEvent {
    /// Whose business it is.
    pub fn user_id(&self) -> Uuid {
        match self {
            CaptainEvent::Captain { user_id, .. }
            | CaptainEvent::Answer { user_id, .. }
            | CaptainEvent::HelmTaken { user_id, .. }
            | CaptainEvent::HelmHeld { user_id, .. }
            | CaptainEvent::HelmUnreached { user_id, .. }
            | CaptainEvent::HelmKept { user_id, .. }
            | CaptainEvent::HelmLost { user_id, .. }
            | CaptainEvent::Changed { user_id } => *user_id,
        }
    }
}
