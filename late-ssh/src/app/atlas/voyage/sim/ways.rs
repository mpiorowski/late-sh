//! The map as a captain at the chart reads it: ways through lit space, what
//! is in reach of a base, and where the signal seems to come from. Pure.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::app::atlas::base::outpost;
use crate::app::atlas::expedition::{Bases, Chart, Fuel, Survey};
use crate::app::atlas::house::model::HouseMap;
use crate::app::atlas::world::{Coord, Distance, HOME, SiteSlot, World};

/// A sector somebody could go to, the base to leave from, and the jumps there.
pub(super) struct Way {
    pub from: Coord,
    pub to: Coord,
    pub path: Vec<Coord>,
}

/// The jumps from `from` to `to` through lit space.
pub(super) fn lit_path(chart: &Chart, from: Coord, to: Coord) -> Option<Vec<Coord>> {
    let mut came: Vec<Option<Coord>> = vec![None; Coord::all().count()];
    came[from.index()] = Some(from);
    let mut open = VecDeque::from([from]);
    while let Some(at) = open.pop_front() {
        if at == to {
            return Some(back_from(to, &came).path);
        }
        for near in at.neighbours().filter(|near| chart.is_lit(*near)) {
            if came[near.index()].is_none() {
                came[near.index()] = Some(at);
                open.push_back(near);
            }
        }
    }
    None
}

/// Which of `bases` a road through the light leads to from `at`: what
/// [`outpost::reaches`] says of each of them, from one look over the map and
/// not one for every base.
pub(super) fn joined(chart: &Chart, at: Coord, bases: &[Coord]) -> Vec<Coord> {
    let mut seen = vec![false; Coord::all().count()];
    seen[at.index()] = true;
    let mut open = VecDeque::from([at]);
    while let Some(here) = open.pop_front() {
        for near in here.neighbours().filter(|near| chart.is_lit(*near)) {
            if !seen[near.index()] {
                seen[near.index()] = true;
                open.push_back(near);
            }
        }
    }
    bases
        .iter()
        .copied()
        .filter(|base| *base == at || base.neighbours().any(|near| seen[near.index()]))
        .collect()
}

/// Every dark sector `wanted` that a ship can jump to through lit space on
/// `tank` from the nearest of `starts`, and still come back from to a base.
pub(super) fn dark_ways(
    chart: &Chart,
    bases: &Bases,
    starts: &[Coord],
    tank: Fuel,
    wanted: impl Fn(Coord) -> bool,
) -> Vec<Way> {
    let tank = usize::from(tank.0);
    let mut came: Vec<Option<Coord>> = vec![None; Coord::all().count()];
    let mut open = VecDeque::new();
    for start in starts {
        came[start.index()] = Some(*start);
        open.push_back((*start, 0));
    }
    let mut ways = Vec::new();
    while let Some((at, jumps)) = open.pop_front() {
        if jumps + 1 >= tank {
            break;
        }
        for near in at.neighbours() {
            if came[near.index()].is_some() {
                continue;
            }
            came[near.index()] = Some(at);
            if chart.is_lit(near) {
                open.push_back((near, jumps + 1));
                continue;
            }
            let home = usize::from(bases.nearest(near).1.0);
            if jumps + 1 + home <= tank && wanted(near) {
                ways.push(back_from(near, &came));
            }
        }
    }
    ways
}

/// Every dark sector one trip can get to that goes out through the light and
/// then from one dark sector into the next, with how many it has to light
/// before that one: over none but the ones it `passes`, no more than `trip` of
/// them with the last, and only where the ship has the fuel left to come home
/// when it gets there. Lighting a sector puts the jump into it back in the
/// tank. Each is looked at once, on the shortest way there is into the dark.
pub(super) fn trip_ways(
    chart: &Chart,
    bases: &Bases,
    starts: &[Coord],
    tank: Fuel,
    trip: usize,
    passes: impl Fn(Coord) -> bool,
) -> Vec<(Coord, usize)> {
    let mut been = vec![false; Coord::all().count()];
    let mut lit = VecDeque::new();
    for start in starts {
        been[start.index()] = true;
        lit.push_back((*start, tank.0));
    }
    // Where the next jump may be into the dark, with what is left after it: the
    // fullest tank first, here and in every step from dark to dark.
    let mut edge = Vec::new();
    while let Some((at, fuel)) = lit.pop_front() {
        let Some(left) = fuel.checked_sub(1) else {
            continue;
        };
        edge.push((at, left));
        for near in at.neighbours().filter(|near| chart.is_lit(*near)) {
            if !std::mem::replace(&mut been[near.index()], true) {
                lit.push_back((near, left));
            }
        }
    }
    let mut ways = Vec::new();
    for before in 0..trip {
        let mut next = Vec::new();
        for (at, left) in edge {
            for near in at.neighbours().filter(|near| !chart.is_lit(*near)) {
                if std::mem::replace(&mut been[near.index()], true) {
                    continue;
                }
                if left >= bases.nearest(near).1.0 && passes(near) {
                    ways.push((near, before));
                    next.push((near, left));
                }
            }
        }
        edge = next;
    }
    ways
}

/// The jumps from `from` to the nearest sector that `is_goal`, over as little
/// dark as there is any way over.
pub(super) fn way_across(
    chart: &Chart,
    from: Coord,
    is_goal: impl Fn(Coord) -> bool,
) -> Option<Vec<Coord>> {
    let mut came: Vec<Option<Coord>> = vec![None; Coord::all().count()];
    let mut open = BinaryHeap::from([Reverse((0_u32, 0_u32, from, from))]);
    while let Some(Reverse((dark, jumps, at, before))) = open.pop() {
        if came[at.index()].is_some() {
            continue;
        }
        came[at.index()] = Some(before);
        if is_goal(at) {
            return Some(back_from(at, &came).path);
        }
        for near in at.neighbours().filter(|near| came[near.index()].is_none()) {
            let dark = dark + u32::from(!chart.is_lit(near));
            open.push(Reverse((dark, jumps + 1, near, at)));
        }
    }
    None
}

/// Back from `to` over what every sector was come to from, to the one that
/// was come to from itself.
fn back_from(to: Coord, came: &[Option<Coord>]) -> Way {
    let mut path = Vec::new();
    let mut at = to;
    loop {
        let before = came[at.index()].expect("it was come to from somewhere");
        if before == at {
            break;
        }
        path.push(at);
        at = before;
    }
    path.reverse();
    Way { from: at, to, path }
}

/// Every sector `wanted` within `reach` of a base, after that base.
pub(super) fn in_reach(
    map: &HouseMap,
    bases: &Bases,
    reach: Distance,
    wanted: impl Fn(Coord) -> bool,
) -> Vec<(Coord, Coord)> {
    Coord::all()
        .map(|target| (bases.nearest(target), target))
        .filter(|((_, away), _)| *away <= reach)
        .map(|((base, _), target)| (base, target))
        .filter(|(_, target)| !outpost::is_base(map, *target) && wanted(*target))
        .collect()
}

/// A reading only found next to the source, or nearly.
const AS_GOOD_AS_THERE: f64 = 97.0;

/// What the house has heard of the signal. Everybody looks at the same map,
/// and so guesses alike.
pub(super) struct Ear {
    /// By sector, how badly the readings so far fit a source there.
    misfit: Vec<f64>,
    loudest: Option<(f64, Coord)>,
}

impl Ear {
    pub(super) fn deaf() -> Ear {
        Ear {
            misfit: vec![0.0; Coord::all().count()],
            loudest: None,
        }
    }

    /// Take in the reading of a sector that was lit. One close by counts for
    /// more.
    pub(super) fn hear(&mut self, world: &World, at: Coord) {
        let Some(site) = world.sector(at).site(SiteSlot::Main) else {
            return;
        };
        let signal = f64::from(site.signal.get());
        for (source, misfit) in Coord::all().zip(&mut self.misfit) {
            let away = f64::from(at.distance(source).0);
            let spread = 1.0 + 0.4 * away;
            let off = signal - (100.0 - 2.0 * away).max(0.0);
            *misfit += (off / spread).powi(2) + 2.0 * spread.ln();
        }
        if signal >= AS_GOOD_AS_THERE && self.loudest.is_none_or(|(most, _)| signal > most) {
            self.loudest = Some((signal, at));
        }
    }

    /// Where the source seems to be: the sector of the deep no ship has
    /// cleared that fits best, or one beside a reading that is as good as
    /// there.
    pub(super) fn guess(&self, chart: &Chart) -> Coord {
        let is_new = |at: Coord| match chart.survey(at) {
            Survey::Dark | Survey::Scouted => true,
            Survey::Lit { .. } | Survey::Taken { .. } => false,
        };
        let beside = self
            .loudest
            .and_then(|(_, at)| at.neighbours().find(|near| is_new(*near)));
        if let Some(beside) = beside {
            return beside;
        }
        Coord::all()
            .filter(|at| at.is_deep() && is_new(*at))
            .min_by(|one, other| self.misfit[one.index()].total_cmp(&self.misfit[other.index()]))
            .unwrap_or(HOME)
    }
}
