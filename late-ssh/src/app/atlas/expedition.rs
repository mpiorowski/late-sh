//! An expedition: the ship, how it is packed, whether it can go, and what
//! it comes back with. Also what the players know of the map ([`Chart`]),
//! where ships launch from ([`Bases`]), and what salvage buys. Pure: the
//! same inputs give the same answer, and the only luck in a trip is its
//! [`RollSeed`].
//!
//! A trip is planned once, at launch ([`plan`]), and resolved once, at
//! landing ([`resolve`]) against the chart as it stands then: whoever lands
//! first is the finder, however late they left.

use super::world::{
    Coord, Danger, Dice, Distance, FORECAST_EXACT_AT, HEIGHT, HOME, HiddenSlot, Richness, Site,
    SiteSlot, Stream, WIDTH, World,
};

/// Fuel in the tank, and what a trip asks of it. A point of fuel carries a
/// ship one sector; the way home is on the house.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fuel(pub u8);

/// What everything here is paid in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Salvage(pub u32);

/// Real time in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hours(pub u32);

/// The seed of one trip's luck, drawn at launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RollSeed(pub u64);

/// How far a player may go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reach {
    /// Up to the wall.
    Near,
    /// The whole map.
    Deep,
}

impl Reach {
    /// Whether a player with this reach is shown what is at `at`. Past the
    /// wall there is only static for the ones who may not go there.
    pub fn covers(self, at: Coord) -> bool {
        match self {
            Reach::Near => !at.is_deep(),
            Reach::Deep => true,
        }
    }
}

/// The points a ship has to split, from [`ShipPoints::START`] to
/// [`ShipPoints::CAP`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShipPoints(u8);

impl ShipPoints {
    /// A new ship.
    pub const START: ShipPoints = ShipPoints(6);
    /// As big as a ship gets.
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

    /// The next point and what it costs; `None` at the cap.
    pub fn upgrade(self) -> Option<Upgrade> {
        match self < ShipPoints::CAP {
            true => Some(Upgrade {
                to: ShipPoints(self.0 + 1),
                cost: Salvage(
                    FIRST_UPGRADE_COST
                        + UPGRADE_COST_STEP * u32::from(self.0 - ShipPoints::START.0),
                ),
            }),
            false => None,
        }
    }
}

/// The first point past [`ShipPoints::START`], and how much dearer each one
/// after it is than the one before.
const FIRST_UPGRADE_COST: u32 = 6;
const UPGRADE_COST_STEP: u32 = 8;

/// One more point on a ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Upgrade {
    pub to: ShipPoints,
    pub cost: Salvage,
}

/// How a ship is packed: every point of it in one of the three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loadout {
    fuel: Fuel,
    scanner: u8,
    hold: u8,
}

/// Why a split is not a loadout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// Points left on the dock.
    Unpacked { points: u16 },
    /// More packed than the ship carries.
    Overpacked { points: u16 },
}

impl Loadout {
    /// `ship`'s points split three ways, all of them and no more.
    pub fn new(ship: ShipPoints, fuel: u8, scanner: u8, hold: u8) -> Result<Loadout, Misfit> {
        let packed = u16::from(fuel) + u16::from(scanner) + u16::from(hold);
        let points = u16::from(ship.0);
        match packed.cmp(&points) {
            std::cmp::Ordering::Less => Err(Misfit::Unpacked {
                points: points - packed,
            }),
            std::cmp::Ordering::Greater => Err(Misfit::Overpacked {
                points: packed - points,
            }),
            std::cmp::Ordering::Equal => Ok(Loadout {
                fuel: Fuel(fuel),
                scanner,
                hold,
            }),
        }
    }

    pub fn fuel(self) -> Fuel {
        self.fuel
    }

    pub fn scanner(self) -> u8 {
        self.scanner
    }

    pub fn hold(self) -> u8 {
        self.hold
    }

    /// The chance in a hundred that this scanner turns up a hidden site,
    /// where there is one left to find.
    pub fn scan_odds(self) -> u8 {
        self.scanner
            .saturating_mul(SCAN_ODDS_PER_POINT)
            .min(SCAN_ODDS_MAX)
    }
}

const SCAN_ODDS_PER_POINT: u8 = 10;
const SCAN_ODDS_MAX: u8 = 90;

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

    /// What a trip to `at` that ended in `outcome` adds.
    pub fn record(&mut self, at: Coord, outcome: Outcome) {
        match outcome {
            Outcome::TurnedBack { .. } => self.scout(at),
            Outcome::Found { .. }
            | Outcome::Uncovered { .. }
            | Outcome::SalvageOnly { .. }
            | Outcome::Nothing => self.light(at),
        }
        for (slot, _) in outcome.finds() {
            self.find(at, slot);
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

/// What a trip asks of the tank: the distance, and what the danger eats.
/// A lit sector's danger is known and flown around: ask for
/// [`Danger::Quiet`].
pub fn fuel_needed(distance: Distance, danger: Danger) -> Fuel {
    let surcharge = match danger {
        Danger::Quiet => 0,
        Danger::Rough => 2,
        Danger::Storm => 4,
    };
    Fuel(distance.0 + surcharge)
}

/// What the player is shown of the way in, at launch.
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

/// A trip that can be flown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub from: Coord,
    pub target: Coord,
    pub distance: Distance,
    pub flight: Flight,
    pub sky: Sky,
    pub loadout: Loadout,
}

/// Why a trip cannot be flown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The target is home.
    Home,
    /// The target is deep and the player's reach is not.
    BeyondTheWall,
    /// The tank does not cover the distance, before any danger.
    OutOfRange { distance: Distance, tank: Fuel },
}

/// Whether a ship packed as `loadout` can go to `target`, and the trip if it
/// can. A plan is not a promise: a tank that covers the distance and not the
/// true danger flies, and turns back.
pub fn plan(
    world: &World,
    chart: &Chart,
    bases: &Bases,
    target: Coord,
    loadout: Loadout,
    reach: Reach,
) -> Result<Plan, Refusal> {
    if target == HOME {
        return Err(Refusal::Home);
    }
    match (reach, target.is_deep()) {
        (Reach::Near, true) => return Err(Refusal::BeyondTheWall),
        (Reach::Near, false) | (Reach::Deep, true | false) => {}
    }
    let (from, distance) = bases.nearest(target);
    if loadout.fuel < fuel_needed(distance, Danger::Quiet) {
        return Err(Refusal::OutOfRange {
            distance,
            tank: loadout.fuel,
        });
    }
    Ok(Plan {
        from,
        target,
        distance,
        flight: Flight::over(distance),
        sky: Sky::over(world, chart, target),
        loadout,
    })
}

/// How a trip ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The danger was worse than the tank: home, empty, with the sector
    /// still dark, but its true danger on the chart. `short` is how much
    /// more fuel it wanted.
    TurnedBack { danger: Danger, short: Fuel },
    /// The first ship to a dark sector: its main site, and with it the
    /// first hidden one if the scanner caught it.
    Found {
        main: Site,
        hidden: Option<Site>,
        salvage: Salvage,
    },
    /// A hidden site the scanner turned up in a lit sector.
    Uncovered {
        slot: HiddenSlot,
        site: Site,
        salvage: Salvage,
    },
    /// Nothing new, and something in the hold.
    SalvageOnly { salvage: Salvage },
    /// Nothing new and nothing in the hold: a barren sector, or no hold.
    Nothing,
}

impl Outcome {
    /// The sites this trip is the finder of, the main one first.
    pub fn finds(self) -> Vec<(SiteSlot, Site)> {
        match self {
            Outcome::Found { main, hidden, .. } => std::iter::once((SiteSlot::Main, main))
                .chain(hidden.map(|site| (SiteSlot::Hidden(HiddenSlot::One), site)))
                .collect(),
            Outcome::Uncovered { slot, site, .. } => vec![(SiteSlot::Hidden(slot), site)],
            Outcome::TurnedBack { .. } | Outcome::SalvageOnly { .. } | Outcome::Nothing => {
                Vec::new()
            }
        }
    }

    /// What it brought home.
    pub fn salvage(self) -> Salvage {
        match self {
            Outcome::Found { salvage, .. }
            | Outcome::Uncovered { salvage, .. }
            | Outcome::SalvageOnly { salvage } => salvage,
            Outcome::TurnedBack { .. } | Outcome::Nothing => Salvage(0),
        }
    }
}

/// What a ship makes of `target`. `survey` is what is known of it when the
/// ship lands, not when it left; `distance` is the one it was planned at.
///
/// A dark sector costs its true danger, then gives up its main site and all
/// the ship can carry. A lit one is safe and pays half. Either way the
/// scanner has one chance at one hidden site, the next not yet found.
pub fn resolve(
    world: &World,
    target: Coord,
    survey: Survey,
    loadout: Loadout,
    distance: Distance,
    roll: RollSeed,
) -> Outcome {
    let sector = world.sector(target);
    let mut dice = Dice::new(roll.0, Stream::Landing);
    let full = haul(loadout.hold, sector.richness, &mut dice);
    let seen = dice.below(100) < u64::from(loadout.scan_odds());
    let scan = |slot| match seen {
        true => sector.site(SiteSlot::Hidden(slot)),
        false => None,
    };
    match survey {
        Survey::Dark | Survey::Scouted => {
            let needed = fuel_needed(distance, sector.danger);
            if loadout.fuel < needed {
                return Outcome::TurnedBack {
                    danger: sector.danger,
                    short: Fuel(needed.0 - loadout.fuel.0),
                };
            }
            match sector.site(SiteSlot::Main) {
                Some(main) => Outcome::Found {
                    main,
                    hidden: scan(HiddenSlot::One),
                    salvage: full,
                },
                None => nothing_new(full),
            }
        }
        Survey::Lit {
            one_found,
            two_found,
        } => {
            let half = Salvage(full.0.div_ceil(2));
            let slot = match (one_found, two_found) {
                (false, true | false) => HiddenSlot::One,
                (true, false) => HiddenSlot::Two,
                (true, true) => return nothing_new(half),
            };
            match scan(slot) {
                Some(site) => Outcome::Uncovered {
                    slot,
                    site,
                    salvage: half,
                },
                None => nothing_new(half),
            }
        }
    }
}

/// A trip that found no site, with `salvage` in the hold.
fn nothing_new(salvage: Salvage) -> Outcome {
    match salvage {
        Salvage(0) => Outcome::Nothing,
        salvage => Outcome::SalvageOnly { salvage },
    }
}

/// What a hold brings back from a dark sector: so much a point by how rich
/// it is, a fifth more or less by luck.
fn haul(hold: u8, richness: Richness, dice: &mut Dice) -> Salvage {
    let per_point = match richness {
        Richness::Barren => 0,
        Richness::Thin => 6,
        Richness::Fair => 9,
        Richness::Rich => 14,
    };
    let luck = 80 + dice.below(41) as u32;
    Salvage((u32::from(hold) * per_point * luck).div_ceil(100))
}

/// What an outpost takes to build.
pub const OUTPOST_COST: Salvage = Salvage(25);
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

/// An outpost, from its first drop of salvage to standing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outpost {
    /// Never more than [`OUTPOST_COST`].
    paid: Salvage,
}

/// What a drop of salvage on an outpost did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delivery {
    /// What it took off the player: only what it still needed.
    pub taken: Salvage,
    pub outpost: Outpost,
}

impl Outpost {
    /// An outpost with `paid` dropped on it so far.
    pub fn with(paid: Salvage) -> Outpost {
        Outpost {
            paid: paid.min(OUTPOST_COST),
        }
    }

    pub fn paid(self) -> Salvage {
        self.paid
    }

    /// Built: ships launch from it.
    pub fn is_standing(self) -> bool {
        self.paid == OUTPOST_COST
    }

    /// `offered` dropped on it.
    pub fn deliver(self, offered: Salvage) -> Delivery {
        let taken = offered.min(Salvage(OUTPOST_COST.0 - self.paid.0));
        Delivery {
            taken,
            outpost: Outpost::with(Salvage(self.paid.0 + taken.0)),
        }
    }
}
