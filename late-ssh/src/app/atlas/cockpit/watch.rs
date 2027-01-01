//! What the shared map says about the player's own ship: whether the captain
//! a session holds is behind it, and when something on it is about to come
//! in. Pure.

use chrono::{DateTime, Duration, Utc};

use crate::app::atlas::house::model::{Deed, LogLine, OldSignal};
use crate::app::atlas::service::rows::{HouseSnapshot, Trip};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::ui::next_night;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::world::Coord;

/// This long before something comes in it is counted down by the second.
const SOON: Duration = Duration::minutes(10);

/// Whether `new` tells of something that changed the player's captain behind
/// the session's back: the clock brought the ship in, or somebody else did
/// something for it. A captain read a moment after `new` may be ahead of it,
/// and then this costs one read more.
pub(super) fn is_behind(
    whereabouts: &Whereabouts,
    old: Option<&HouseSnapshot>,
    new: &HouseSnapshot,
    me: CaptainId,
) -> bool {
    let trip = new
        .out
        .iter()
        .find(|ship| ship.captain == me)
        .map(|ship| ship.trip);
    if !is_there(whereabouts, trip) {
        return true;
    }
    let Some(old) = old else {
        return false;
    };
    old.map.world != new.map.world
        || new
            .log
            .iter()
            .take_while(|line| old.log.first() != Some(line))
            .any(|line| touches(line, me))
}

/// Whether the ship is where the map has it; `None` is at a base. The hours
/// are left out: stored they are a little rounder.
fn is_there(whereabouts: &Whereabouts, trip: Option<Trip>) -> bool {
    match (whereabouts, trip) {
        (Whereabouts::Docked { .. }, None) => true,
        (Whereabouts::Voyage(voyage), Some(Trip::ByHand { from, at, .. })) => {
            (voyage.from, voyage.at) == (from, at)
        }
        (Whereabouts::Expedition(flown), Some(Trip::Expedition { from, target, .. })) => {
            (flown.from, flown.target) == (from, target)
        }
        (Whereabouts::Homeward(homeward), Some(Trip::Homeward { from, to, .. })) => {
            (homeward.from, homeward.to) == (from, to)
        }
        (Whereabouts::Adrift(adrift), Some(Trip::Adrift { at, .. })) => adrift.voyage.at == at,
        (
            Whereabouts::Docked { .. }
            | Whereabouts::Voyage(_)
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_),
            _,
        ) => false,
    }
}

/// Whether what somebody else or the clock did is on this captain too, or
/// what they did in another session that needs no helm for it. What is done
/// at the helm came with the answer to it.
fn touches(line: &LogLine, me: CaptainId) -> bool {
    match &line.deed {
        Deed::WreckRecovered { owner, .. } => *owner == Some(me) && line.captain != Some(me),
        Deed::FuelPassed { to, .. } => *to == me,
        // Out of their bank. A name is on the map and nowhere else.
        Deed::OutpostStarted { .. }
        | Deed::OutpostGiven { .. }
        | Deed::OutpostStood { .. }
        | Deed::OutpostRaised { .. } => line.captain == Some(me),
        // Everybody who won in it is paid, and who was docked there moves.
        Deed::SiegeHeld { .. } | Deed::SiegeLost { .. } => true,
        Deed::HeartFell | Deed::WorldOpened => true,
        Deed::Scouted { .. }
        | Deed::Lit { .. }
        | Deed::Found { .. }
        | Deed::Named { .. }
        | Deed::LockOpened { .. }
        | Deed::CrewLost { .. }
        | Deed::Wrecked { .. }
        | Deed::WentAdrift { .. }
        | Deed::WaveBeaten { .. }
        | Deed::Held { .. }
        | Deed::TakenBack { .. }
        | Deed::WentDim { .. }
        | Deed::Lost { .. }
        | Deed::BearingTaken { .. }
        | Deed::FixMade
        | Deed::VoiceBeaten { .. }
        | Deed::HeartBeaten
        | Deed::SiegeOpened { .. }
        | Deed::VoiceSilenced { .. }
        | Deed::VoiceReturned { .. }
        | Deed::HeartOpened { .. }
        | Deed::HeartShut => false,
    }
}

/// The step of the clock the map is drawn at; a frame is due when it moves.
/// Ships move and count down with no event behind them: by the second while
/// one is about to come in, by the minute while any is out, and not at all
/// on a map where nothing is on its way.
pub(super) fn step(house: &HouseSnapshot, now: DateTime<Utc>) -> Option<i64> {
    let ships = house.out.iter().filter_map(|ship| match ship.trip {
        Trip::Expedition { lands_at, .. } | Trip::Homeward { lands_at, .. } => Some(lands_at),
        Trip::Adrift { tow_at, .. } => Some(tow_at),
        Trip::ByHand { .. } => None,
    });
    let sieges = house.map.sieges.iter().map(|siege| siege.closes_at);
    let heart = match house.map.signal {
        OldSignal::Open { until, .. } => Some(until),
        OldSignal::Singing { .. } | OldSignal::Fallen { .. } => None,
    };
    let is_dim = Coord::all().any(|at| house.map.chart.is_dim(at));
    let night = is_dim.then(|| next_night(now));
    let next = ships
        .chain(sieges)
        .chain(heart)
        .chain(night)
        .filter(|at| *at > now)
        .min()?;
    Some(match next - now < SOON {
        true => now.timestamp(),
        false => now.timestamp() / 60,
    })
}
