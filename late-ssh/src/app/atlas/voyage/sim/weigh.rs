//! What a captain makes of a ship against a foe at the source before they go:
//! how fast it would beat the foe, against how fast the foe would beat it. That
//! goes by the tables (`content/`), so it moves with them. It is a rule of thumb
//! that says which of two ships is the better one, and not how often one wins.
//! Pure.
//!
//! It does not see repairs, healing, static in the ship's own rooms, how
//! practised the crew is, or what a layer that a borrower takes is worth. The
//! ship's own shots are counted as they come on average, so it does not see that
//! few heavy ones are more of a gamble than many light ones.

use super::kit::takes_spikes;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{
    Fire, FoeSpec, GunAction, Hit, HullSpec, Knack, Nature, PartEffect, Phase,
};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::fight::pilots::{Shows, shows};
use crate::app::atlas::ship::blueprint::{Area, Blueprint, Tile};
use crate::app::atlas::ship::model::Ship;
use crate::app::atlas::unit::{Health, HullPoints, Level, Percent, Spikes};

/// Beats of a long fight, which is what the ship's own wear is counted over.
const A_FIGHT: f64 = 300.0;
/// How fast a gun charges with somebody good at it, in percent, and what each
/// power that nothing else asks for adds to that, up to so many. Only while the
/// foe holds its fire: at any other time the engines have it.
const MANNED: f64 = 135.0;
const SPARE: f64 = 12.0;
const SPARE_MOST: u8 = 4;
/// Beats in which one more layer is up again: a body's, and the ship's own.
const SHELL_BACK: f64 = 25.0;
const LAYER_BACK: f64 = 40.0;
/// Power of a shield for each layer.
const A_LAYER: f64 = 2.0;
/// Beats in which a body mends a level.
const MENDS: f64 = 120.0;
/// A hit through a part that is broken down, and the hull that static eats in
/// a room in so many beats.
const WOUND: f64 = 1.5;
const EATS: f64 = 30.0;
/// The most of a body that static keeps quiet, as a share.
const HUSHED: f64 = 0.3;
/// Shots of a hundred that an engine takes the ship out of the way of, that each
/// level of a body's tail does, and the most of them, as shares.
const DODGE: f64 = 0.1;
const TAIL: f64 = 0.15;
const DODGE_MOST: f64 = 0.8;
/// Hull that a shot takes from which it flies about as long as a line does.
const HEAVY: f64 = 4.0;
/// Layers a shell may have for its guns to be let go one by one. With more of
/// them up they wait for one another.
const PICKED_OFF: f64 = 1.0;
/// Rooms a line crosses that nobody could aim.
const BLIND_LINE: f64 = 1.5;
/// What static in a room is to a ship, as a share of all it has.
const STATIC: f64 = 0.06;
/// No ship goes through a fight for less than this of itself.
const LEAST_WEAR: f64 = 0.05;

/// A ship in some hull and a foe it may meet, with all that does not hang on
/// what is fitted.
#[derive(Clone)]
pub(super) struct Meeting<'a> {
    ship: &'a Ship,
    hull: &'static HullSpec,
    spikes: Spikes,
    /// The most rooms of the ship that one line crosses.
    own_line: f64,
    foe: &'static FoeSpec,
    shows: Shows,
    /// The same of the foe.
    line: f64,
}

/// What the parts aboard do, of the ship or of the foe.
struct Bends {
    sees: bool,
    spare_layers: f64,
    faster_guns: f64,
    shields_crew: bool,
    stops_lines: bool,
    /// Both as a share.
    slower_static: f64,
    faster_repair: f64,
}

/// The guns as they are fired, and what they leave the ship.
struct Volley<'a> {
    guns: &'a [GunId],
    engines: f64,
    /// How fast they charge, in percent.
    speed: f64,
    /// Whether the scanner has power, and the shots go where they are meant to.
    is_aimed: bool,
}

/// What the guns do to a foe for each beat.
struct Pace {
    hull: f64,
    /// Spikes it takes.
    spikes: f64,
    /// Levels off the part that is aimed at, and off any other.
    aimed: f64,
    around: f64,
    /// Rooms that static comes down in.
    noise: f64,
}

impl Pace {
    const NONE: Pace = Pace {
        hull: 0.0,
        spikes: 0.0,
        aimed: 0.0,
        around: 0.0,
        noise: 0.0,
    };
}

/// How a foe is brought down.
struct Fall {
    beats: f64,
    /// The share of them before the last spike was gone.
    spiked: f64,
    /// The share of its fire that is left on the whole of them.
    fire: f64,
}

/// What a shot meets where it lands.
struct Landing {
    /// How often it hits: nothing that is dodged takes a layer down.
    hits: f64,
    /// It takes double while it is open.
    double: f64,
    wound: f64,
    is_aimed: bool,
    rooms: f64,
}

/// One shot that a layer stops.
struct Shot {
    hull: f64,
    breaks: f64,
    leaves_static: f64,
    /// Whether it goes where it is aimed.
    is_aimed: bool,
}

impl<'a> Meeting<'a> {
    pub(super) fn new(ship: &'a Ship, design: HullId, spikes: Spikes, foe: FoeId) -> Meeting<'a> {
        let (hull, spec) = (design.spec(), foe.spec());
        Meeting {
            ship,
            hull,
            spikes,
            own_line: longest_line(&hull.blueprint) as f64,
            foe: spec,
            shows: shows(foe),
            line: longest_line(&spec.body) as f64,
        }
    }

    /// How the ship stands with these aboard, in thousandths: 500 is even.
    /// Everybody it has a berth for is aboard.
    pub(super) fn chance(&self, guns: &[GunId], parts: &[PartId]) -> u32 {
        let bends = parts_do(parts);
        // Without a spike left the guns that take them are switched off.
        let dry: Vec<GunId> = guns
            .iter()
            .copied()
            .filter(|gun| !takes_spikes(*gun))
            .collect();
        let (all, dry) = (self.manned(guns, &bends), self.manned(&dry, &bends));
        let Some(fall) = self.falls_in(&all, &dry) else {
            return 0;
        };
        // How many long fights' worth of its fire the ship is in.
        let long = fall.fire * fall.beats / A_FIGHT;
        let wear = |volley: &Volley| self.wear(&bends, volley.engines, long);
        let wear = mixed(fall.spiked, wear(&all), wear(&dry)) * long;
        // How many of these foes the ship would outlast.
        let times = 1.0 / wear;
        (1000.0 * times / (1.0 + times)) as u32
    }

    /// The guns with somebody at them, and with what power they leave.
    fn manned<'g>(&self, guns: &'g [GunId], bends: &Bends) -> Volley<'g> {
        let systems = self.ship.systems;
        let fed: u8 = guns.iter().map(|gun| gun.spec().power.0).sum();
        let asked = systems.shields.0 + fed;
        let left = self.ship.reactor.get().saturating_sub(asked);
        let scanner = u8::from(!bends.sees);
        let engines = systems.engines.0.min(left.saturating_sub(scanner));
        let spare = f64::from(left.min(SPARE_MOST)) * SPARE * holds(self.foe.rhythm);
        Volley {
            guns,
            engines: f64::from(engines),
            speed: MANNED + spare + bends.faster_guns,
            is_aimed: bends.sees || left > 0,
        }
    }

    /// How it falls to all of the guns for as long as there are spikes, and then
    /// to the `dry` ones, that take none. `None` when it never does.
    fn falls_in(&self, all: &Volley, dry: &Volley) -> Option<Fall> {
        let (beats, spiked) = self.beats_to_fall(all, dry)?;
        let [limp, limp_dry] = [all, dry].map(|volley| self.pace(volley, self.soft()));
        let around = mixed(spiked, limp.around, limp_dry.around);
        let hushed = mixed(spiked, self.hushed(&limp), self.hushed(&limp_dry));
        let guns = f64::from(self.foe.systems.guns.0);
        let until_mute = beats_for(guns, around - self.mends());
        let fire = match beats < until_mute {
            true => 1.0 - beats / (2.0 * until_mute),
            false => until_mute / (2.0 * beats),
        };
        Some(Fall {
            beats,
            spiked,
            fire: fire * (1.0 - hushed),
        })
    }

    /// The beats it takes to bring it down, and the share of them before the last
    /// spike was gone. `None` if they run out of all that marks it. The part they
    /// go for breaks a level at a time, and with each level of its tail more of
    /// the shots hit.
    fn beats_to_fall(&self, all: &Volley, dry: &Volley) -> Option<(f64, f64)> {
        let mut hull = f64::from(self.foe.hull.0);
        let mut spikes = f64::from(self.spikes.0);
        let mut beats = 0.0;
        // When the last spike was gone.
        let mut ran_out: Option<f64> = None;
        let mut broken = 0;
        // Of the level they work on: what is left to break, and since when.
        let mut whole = 1.0;
        let mut level = 0.0;
        loop {
            let (volley, is_dry) = match ran_out {
                Some(_) => (dry, true),
                None => (all, false),
            };
            let pace = self.pace(volley, broken);
            let breaking = pace.aimed + pace.around;
            let runs_out = match is_dry {
                true => f64::INFINITY,
                false => beats_for(spikes, pace.spikes),
            };
            let breaks = match broken == self.soft() {
                true => f64::INFINITY,
                false => beats_for(whole, breaking),
            };
            let falls = beats_for(hull, pace.hull);
            let next = breaks.min(runs_out);
            if falls <= next {
                let beats = beats + falls;
                let spiked = ran_out.map_or(1.0, |at| at / beats);
                return beats.is_finite().then_some((beats, spiked));
            }
            hull -= pace.hull * next;
            spikes = (spikes - pace.spikes * next).max(0.0);
            beats += next;
            level += next;
            if breaks <= next {
                broken += 1;
                // While they work on the next one, this one is mended every so
                // often and has to be broken again.
                whole = 1.0 + self.mends() * level;
                level = 0.0;
            } else {
                ran_out = Some(beats);
                whole -= breaking * next;
            }
        }
    }

    /// The levels of the part to go for: the tail that takes it out of the way,
    /// and the smallest of a foe that has none.
    fn soft(&self) -> u8 {
        let systems = self.foe.systems;
        let others = [systems.guns, systems.shields, systems.scanner];
        let levels = match systems.engines.0 {
            0 => others
                .iter()
                .map(|level| level.0)
                .filter(|level| *level > 0),
            tail => return tail,
        };
        levels.min().unwrap_or(1)
    }

    /// Levels it mends in a beat. A part makes people quicker at it, and a body
    /// has none.
    fn mends(&self) -> f64 {
        match self.foe.nature {
            Nature::Glyph => 1.0 / MENDS,
            Nature::DeadShip { .. } => (1.0 + parts_do(self.foe.parts).faster_repair) / MENDS,
        }
    }

    /// The share of it that static keeps quiet.
    fn hushed(&self, pace: &Pace) -> f64 {
        let often = 100.0 * pace.noise;
        let slower = parts_do(self.foe.parts).slower_static;
        HUSHED * (1.0 - slower) * often / (1.0 + often)
    }

    /// What the guns do to it with so many levels of that part broken: static
    /// takes layers and the tail away, which lets more static in, so it is
    /// asked again until it settles.
    fn pace(&self, volley: &Volley, broken: u8) -> Pace {
        if volley.guns.is_empty() {
            return Pace::NONE;
        }
        let mut pace = self.volley(volley, broken, 0.0);
        for _ in 0..2 {
            pace = self.volley(volley, broken, self.hushed(&pace));
        }
        pace.hull += self.hushed(&pace) * self.rooms() / EATS;
        pace
    }

    fn rooms(&self) -> f64 {
        self.foe.body.rooms.len() as f64
    }

    /// One round of its rhythm for a foe that shuts: each gun is let go to land
    /// as it opens, and again while it is open as far as it charges in time.
    /// With any other foe it is one volley, and all the guns wait for the
    /// slowest.
    ///
    /// The thinnest shots strip the layers for the rest, and lines come last.
    /// Not as it opens: what flies longest was let go first then, and meets
    /// every layer there is.
    fn volley(&self, volley: &Volley, broken: u8, hushed: f64) -> Pace {
        let shows = self.shows;
        let [shut, sound, open] = [shows.shut, shows.sound, shows.open].map(f64::from);
        let charge = |gun: GunId| f64::from(gun.spec().charge.0) * 100.0 / volley.speed;
        let slowest = volley.guns.iter().map(|gun| charge(*gun));
        let slowest = slowest.fold(0.0, f64::max);
        let has_shell = shows.shut > 0;
        let shell = self.layers(volley, slowest) * (1.0 - hushed);
        let grown = shell.min(slowest / SHELL_BACK * (1.0 - hushed));
        // Beats from one time it goes off to the next.
        let waits = |gun: GunId| match has_shell && shell <= PICKED_OFF {
            true => charge(gun),
            false => slowest,
        };
        // How often it goes off. One that is only just ready again in time
        // seldom is.
        let times = |gun: GunId| match has_shell {
            true => ((sound + open) / waits(gun)).max(1.0),
            false => 1.0,
        };
        let tail = f64::from(self.foe.systems.engines.0.saturating_sub(broken));
        let dodged = (TAIL * tail).min(DODGE_MOST) * (1.0 - hushed);
        let there = Landing {
            hits: 1.0 - dodged,
            double: (sound + 2.0 * open) / (sound + open),
            wound: match broken >= self.soft() && volley.is_aimed {
                true => WOUND,
                false => 1.0,
            },
            is_aimed: volley.is_aimed,
            rooms: self.rooms(),
        };
        let mut pace = Pace::NONE;
        let most = volley.guns.iter().map(|gun| times(*gun));
        let most = most.fold(0.0, f64::max).ceil() as u32;
        for nth in 0..most {
            let is_opening = has_shell && nth == 0;
            // Each with the share of the rounds it is there in.
            let mut shots: Vec<(Shot, f64)> = Vec::new();
            let mut lines: Vec<(Hit, u32, f64)> = Vec::new();
            for gun in volley.guns {
                let share = (times(*gun) - f64::from(nth)).min(1.0);
                if share <= 0.0 {
                    continue;
                }
                let spec = gun.spec();
                let charges = match is_opening {
                    true => shut / charge(*gun),
                    false => waits(*gun) / charge(*gun),
                };
                let saved = saved_up(spec.knack, charges);
                match spec.action {
                    GunAction::Pulse { shots: each, hit } => {
                        let shot = |_| (shot(hit, spec.knack, shows.joined, true), share);
                        shots.extend((0..u32::from(each) * saved).map(shot));
                        shots.extend(sent_back(spec.knack, shows).map(|shot| (shot, share)));
                    }
                    GunAction::Scatter { shots: each, hit } => {
                        let shot = |_| (shot(hit, spec.knack, shows.joined, false), share);
                        shots.extend((0..u32::from(each) * saved).map(shot));
                    }
                    GunAction::Cutter { hit, weakened } => {
                        lines.push((hit, u32::from(weakened.0), share));
                    }
                    GunAction::Spike { .. }
                    | GunAction::Jammer { .. }
                    | GunAction::Brood { .. } => {}
                }
            }
            shots.sort_by(|(a, _), (b, _)| a.hull.total_cmp(&b.hull));
            if is_opening {
                shots.sort_by_key(|(shot, _)| shot.hull < HEAVY);
            }
            let mut up = match is_opening {
                true => shell,
                false => grown,
            };
            let before = up;
            for (shot, share) in shots {
                let stopped = (up / share).min(there.hits);
                up -= stopped * share;
                pace.land(&shot, (there.hits - stopped) * share, &there);
            }
            let up = match is_opening {
                true => before,
                false => up,
            };
            for (hit, weakened, share) in lines {
                pace.cross(weaker(hit, weakened, up), self.line, share, &there);
            }
        }
        for gun in volley.guns {
            // Charges in the time it is shut.
            let early = (shut / charge(*gun)).floor();
            match gun.spec().action {
                // What hangs outside comes down past every layer.
                GunAction::Pulse { shots: each, hit } if waits_outside(gun.spec().knack) => {
                    let shot = shot(hit, gun.spec().knack, shows.joined, true);
                    pace.land(&shot, there.hits * f64::from(each) * early, &there);
                }
                // A spike goes in while it is shut as well, for half, but for
                // the last one, which waits until it opens.
                GunAction::Spike { hit } => {
                    pace.stick(hit, times(*gun), (early - 1.0).max(0.0), &there);
                }
                GunAction::Pulse { .. }
                | GunAction::Scatter { .. }
                | GunAction::Cutter { .. }
                | GunAction::Jammer { .. }
                | GunAction::Brood { .. } => {}
            }
        }
        pace.over(match has_shell {
            true => shut + sound + open,
            false => slowest,
        })
    }

    /// Its layers, with what the jammers keep out of its shields.
    fn layers(&self, volley: &Volley, slowest: f64) -> f64 {
        let jammed: f64 = volley
            .guns
            .iter()
            .map(|gun| match gun.spec().action {
                GunAction::Jammer { power, lasts } => {
                    f64::from(power.0) * (f64::from(lasts.0) / slowest).min(1.0)
                }
                GunAction::Pulse { .. }
                | GunAction::Spike { .. }
                | GunAction::Cutter { .. }
                | GunAction::Scatter { .. }
                | GunAction::Brood { .. } => 0.0,
            })
            .sum();
        let power = f64::from(self.foe.systems.shields.0) - jammed;
        (power / A_LAYER).max(0.0).ceil()
    }

    /// What each long fight of so many takes of the ship if the foe keeps all its
    /// fire, as a share of what it has: hull, crew and levels.
    fn wear(&self, bends: &Bends, engines: f64, long: f64) -> f64 {
        let theirs = parts_do(self.foe.parts);
        let systems = self.ship.systems;
        let hull = f64::from(self.hull.hull.0);
        let crew = f64::from(self.hull.crew_limit);
        let levels = [
            systems.guns,
            systems.shields,
            systems.engines,
            systems.scanner,
            systems.medbay,
        ];
        let levels: f64 = levels.iter().map(|level| f64::from(level.0)).sum();
        let hits = 1.0 - (DODGE * engines).min(DODGE_MOST);
        let up = (f64::from(systems.shields.0) / A_LAYER).ceil();
        let faster = 1.0 + theirs.faster_guns / 100.0;
        let beats = A_FIGHT * burns(self.foe.rhythm) * faster;
        let volleys = |gun: &GunId| beats / f64::from(gun.spec().charge.0);
        let men = |hit: Hit| f64::from(hit.crew.0) / 100.0 / crew / 2.0;
        let rest = |hit: Hit| {
            f64::from(hit.hull.0) / hull
                + f64::from(hit.room.0) / levels
                + f64::from(hit.leaves_static.0) / 100.0 * STATIC
        };
        let past_layers = |hit: Hit| match bends.shields_crew {
            true => rest(hit),
            false => rest(hit) + men(hit),
        };
        // Of what a layer stops: how many, and what they would do.
        let (mut shots, mut harm) = (0.0, 0.0);
        let mut wear = 0.0;
        for gun in self.foe.guns {
            match gun.spec().action {
                GunAction::Pulse { shots: each, hit } | GunAction::Scatter { shots: each, hit } => {
                    let all = volleys(gun) * f64::from(each) * hits;
                    shots += all;
                    harm += all * (rest(hit) + men(hit));
                }
                GunAction::Spike { hit } => wear += volleys(gun) * hits * past_layers(hit),
                GunAction::Cutter { hit, weakened } => {
                    let hit = weaker(hit, u32::from(weakened.0), up / 2.0);
                    let crossed = match bends.stops_lines {
                        true => 1.0,
                        false => self.own_line,
                    };
                    wear += volleys(gun) * past_layers(hit) * crossed;
                }
                GunAction::Jammer { .. } | GunAction::Brood { .. } => {}
            }
        }
        if shots > 0.0 {
            // The spare layers are there once, however long it takes.
            let past = shots * bare(up, shots) - bends.spare_layers / long;
            wear += harm * past.max(0.0) / shots;
        }
        wear.max(LEAST_WEAR)
    }
}

impl Pace {
    /// A shot comes down, so often.
    fn land(&mut self, shot: &Shot, often: f64, there: &Landing) {
        let wound = match shot.is_aimed {
            true => there.wound,
            false => 1.0,
        };
        self.hull += shot.hull * there.double * wound * often;
        self.noise += shot.leaves_static * often;
        match shot.is_aimed && there.is_aimed {
            true => self.aimed += shot.breaks * often,
            false => self.around += shot.breaks * often / there.rooms,
        }
    }

    /// A line goes through it, so often. Nothing gets out of its way.
    fn cross(&mut self, hit: Hit, line: f64, often: f64, there: &Landing) {
        let crossed = match there.is_aimed {
            true => line,
            false => BLIND_LINE,
        };
        let breaks = f64::from(hit.room.0) * often;
        let hull = f64::from(hit.hull.0) * often;
        self.hull += hull * there.double * (crossed + there.wound - 1.0);
        self.around += breaks * crossed / there.rooms;
        if there.is_aimed {
            self.aimed += breaks;
        }
    }

    /// Spikes, so many when it is not shut and so many when it is.
    fn stick(&mut self, hit: Hit, open: f64, shut: f64, there: &Landing) {
        let fired = open + shut;
        let hull = f64::from(hit.hull.0) * there.hits * there.wound;
        self.hull += hull * (open * there.double + shut / 2.0);
        self.spikes += fired;
        self.noise += f64::from(hit.leaves_static.0) / 100.0 * there.hits * fired;
        let breaks = f64::from(hit.room.0) * there.hits * fired;
        match there.is_aimed {
            true => self.aimed += breaks,
            false => self.around += breaks / there.rooms,
        }
    }

    /// All of it for each of so many beats.
    fn over(self, beats: f64) -> Pace {
        Pace {
            hull: self.hull / beats,
            spikes: self.spikes / beats,
            aimed: self.aimed / beats,
            around: self.around / beats,
            noise: self.noise / beats,
        }
    }
}

/// What holds for a share of the time, and what for the rest of it.
fn mixed(share: f64, one: f64, rest: f64) -> f64 {
    one * share + rest * (1.0 - share)
}

/// How often a shot finds none of so many layers up, with so many shots in a long
/// fight. Layers come back one by one and shots come by luck, so a few get past
/// even where more layers come back than are shot away.
fn bare(layers: f64, shots: f64) -> f64 {
    let back = A_FIGHT / LAYER_BACK / shots;
    let each = (0..=layers as i32).map(|up| back.powi(up));
    1.0 / each.sum::<f64>()
}

/// How long so much takes at a pace: for ever at none.
fn beats_for(all: f64, pace: f64) -> f64 {
    match pace > 0.0 {
        true => all / pace,
        false => f64::INFINITY,
    }
}

fn shot(hit: Hit, knack: Knack, joined: usize, is_aimed: bool) -> Shot {
    let (burnt, rooms) = match knack {
        Knack::BurnsHull(own) => (own.0, 1),
        Knack::GoesNextDoor => (0, 1 + joined),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. } => (0, 1),
    };
    Shot {
        hull: f64::from(hit.hull.0.saturating_sub(burnt)),
        breaks: f64::from(hit.room.0) * rooms as f64,
        leaves_static: f64::from(hit.leaves_static.0) / 100.0,
        is_aimed,
    }
}

/// A line through so many layers, each of which takes a share off all it does.
/// What is left is counted in whole points, so a thin one comes to nothing.
fn weaker(hit: Hit, weakened: u32, layers: f64) -> Hit {
    let left = (100.0 - f64::from(weakened) * layers).max(0.0) as u32;
    let part = |whole: u32| whole * left / 100;
    Hit {
        hull: HullPoints(part(u32::from(hit.hull.0)) as u16),
        room: Level(part(u32::from(hit.room.0)) as u8),
        crew: Health(part(u32::from(hit.crew.0)) as u8),
        leaves_static: Percent(part(u32::from(hit.leaves_static.0)) as u8),
    }
}

pub(super) fn waits_outside(knack: Knack) -> bool {
    match knack {
        Knack::WaitsOutside => true,
        Knack::Plain
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => false,
    }
}

/// Charges a gun lets go of at once, of those it had the time for.
fn saved_up(knack: Knack, charges: f64) -> u32 {
    match knack {
        Knack::SavesUp { most } => (charges as u32).clamp(1, u32::from(most)),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => 1,
    }
}

/// The foe's own shot that comes back with one, if it has any that turn.
fn sent_back(knack: Knack, foe: Shows) -> Option<Shot> {
    match knack {
        Knack::TurnsBack => foe.heaviest.map(|hull| Shot {
            hull: f64::from(hull.0),
            breaks: 0.0,
            leaves_static: 0.0,
            is_aimed: true,
        }),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => None,
    }
}

/// How much of the time a foe's guns charge, where pouring counts double.
fn burns(rhythm: &[Phase]) -> f64 {
    let all: u32 = rhythm.iter().map(|phase| phase.lasts.0).sum();
    let fired: u32 = rhythm
        .iter()
        .map(|phase| match phase.fire {
            Fire::Holds => 0,
            Fire::Fires => phase.lasts.0,
            Fire::Pours => 2 * phase.lasts.0,
        })
        .sum();
    match all {
        0 => 1.0,
        _ => f64::from(fired) / f64::from(all),
    }
}

/// How much of the time a foe holds its fire.
fn holds(rhythm: &[Phase]) -> f64 {
    let all: u32 = rhythm.iter().map(|phase| phase.lasts.0).sum();
    let held = rhythm.iter().filter(|phase| match phase.fire {
        Fire::Holds => true,
        Fire::Fires | Fire::Pours => false,
    });
    let held: u32 = held.map(|phase| phase.lasts.0).sum();
    match all {
        0 => 0.0,
        _ => f64::from(held) / f64::from(all),
    }
}

/// Two of a kind do not add up.
fn parts_do(parts: &[PartId]) -> Bends {
    let mut bends = Bends {
        sees: false,
        spare_layers: 0.0,
        faster_guns: 0.0,
        shields_crew: false,
        stops_lines: false,
        slower_static: 0.0,
        faster_repair: 0.0,
    };
    for part in parts {
        match part.spec().effect {
            PartEffect::FreeScanner(_) => bends.sees = true,
            PartEffect::SpareLayers(layers) => bends.spare_layers = f64::from(layers.0),
            PartEffect::FasterGuns(share) => bends.faster_guns = f64::from(share.0),
            PartEffect::LayersForCrew => bends.shields_crew = true,
            PartEffect::StopsLines => bends.stops_lines = true,
            PartEffect::SlowerStatic(share) => bends.slower_static = f64::from(share.0) / 100.0,
            PartEffect::FasterRepair(share) => bends.faster_repair = f64::from(share.0) / 100.0,
            PartEffect::HalvesCondition
            | PartEffect::FasterDrive(_)
            | PartEffect::KeepsStaticOut(_)
            | PartEffect::GunsKeepCharge
            | PartEffect::EnginesAtOnce
            | PartEffect::StaticPowers(_)
            | PartEffect::ChokesBoarders(_)
            | PartEffect::Key
            | PartEffect::CarriesWrecks
            | PartEffect::MoreSalvage(_)
            | PartEffect::SlipsPast(_)
            | PartEffect::BiggerTank(_) => {}
        }
    }
    bends
}

/// The most rooms that a line from the middle of one to the middle of another
/// crosses.
pub(super) fn longest_line(body: &Blueprint) -> usize {
    let rooms = body.rooms;
    rooms
        .iter()
        .enumerate()
        .flat_map(|(place, from)| {
            rooms[place + 1..].iter().map(|to| {
                let line = line(from.floor, to.floor);
                let is_crossed = |floor: Area| line.iter().any(|tile| floor.contains(*tile));
                rooms.iter().filter(|room| is_crossed(room.floor)).count()
            })
        })
        .max()
        .unwrap_or(1)
}

fn line(from: Area, to: Area) -> Vec<Tile> {
    let middle = |floor: Area| {
        (
            i32::from(floor.x + (floor.columns - 1) / 2),
            i32::from(floor.y + (floor.rows - 1) / 2),
        )
    };
    let ((x, y), (to_x, to_y)) = (middle(from), middle(to));
    let steps = (to_x - x).abs().max((to_y - y).abs()).max(1);
    // To the nearest tile.
    let on = |from: i32, to: i32, step: i32| {
        ((2 * (from * steps + (to - from) * step) + steps) / (2 * steps)) as u8
    };
    (0..=steps)
        .map(|step| Tile {
            x: on(x, to_x, step),
            y: on(y, to_y, step),
        })
        .collect()
}
