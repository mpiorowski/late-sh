//! The atlas' answers in words: what a command did, why it was refused, and
//! what a key found nothing to do about, each as the banner that says it.

use super::expedition::{BadGround, Delivery, OUTPOST_COST, OUTPOST_SPACING, Outcome, Reach};
use super::expedition::{Salvage, ShipPoints};
use super::name::{BadName, SiteName};
use super::panel_ui::{misfit_words, refusal_words};
use super::records::{Landing, Voyage};
use super::svc::AtlasRefusal;
use super::ui::{base_name, sector_name, time_left};
use super::world::{Coord, Danger, SUGGESTED_NAME_MAX};
use crate::app::common::primitives::Banner;

pub(super) fn ship_back() -> Banner {
    Banner::success("Your ship is back. Press o for its report.")
}

pub(super) fn launched(voyage: Voyage) -> Banner {
    Banner::success(&format!(
        "Launched for {}. It lands in {}.",
        sector_name(voyage.target),
        time_left(voyage.launched_at, voyage.lands_at)
    ))
}

/// How a trip ended, with the numbers that matter for the next one.
pub(super) fn opened(landing: &Landing) -> Banner {
    let at = sector_name(landing.voyage.target);
    match landing.outcome {
        Outcome::TurnedBack { danger, short } => {
            let met = match danger {
                Danger::Quiet => "quiet, but too far",
                Danger::Rough => "rough",
                Danger::Storm => "a storm",
            };
            Banner::info(&format!(
                "Turned back. {at} is {met}: the ship was {} fuel short.",
                short.0
            ))
        }
        Outcome::Found { salvage, .. } => {
            Banner::success(&format!("First to {at}. {}", brought(salvage)))
        }
        Outcome::Uncovered { salvage, .. } => Banner::success(&format!(
            "The scanner found something at {at}. {}",
            brought(salvage)
        )),
        Outcome::SalvageOnly { salvage } => {
            Banner::info(&format!("Nothing new at {at}. {}", brought(salvage)))
        }
        Outcome::Nothing => Banner::info(&format!("Nothing new at {at}, and nothing in the hold.")),
    }
}

fn brought(salvage: Salvage) -> String {
    match salvage {
        Salvage(0) => "No salvage this time.".to_string(),
        Salvage(points) => format!("The hold brought {points} salvage."),
    }
}

pub(super) fn named(name: &SiteName) -> Banner {
    Banner::success(&format!("{} is on the map.", name.as_str()))
}

pub(super) fn upgraded(to: ShipPoints) -> Banner {
    Banner::success(&format!(
        "Your ship has {} points now. Tab packs the new one.",
        to.get()
    ))
}

/// Salvage dropped on an outpost, the first of it or more.
pub(super) fn delivered(at: Coord, delivery: Delivery) -> Banner {
    let at = sector_name(at);
    let given = delivery.taken.0;
    Banner::success(&match delivery.outpost.is_standing() {
        true => format!("{given} salvage given. The outpost at {at} stands."),
        false => format!(
            "{given} salvage given. The outpost at {at} has {} of {}.",
            delivery.outpost.paid().0,
            OUTPOST_COST.0
        ),
    })
}

/// Why the answer was no.
pub(super) fn refused(refusal: AtlasRefusal, reach: Reach) -> Banner {
    Banner::error(&match refusal {
        AtlasRefusal::Misfit(misfit) => misfit_words(misfit),
        AtlasRefusal::Route(refusal) => refusal_words(refusal),
        AtlasRefusal::InTheAir => "Your ship is still out. One trip at a time.".to_string(),
        AtlasRefusal::NothingToOpen => "That report is open already.".to_string(),
        AtlasRefusal::NotFound => "Nothing has been found there.".to_string(),
        AtlasRefusal::NotTheFinder => "Only its finder can name it.".to_string(),
        AtlasRefusal::AlreadyNamed => "It has a name already.".to_string(),
        AtlasRefusal::FullSize => "Your ship is as big as they get.".to_string(),
        AtlasRefusal::NotEnoughSalvage { cost, have } => {
            format!("That costs {} salvage and you have {}.", cost.0, have.0)
        }
        AtlasRefusal::BadGround(BadGround::Dark) => {
            "An outpost needs a lit sector. Nobody has been here.".to_string()
        }
        AtlasRefusal::BadGround(BadGround::TooClose { to }) => format!(
            "Too close to {}. Outposts stand {} sectors apart.",
            base_name(reach, to),
            OUTPOST_SPACING.0
        ),
        AtlasRefusal::NoOutpost => "No outpost here to give to. Press b to start one.".to_string(),
        AtlasRefusal::AlreadyStanding => "This outpost is built and needs no more.".to_string(),
    })
}

pub(super) fn failed() -> Banner {
    Banner::error("That did not go through. Nothing was spent, try again.")
}

pub(super) fn bad_name(why: BadName) -> Banner {
    Banner::error(&match why {
        BadName::Empty => "A name needs at least one letter.".to_string(),
        BadName::TooLong => format!("A name fits {SUGGESTED_NAME_MAX} columns."),
        BadName::Unprintable => "That name has a character that does not show.".to_string(),
    })
}

pub(super) fn no_report() -> Banner {
    Banner::info("No report waiting. Launch a ship to get one.")
}

pub(super) fn no_salvage() -> Banner {
    Banner::error("You have no salvage to give. Pack the hold to bring some home.")
}

/// Nothing to show at `at`.
pub(super) fn no_finds(at: Coord, reach: Reach) -> Banner {
    Banner::info(&match reach.covers(at) {
        true => format!("Nothing has been found at {}.", sector_name(at)),
        false => "Static. Nothing can be read from here.".to_string(),
    })
}
