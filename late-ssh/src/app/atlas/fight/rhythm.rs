//! What a foe is at on a beat: which [`Phase`] of its rhythm it is in, and
//! what that does to its fire, its body and the air. It is worked out from
//! the beat alone and stored nowhere, so a captain who knows the kind can
//! count along without a scanner.

use super::gauge;
use super::model::Vessel;
use super::numbers;
use super::view::PhaseSight;
use crate::app::atlas::content::model::{Air, Fire, Guard, GunAction, Phase};
use crate::app::atlas::unit::Beats;

/// The phase a vessel is in and the one after it. A captain's ship has no
/// rhythm, and neither has a steady foe.
pub(super) fn now(vessel: &Vessel, beat: Beats) -> Option<PhaseSight> {
    let rhythm = gauge::foe_spec(vessel)?.rhythm;
    let round: u32 = rhythm.iter().map(|phase| phase.lasts.0).sum();
    let mut into = beat.0.checked_rem(round)?;
    for (place, phase) in rhythm.iter().enumerate() {
        if into < phase.lasts.0 {
            return Some(PhaseSight {
                now: phase,
                left: Beats(phase.lasts.0 - into),
                next: &rhythm[(place + 1) % rhythm.len()],
            });
        }
        into -= phase.lasts.0;
    }
    None
}

const STEADY: Phase = Phase {
    name: "",
    lasts: Beats(0),
    fire: Fire::Fires,
    guard: Guard::Sound,
    air: Air::Clear,
};

/// The phase a vessel is in; the one that bends nothing for one without a
/// rhythm.
fn phase(vessel: &Vessel, beat: Beats) -> &'static Phase {
    now(vessel, beat).map_or(&STEADY, |sight| sight.now)
}

/// Whether a ready gun of the vessel waits for the next phase.
pub(super) fn holds(vessel: &Vessel, beat: Beats) -> bool {
    match phase(vessel, beat).fire {
        Fire::Holds => true,
        Fire::Fires | Fire::Pours => false,
    }
}

/// How fast its guns charge, in percent of what they would.
pub(super) fn pace(vessel: &Vessel, beat: Beats) -> u32 {
    match phase(vessel, beat).fire {
        Fire::Holds | Fire::Fires => 100,
        Fire::Pours => numbers::POURS,
    }
}

/// What a hit on it takes off its hull, in percent of what it would.
pub(super) fn bare(vessel: &Vessel, beat: Beats) -> u32 {
    match phase(vessel, beat).guard {
        Guard::Shut => numbers::SHUT,
        Guard::Sound => 100,
        Guard::Open => numbers::OPEN,
    }
}

/// Whether static is about on this beat, to settle on the other vessel.
pub(super) fn static_falls(vessel: &Vessel, beat: Beats) -> bool {
    match now(vessel, beat) {
        Some(PhaseSight { now, left, .. }) => match now.air {
            Air::Clear => false,
            Air::Thick => (now.lasts.0 - left.0 + 1).is_multiple_of(numbers::THICK_FALLS),
        },
        None => false,
    }
}

/// Whether its shell is shut.
pub(super) fn is_shut(vessel: &Vessel, beat: Beats) -> bool {
    match phase(vessel, beat).guard {
        Guard::Shut => true,
        Guard::Sound | Guard::Open => false,
    }
}

/// Whether a shot comes to nothing on it. A shut shell is a shell: spikes go
/// through it as they go through any, and so does a jam.
pub(super) fn glances(vessel: &Vessel, beat: Beats, action: GunAction) -> bool {
    match action {
        GunAction::Jammer { .. } | GunAction::Spike { .. } => false,
        GunAction::Pulse { .. }
        | GunAction::Scatter { .. }
        | GunAction::Cutter { .. }
        | GunAction::Brood { .. } => is_shut(vessel, beat),
    }
}
