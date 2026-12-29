//! Sieges: when the dark moves on an outpost, and how it ends. Pure.
//!
//! When is the world's own luck: a day in three has a moment at which one
//! opens, the same on every replica, and [`due`] answers inside that moment
//! alone. Nothing remembers a siege that is over, so the moment is short:
//! asked every few seconds it is not missed, and a siege held at once does
//! not come back.
//!
//! Fighting a wave is `voyage::flight::act` with `HelmOrder::Defend`, and a
//! win is a `Deed::WaveBeaten`, which the service adds to `Siege::won_by`.

use chrono::{DateTime, Datelike, Duration, NaiveTime, Utc};

use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::model::Rank;
use crate::app::atlas::expedition::{RollSeed, Salvage};
use crate::app::atlas::house::model::{Deed, HouseMap, Siege, WorldPhase};
use crate::app::atlas::unit::{Percent, SiegeId, Wins};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::world::{Coord, Dice, Distance, Stream};

/// Days in a hundred with a siege in them, if there is an outpost to
/// besiege.
const SIEGE_DAYS: Percent = Percent(33);
/// How long the moment lasts in which one can open.
pub const MOMENT: Duration = Duration::minutes(3);
/// How long the house has.
const WINDOW: Duration = Duration::hours(48);
/// One win for this many active captains: a house of eight holds with
/// whoever is there, because one that loses its outposts never gets far.
const CAPTAINS_A_WIN: u32 = 8;
const MOST_WINS: u32 = 10;
/// An outpost with the dark this near is on the edge of the light.
const EDGE: Distance = Distance(3);
/// The dark leaves a house its first outpost.
const FEWEST_OUTPOSTS: usize = 2;
/// What each defender of an outpost that held is paid.
const PAY: Salvage = Salvage(60);

/// How a siege ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub deed: Deed,
    /// To every one of `Siege::won_by`.
    pub pay: Salvage,
    /// What stands there now.
    pub outpost: OutpostState,
}

/// The siege to open now, if one is due: on an outpost at the edge of the
/// light, never two at once. `active` is how many captains played in the last
/// week.
pub fn due(
    map: &HouseMap,
    id: SiegeId,
    active: u32,
    now: DateTime<Utc>,
    luck: RollSeed,
) -> Option<(Siege, Deed)> {
    match map.phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => return None,
    }
    let opens = moment(map, now)?;
    if !map.sieges.is_empty() || now < opens || now >= opens + MOMENT {
        return None;
    }
    let bases = outpost::bases(map);
    if bases.outposts().len() < FEWEST_OUTPOSTS {
        return None;
    }
    let edge: Vec<Coord> = bases
        .outposts()
        .iter()
        .copied()
        .filter(|at| Coord::all().any(|near| near.distance(*at) <= EDGE && !map.chart.is_lit(near)))
        .collect();
    if edge.is_empty() {
        return None;
    }
    let mut dice = Dice::new(luck.0, Stream::Raid);
    let at = *dice.pick(&edge);
    let foes = encounter::foes(encounter::tier(&map.world, at), Rank::Plain);
    let siege = Siege {
        id,
        at,
        foe: *dice.pick(&foes),
        needs: wins(active, CAPTAINS_A_WIN, MOST_WINS),
        won_by: Vec::new(),
        opened_at: now,
        closes_at: now + WINDOW,
    };
    let deed = Deed::SiegeOpened {
        siege: id,
        at,
        needs: siege.needs,
        closes_at: siege.closes_at,
    };
    Some((siege, deed))
}

/// How a siege that is over ended, for the outpost as it stands; `None`
/// while it goes on.
pub fn verdict(siege: &Siege, outpost: OutpostState, now: DateTime<Utc>) -> Option<Verdict> {
    if is_held(siege) {
        Some(Verdict {
            deed: Deed::SiegeHeld {
                siege: siege.id,
                at: siege.at,
            },
            pay: PAY,
            outpost,
        })
    } else if now >= siege.closes_at {
        Some(Verdict {
            deed: Deed::SiegeLost {
                siege: siege.id,
                at: siege.at,
            },
            pay: Salvage(0),
            outpost: OutpostState::Fallen { paid: Salvage(0) },
        })
    } else {
        None
    }
}

/// Whether a wave can still be fought.
pub fn goes_on(siege: &Siege, now: DateTime<Utc>) -> bool {
    !is_held(siege) && now < siege.closes_at
}

fn is_held(siege: &Siege) -> bool {
    siege.won_by.len() >= usize::from(siege.needs.0)
}

/// The moment of `now`'s day, on a day that has one.
fn moment(map: &HouseMap, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let day = now.date_naive();
    let mut dice = map.world.dice(Stream::Siege {
        day: day.num_days_from_ce().unsigned_abs(),
    });
    let minute = dice.below(24 * 60 - MOMENT.num_minutes() as u64);
    dice.chance(SIEGE_DAYS)
        .then(|| day.and_time(NaiveTime::MIN).and_utc() + Duration::minutes(minute as i64))
}

/// One win for so many active captains, at least one.
pub(super) fn wins(active: u32, captains_a_win: u32, most: u32) -> Wins {
    Wins(active.div_ceil(captains_a_win).clamp(1, most) as u8)
}
