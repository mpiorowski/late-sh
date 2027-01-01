//! The atlas' world: a grid of sectors, and what waits in each of them. A
//! pure function of the world's seed and a position, so nothing here is
//! stored, every session and every pod reads the same sky, and a sector is
//! the same before and after anybody has been there. What the players have
//! found is not world state (`expedition::Chart`).
//!
//! One distance everywhere ([`Coord::distance`]): the straight line between
//! two sectors, rounded to whole sectors. All eight neighbours of a sector
//! are one away, and the wall is a circle.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::content::signal::VoiceId;
use super::content::stations::{Ground, StationId};
use super::site::{Rarity, SiteKind};
use super::unit::Percent;

/// Sectors across the map.
pub const WIDTH: u8 = 64;
/// Sectors down the map.
pub const HEIGHT: u8 = 32;

/// Where every ship starts, on every world: the middle of the map.
pub const HOME: Coord = Coord {
    x: WIDTH / 2,
    y: HEIGHT / 2,
};

/// The wall: a sector farther than this from home is deep.
pub const WALL_RADIUS: Distance = Distance(14);

/// The lit neighbours from which a forecast is never wrong.
pub const FORECAST_EXACT_AT: u8 = 3;

/// How often, in a hundred, a forecast is right with no lit neighbour, with
/// one, and with two.
const FORECAST_ODDS: [u64; FORECAST_EXACT_AT as usize] = [50, 70, 85];

/// How far from home the source is: a narrow ring, so no house has a much
/// longer way to go than another. And this far from the edge of the map, so
/// there is sky all around it to read the signal from.
const SOURCE_FROM_HOME: RangeInclusive<Distance> = Distance(23)..=Distance(24);
const SOURCE_FROM_EDGE: u8 = 3;

/// The doorstep: this near to home there is never a storm, and what lives
/// here is what a first ship can learn on (`voyage::encounter::locals`).
pub const DOORSTEP: Distance = Distance(2);

/// The shallows, past the doorstep: what lives here is less drowsy,
/// and there may be storms. Past them the dark is what it is.
pub const SHALLOWS: Distance = Distance(4);

/// Where the stations of a world stand. From the source inward: once the
/// answers have their places ([`seat_answers`]), in this order there is always
/// a kind left for each of the others, whichever were picked before it.
const STANDS: [Ground; 7] = [
    Ground::NearSource,
    Ground::Deep,
    Ground::Deep,
    Ground::Deep,
    Ground::BeforeWall,
    Ground::BeforeWall,
    Ground::Shallows,
];
/// The nearest two of them are, so the way from one to the next is a trip.
const STATION_SPACING: Distance = Distance(6);
/// How far the one near the source is from it: never beside it.
const NEAR_SOURCE: RangeInclusive<Distance> = Distance(2)..=Distance(4);
/// The farthest from home the ones in the deep are: nearer than the source,
/// whichever way they lie.
const DEEP_STATIONS_TO: Distance = Distance(22);

/// Signal lost per sector away from the source.
const SIGNAL_PER_SECTOR: f64 = 2.0;
/// Noise, per sector from the source: wide out here, next to nothing close
/// in. The sky bends a whole region's readings together by up to
/// [`SIGNAL_BEND`] ([`World::bend`]), so a house cannot average it away, and
/// each site is off on its own by up to [`SIGNAL_GRAIN`]. Readings from this
/// side of the wall say which way to go; only going there says where.
const SIGNAL_BEND: f64 = 1.4;
const SIGNAL_GRAIN: f64 = 0.6;
/// Sectors between the points the bend is drawn at: about as wide as the
/// near map.
const BEND_CELL: u8 = 32;

/// Empty sectors in a hundred, and the distance from home inside which
/// there are none: a first trip never comes home with nothing to name.
const EMPTY_ODDS: u64 = 10;
const NEVER_EMPTY_WITHIN: Distance = Distance(3);

/// A hidden site is drawn as if it lay this much farther from home: the
/// scanner finds the better places.
const HIDDEN_BONUS: u64 = 16;

/// Which world this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorldSeed(pub u64);

/// Whole sectors, as [`Coord::distance`] counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Distance(pub u8);

/// A sector's position, always on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "(u8, u8)", into = "(u8, u8)")]
pub struct Coord {
    x: u8,
    y: u8,
}

impl TryFrom<(u8, u8)> for Coord {
    type Error = &'static str;

    fn try_from((x, y): (u8, u8)) -> Result<Coord, &'static str> {
        Coord::new(i32::from(x), i32::from(y)).ok_or("an atlas sector is off the map")
    }
}

impl From<Coord> for (u8, u8) {
    fn from(at: Coord) -> (u8, u8) {
        (at.x, at.y)
    }
}

impl Coord {
    /// The sector at column `x` and row `y`, both from the top left; `None`
    /// off the map.
    pub fn new(x: i32, y: i32) -> Option<Coord> {
        match (u8::try_from(x), u8::try_from(y)) {
            (Ok(x), Ok(y)) if x < WIDTH && y < HEIGHT => Some(Coord { x, y }),
            (Ok(_), Ok(_)) | (Err(_), _) | (_, Err(_)) => None,
        }
    }

    /// Every sector, a row at a time from the top left.
    pub fn all() -> impl Iterator<Item = Coord> {
        (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| Coord { x, y }))
    }

    pub fn x(self) -> u8 {
        self.x
    }

    pub fn y(self) -> u8 {
        self.y
    }

    /// The straight line to `other`, to the nearest whole sector.
    pub fn distance(self, other: Coord) -> Distance {
        let dx = u32::from(self.x.abs_diff(other.x));
        let dy = u32::from(self.y.abs_diff(other.y));
        // The rounded root in whole numbers: floor(sqrt(n) + 1/2).
        Distance((4 * (dx * dx + dy * dy)).isqrt().div_ceil(2) as u8)
    }

    /// The sectors that touch this one: eight, fewer at the edge.
    pub fn neighbours(self) -> impl Iterator<Item = Coord> {
        (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
            .filter(|step| *step != (0, 0))
            .filter_map(move |(dx, dy)| Coord::new(i32::from(self.x) + dx, i32::from(self.y) + dy))
    }

    /// Beyond the wall.
    pub fn is_deep(self) -> bool {
        self.distance(HOME) > WALL_RADIUS
    }

    /// The sector's place in [`Coord::all`].
    pub(super) fn index(self) -> usize {
        usize::from(self.y) * usize::from(WIDTH) + usize::from(self.x)
    }
}

/// What the way into a dark sector costs a ship, mildest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Danger {
    Quiet,
    Rough,
    Storm,
}

impl Danger {
    pub fn label(self) -> &'static str {
        match self {
            Danger::Quiet => "quiet",
            Danger::Rough => "rough",
            Danger::Storm => "storm",
        }
    }
}

/// How much there is to pick up in a sector, poorest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Richness {
    Barren,
    Thin,
    Fair,
    Rich,
}

impl Richness {
    pub fn label(self) -> &'static str {
        match self {
            Richness::Barren => "barren",
            Richness::Thin => "thin",
            Richness::Fair => "fair",
            Richness::Rich => "rich",
        }
    }
}

/// How loud the source is from a site, 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Signal(u8);

impl Signal {
    /// What only the source itself reads.
    const SOURCE: Signal = Signal(100);

    pub fn get(self) -> u8 {
        self.0
    }

    /// Whether the site it was read on is the source: nowhere else is it
    /// this loud.
    pub fn is_source(self) -> bool {
        self == Signal::SOURCE
    }
}

/// Which of a sector's sites: the main one, which the first ship there
/// finds, or one a scanner has to turn up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SiteSlot {
    Main,
    Hidden(HiddenSlot),
}

/// Which of the two sites a scanner can turn up, in the order it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HiddenSlot {
    One,
    Two,
}

impl SiteSlot {
    /// The slot as a stored number: 0 for the main site, then 1 and 2.
    pub fn number(self) -> u8 {
        match self {
            SiteSlot::Main => 0,
            SiteSlot::Hidden(HiddenSlot::One) => 1,
            SiteSlot::Hidden(HiddenSlot::Two) => 2,
        }
    }

    pub fn from_number(number: u8) -> Option<SiteSlot> {
        match number {
            0 => Some(SiteSlot::Main),
            1 => Some(SiteSlot::Hidden(HiddenSlot::One)),
            2 => Some(SiteSlot::Hidden(HiddenSlot::Two)),
            _ => None,
        }
    }
}

/// A place to find.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub kind: SiteKind,
    /// What its picture and its name are drawn from.
    pub seed: u64,
    pub signal: Signal,
}

impl Site {
    /// A name for the finder to take or type over: letters, spaces, and
    /// digits, at most [`SUGGESTED_NAME_MAX`] characters.
    pub fn suggested_name(self) -> String {
        let mut dice = Dice::new(self.seed, Stream::Name);
        let word = word(&mut dice);
        match dice.below(3) {
            0 => word,
            1 => format!("{word} {}", dice.pick(&PLACES)),
            _ => format!("{word} {}", 2 + dice.below(98)),
        }
    }
}

/// The longest name [`Site::suggested_name`] gives.
pub const SUGGESTED_NAME_MAX: usize = 22;

/// The sounds a name starts its syllables with. Short of a few on purpose:
/// what they spelled together was not something to put on a map.
const ONSETS: [&str; 18] = [
    "b", "br", "c", "cr", "d", "dr", "f", "h", "l", "m", "n", "r", "s", "st", "t", "th", "v", "y",
];
const VOWELS: [&str; 10] = ["a", "e", "i", "o", "u", "a", "e", "o", "ae", "ia"];
const CODAS: [&str; 12] = [
    "", "n", "r", "s", "l", "x", "th", "nd", "rn", "sk", "m", "ra",
];
const PLACES: [&str; 12] = [
    "Reach", "Hollow", "Drift", "Rest", "Gate", "Landing", "Light", "Shoal", "Deep", "Lantern",
    "Harbor", "Edge",
];

/// Two or three syllables and an ending, with a capital.
fn word(dice: &mut Dice) -> String {
    let mut word = String::new();
    for _ in 0..2 + dice.below(5) / 4 {
        word.push_str(dice.pick(&ONSETS));
        word.push_str(dice.pick(&VOWELS));
    }
    word.push_str(dice.pick(&CODAS));
    word[..1].make_ascii_uppercase();
    word
}

/// One sector, as it truly is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sector {
    pub danger: Danger,
    pub richness: Richness,
    sites: Sites,
}

/// The sites a sector can have: never a hidden one without a main one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sites {
    Empty,
    One(Site),
    Two(Site, Site),
    Three(Site, Site, Site),
}

impl Sector {
    pub fn site(&self, slot: SiteSlot) -> Option<Site> {
        match (self.sites, slot) {
            (Sites::Empty, SiteSlot::Main | SiteSlot::Hidden(_))
            | (Sites::One(_), SiteSlot::Hidden(_))
            | (Sites::Two(..), SiteSlot::Hidden(HiddenSlot::Two)) => None,
            (Sites::One(site) | Sites::Two(site, _) | Sites::Three(site, _, _), SiteSlot::Main)
            | (Sites::Two(_, site) | Sites::Three(_, site, _), SiteSlot::Hidden(HiddenSlot::One))
            | (Sites::Three(_, _, site), SiteSlot::Hidden(HiddenSlot::Two)) => Some(site),
        }
    }
}

/// A station and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Station {
    pub kind: StationId,
    pub at: Coord,
}

/// One world: its seed, and where that hides the source and the stations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct World {
    seed: WorldSeed,
    source: Coord,
    stations: [Station; STANDS.len()],
}

impl World {
    pub fn new(seed: WorldSeed) -> World {
        let hiding: Vec<Coord> = Coord::all()
            .filter(|at| {
                SOURCE_FROM_HOME.contains(&at.distance(HOME))
                    && (SOURCE_FROM_EDGE..WIDTH - SOURCE_FROM_EDGE).contains(&at.x)
                    && (SOURCE_FROM_EDGE..HEIGHT - SOURCE_FROM_EDGE).contains(&at.y)
            })
            .collect();
        let source = *Dice::new(seed.0, Stream::Source).pick(&hiding);
        World {
            seed,
            source,
            stations: hide_stations(seed, source),
        }
    }

    /// Every station, found or not. For the rules alone, like
    /// [`World::is_source`]: a player learns of one by `voyage::station` and
    /// `voyage::rumour`.
    pub(super) fn stations(&self) -> &[Station] {
        &self.stations
    }

    /// The station whose sector `at` is.
    pub(super) fn station(&self, at: Coord) -> Option<StationId> {
        let here = self.stations.iter().find(|station| station.at == at);
        here.map(|station| station.kind)
    }

    /// Luck that is the world's own: the same roll for whoever asks.
    pub(super) fn dice(&self, stream: Stream) -> Dice {
        Dice::new(self.seed.0, stream)
    }

    /// Whether the source is at `at`. For the rules alone: a player learns
    /// it by going there.
    pub(super) fn is_source(&self, at: Coord) -> bool {
        at == self.source
    }

    /// What is truly at `at`. Home is an empty, quiet sector. For the
    /// service and for sectors already lit: a dark one is shown by its
    /// [`World::forecast`] alone.
    pub fn sector(&self, at: Coord) -> Sector {
        if at == HOME {
            return Sector {
                danger: Danger::Quiet,
                richness: Richness::Barren,
                sites: Sites::Empty,
            };
        }
        let mut dice = Dice::new(self.seed.0, Stream::Sector(at));
        let out = u64::from(at.distance(HOME).0);
        let danger = match danger(&mut dice, out) {
            Danger::Storm if at.distance(HOME) <= DOORSTEP => Danger::Rough,
            danger => danger,
        };
        let richness = match dice.below(100) {
            0..10 => Richness::Barren,
            10..45 => Richness::Thin,
            45..82 => Richness::Fair,
            _ => Richness::Rich,
        };
        let empty = dice.below(100) < EMPTY_ODDS && at.distance(HOME) > NEVER_EMPTY_WITHIN;
        let hidden = dice.below(100);
        let seeds = [dice.next(), dice.next(), dice.next()];
        if at == self.source {
            return Sector {
                danger: Danger::Storm,
                richness: Richness::Rich,
                sites: Sites::One(Site {
                    kind: SiteKind::Anomaly,
                    seed: seeds[0],
                    signal: Signal::SOURCE,
                }),
            };
        }
        let station = self.station(at);
        let main = match station {
            Some(kind) => Site {
                kind: SiteKind::Station(kind),
                ..self.site(at, seeds[0], out)
            },
            None => self.site(at, seeds[0], out),
        };
        let one = self.site(at, seeds[1], out + HIDDEN_BONUS);
        let two = self.site(at, seeds[2], out + HIDDEN_BONUS);
        let sites = match (empty && station.is_none(), hidden) {
            (true, _) => Sites::Empty,
            (false, 0..55) => Sites::One(main),
            (false, 55..88) => Sites::Two(main, one),
            (false, _) => Sites::Three(main, one, two),
        };
        Sector {
            danger,
            richness,
            sites,
        }
    }

    /// The danger a player is shown for a dark sector with `lit_neighbours`
    /// lit around it. It can be a step out, never two (a storm is never
    /// called quiet), it is right more often the more neighbours are lit,
    /// and from [`FORECAST_EXACT_AT`] it is right. Once right it stays
    /// right as more neighbours light up.
    pub fn forecast(&self, at: Coord, lit_neighbours: u8) -> Danger {
        let truth = self.sector(at).danger;
        let mut dice = Dice::new(self.seed.0, Stream::Forecast(at));
        let right = match FORECAST_ODDS.get(usize::from(lit_neighbours)) {
            Some(odds) => dice.below(100) < *odds,
            None => true,
        };
        match (right, truth) {
            (true, truth) => truth,
            (false, Danger::Quiet | Danger::Storm) => Danger::Rough,
            (false, Danger::Rough) => match dice.below(2) {
                0 => Danger::Quiet,
                _ => Danger::Storm,
            },
        }
    }

    /// How the sky bends the signal at `at`, from -1 to 1: drawn at the
    /// corners of a coarse grid and smooth between them, so sectors near
    /// each other are bent alike.
    fn bend(&self, at: Coord) -> f64 {
        let (left, right, across) = between(at.x);
        let (top, bottom, down) = between(at.y);
        let corner = |x, y| Dice::new(self.seed.0, Stream::Bend { x, y }).swing();
        let row = |y| corner(left, y) * (1.0 - across) + corner(right, y) * across;
        row(top) * (1.0 - down) + row(bottom) * down
    }

    /// The site `seed` makes at `at`, `out` sectors from home for its
    /// rarity.
    fn site(&self, at: Coord, seed: u64, out: u64) -> Site {
        let mut dice = Dice::new(seed, Stream::Site);
        let rarity = rarity(&mut dice, out);
        let kinds = SiteKind::WILD.map(|kind| (kind.rarity() == rarity).then_some(kind));
        let kinds: Vec<SiteKind> = kinds.into_iter().flatten().collect();
        let kind = *dice.pick(&kinds);
        let away = f64::from(at.distance(self.source).0);
        let noise = SIGNAL_BEND * self.bend(at) + SIGNAL_GRAIN * dice.swing();
        let signal = 100.0 + away * (noise - SIGNAL_PER_SECTOR);
        Site {
            kind,
            seed,
            // Only the source itself reads 100.
            signal: Signal(signal.round().clamp(0.0, 99.0) as u8),
        }
    }
}

/// Which stations a world has and where: no kind twice, none near another.
/// Three of them answer a voice of the Old Signal ([`seat_answers`]) and four
/// answer none. Every world has every voice.
fn hide_stations(seed: WorldSeed, source: Coord) -> [Station; STANDS.len()] {
    let answers = seat_answers(seed);
    let mut dice = Dice::new(seed.0, Stream::Stations);
    let mut hidden: Vec<Station> = Vec::new();
    STANDS.map(|ground| {
        let kinds: Vec<StationId> = match answers[hidden.len()] {
            Some(kind) => vec![kind],
            None => StationId::ALL
                .into_iter()
                .filter(|kind| kind.spec().answers.is_none())
                .filter(|kind| kind.spec().stands.contains(&ground))
                .filter(|kind| hidden.iter().all(|one| one.kind != *kind))
                .collect(),
        };
        let sectors: Vec<Coord> = Coord::all()
            .filter(|at| ground_at(source, *at) == Some(ground))
            .filter(|at| {
                let mut others = hidden.iter();
                others.all(|one| one.at.distance(*at) >= STATION_SPACING)
            })
            .collect();
        let station = Station {
            kind: *dice.pick(&kinds),
            at: *dice.pick(&sectors),
        };
        hidden.push(station);
        station
    })
}

/// The kinds that answer a voice, each on one of [`STANDS`] it may stand on,
/// and `None` where another kind goes. One voice has no answer, each of the
/// four as likely. Of all the ways to seat the three others one is drawn, and
/// none that has them all past the wall: a house is to have one in reach
/// before it goes there.
fn seat_answers(seed: WorldSeed) -> [Option<StationId>; STANDS.len()] {
    let mut dice = Dice::new(seed.0, Stream::Answers);
    let unanswered = *dice.pick(&VoiceId::ALL);
    let answers = StationId::ALL
        .into_iter()
        .filter(|kind| match kind.spec().answers {
            Some(voice) => voice != unanswered,
            None => false,
        });
    let mut seatings: Vec<[Option<StationId>; STANDS.len()]> = vec![[None; STANDS.len()]];
    for kind in answers {
        seatings = seatings
            .into_iter()
            .flat_map(|seated| {
                let may_stand = move |stand: &usize| {
                    seated[*stand].is_none() && kind.spec().stands.contains(&STANDS[*stand])
                };
                (0..STANDS.len()).filter(may_stand).map(move |stand| {
                    let mut with_it = seated;
                    with_it[stand] = Some(kind);
                    with_it
                })
            })
            .collect();
    }
    seatings.retain(|seated| {
        let mut taken = STANDS.iter().zip(seated).filter(|(_, kind)| kind.is_some());
        taken.any(|(ground, _)| match ground {
            Ground::Shallows | Ground::BeforeWall => true,
            Ground::Deep | Ground::NearSource => false,
        })
    });
    *dice.pick(&seatings)
}

/// Which kind of ground `at` is for a station, if one may stand there.
fn ground_at(source: Coord, at: Coord) -> Option<Ground> {
    let (out, from_source) = (at.distance(HOME), at.distance(source));
    if from_source < *NEAR_SOURCE.start() {
        None
    } else if NEAR_SOURCE.contains(&from_source) {
        Some(Ground::NearSource)
    } else if at.is_deep() {
        (out <= DEEP_STATIONS_TO).then_some(Ground::Deep)
    } else if out > SHALLOWS {
        Some(Ground::BeforeWall)
    } else if out > DOORSTEP {
        Some(Ground::Shallows)
    } else {
        None
    }
}

/// The two points of the bend's grid either side of `along`, and how far
/// from the first to the second it lies, eased so the sky has no creases.
fn between(along: u8) -> (u8, u8, f64) {
    let cell = along / BEND_CELL;
    let part = f64::from(along % BEND_CELL) / f64::from(BEND_CELL);
    (cell, cell + 1, part * part * (3.0 - 2.0 * part))
}

/// The danger `out` sectors from home: worse the farther out.
fn danger(dice: &mut Dice, out: u64) -> Danger {
    let storm = (out * 10).min(200);
    let rough = (120 + out * 15).min(400);
    match dice.below(1000) {
        roll if roll < storm => Danger::Storm,
        roll if roll < storm + rough => Danger::Rough,
        _ => Danger::Quiet,
    }
}

/// How rare a site `out` sectors from home is: rarer the farther out. Over
/// the whole map the main sites come to about 70, 22, 7, and 1 in a hundred.
fn rarity(dice: &mut Dice, out: u64) -> Rarity {
    let singular = 1 + out / 2;
    let rare = 25 + out * 5 / 2;
    let uncommon = 130 + out * 5;
    match dice.below(1000) {
        roll if roll < singular => Rarity::Singular,
        roll if roll < singular + rare => Rarity::Rare,
        roll if roll < singular + rare + uncommon => Rarity::Uncommon,
        _ => Rarity::Common,
    }
}

/// What a run of dice is for: the same seed gives each its own run.
#[derive(Clone, Copy)]
pub(super) enum Stream {
    Source,
    Sector(Coord),
    Forecast(Coord),
    /// A point of the signal's bend ([`World::bend`]).
    Bend {
        x: u8,
        y: u8,
    },
    Site,
    Name,
    /// Everything that falls to luck in one fight (`fight::model::Fight`).
    Fight,
    /// Everything that falls to luck on one hand flown trip
    /// (`voyage::model::Voyage`).
    Voyage,
    /// Everything that falls to luck on one expedition
    /// (`voyage::expedition::land`).
    Errand,
    /// What a sector holds (`voyage::encounter::holds`).
    Holds(Coord),
    /// The shelf of one base on one day (`base::store::stock`), the day
    /// counted from the common era.
    Shelf {
        base: Coord,
        day: u32,
    },
    /// Whether and when the dark moves on one day (`house::siege::due`).
    Siege {
        day: u32,
    },
    /// Which outpost it moves on, and with what.
    Raid,
    /// Where a captain's hunts of one day are and what they are
    /// (`voyage::hunt::today`), the day counted from the common era.
    Hunt {
        day: u32,
        at: Coord,
    },
    /// The names of a captain's first crew (`base::dock::new_captain`).
    Muster,
    /// Which of two sectors as far out the dark is on first on one night
    /// (`house::night::fall`), the day counted from the common era.
    Night {
        day: u32,
        at: Coord,
    },
    /// What came with the dark to a sector it took so many times before
    /// (`voyage::encounter::shade`).
    Shade {
        at: Coord,
        fell: u16,
    },
    /// Which stations there are and where ([`hide_stations`]).
    Stations,
    /// Which voices they answer, and which of them do ([`seat_answers`]).
    Answers,
}

impl Stream {
    fn salt(self) -> u64 {
        match self {
            Stream::Source => 1 << 32,
            Stream::Sector(at) => (2 << 32) | at.index() as u64,
            Stream::Forecast(at) => (3 << 32) | at.index() as u64,
            Stream::Site => 4 << 32,
            Stream::Name => 5 << 32,
            Stream::Fight => 8 << 32,
            Stream::Voyage => 9 << 32,
            Stream::Errand => 10 << 32,
            Stream::Holds(at) => (11 << 32) | at.index() as u64,
            Stream::Siege { day } => (12 << 32) | u64::from(day),
            Stream::Muster => 13 << 32,
            Stream::Raid => 14 << 32,
            Stream::Stations => 15 << 32,
            Stream::Answers => 16 << 32,
            // Eleven bits hold every index.
            Stream::Shelf { base, day } => (1 << 48) | (u64::from(day) << 11) | base.index() as u64,
            Stream::Hunt { day, at } => (2 << 48) | (u64::from(day) << 11) | at.index() as u64,
            Stream::Night { day, at } => (3 << 48) | (u64::from(day) << 11) | at.index() as u64,
            Stream::Shade { at, fell } => (4 << 48) | (u64::from(fell) << 11) | at.index() as u64,
            Stream::Bend { x, y } => (7 << 32) | (u64::from(y) << 8) | u64::from(x),
        }
    }
}

/// SplitMix64, as a stream. Stored with the fight or the trip whose luck it
/// is, so one that is resumed rolls on from where it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Dice(u64);

impl Dice {
    pub(super) fn new(seed: u64, stream: Stream) -> Dice {
        // Two rounds, so seeds and salts next to each other land far apart.
        let salted = Dice(seed).next() ^ stream.salt();
        Dice(Dice(salted).next())
    }

    pub(super) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// Anywhere from -1 to 1.
    fn swing(&mut self) -> f64 {
        self.below(2001) as f64 / 1000.0 - 1.0
    }

    /// Whether something with this many chances in a hundred happens.
    pub(super) fn chance(&mut self, odds: Percent) -> bool {
        self.below(100) < u64::from(odds.0)
    }

    pub(super) fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len() as u64) as usize]
    }
}
