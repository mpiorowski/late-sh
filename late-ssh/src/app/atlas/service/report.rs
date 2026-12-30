//! The log lines and the beats of what was done. Called by
//! `svc.rs` alone: one place says what is counted as what. A thing that
//! happened is one beat, so what a deed of the log says already
//! (`Deed::Wrecked`) is not counted again for the answer that told of it.

use uuid::Uuid;

use super::command::{CaptainCommand, CaptainDone, CaptainRefusal};
use super::rows::{Unread, Unreadable};
use super::settle::{Homecoming, Settled, UndoneNights};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::voyage::model::{ExpeditionEnd, Told, VoyageEnd};
use crate::metrics::{self, AtlasBeat, AtlasGround};

/// A command by name, for the span and the log: a fight in full is no line
/// of either.
pub(in crate::app::atlas) fn command(command: &CaptainCommand) -> &'static str {
    match command {
        CaptainCommand::Helm(_) => "helm",
        CaptainCommand::PassFuel { .. } => "pass_fuel",
        CaptainCommand::FinishFight { .. } => "finish_fight",
        CaptainCommand::Dock(_) => "dock",
        CaptainCommand::StartOutpost { .. } => "start_outpost",
        CaptainCommand::GiveOutpost { .. } => "give_outpost",
        CaptainCommand::Name { .. } => "name",
        CaptainCommand::ReadReport { .. } => "read_report",
    }
}

/// A command that went through. Its lines of the log are
/// [`log_lines`]'s.
pub(in crate::app::atlas) fn done(user_id: Uuid, username: &str, done: &CaptainDone) {
    let beat = match done {
        CaptainDone::Helm { told, heard } => {
            tracing::info!(user_id = %user_id, username = %username, told = ?told, heard = heard.len(), "atlas order at the helm");
            told_beat(told)
        }
        CaptainDone::Dock(order) => {
            tracing::info!(user_id = %user_id, username = %username, order = ?order, "atlas order at a dock");
            Some(AtlasBeat::DockWork)
        }
        CaptainDone::OutpostPaid { at, taken, state } => {
            tracing::info!(user_id = %user_id, username = %username, at = ?at, taken = taken.0, state = ?state, "salvage put into an atlas outpost");
            None
        }
        CaptainDone::Named { at, slot, name } => {
            tracing::info!(user_id = %user_id, username = %username, at = ?at, slot = ?slot, name = name.as_str(), "atlas site named");
            None
        }
        CaptainDone::ReportRead(report) => {
            tracing::info!(user_id = %user_id, username = %username, expedition_id = %report.flown.id.0, "atlas report read");
            Some(AtlasBeat::ReportRead)
        }
    };
    if let Some(beat) = beat {
        metrics::record_atlas(beat);
    }
}

/// `None` for what a deed counts.
fn told_beat(told: &Told) -> Option<AtlasBeat> {
    match told {
        Told::Launched => Some(AtlasBeat::VoyageLaunched),
        Told::Arrived { .. } => Some(AtlasBeat::Jumped),
        Told::SlippedPast { .. } => Some(AtlasBeat::SlippedPast),
        Told::Scanned(_) => Some(AtlasBeat::Scanned),
        Told::Static => Some(AtlasBeat::HeardStatic),
        Told::Searched { .. } => Some(AtlasBeat::Searched),
        Told::Chosen { .. } => Some(AtlasBeat::EventChosen),
        Told::Faced { .. } => Some(AtlasBeat::Faced),
        Told::Fought { end, .. } => Some(match end {
            FightEnd::Won => AtlasBeat::FightWon,
            FightEnd::Left => AtlasBeat::FightLeft,
            FightEnd::FoeLeft => AtlasBeat::FightFoeLeft,
            FightEnd::HullLost | FightEnd::CrewLost => AtlasBeat::FightLost,
        }),
        Told::Ended(VoyageEnd::Docked { .. }) => Some(AtlasBeat::VoyageDocked),
        Told::HandedOver { .. } => Some(AtlasBeat::HandedOver),
        Told::SentOut { .. } => Some(AtlasBeat::SentOut),
        Told::Bought { .. } => Some(AtlasBeat::Bought),
        Told::Towed { .. } => Some(AtlasBeat::TowCalled),
        Told::EventGone
        | Told::Unlocked { .. }
        | Told::FuelPassed { .. }
        | Told::Ended(VoyageEnd::Adrift { .. } | VoyageEnd::Wrecked { .. }) => None,
    }
}

/// Every deed, once.
pub(in crate::app::atlas) fn log_lines(lines: &[LogLine]) {
    for line in lines {
        metrics::record_atlas(deed_beat(&line.deed));
        if let Some((ground, sectors)) = ground(&line.deed) {
            metrics::record_atlas_ground(ground, sectors);
        }
        tracing::info!(
            captain = ?line.captain.map(|captain| captain.0),
            at = %line.at,
            deed = ?line.deed,
            "atlas deed"
        );
    }
}

/// What a deed moved between the house and the dark, in sectors.
fn ground(deed: &Deed) -> Option<(AtlasGround, usize)> {
    match deed {
        Deed::WentDim { sectors, .. } => Some((AtlasGround::Dimmed, sectors.len())),
        Deed::Lost { sectors, .. } => Some((AtlasGround::Lost, sectors.len())),
        Deed::Held { .. } => Some((AtlasGround::Held, 1)),
        Deed::TakenBack { .. } => Some((AtlasGround::TakenBack, 1)),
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

fn deed_beat(deed: &Deed) -> AtlasBeat {
    match deed {
        Deed::Scouted { .. } => AtlasBeat::Scouted,
        Deed::Lit { .. } => AtlasBeat::Lit,
        Deed::Found { .. } => AtlasBeat::SiteFound,
        Deed::Named { .. } => AtlasBeat::Named,
        Deed::LockOpened { .. } => AtlasBeat::LockOpened,
        Deed::CrewLost { .. } => AtlasBeat::CrewLost,
        Deed::Wrecked { .. } => AtlasBeat::Wrecked,
        Deed::WreckRecovered { .. } => AtlasBeat::WreckRecovered,
        Deed::WentAdrift { .. } => AtlasBeat::WentAdrift,
        Deed::FuelPassed { .. } => AtlasBeat::FuelPassed,
        Deed::OutpostStarted { .. } => AtlasBeat::OutpostStarted,
        Deed::OutpostGiven { .. } => AtlasBeat::Delivered,
        Deed::OutpostStood { .. } => AtlasBeat::OutpostStanding,
        Deed::OutpostRaised { .. } => AtlasBeat::OutpostRaised,
        Deed::WaveBeaten { .. } => AtlasBeat::WaveBeaten,
        Deed::Held { .. } => AtlasBeat::SectorHeld,
        Deed::TakenBack { .. } => AtlasBeat::SectorTakenBack,
        Deed::WentDim { .. } => AtlasBeat::SectorsDim,
        Deed::Lost { .. } => AtlasBeat::SectorsLost,
        Deed::BearingTaken { .. } => AtlasBeat::BearingTaken,
        Deed::FixMade => AtlasBeat::FixMade,
        Deed::VoiceBeaten { .. } => AtlasBeat::VoiceBeaten,
        Deed::HeartBeaten => AtlasBeat::HeartBeaten,
        Deed::WorldOpened => AtlasBeat::WorldOpened,
        Deed::SiegeOpened { .. } => AtlasBeat::SiegeOpened,
        Deed::SiegeHeld { .. } => AtlasBeat::SiegeHeld,
        Deed::SiegeLost { .. } => AtlasBeat::SiegeLost,
        Deed::VoiceSilenced { .. } => AtlasBeat::VoiceSilenced,
        Deed::VoiceReturned { .. } => AtlasBeat::VoiceReturned,
        Deed::HeartOpened { .. } => AtlasBeat::HeartOpened,
        Deed::HeartShut => AtlasBeat::HeartShut,
        Deed::HeartFell => AtlasBeat::WorldEnded,
    }
}

/// Which rule said no.
pub(in crate::app::atlas) fn refusal(refusal: CaptainRefusal) -> AtlasBeat {
    match refusal {
        CaptainRefusal::Helm(_) => AtlasBeat::RefusedHelm,
        CaptainRefusal::Dock(_) => AtlasBeat::RefusedDock,
        CaptainRefusal::Outpost(_) => AtlasBeat::RefusedOutpost,
        CaptainRefusal::NotAtTheHelm => AtlasBeat::RefusedNotAtTheHelm,
        CaptainRefusal::NoFight => AtlasBeat::RefusedNoFight,
        CaptainRefusal::NotFound | CaptainRefusal::NotTheFinder | CaptainRefusal::AlreadyNamed => {
            AtlasBeat::RefusedName
        }
        CaptainRefusal::NoReport => AtlasBeat::RefusedNoReport,
    }
}

/// What the clock did, and the nights and the ships it could not. That the
/// house is behind is its caller's to pass on.
pub(in crate::app::atlas) fn settled(settled: &Settled) {
    match &settled.nights {
        Ok(nights) => {
            for night in nights {
                metrics::record_atlas(AtlasBeat::NightDone);
                tracing::info!(day = %night.day, played = night.played, dimmed = night.dimmed, lost = night.lost, "atlas night done");
            }
        }
        Err(UndoneNights { done, today, error }) => {
            metrics::record_atlas(AtlasBeat::NightFailed);
            late_core::error_span!(
                "atlas_night_failed",
                error = ?error,
                done = %done,
                today = %today,
                "failed to do the atlas nights that are due"
            );
        }
    }
    for ship in &settled.ships {
        let user_id = ship.captain.0;
        metrics::record_atlas(match &ship.how {
            Homecoming::Expedition(report) => {
                tracing::info!(user_id = %user_id, expedition_id = %report.flown.id.0, target = ?report.flown.target, end = ?report.end, brought = ?report.brought, "atlas expedition landed");
                match report.end {
                    ExpeditionEnd::Won { .. } => AtlasBeat::ExpeditionWon,
                    ExpeditionEnd::Held { .. } => AtlasBeat::ExpeditionHeld,
                    ExpeditionEnd::TookBack { .. } => AtlasBeat::ExpeditionTookBack,
                    ExpeditionEnd::Event { .. } => AtlasBeat::ExpeditionEvent,
                    ExpeditionEnd::Still => AtlasBeat::ExpeditionStill,
                    ExpeditionEnd::TurnedBack { .. } => AtlasBeat::ExpeditionTurnedBack,
                    ExpeditionEnd::AlreadyLit => AtlasBeat::ExpeditionAlreadyLit,
                    ExpeditionEnd::Static => AtlasBeat::ExpeditionStatic,
                }
            }
            Homecoming::Autopilot(end) => {
                tracing::info!(user_id = %user_id, end = ?end, "atlas ship came home");
                AtlasBeat::CameHome
            }
            Homecoming::Tow(end) => {
                tracing::info!(user_id = %user_id, end = ?end, "atlas ship towed home");
                AtlasBeat::Towed
            }
        });
    }
    log_lines(&settled.log);
    unread(&settled.unread);
    for stuck in &settled.failures {
        metrics::record_atlas(AtlasBeat::HouseSettleFailed);
        late_core::error_span!(
            "atlas_house_settle_failed",
            error = ?stuck.error,
            user_id = %stuck.captain.0,
            "failed to bring in an atlas ship that is due"
        );
    }
}

/// Rows another version of the game stored and this one cannot read.
pub(in crate::app::atlas) fn unread(rows: &[Unread]) {
    for row in rows {
        metrics::record_atlas(match row.what {
            Unreadable::Encounter => AtlasBeat::EncounterUnreadable,
            Unreadable::Captain => AtlasBeat::CaptainUnreadable,
            Unreadable::Report => AtlasBeat::ReportUnreadable,
            Unreadable::Wreck => AtlasBeat::WreckUnreadable,
            Unreadable::Siege => AtlasBeat::SiegeUnreadable,
            Unreadable::Deed => AtlasBeat::DeedUnreadable,
        });
        late_core::error_span!(
            "atlas_row_unreadable",
            error = ?row.error,
            what = ?row.what,
            id = %row.id,
            "an atlas row does not read back"
        );
    }
}

/// `what` was being done with the helm.
pub(in crate::app::atlas) fn helm_failed(user_id: Uuid, what: &'static str, error: &anyhow::Error) {
    metrics::record_atlas(AtlasBeat::HelmFailed);
    late_core::error_span!(
        "atlas_helm_failed",
        error = ?error,
        user_id = %user_id,
        what,
        "failed to reach an atlas helm"
    );
}

/// The player goes without their captain until the next read.
pub(in crate::app::atlas) fn captain_unread(user_id: Uuid, username: &str, error: &anyhow::Error) {
    metrics::record_atlas(AtlasBeat::CaptainLoadFailed);
    late_core::error_span!(
        "atlas_captain_load_failed",
        error = ?error,
        user_id = %user_id,
        username = %username,
        "failed to read an atlas captain"
    );
}
