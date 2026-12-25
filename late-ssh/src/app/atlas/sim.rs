//! The atlas played by a rule, a day at a time, through the real machine
//! (`expedition.rs`), so the pace is a number the tests can read: the day a
//! lone player reaches the wall, how much of the map a house has lit by any
//! day, how often a sensibly packed ship turns back, and what each way of
//! packing is worth. `sim_test.rs` pins the targets; every change to the
//! world's odds or the expedition's numbers goes through it. Pure: seeded
//! dice, a day counter instead of a clock, no I/O.
//!
//! Everybody sends one ship a day and looks in once a day, so a hop costs
//! as long as a day's flight and a haul costs three. Nobody sees where the
//! others are headed: two ships for one sector is a thing that happens, and
//! the second gets what is left.

use super::expedition::{
    Bases, Chart, Flight, Loadout, Outcome, Outpost, Plan, Reach, RollSeed, Salvage, ShipPoints,
    Sky, check_ground, fuel_needed, plan, resolve,
};
use super::world::{
    Coord, Danger, Dice, Distance, HOME, SiteSlot, Stream, WALL_RADIUS, World, WorldSeed,
};

/// What a simulated player is after: where the ship is pointed, among the
/// dark sectors the packing rule ([`pack`]) reaches, and what the salvage
/// goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// The one farthest from home, and all of the salvage on the outpost
    /// being built: the player who wants to see the wall.
    Outward,
    /// Any of them, and half on the outpost: a house of people who each like
    /// a different corner and their own ship.
    Anywhere,
}

/// The fuel a simulated player packs for a dark sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Margin {
    /// The distance and nothing over: a bet on a quiet sky.
    Bare,
    /// What the forecast asks: a bet on the forecast.
    Forecast,
    /// What the forecast asks, and a step worse while it can be wrong: this
    /// ship never turns back.
    Safe,
}

/// What a simulated player does with the points the fuel leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spare {
    Hold,
    /// Half and half, the odd point to the hold.
    Split,
    Scanner,
}

/// How a simulated player packs, every trip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packing {
    pub margin: Margin,
    pub spare: Spare,
}

impl Packing {
    /// A bit of everything.
    pub const SENSIBLE: Packing = Packing {
        margin: Margin::Forecast,
        spare: Spare::Split,
    };
}

/// Who plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crew {
    /// A player each.
    pub packings: Vec<Packing>,
    pub aim: Aim,
    pub reach: Reach,
}

/// The map at the end of one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dusk {
    /// Sectors lit this side of the wall, and beyond it, home aside.
    pub near_lit: usize,
    pub deep_lit: usize,
    /// The farthest lit sector from home.
    pub farthest: Distance,
    pub outposts: usize,
    /// Points on the whole house's ships.
    pub points: u32,
    /// Trips into the dark that landed so far, and how many turned back.
    pub dark_trips: u32,
    pub turned_back: u32,
    /// Sites found so far, by player, and how many were hidden ones.
    pub found: Vec<u32>,
    pub hidden_found: u32,
}

/// Sectors this side of the wall and beyond it, home aside.
pub fn sectors(reach: Reach) -> usize {
    let near = Coord::all().filter(|at| !at.is_deep()).count() - 1;
    match reach {
        Reach::Near => near,
        Reach::Deep => Coord::all().count() - 1 - near,
    }
}

/// A trip under way.
struct Trip {
    plan: Plan,
    /// The day the player finds it landed.
    lands: u32,
    roll: RollSeed,
}

struct Player {
    packing: Packing,
    points: ShipPoints,
    purse: Salvage,
    trip: Option<Trip>,
}

/// A sector somebody could send a ship to today.
struct Target {
    at: Coord,
    distance: Distance,
    sky: Sky,
}

struct House {
    world: World,
    reach: Reach,
    aim: Aim,
    chart: Chart,
    bases: Bases,
    rising: Option<(Coord, Outpost)>,
    players: Vec<Player>,
    dice: Dice,
    dusk: Dusk,
}

/// Play `crew` on the world of `seed` for `days`, a [`Dusk`] each.
pub fn play(crew: Crew, seed: WorldSeed, days: u32) -> Vec<Dusk> {
    let mut house = House {
        world: World::new(seed),
        reach: crew.reach,
        aim: crew.aim,
        chart: Chart::dark(),
        bases: Bases::new(Vec::new()),
        rising: None,
        players: crew
            .packings
            .iter()
            .map(|packing| Player {
                packing: *packing,
                points: ShipPoints::START,
                purse: Salvage(0),
                trip: None,
            })
            .collect(),
        dice: Dice::new(seed.0, Stream::Landing),
        dusk: Dusk {
            near_lit: 0,
            deep_lit: 0,
            farthest: Distance(0),
            outposts: 0,
            points: 0,
            dark_trips: 0,
            turned_back: 0,
            found: vec![0; crew.packings.len()],
            hidden_found: 0,
        },
    };
    (1..=days).map(|day| house.day(day)).collect()
}

impl House {
    /// One day: ships land, salvage is spent, ships leave.
    fn day(&mut self, day: u32) -> Dusk {
        // The first to look in changes every day, or the same players would
        // win every race for a sector.
        let crew = self.players.len();
        for turn in 0..crew {
            self.land((turn + day as usize) % crew, day);
        }
        self.found_outpost();
        let targets = self.targets();
        for player in 0..self.players.len() {
            if self.players[player].trip.is_none() {
                self.send(player, day, &targets);
            }
        }
        self.dusk.outposts = self.bases.outposts().len();
        self.dusk.points = self
            .players
            .iter()
            .map(|player| u32::from(player.points.get()))
            .sum();
        self.dusk.clone()
    }

    fn land(&mut self, player: usize, day: u32) {
        let Some(trip) = self.players[player].trip.take_if(|trip| trip.lands <= day) else {
            return;
        };
        let target = trip.plan.target;
        let outcome = resolve(
            &self.world,
            target,
            self.chart.survey(target),
            trip.plan.loadout,
            trip.plan.distance,
            trip.roll,
        );
        let was_lit = self.chart.is_lit(target);
        self.chart.record(target, outcome);
        if !was_lit && self.chart.is_lit(target) {
            match target.is_deep() {
                true => self.dusk.deep_lit += 1,
                false => self.dusk.near_lit += 1,
            }
            self.dusk.farthest = self.dusk.farthest.max(target.distance(HOME));
        }
        match trip.plan.sky {
            Sky::Dark { .. } => self.dusk.dark_trips += 1,
            Sky::Lit => {}
        }
        match outcome {
            Outcome::TurnedBack { .. } => self.dusk.turned_back += 1,
            Outcome::Found { .. }
            | Outcome::Uncovered { .. }
            | Outcome::SalvageOnly { .. }
            | Outcome::Nothing => {}
        }
        for (slot, _) in outcome.finds() {
            self.dusk.found[player] += 1;
            match slot {
                SiteSlot::Main => {}
                SiteSlot::Hidden(_) => self.dusk.hidden_found += 1,
            }
        }
        self.spend(player, outcome.salvage());
    }

    /// The outpost being built gets its share of what came home, the ship the
    /// rest, a point as soon as the purse covers one.
    fn spend(&mut self, player: usize, haul: Salvage) {
        let mut kept = haul;
        if let Some((at, outpost)) = self.rising {
            let share = match self.aim {
                Aim::Outward => haul,
                Aim::Anywhere => Salvage(haul.0 / 2),
            };
            let delivery = outpost.deliver(share);
            kept = Salvage(haul.0 - delivery.taken.0);
            self.rising = match delivery.outpost.is_standing() {
                true => {
                    let mut outposts = self.bases.outposts().to_vec();
                    outposts.push(at);
                    self.bases = Bases::new(outposts);
                    None
                }
                false => Some((at, delivery.outpost)),
            };
        }
        let player = &mut self.players[player];
        player.purse = Salvage(player.purse.0 + kept.0);
        while let Some(upgrade) = player.points.upgrade()
            && upgrade.cost <= player.purse
        {
            player.purse = Salvage(player.purse.0 - upgrade.cost.0);
            player.points = upgrade.to;
        }
    }

    /// With nothing being built, start the outpost that puts the most dark
    /// sectors a day's flight nearer, if any puts a fair few.
    fn found_outpost(&mut self) {
        if self.rising.is_some() {
            return;
        }
        let dark: Vec<(Coord, Distance)> = Coord::all()
            .filter(|at| self.in_reach(*at) && !self.chart.is_lit(*at))
            .map(|at| (at, self.bases.nearest(at).1))
            .collect();
        let best = Coord::all()
            .filter(|at| check_ground(&self.chart, &self.bases, &[], *at).is_ok())
            .map(|ground| {
                let nearer = dark
                    .iter()
                    .filter(|(at, now)| {
                        let then = ground.distance(*at);
                        then < *now && Flight::over(then) < Flight::Haul
                    })
                    .count();
                (nearer, ground)
            })
            .max();
        match best {
            Some((nearer, ground)) if nearer >= WORTH_BUILDING => {
                self.rising = Some((ground, Outpost::with(Salvage(0))));
            }
            Some(_) | None => {}
        }
    }

    fn in_reach(&self, at: Coord) -> bool {
        match self.reach {
            Reach::Near => !at.is_deep(),
            Reach::Deep => true,
        }
    }

    /// Everywhere a ship of this house may go today, with what is shown of
    /// the way in.
    fn targets(&self) -> Vec<Target> {
        Coord::all()
            .filter(|at| *at != HOME && self.in_reach(*at))
            .map(|at| Target {
                at,
                distance: self.bases.nearest(at).1,
                sky: Sky::over(&self.world, &self.chart, at),
            })
            .collect()
    }

    /// Into the dark if the ship can, a day's flight if there is one, and
    /// else out to a lit sector for salvage and a look around.
    fn send(&mut self, player: usize, day: u32, targets: &[Target]) {
        let Player {
            points, packing, ..
        } = self.players[player];
        let packed: Vec<(&Target, Loadout)> = targets
            .iter()
            .filter_map(|target| pack(points, packing, target).map(|loadout| (target, loadout)))
            .collect();
        let hauls = |target: &Target| Flight::over(target.distance) == Flight::Haul;
        let is_dark = |target: &Target| target.sky != Sky::Lit;
        let tiers: [&dyn Fn(&Target) -> bool; 3] = [
            &|target| is_dark(target) && !hauls(target),
            &is_dark,
            &|target| !is_dark(target) && !hauls(target),
        ];
        let mut open = tiers
            .iter()
            .map(|wanted| -> Vec<(&Target, Loadout)> {
                packed
                    .iter()
                    .copied()
                    .filter(|(target, _)| wanted(target))
                    .collect()
            })
            .find(|open| !open.is_empty())
            .expect("the sectors around home are always a trip");
        match self.aim {
            Aim::Outward => {
                let farthest = open
                    .iter()
                    .map(|(target, _)| target.at.distance(HOME))
                    .max();
                open.retain(|(target, _)| Some(target.at.distance(HOME)) == farthest);
            }
            Aim::Anywhere => {}
        }
        let (target, loadout) = *self.dice.pick(&open);
        let plan = plan(
            &self.world,
            &self.chart,
            &self.bases,
            target.at,
            loadout,
            self.reach,
        )
        .expect("the packing rule only offers trips that can be flown");
        self.players[player].trip = Some(Trip {
            plan,
            // Seen the next day at the soonest.
            lands: day + plan.flight.hours().0.div_ceil(24),
            roll: RollSeed(self.dice.next()),
        });
    }
}

/// Dark sectors an outpost must bring nearer for the house to start one.
const WORTH_BUILDING: usize = 12;

/// How a player of this `packing` packs for `target`, always with a third of
/// the ship left once the fuel is in. `None` when that does not fit.
fn pack(points: ShipPoints, packing: Packing, target: &Target) -> Option<Loadout> {
    let tank = points.get() - points.get().div_ceil(3);
    let asks = |danger| fuel_needed(target.distance, danger).0;
    let fuel = match (target.sky, packing.margin) {
        (Sky::Lit, Margin::Bare | Margin::Forecast | Margin::Safe)
        | (Sky::Dark { .. }, Margin::Bare) => asks(Danger::Quiet),
        (Sky::Dark { forecast, .. }, Margin::Forecast)
        | (
            Sky::Dark {
                forecast,
                exact: true,
            },
            Margin::Safe,
        ) => asks(forecast),
        (
            Sky::Dark {
                forecast,
                exact: false,
            },
            Margin::Safe,
        ) => asks(match forecast {
            Danger::Quiet => Danger::Rough,
            Danger::Rough | Danger::Storm => Danger::Storm,
        }),
    };
    if fuel > tank {
        return None;
    }
    let left = points.get() - fuel;
    let scanner = match packing.spare {
        Spare::Hold => 0,
        Spare::Split => left / 2,
        Spare::Scanner => left,
    };
    Some(Loadout::new(points, fuel, scanner, left - scanner).expect("the split adds up"))
}

/// The first day of `days` that ends with the wall next door: a sector on
/// the last ring before it lit.
pub fn wall_on(days: &[Dusk]) -> Option<u32> {
    first_day(days, |dusk| dusk.farthest >= WALL_RADIUS)
}

/// The first day, counted from 1, whose dusk `is` true of.
pub fn first_day(days: &[Dusk], is: impl Fn(&Dusk) -> bool) -> Option<u32> {
    days.iter().position(is).map(|day| day as u32 + 1)
}
