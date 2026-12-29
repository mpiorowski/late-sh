//! What a sector holds, and what a captain may know of it. Pure, from the
//! world's seed and the tables of `content/`, and the same for whoever comes
//! and whenever.
//!
//! Like the generator, the tables are under an open world: a new foe, event,
//! condition or lock changes what dark sectors hold.

use super::model::{Encounter, Holds, Known};
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::model::{Rank, Tier};
use crate::app::atlas::expedition::{Sky, Survey};
use crate::app::atlas::house::model::HouseMap;
use crate::app::atlas::unit::{Level, Percent};
use crate::app::atlas::world::{Coord, Danger, Distance, HOME, SiteSlot, Stream, World};

/// The farthest from home the near and the middle belt go. The far one ends
/// at the wall.
const NEAR_TO: Distance = Distance(5);
const MID_TO: Distance = Distance(9);

/// What a dark sector holds by its danger, in a hundred: a nest, then an
/// event, and nothing but the site for the rest.
const QUIET: (u64, u64) = (30, 45);
const ROUGH: (u64, u64) = (80, 15);
const STORM: (u64, u64) = (92, 8);

/// How many lit sectors in a hundred keep a lock, and how near home there
/// are none.
const LOCKED: Percent = Percent(8);
const NO_LOCK_WITHIN: Distance = Distance(2);

/// What waits at `at`. Home and the sectors beside it are still.
pub fn holds(world: &World, at: Coord) -> Holds {
    let sector = world.sector(at);
    let mut dice = world.dice(Stream::Holds(at));
    let roll = dice.below(100);
    let condition = *dice.pick(&ConditionId::ALL);
    let locked = dice.chance(LOCKED);
    let lock = *dice.pick(&LockId::ALL);
    let tier = tier(world, at);
    let (nest, event) = match sector.danger {
        Danger::Quiet => QUIET,
        Danger::Rough => ROUGH,
        Danger::Storm => STORM,
    };
    let encounter = if world.is_source(at) {
        Encounter::OldSignal
    } else if at.distance(HOME) <= Distance(1) {
        Encounter::Still
    } else if roll < nest {
        let rank = match sector.danger {
            Danger::Quiet | Danger::Rough => Rank::Plain,
            Danger::Storm => Rank::Strong,
        };
        Encounter::Nest(*dice.pick(&foes(tier, rank)))
    } else if roll < nest + event || sector.site(SiteSlot::Main).is_none() {
        // A sector with no site is never still: a jump always finds something.
        let events: Vec<EventId> = EventId::ALL
            .into_iter()
            .filter(|event| event.spec().tier <= tier)
            .collect();
        Encounter::Event(*dice.pick(&events))
    } else {
        Encounter::Still
    };
    Holds {
        encounter,
        condition: match sector.danger {
            Danger::Quiet | Danger::Rough => None,
            Danger::Storm => Some(condition),
        },
        lock: match encounter {
            Encounter::OldSignal => None,
            Encounter::Nest(_) | Encounter::Event(_) | Encounter::Still => {
                (locked && at.distance(HOME) > NO_LOCK_WITHIN).then_some(lock)
            }
        },
    }
}

/// How far out a sector is, on every world: a tier without the source, whose
/// place nobody is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Belt {
    Near,
    Mid,
    Far,
    /// Past the wall.
    Deep,
}

pub fn belt(at: Coord) -> Belt {
    let out = at.distance(HOME);
    if at.is_deep() {
        Belt::Deep
    } else if out > MID_TO {
        Belt::Far
    } else if out > NEAR_TO {
        Belt::Mid
    } else {
        Belt::Near
    }
}

/// What belongs this far out.
pub fn tier(world: &World, at: Coord) -> Tier {
    match (world.is_source(at), belt(at)) {
        (true, _) => Tier::Source,
        (false, Belt::Near) => Tier::Near,
        (false, Belt::Mid) => Tier::Mid,
        (false, Belt::Far) => Tier::Far,
        (false, Belt::Deep) => Tier::Deep,
    }
}

/// The scanner a ship needs to read what a sector of a tier holds from
/// beside it.
pub fn scan_needs(tier: Tier) -> Level {
    match tier {
        Tier::Near => Level(1),
        Tier::Mid | Tier::Far => Level(2),
        Tier::Deep | Tier::Source => Level(3),
    }
}

/// All of a sector that may be shown: a forecast for a dark one, exact
/// around a beacon and wherever `Sky::over` says so.
pub fn known(map: &HouseMap, at: Coord) -> Known {
    match (map.chart.survey(at), Sky::over(&map.world, &map.chart, at)) {
        (Survey::Scouted, _) => Known::Scouted(holds(&map.world, at)),
        (Survey::Lit { .. }, _) | (Survey::Dark, Sky::Lit) => Known::Lit {
            lock: shut(map, at),
        },
        (Survey::Dark, Sky::Dark { forecast, exact }) => match outpost::under_beacon(map, at) {
            true => Known::Dark {
                forecast: map.world.sector(at).danger,
                exact: true,
            },
            false => Known::Dark { forecast, exact },
        },
    }
}

/// The lock of a lit sector, while it is shut.
pub(super) fn shut(map: &HouseMap, at: Coord) -> Option<LockId> {
    match map.chart.is_lit(at) && !map.opened.contains(&at) {
        true => holds(&map.world, at).lock,
        false => None,
    }
}

/// The foes of a tier and rank. Where the table has none it is the other
/// rank of the tier, then the tier before it, so there is always one.
pub(in crate::app::atlas) fn foes(tier: Tier, rank: Rank) -> Vec<FoeId> {
    let of = |tier: Tier, ranks: &[Rank]| -> Vec<FoeId> {
        FoeId::ALL
            .into_iter()
            .filter(|foe| foe.spec().tier == tier && ranks.contains(&foe.spec().rank))
            .collect()
    };
    inward(tier)
        .iter()
        .flat_map(|tier| [of(*tier, &[rank]), of(*tier, &[Rank::Plain, Rank::Strong])])
        .find(|foes| !foes.is_empty())
        .expect("something lives around home")
}

/// A tier and the ones nearer home, itself first.
pub(in crate::app::atlas) fn inward(tier: Tier) -> &'static [Tier] {
    const INWARD: [Tier; 5] = [Tier::Source, Tier::Deep, Tier::Far, Tier::Mid, Tier::Near];
    match tier {
        Tier::Source => &INWARD,
        Tier::Deep => &INWARD[1..],
        Tier::Far => &INWARD[2..],
        Tier::Mid => &INWARD[3..],
        Tier::Near => &INWARD[4..],
    }
}
