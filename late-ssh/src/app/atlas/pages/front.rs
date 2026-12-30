//! The front: what the dark is on tonight, what it took last night, and what
//! was won from it since. Pure.

use std::collections::BTreeMap;

use chrono::Duration;

use super::scene::{Scene, jumps};
use super::words;
use crate::app::atlas::base::outpost;
use crate::app::atlas::expedition::{Light, Survey};
use crate::app::atlas::house::model::Deed;
use crate::app::atlas::house::night;
use crate::app::atlas::records::Keeper;
use crate::app::atlas::world::Coord;

/// How long a sector that was won stays news.
const FRESH: Duration = Duration::days(1);

/// Whether the next night takes it unless somebody holds it before.
pub(super) fn is_at_stake(scene: &Scene<'_>, at: Coord) -> bool {
    let map = scene.map();
    !scene.is_closed() && map.chart.is_dim(at) && !night::is_kept(map, at)
}

/// What the next night takes, the nearest to the ship first.
pub(super) fn at_stake(scene: &Scene<'_>) -> Vec<Coord> {
    nearest_first(
        scene,
        Coord::all().filter(|at| is_at_stake(scene, *at)).collect(),
    )
}

/// Dim, but in the shelter of a base: it can wait.
pub(super) fn can_wait(scene: &Scene<'_>) -> Vec<Coord> {
    let map = scene.map();
    let waits = |at: Coord| !scene.is_closed() && map.chart.is_dim(at) && night::is_kept(map, at);
    nearest_first(scene, Coord::all().filter(|at| waits(*at)).collect())
}

/// What the last night took and the dark still has.
pub(super) fn lost(scene: &Scene<'_>) -> Vec<Coord> {
    let last_night = scene
        .house
        .log
        .iter()
        .filter(|line| line.at.date_naive() == scene.today());
    let taken = last_night.filter_map(|line| match &line.deed {
        Deed::Lost { sectors, .. } => Some(sectors),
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
        | Deed::Held { .. }
        | Deed::TakenBack { .. }
        | Deed::BearingTaken { .. }
        | Deed::FixMade
        | Deed::VoiceBeaten { .. }
        | Deed::HeartBeaten
        | Deed::WorldOpened
        | Deed::WentDim { .. }
        | Deed::SiegeOpened { .. }
        | Deed::SiegeHeld { .. }
        | Deed::SiegeLost { .. }
        | Deed::VoiceSilenced { .. }
        | Deed::VoiceReturned { .. }
        | Deed::HeartOpened { .. }
        | Deed::HeartShut
        | Deed::HeartFell => None,
    });
    let has_it = |at: &Coord| match scene.map().chart.survey(*at) {
        Survey::Taken { .. } => true,
        Survey::Dark | Survey::Scouted | Survey::Lit { .. } => false,
    };
    nearest_first(scene, taken.flatten().copied().filter(has_it).collect())
}

/// What was held or taken back in the last day and is safe since, each with
/// who did it, the newest first.
pub(super) fn won(scene: &Scene<'_>) -> Vec<(Coord, Keeper)> {
    let is_steady = |at: Coord| match scene.map().chart.survey(at) {
        Survey::Lit { light, .. } => light == Light::Steady,
        Survey::Dark | Survey::Scouted | Survey::Taken { .. } => false,
    };
    let mut won: Vec<(Coord, Keeper)> = scene
        .house
        .keepers
        .keys()
        .filter(|at| is_steady(**at))
        .filter_map(|at| Some((*at, last_keeper(scene, *at)?)))
        .filter(|(_, keeper)| scene.clock.now - keeper.at < FRESH)
        .collect();
    won.sort_by_key(|(at, keeper)| (std::cmp::Reverse(keeper.at), *at));
    won
}

/// Who won it from the dark the last time.
pub(super) fn last_keeper(scene: &Scene<'_>, at: Coord) -> Option<Keeper> {
    scene
        .keepers(at)
        .iter()
        .max_by_key(|keeper| keeper.at)
        .copied()
}

/// `three sectors past Cold Lantern and one sector past home`.
pub(super) fn by_base(scene: &Scene<'_>, sectors: &[Coord]) -> String {
    let bases = outpost::bases(scene.map());
    let mut lots: BTreeMap<Coord, Vec<Coord>> = BTreeMap::new();
    for at in sectors {
        lots.entry(bases.nearest(*at).0).or_default().push(*at);
    }
    let mut lots: Vec<(Coord, Vec<Coord>)> = lots.into_iter().collect();
    lots.sort_by_key(|(_, sectors)| std::cmp::Reverse(sectors.len()));
    let lots = lots
        .iter()
        .map(|(past, sectors)| words::sectors_past(scene, sectors, *past))
        .collect::<Vec<String>>();
    words::listed(&lots)
}

/// The front in a sentence, while there is something to hold.
pub(in crate::app::atlas) fn in_a_line(scene: &Scene<'_>) -> Option<String> {
    match at_stake(scene).as_slice() {
        [] => None,
        dim => Some(format!("The dark is on {}.", by_base(scene, dim))),
    }
}

fn nearest_first(scene: &Scene<'_>, mut sectors: Vec<Coord>) -> Vec<Coord> {
    sectors.sort_by_key(|at| jumps(scene.at(), *at));
    sectors
}
