//! What the rules of every folder here count in and look at: fuel and
//! salvage, a ship's reactor, the seed of luck, what the players know of
//! the map ([`Chart`], [`Sky`]), where ships launch from ([`Bases`]), where an
//! outpost may stand, and how long a ship is gone that flies by itself
//! ([`Flight`]). Pure.

use serde::{Deserialize, Serialize};

use super::world::{
    Coord, Danger, Distance, FORECAST_EXACT_AT, HEIGHT, HOME, HiddenSlot, SiteSlot, WIDTH, World,
};

/// Fuel in the tank, and what a trip asks of it. A point of fuel carries a
/// ship one sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Fuel(pub u8);

/// What everything here is paid in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Salvage(pub u32);

/// Real time in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Hours(pub u32);

/// The seed of one fight's or one trip's luck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RollSeed(pub u64);

/// What a ship's reactor puts out, from [`ShipPoints::START`] to
/// [`ShipPoints::CAP`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct ShipPoints(u8);

impl TryFrom<u8> for ShipPoints {
    type Error = &'static str;

    fn try_from(points: u8) -> Result<ShipPoints, &'static str> {
        ShipPoints::new(points).ok_or("no atlas ship has that many points")
    }
}

impl From<ShipPoints> for u8 {
    fn from(points: ShipPoints) -> u8 {
        points.0
    }
}

impl ShipPoints {
    /// A new ship.
    pub const START: ShipPoints = ShipPoints(6);
    /// As big as a reactor gets.
    pub const CAP: ShipPoints = ShipPoints(16);

    /// Stored points read back; `None` for a ship that cannot be.
    pub fn new(points: u8) -> Option<ShipPoints> {
        match (ShipPoints::START.0..=ShipPoints::CAP.0).contains(&points) {
            true => Some(ShipPoints(points)),
            false => None,
        }
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

/// What the players know of one sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Survey {
    /// No ship has been near it.
    Dark,
    /// Still dark, but a ship turned back from it, so its true danger is
    /// known.
    Scouted,
    /// A ship has: its main site is found, if it has one. The hidden ones
    /// are found or not, each on its own.
    Lit { one_found: bool, two_found: bool },
}

/// The shared map: what has been found, sector by sector. Rebuilt from the
/// stored trips in any order ([`Chart::scout`], [`Chart::light`],
/// [`Chart::find`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chart {
    /// By [`Coord::index`].
    surveys: Vec<Survey>,
}

impl Chart {
    /// Nothing known but home.
    pub fn dark() -> Chart {
        let mut chart = Chart {
            surveys: vec![Survey::Dark; usize::from(WIDTH) * usize::from(HEIGHT)],
        };
        chart.light(HOME);
        chart
    }

    pub fn survey(&self, at: Coord) -> Survey {
        self.surveys[at.index()]
    }

    pub fn is_lit(&self, at: Coord) -> bool {
        match self.survey(at) {
            Survey::Dark | Survey::Scouted => false,
            Survey::Lit { .. } => true,
        }
    }

    pub fn lit_neighbours(&self, at: Coord) -> u8 {
        at.neighbours().filter(|near| self.is_lit(*near)).count() as u8
    }

    /// A ship turned back from `at`.
    pub fn scout(&mut self, at: Coord) {
        let survey = &mut self.surveys[at.index()];
        match survey {
            Survey::Dark => *survey = Survey::Scouted,
            Survey::Scouted | Survey::Lit { .. } => {}
        }
    }

    /// A ship has been to `at`.
    pub fn light(&mut self, at: Coord) {
        let survey = &mut self.surveys[at.index()];
        match survey {
            Survey::Dark | Survey::Scouted => {
                *survey = Survey::Lit {
                    one_found: false,
                    two_found: false,
                };
            }
            Survey::Lit { .. } => {}
        }
    }

    /// The site in `slot` of `at` is found, which lights `at` too.
    pub fn find(&mut self, at: Coord, slot: SiteSlot) {
        self.light(at);
        match (&mut self.surveys[at.index()], slot) {
            (Survey::Dark | Survey::Scouted, _) | (Survey::Lit { .. }, SiteSlot::Main) => {}
            (Survey::Lit { one_found, .. }, SiteSlot::Hidden(HiddenSlot::One)) => *one_found = true,
            (Survey::Lit { two_found, .. }, SiteSlot::Hidden(HiddenSlot::Two)) => *two_found = true,
        }
    }
}

/// Where ships launch from: home, always, and every standing outpost,
/// whoever built it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bases {
    outposts: Vec<Coord>,
}

impl Bases {
    /// Home and `outposts`, in any order.
    pub fn new(outposts: Vec<Coord>) -> Bases {
        Bases { outposts }
    }

    pub fn outposts(&self) -> &[Coord] {
        &self.outposts
    }

    /// The base a ship for `target` launches from and how far it flies: at
    /// least one sector, so a sector with an outpost on it is a short trip
    /// and never a free one. Of two as near, home, then the first on the map.
    pub fn nearest(&self, target: Coord) -> (Coord, Distance) {
        let mut nearest = (HOME.distance(target), None);
        for outpost in &self.outposts {
            nearest = nearest.min((outpost.distance(target), Some(*outpost)));
        }
        let (distance, outpost) = nearest;
        (outpost.unwrap_or(HOME), distance.max(Distance(1)))
    }
}

/// How long a trip is, by how far it flies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Flight {
    /// Back the same day.
    Hop,
    /// Back tomorrow.
    Day,
    /// Back in three days.
    Haul,
}

/// The farthest a hop and a day's flight go.
const HOP_MAX: Distance = Distance(3);
const DAY_MAX: Distance = Distance(8);

impl Flight {
    pub fn over(distance: Distance) -> Flight {
        if distance <= HOP_MAX {
            Flight::Hop
        } else if distance <= DAY_MAX {
            Flight::Day
        } else {
            Flight::Haul
        }
    }

    pub fn hours(self) -> Hours {
        match self {
            Flight::Hop => Hours(6),
            Flight::Day => Hours(24),
            Flight::Haul => Hours(72),
        }
    }
}

/// What the player is shown of the way in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    /// The sector is lit: safe.
    Lit,
    /// The danger as forecast. `exact` when it cannot be wrong: enough
    /// neighbours are lit, or a ship turned back from here.
    Dark { forecast: Danger, exact: bool },
}

impl Sky {
    pub fn over(world: &World, chart: &Chart, target: Coord) -> Sky {
        match chart.survey(target) {
            Survey::Lit { .. } => Sky::Lit,
            Survey::Scouted => Sky::Dark {
                forecast: world.sector(target).danger,
                exact: true,
            },
            Survey::Dark => {
                let lit = chart.lit_neighbours(target);
                Sky::Dark {
                    forecast: world.forecast(target, lit),
                    exact: lit >= FORECAST_EXACT_AT,
                }
            }
        }
    }
}

/// The nearest two bases may stand.
pub const OUTPOST_SPACING: Distance = Distance(5);

/// Why an outpost cannot be started somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadGround {
    /// Nobody has been there.
    Dark,
    /// Another base, standing or being built, is nearer than
    /// [`OUTPOST_SPACING`].
    TooClose { to: Coord },
}

/// Whether an outpost may be started at `at`. `rising` are the ones still
/// being built, which keep their distance like the standing ones.
pub fn check_ground(
    chart: &Chart,
    bases: &Bases,
    rising: &[Coord],
    at: Coord,
) -> Result<(), BadGround> {
    if !chart.is_lit(at) {
        return Err(BadGround::Dark);
    }
    let taken = std::iter::once(&HOME).chain(&bases.outposts).chain(rising);
    match taken
        .filter(|base| base.distance(at) < OUTPOST_SPACING)
        .min_by_key(|base| base.distance(at))
    {
        Some(base) => Err(BadGround::TooClose { to: *base }),
        None => Ok(()),
    }
}
