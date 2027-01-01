//! What a find looks like: `draw` turns a kind and a seed into a card-sized
//! picture, the same one every time. Pure: no I/O, no shared RNG, no
//! terminal types.
//!
//! A picture is composed on a canvas of dots, two across and four down to a
//! cell, which makes a dot as tall as it is wide: a round body is round. A
//! dot carries a colour and an amount of light, and a halftone screen picked
//! per picture decides which dots are lit, so shade shows twice, as density
//! and as colour. Lit dots leave as one braille character a cell; stars
//! leave as ASCII. Neither is ever drawn two cells wide (block elements and
//! geometric shapes are East Asian Ambiguous, so none is used).
//!
//! The random numbers and the noise are written out here rather than taken
//! from `rand`, whose generators may change between releases: a find is
//! somebody's, and an upgrade must not redraw it.

use std::f32::consts::{PI, TAU};

use super::content::stations::StationId;
use super::site::SiteKind;

mod station;

/// Cells across, the same as a Dead Channel poster.
pub const WIDTH: usize = 32;
/// Cells down, the same as a Dead Channel poster.
pub const HEIGHT: usize = 12;

/// A foreground colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// One character and its colour. A space is an empty cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub ink: Rgb,
}

/// A finished picture, `WIDTH` by `HEIGHT` cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    cells: [[Cell; WIDTH]; HEIGHT],
}

impl Picture {
    /// The rows, top to bottom.
    pub fn rows(&self) -> &[[Cell; WIDTH]; HEIGHT] {
        &self.cells
    }

    /// The characters alone, one line a row, full width.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        for row in &self.cells {
            out.extend(row.iter().map(|cell| cell.ch));
            out.push('\n');
        }
        out
    }

    /// The picture in ANSI truecolor, one line a row.
    pub fn ansi(&self) -> String {
        let mut out = String::new();
        for row in &self.cells {
            for Cell { ch, ink } in row {
                match ch {
                    ' ' => out.push(' '),
                    ch => out.push_str(&format!("\x1b[38;2;{};{};{}m{ch}", ink.r, ink.g, ink.b)),
                }
            }
            out.push_str("\x1b[0m\n");
        }
        out
    }
}

/// Draws a find. The same kind and seed always give the same picture.
pub fn draw(kind: SiteKind, seed: u64) -> Picture {
    let mut rng = Rng::new(scramble(seed) ^ salt(kind));
    match kind {
        SiteKind::Rock => rock(&mut rng),
        SiteKind::Ice => ice(&mut rng),
        SiteKind::Gas => gas(&mut rng),
        SiteKind::Belt => belt(&mut rng),
        SiteKind::Ocean => ocean(&mut rng),
        SiteKind::Ringed => ringed(&mut rng),
        SiteKind::Storm => storm(&mut rng),
        SiteKind::Twin => twin(&mut rng),
        SiteKind::Garden => garden(&mut rng),
        SiteKind::Wreck => wreck(&mut rng),
        SiteKind::Ruin => ruin(&mut rng),
        SiteKind::Anomaly => anomaly(&mut rng),
        SiteKind::Station(station) => station::draw(&mut rng, station),
    }
    .develop()
}

/// Keeps two kinds drawn from one seed from sharing a sky. Never renumber:
/// it would redraw every find of that kind.
fn salt(kind: SiteKind) -> u64 {
    match kind {
        SiteKind::Rock => 1,
        SiteKind::Ice => 2,
        SiteKind::Gas => 3,
        SiteKind::Belt => 4,
        SiteKind::Ocean => 5,
        SiteKind::Ringed => 6,
        SiteKind::Storm => 7,
        SiteKind::Twin => 8,
        SiteKind::Garden => 9,
        SiteKind::Wreck => 10,
        SiteKind::Ruin => 11,
        SiteKind::Anomaly => 12,
        SiteKind::Station(StationId::SaltHouse) => 13,
        SiteKind::Station(StationId::PawnShop) => 14,
        SiteKind::Station(StationId::CoilWinder) => 15,
        SiteKind::Station(StationId::WheelHouse) => 16,
        SiteKind::Station(StationId::ClockMender) => 17,
        SiteKind::Station(StationId::CountingHouse) => 18,
        SiteKind::Station(StationId::LockSmith) => 19,
        SiteKind::Station(StationId::DoorYard) => 20,
        SiteKind::Station(StationId::LeadWard) => 21,
        SiteKind::Station(StationId::LetterOffice) => 22,
        SiteKind::Station(StationId::BoneYard) => 23,
        SiteKind::Station(StationId::BoilerRoom) => 24,
    }
}

// Chance and noise

/// SplitMix64.
struct Rng(u64);

fn scramble(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self(scramble(seed))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        scramble(self.0)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    /// A whole number from `low` to `high`, both included.
    fn whole(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u64) as i32
    }

    fn chance(&mut self, odds: f32) -> bool {
        self.unit() < odds
    }

    fn sign(&mut self) -> f32 {
        match self.chance(0.5) {
            true => 1.0,
            false => -1.0,
        }
    }

    fn pick<T: Copy>(&mut self, options: &[T]) -> T {
        options[(self.next() % options.len() as u64) as usize]
    }

    /// A direction, uniform over the sphere.
    fn direction(&mut self) -> V3 {
        let z = self.range(-1.0, 1.0);
        let turn = self.range(0.0, TAU);
        let flat = (1.0 - z * z).sqrt();
        [flat * turn.cos(), flat * turn.sin(), z]
    }

    fn noise(&mut self) -> Noise {
        Noise(self.next())
    }
}

/// A field of smooth values in 0..1.
#[derive(Clone, Copy)]
struct Noise(u64);

impl Noise {
    fn corner(self, x: i32, y: i32, z: i32) -> f32 {
        let key = (x as u32 as u64).wrapping_mul(0x9E37_79B1)
            ^ (y as u32 as u64).wrapping_mul(0x85EB_CA77_C2B2)
            ^ (z as u32 as u64).wrapping_mul(0x27D4_EB2F_1656_67C5);
        (scramble(self.0 ^ key) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn at(self, p: V3) -> f32 {
        let cell = p.map(f32::floor);
        let ease = |i: usize| {
            let t = p[i] - cell[i];
            t * t * (3.0 - 2.0 * t)
        };
        let (tx, ty, tz) = (ease(0), ease(1), ease(2));
        let [x, y, z] = cell.map(|v| v as i32);
        let edge = |dy: i32, dz: i32| {
            mix(
                self.corner(x, y + dy, z + dz),
                self.corner(x + 1, y + dy, z + dz),
                tx,
            )
        };
        mix(
            mix(edge(0, 0), edge(1, 0), ty),
            mix(edge(0, 1), edge(1, 1), ty),
            tz,
        )
    }

    /// Three octaves, stretched so the ends of the range are reached.
    fn rough(self, p: V3) -> f32 {
        let sum = self.at(p) * 0.55
            + self.at(scale(p, 2.1)) * 0.29
            + self.at(scale(add(p, [7.3, 1.7, 4.1]), 4.3)) * 0.16;
        ((sum - 0.5) * 1.7 + 0.5).clamp(0.0, 1.0)
    }

    fn flat(self, x: f32, y: f32) -> f32 {
        self.at([x, y, 0.5])
    }

    /// Near 1 along thin winding lines, 0 away from them.
    fn vein(self, p: V3, width: f32) -> f32 {
        let off = (self.at(p) * 0.7 + self.at(scale(p, 2.3)) * 0.3 - 0.5).abs();
        (1.0 - off / width).max(0.0)
    }
}

// Vectors and colours. Axes: x right, y down, z toward the viewer.

type V3 = [f32; 3];

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn step(low: f32, high: f32, v: f32) -> f32 {
    let t = ((v - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: V3, k: f32) -> V3 {
    a.map(|v| v * k)
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> V3 {
    scale(a, 1.0 / length(a))
}

/// A turn in space, as the three axes of the turned thing.
#[derive(Clone, Copy)]
struct Spin([V3; 3]);

impl Spin {
    /// The thing's own axis (its y) points along `pole`.
    fn about(pole: V3, turn: f32) -> Self {
        let side = match pole[1].abs() > 0.95 {
            true => [1.0, 0.0, 0.0],
            false => [0.0, 1.0, 0.0],
        };
        let a = unit(cross(side, pole));
        let b = cross(pole, a);
        let (s, c) = turn.sin_cos();
        let x = add(scale(a, c), scale(b, s));
        Self([x, pole, cross(x, pole)])
    }

    /// A pole near upright, leaning by up to `lean` radians.
    fn leaning(rng: &mut Rng, lean: f32) -> Self {
        let roll = rng.range(-lean, lean);
        let nod = rng.range(-0.45, 0.45);
        let pole = [roll.sin() * nod.cos(), roll.cos() * nod.cos(), nod.sin()];
        Self::about(pole, rng.range(0.0, TAU))
    }

    fn any(rng: &mut Rng) -> Self {
        Self::about(rng.direction(), rng.range(0.0, TAU))
    }

    fn inward(&self, v: V3) -> V3 {
        self.0.map(|axis| dot(axis, v))
    }
}

type Tint = [f32; 3];

fn blend(a: Tint, b: Tint, t: f32) -> Tint {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

/// Hue in degrees, saturation and lightness in 0..1.
fn hsl(hue: f32, saturation: f32, lightness: f32) -> Tint {
    let reach = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue.rem_euclid(360.0) / 30.0) % 12.0;
        lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

const WHITE: Tint = [0.97, 0.98, 1.0];

// The canvas

const DOTS_X: i32 = WIDTH as i32 * 2;
const DOTS_Y: i32 = HEIGHT as i32 * 4;

#[derive(Clone, Copy)]
enum Dot {
    /// Nothing here: a star may show.
    Sky,
    /// Something is here, lit or not: it hides what is behind it.
    Matter {
        tint: Tint,
        light: f32,
        /// How hard the dot pulls its cell's one colour toward its own.
        pull: f32,
    },
    /// A lit dot of haze, its colour already dimmed.
    Glow { tint: Tint },
}

/// The halftone: which dots a given amount of light turns on.
#[derive(Clone, Copy)]
enum Screen {
    /// A regular 4 by 4 grid.
    Even,
    /// An irregular grain.
    Grain,
    /// Engraved lines, one step along x and `1` or `-1` steps along y.
    Hatch(i32),
    /// Engraved lines lying flat.
    Lines,
}

const EVEN: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

impl Screen {
    fn any(rng: &mut Rng) -> Self {
        let lean = rng.pick(&[1, -1]);
        rng.pick(&[
            Screen::Even,
            Screen::Even,
            Screen::Grain,
            Screen::Grain,
            Screen::Hatch(lean),
            Screen::Lines,
        ])
    }

    /// The light a dot needs to turn on.
    fn threshold(self, x: i32, y: i32) -> f32 {
        let even = (EVEN[(y & 3) as usize][(x & 3) as usize] + 0.5) / 16.0;
        let line = |n: i32| [0.0, 0.5, 0.75, 0.25][(n & 3) as usize] + even * 0.25;
        match self {
            Screen::Even => even,
            Screen::Grain => {
                (52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract()
            }
            Screen::Hatch(lean) => line(x + y * lean) * 0.6 + even * 0.4,
            Screen::Lines => line(y) * 0.45 + even * 0.55,
        }
    }
}

struct Canvas {
    dots: Vec<Dot>,
    /// Characters that show where their whole cell is sky.
    marks: [[Option<(char, Tint)>; WIDTH]; HEIGHT],
    screen: Screen,
}

impl Canvas {
    fn new(screen: Screen) -> Self {
        Self {
            dots: vec![Dot::Sky; (DOTS_X * DOTS_Y) as usize],
            marks: [[None; WIDTH]; HEIGHT],
            screen,
        }
    }

    /// Where a dot lives, if it is on the canvas at all.
    fn place(x: i32, y: i32) -> Option<usize> {
        match (0..DOTS_X).contains(&x) && (0..DOTS_Y).contains(&y) {
            true => Some((y * DOTS_X + x) as usize),
            false => None,
        }
    }

    fn put(&mut self, x: i32, y: i32, dot: Dot) {
        if let Some(at) = Self::place(x, y) {
            self.dots[at] = dot;
        }
    }

    fn shade(&mut self, x: i32, y: i32, tint: Tint, light: f32) {
        self.put(
            x,
            y,
            Dot::Matter {
                tint,
                light,
                pull: 1.0,
            },
        );
    }

    /// A small bright thing whose colour wins its cell.
    fn spark(&mut self, x: i32, y: i32, tint: Tint) {
        self.put(
            x,
            y,
            Dot::Matter {
                tint,
                light: 2.0,
                pull: 12.0,
            },
        );
    }

    /// Glow over open sky: lit dots only, so stars still show between them.
    fn haze(&mut self, x: i32, y: i32, tint: Tint, light: f32) {
        let Some(at) = Self::place(x, y) else {
            return;
        };
        match self.dots[at] {
            Dot::Matter { .. } | Dot::Glow { .. } => {}
            Dot::Sky => {
                // Always in grain: thin light on engraved lines reads as rain.
                if light > Screen::Grain.threshold(x, y) {
                    let tint = scale(tint, 0.5 + 0.5 * light.min(1.0));
                    self.dots[at] = Dot::Glow { tint };
                }
            }
        }
    }

    fn mark(&mut self, x: i32, y: i32, ch: char, tint: Tint) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            self.marks[y as usize][x as usize] = Some((ch, tint));
        }
    }

    /// Runs `paint` over every dot, handing it the dot's centre.
    fn each(&mut self, mut paint: impl FnMut(&mut Self, i32, i32, f32, f32)) {
        for y in 0..DOTS_Y {
            for x in 0..DOTS_X {
                paint(self, x, y, x as f32 + 0.5, y as f32 + 0.5);
            }
        }
    }

    fn develop(&self) -> Picture {
        let empty = Cell {
            ch: ' ',
            ink: Rgb { r: 0, g: 0, b: 0 },
        };
        let mut cells = [[empty; WIDTH]; HEIGHT];
        for (row, line) in cells.iter_mut().enumerate() {
            for (column, cell) in line.iter_mut().enumerate() {
                *cell = self.develop_cell(row, column, empty);
            }
        }
        Picture { cells }
    }

    fn develop_cell(&self, row: usize, column: usize, empty: Cell) -> Cell {
        /// Braille's bit for each dot of a cell, by row then column.
        const BITS: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
        let mut lit: Vec<(Tint, f32, f32)> = Vec::with_capacity(8);
        let mut bits = 0;
        let mut open = true;
        for (dy, pair) in BITS.iter().enumerate() {
            for (dx, bit) in pair.iter().enumerate() {
                let (x, y) = (column * 2 + dx, row * 4 + dy);
                match self.dots[y * DOTS_X as usize + x] {
                    Dot::Sky => {}
                    Dot::Glow { tint } => {
                        bits |= bit;
                        lit.push((tint, 1.0, 0.6));
                    }
                    Dot::Matter { tint, light, pull } => {
                        open = false;
                        if light > self.screen.threshold(x as i32, y as i32) {
                            bits |= bit;
                            lit.push((tint, light.min(1.0), pull));
                        }
                    }
                }
            }
        }
        if bits != 0 {
            return Cell {
                ch: char::from_u32(0x2800 + bits).expect("a braille pattern"),
                ink: ink_of(&lit),
            };
        }
        match (open, self.marks[row][column]) {
            (true, Some((ch, tint))) => Cell {
                ch,
                ink: readable(tint),
            },
            (true, None) | (false, _) => empty,
        }
    }
}

/// One colour for a cell of lit dots: the dot colour closest to all the
/// others, so a coast is green or blue and never the mud between.
fn ink_of(lit: &[(Tint, f32, f32)]) -> Rgb {
    let strain = |tint: Tint| -> f32 {
        lit.iter()
            .map(|(other, _, pull)| length(sub(tint, *other)) * pull)
            .sum()
    };
    let mut best = lit[0].0;
    let mut least = strain(best);
    for (tint, _, _) in &lit[1..] {
        let sum = strain(*tint);
        if sum < least {
            least = sum;
            best = *tint;
        }
    }
    let light = lit.iter().map(|(_, light, _)| light).sum::<f32>() / lit.len() as f32;
    readable(scale(best, 0.42 + 0.58 * light))
}

/// Lifts a colour too dark for a dark terminal, keeping its hue.
fn readable(tint: Tint) -> Rgb {
    const FLOOR: f32 = 0.24;
    let luma = 0.3 * tint[0] + 0.59 * tint[1] + 0.11 * tint[2];
    let tint = match luma < FLOOR {
        true => {
            let raised = scale(tint, (FLOOR / luma.max(0.02)).min(1.6));
            let luma = 0.3 * raised[0] + 0.59 * raised[1] + 0.11 * raised[2];
            blend(raised, WHITE, ((FLOOR - luma) / (1.0 - luma)).max(0.0))
        }
        false => tint,
    };
    let [r, g, b] = tint.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    Rgb { r, g, b }
}

// The sky behind

fn star(c: &mut Canvas, rng: &mut Rng, x: i32, y: i32) {
    let tint = rng.pick(&[
        WHITE,
        [0.75, 0.84, 1.0],
        [1.0, 0.88, 0.7],
        [1.0, 0.72, 0.6],
        [0.62, 0.66, 0.74],
        [0.55, 0.6, 0.7],
    ]);
    let ch = rng.pick(&['.', '.', '.', '\'', '\'', '`', ',', '+', '*']);
    c.mark(x, y, ch, tint);
}

fn stars(c: &mut Canvas, rng: &mut Rng, count: i32) {
    for _ in 0..count {
        let (x, y) = (rng.whole(0, 31), rng.whole(0, 11));
        star(c, rng, x, y);
    }
}

#[derive(Clone, Copy)]
enum Sky {
    Bare,
    Scattered,
    Crowded,
    River,
    Cluster,
    Nebula,
    Sun,
}

/// A star field with a character of its own.
fn sky(c: &mut Canvas, rng: &mut Rng) {
    let style = rng.pick(&[
        Sky::Bare,
        Sky::Scattered,
        Sky::Scattered,
        Sky::Crowded,
        Sky::River,
        Sky::Cluster,
        Sky::Nebula,
        Sky::Nebula,
        Sky::Sun,
    ]);
    let (px, py) = (rng.range(4.0, 60.0), rng.range(4.0, 44.0));
    match style {
        Sky::Bare => stars(c, rng, 5),
        Sky::Scattered => {
            let count = rng.whole(12, 24);
            stars(c, rng, count);
        }
        Sky::Crowded => {
            let count = rng.whole(48, 80);
            stars(c, rng, count);
        }
        Sky::River => {
            let (s, co) = rng.range(0.0, PI).sin_cos();
            for _ in 0..90 {
                let along = rng.range(-42.0, 42.0);
                let off = (rng.unit() + rng.unit() + rng.unit() - 1.5) * 9.0;
                let (x, y) = (px + along * co - off * s, py + along * s + off * co);
                star(c, rng, (x / 2.0) as i32, (y / 4.0) as i32);
            }
            stars(c, rng, 6);
        }
        Sky::Cluster => {
            for _ in 0..26 {
                let out = rng.unit() * rng.unit() * 18.0;
                let (s, co) = rng.range(0.0, TAU).sin_cos();
                star(
                    c,
                    rng,
                    ((px + out * co) / 2.0) as i32,
                    ((py + out * s) / 4.0) as i32,
                );
            }
            stars(c, rng, 8);
        }
        Sky::Nebula => {
            let hue = rng.range(0.0, 360.0);
            let near = hsl(hue, 0.55, 0.36);
            let far = hsl(hue + rng.sign() * rng.range(30.0, 80.0), 0.55, 0.36);
            nebula(c, rng, near, far, 0.34);
            stars(c, rng, 12);
        }
        Sky::Sun => {
            let tint = hsl(rng.pick(&[42.0, 200.0, 18.0, 55.0]), 0.9, 0.8);
            sun(c, rng, px, py, tint);
            stars(c, rng, 10);
        }
    }
}

fn nebula(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint, strength: f32) {
    let (shape, hue) = (rng.noise(), rng.noise());
    let stretch = rng.range(0.5, 1.6);
    c.each(|c, x, y, fx, fy| {
        let v = shape.rough([fx / 22.0 * stretch, fy / 16.0, 0.3]);
        let light = step(0.5, 0.95, v) * strength;
        let tint = blend(near, far, step(0.35, 0.65, hue.flat(fx / 18.0, fy / 18.0)));
        c.haze(x, y, tint, light);
    });
}

/// A near star: a small disc, a glow and long spikes.
fn sun(c: &mut Canvas, rng: &mut Rng, px: f32, py: f32, tint: Tint) {
    let r = rng.range(1.2, 3.4);
    let reach = r * rng.range(3.0, 6.0);
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = ((fx - px).abs(), (fy - py).abs());
        let away = (dx * dx + dy * dy).sqrt();
        if away < r {
            c.shade(x, y, tint, 1.0);
        } else if dx.min(dy) < 0.6 && away < reach {
            c.shade(x, y, tint, 1.2 - away / reach);
        } else {
            c.haze(x, y, tint, 0.55 * (1.0 - (away - r) / (r * 1.8)));
        }
    });
}

#[derive(Clone, Copy)]
enum Passing {
    Nothing,
    Comet,
    Pebbles,
}

/// Now and then something crosses the view.
fn passing(c: &mut Canvas, rng: &mut Rng) {
    match rng.pick(&[
        Passing::Nothing,
        Passing::Nothing,
        Passing::Nothing,
        Passing::Nothing,
        Passing::Nothing,
        Passing::Nothing,
        Passing::Nothing,
        Passing::Nothing,
        Passing::Comet,
        Passing::Pebbles,
    ]) {
        Passing::Nothing => {}
        Passing::Comet => {
            let (px, py) = (rng.range(6.0, 58.0), rng.range(4.0, 20.0));
            let turn = rng.range(0.0, TAU);
            let tail = rng.range(14.0, 30.0);
            let tint = hsl(rng.range(170.0, 220.0), 0.6, 0.8);
            comet(c, px, py, turn, tail, tint);
        }
        Passing::Pebbles => {
            let sun = sunlight(rng, 30.0, 80.0);
            let tint = hsl(rng.range(0.0, 60.0), 0.15, 0.6);
            let (px, py) = (rng.range(0.0, 64.0), rng.range(30.0, 48.0));
            for _ in 0..rng.whole(3, 8) {
                let r = rng.range(0.8, 3.0);
                let at = (px + rng.range(-20.0, 20.0), py + rng.range(-6.0, 6.0));
                boulder(c, rng, at, r, sun, tint);
            }
        }
    }
}

fn comet(c: &mut Canvas, px: f32, py: f32, turn: f32, tail: f32, tint: Tint) {
    let (s, co) = turn.sin_cos();
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = (fx - px, fy - py);
        let (along, off) = (dx * co + dy * s, (dy * co - dx * s).abs());
        if dx * dx + dy * dy < 2.4 {
            c.spark(x, y, WHITE);
        } else if (0.0..tail).contains(&along) && off < 0.8 + along * 0.14 {
            c.haze(x, y, tint, 0.85 * (1.0 - along / tail));
        }
    });
}

/// Where the light comes from: `phase` 0 is behind the viewer, 90 is from
/// the side, past that the lit part is a crescent.
fn sunlight(rng: &mut Rng, low: f32, high: f32) -> V3 {
    let turn = rng.range(0.0, TAU);
    light_from(turn, rng.range(low, high))
}

fn light_from(turn: f32, phase: f32) -> V3 {
    let (s, c) = phase.to_radians().sin_cos();
    [turn.cos() * s, turn.sin() * s, c]
}

// Round bodies

/// What the ground is like at one point of a body.
struct Ground {
    tint: Tint,
    albedo: f32,
    /// Light it gives off itself, seen on the night side too.
    glow: f32,
    /// Added to the surface normal: relief.
    bump: V3,
}

impl Ground {
    fn plain(tint: Tint, albedo: f32) -> Self {
        Self {
            tint,
            albedo,
            glow: 0.0,
            bump: [0.0; 3],
        }
    }
}

/// A surface: the ground at a point of the unit sphere, y toward a pole.
type Skin = Box<dyn Fn(V3) -> Ground>;

#[derive(Clone, Copy)]
struct Ball {
    x: f32,
    y: f32,
    r: f32,
}

#[derive(Clone, Copy)]
struct Lamp {
    sun: V3,
    /// Light on the night side.
    dusk: f32,
    /// How far the light reaches round the edge of day.
    soft: f32,
}

impl Lamp {
    fn new(rng: &mut Rng, sun: V3) -> Self {
        Self {
            sun,
            dusk: rng.pick(&[0.0, 0.0, 0.05, 0.09]),
            soft: rng.range(0.08, 0.4),
        }
    }

    fn on(&self, normal: V3) -> f32 {
        let day = step(-self.soft, 0.62, dot(normal, self.sun));
        self.dusk + (1.0 - self.dusk) * day
    }
}

fn globe(c: &mut Canvas, ball: Ball, lamp: Lamp, spin: Spin, skin: &Skin) {
    let sun = spin.inward(lamp.sun);
    let inner = Lamp { sun, ..lamp };
    c.each(|c, x, y, fx, fy| {
        let (nx, ny) = ((fx - ball.x) / ball.r, (fy - ball.y) / ball.r);
        let flat = nx * nx + ny * ny;
        if flat > 1.0 {
            return;
        }
        let p = spin.inward([nx, ny, (1.0 - flat).sqrt()]);
        let ground = skin(p);
        let light = ground.albedo * inner.on(unit(add(p, ground.bump)));
        // The night limb stays just visible, so a crescent is a whole world.
        let limb = match flat.sqrt() > 1.0 - 1.1 / ball.r {
            true => 0.2,
            false => 0.0,
        };
        c.put(
            x,
            y,
            Dot::Matter {
                tint: ground.tint,
                light: light.max(ground.glow).max(limb),
                pull: match ground.glow > light {
                    true => 6.0,
                    false => 1.0,
                },
            },
        );
    });
}

/// A shell of lit air around a body.
fn air(c: &mut Canvas, ball: Ball, lamp: Lamp, tint: Tint, depth: f32) {
    c.each(|c, x, y, fx, fy| {
        let d = [(fx - ball.x) / ball.r, (fy - ball.y) / ball.r, 0.0];
        let out = (length(d) - 1.0) * ball.r;
        if (0.0..depth).contains(&out) {
            let light = lamp.on(unit(d)) * 0.8 * (1.0 - out / depth);
            c.haze(x, y, tint, light);
        }
    });
}

#[derive(Clone, Copy)]
enum Framing {
    /// The whole disc, filling the card.
    Whole,
    /// A small disc in a lot of sky.
    Far,
    /// Too big for the card: an edge is cut off.
    Close,
    /// Only a curve of it, along a side or a corner.
    Horizon,
}

fn frame(rng: &mut Rng, options: &[Framing]) -> Ball {
    match rng.pick(options) {
        Framing::Whole => Ball {
            x: 32.0 + rng.range(-12.0, 12.0),
            y: 24.0 + rng.range(-3.0, 3.0),
            r: rng.range(15.0, 21.5),
        },
        Framing::Far => Ball {
            x: rng.range(14.0, 50.0),
            y: rng.range(14.0, 34.0),
            r: rng.range(9.5, 13.5),
        },
        Framing::Close => Ball {
            x: 32.0 + rng.sign() * rng.range(8.0, 26.0),
            y: 24.0 + rng.sign() * rng.range(2.0, 14.0),
            r: rng.range(23.0, 32.0),
        },
        Framing::Horizon => {
            let r = rng.range(42.0, 80.0);
            let turn = PI * rng.pick(&[0.5, 0.5, 0.5, 0.3, 0.7, 0.18, 0.82, 1.3, 1.7])
                + rng.range(-0.15, 0.15);
            let reach = r + rng.range(-7.0, 5.0);
            Ball {
                x: 32.0 + turn.cos() * reach,
                y: 24.0 + turn.sin() * reach,
                r,
            }
        }
    }
}

impl Ball {
    /// How much finer the ground has to be drawn when only a patch of it is
    /// in view: 1 for a body seen whole.
    fn nearness(self) -> f32 {
        (self.r / 22.0).clamp(1.0, 3.0)
    }

    /// Which way it is turned. A horizon shows any part of a body; a whole
    /// one leans by up to `lean`.
    fn turned(self, rng: &mut Rng, lean: f32) -> Spin {
        match self.r > 40.0 {
            true => Spin::any(rng),
            false => Spin::leaning(rng, lean),
        }
    }
}

const ANY_FRAME: [Framing; 7] = [
    Framing::Whole,
    Framing::Whole,
    Framing::Whole,
    Framing::Far,
    Framing::Close,
    Framing::Close,
    Framing::Horizon,
];

/// A sun that lights the part of `ball` the card shows.
fn sun_for(rng: &mut Rng, ball: Ball) -> V3 {
    let (dx, dy) = (32.0 - ball.x, 24.0 - ball.y);
    match (dx * dx + dy * dy).sqrt() > ball.r * 0.55 {
        true => light_from(dy.atan2(dx) + rng.range(-1.2, 1.2), rng.range(35.0, 85.0)),
        false => {
            let high = rng.pick(&[55.0, 75.0, 95.0, 122.0]);
            sunlight(rng, 20.0, high)
        }
    }
}

/// Small companions in the open sky, or crossing the face.
fn moons(c: &mut Canvas, rng: &mut Rng, ball: Ball, lamp: Lamp) {
    let count = rng.pick(&[0, 0, 0, 1, 1, 2, 3]);
    for _ in 0..count {
        let r = rng.range(1.4, 5.0);
        let at = Ball {
            x: rng.range(3.0, 61.0),
            y: rng.range(3.0, 45.0),
            r,
        };
        let away = ((at.x - ball.x).powi(2) + (at.y - ball.y).powi(2)).sqrt() - ball.r;
        // On the rim it would read as a lump on the body.
        if away.abs() < r + 1.5 {
            continue;
        }
        if away < 0.0 {
            let cast = 1.0 + r * 2.2;
            shadow(c, at.x - lamp.sun[0] * cast, at.y - lamp.sun[1] * cast, r);
            shadow(c, at.x, at.y, r + 0.9);
        }
        // Too small for detail: one clean shaded colour.
        let tint = stone_tint(rng);
        let skin: Skin = Box::new(move |_| Ground::plain(tint, 1.1));
        let spin = Spin::any(rng);
        globe(c, at, lamp, spin, &skin);
    }
}

/// Puts out the light in a disc, over matter only.
fn shadow(c: &mut Canvas, px: f32, py: f32, r: f32) {
    c.each(|c, x, y, fx, fy| {
        let near = (fx - px).powi(2) + (fy - py).powi(2) < r * r;
        let at = (y * DOTS_X + x) as usize;
        if let (true, Dot::Matter { tint, .. }) = (near, c.dots[at]) {
            c.shade(x, y, tint, 0.0);
        }
    });
}

/// One world in its sky, the shape most kinds share.
fn world(
    rng: &mut Rng,
    frames: &[Framing],
    skin: impl FnOnce(&mut Rng, f32) -> Skin,
    glow: impl FnOnce(&mut Rng) -> Option<Tint>,
) -> Canvas {
    let mut c = Canvas::new(Screen::any(rng));
    sky(&mut c, rng);
    let ball = frame(rng, frames);
    let sun = sun_for(rng, ball);
    let lamp = Lamp::new(rng, sun);
    let skin = skin(rng, ball.nearness());
    if let Some(tint) = glow(rng) {
        let depth = rng.range(2.0, 5.0);
        air(&mut c, ball, lamp, tint, depth);
    }
    let spin = ball.turned(rng, 1.2);
    globe(&mut c, ball, lamp, spin, &skin);
    moons(&mut c, rng, ball, lamp);
    passing(&mut c, rng);
    c
}

// Surfaces

#[derive(Clone, Copy)]
struct Crater {
    at: V3,
    r: f32,
}

fn craters(rng: &mut Rng, count: i32, small: f32, large: f32) -> Vec<Crater> {
    (0..count)
        .map(|_| {
            let t = rng.unit();
            Crater {
                at: rng.direction(),
                r: mix(small, large, t * t * t),
            }
        })
        .collect()
}

/// The relief and the floor shade craters leave at a point.
fn pocked(craters: &[Crater], p: V3) -> (V3, f32) {
    let mut bump = [0.0; 3];
    let mut floor = 1.0;
    for crater in craters {
        let off = sub(p, crater.at);
        let d = length(off) / crater.r;
        if d < 0.6 {
            floor *= 0.62;
        } else if d < 1.0 {
            // The wall leans in toward the middle.
            bump = add(bump, scale(off, -1.6 / crater.r));
        } else if d < 1.28 {
            bump = add(bump, scale(off, 0.6 / crater.r));
            floor *= 1.25;
        }
    }
    (bump, floor)
}

/// The slope of a noise field, for relief.
fn slope(noise: Noise, p: V3, fine: f32, strength: f32) -> V3 {
    let at = |p: V3| noise.at(scale(p, fine));
    let here = at(p);
    let e = 0.35 / fine;
    let rise = [
        at(add(p, [e, 0.0, 0.0])) - here,
        at(add(p, [0.0, e, 0.0])) - here,
        at(add(p, [0.0, 0.0, e])) - here,
    ];
    scale(rise, -strength / 0.35)
}

/// Cells on a sphere: which plate a point is on and how far its edge is.
fn plate(seats: &[V3], p: V3) -> (usize, f32) {
    let (mut first, mut second, mut on) = (9.0, 9.0, 0);
    for (i, seat) in seats.iter().enumerate() {
        let d = length(sub(p, *seat));
        if d < first {
            (second, first, on) = (first, d, i);
        } else if d < second {
            second = d;
        }
    }
    (on, second - first)
}

#[derive(Clone, Copy)]
enum RockLook {
    Cratered,
    Seas,
    Canyons,
    Molten,
    Dunes,
    Rugged,
}

fn stone_tint(rng: &mut Rng) -> Tint {
    let (hue, saturation, lightness) = rng.pick(&[
        (12.0, 0.6, 0.58),
        (24.0, 0.65, 0.62),
        (38.0, 0.6, 0.68),
        (48.0, 0.45, 0.74),
        (350.0, 0.35, 0.64),
        (215.0, 0.14, 0.7),
        (30.0, 0.06, 0.74),
        (275.0, 0.22, 0.66),
        (90.0, 0.2, 0.6),
        (165.0, 0.18, 0.62),
    ]);
    hsl(
        hue + rng.range(-9.0, 9.0),
        saturation * rng.range(0.8, 1.2),
        lightness + rng.range(-0.05, 0.08),
    )
}

fn rock_skin(rng: &mut Rng, near: f32) -> Skin {
    let tint = stone_tint(rng);
    let other = match rng.chance(0.4) {
        true => stone_tint(rng),
        false => scale(tint, 0.7),
    };
    let (n, m) = (rng.noise(), rng.noise());
    let fine = rng.range(1.6, 3.4) * near;
    match rng.pick(&[
        RockLook::Cratered,
        RockLook::Cratered,
        RockLook::Seas,
        RockLook::Canyons,
        RockLook::Molten,
        RockLook::Dunes,
        RockLook::Rugged,
    ]) {
        RockLook::Cratered => {
            let count = (rng.whole(8, 44) as f32 * near * near) as i32;
            let large = rng.range(0.3, 0.8) / near;
            let pits = craters(rng, count, 0.13 / near, large);
            Box::new(move |p| {
                let (bump, floor) = pocked(&pits, p);
                Ground {
                    tint: blend(other, tint, step(0.3, 0.6, n.rough(scale(p, fine)))),
                    albedo: 0.9 * floor,
                    glow: 0.0,
                    bump,
                }
            })
        }
        RockLook::Seas => {
            let pits = craters(rng, (14.0 * near) as i32, 0.08, 0.3 / near);
            let level = rng.range(0.4, 0.6);
            Box::new(move |p| {
                let (bump, floor) = pocked(&pits, p);
                let land = step(level - 0.05, level + 0.05, n.rough(scale(p, fine * 0.6)));
                Ground {
                    tint: blend(other, tint, land),
                    albedo: mix(0.32, 1.0, land) * floor,
                    glow: 0.0,
                    bump,
                }
            })
        }
        RockLook::Canyons => {
            let width = rng.range(0.05, 0.12);
            Box::new(move |p| {
                let cut = n.vein(scale(p, fine * 0.7), width);
                Ground {
                    tint: blend(tint, other, m.rough(scale(p, 2.0))),
                    albedo: 0.95 - 0.85 * step(0.1, 0.6, cut),
                    glow: 0.0,
                    bump: slope(n, p, fine * 1.4, 0.5),
                }
            })
        }
        RockLook::Molten => {
            let fire = hsl(rng.pick(&[8.0, 22.0, 38.0, 335.0]), 1.0, 0.58);
            let crust = scale(blend(tint, [0.4, 0.4, 0.45], 0.5), 0.8);
            let width = rng.range(0.05, 0.11);
            Box::new(move |p| {
                let crack =
                    n.vein(scale(p, fine * 0.8), width) * step(0.3, 0.6, m.at(scale(p, 1.3)));
                match crack > 0.25 {
                    true => Ground {
                        tint: blend(fire, [1.0, 0.95, 0.6], step(0.6, 1.0, crack)),
                        albedo: 1.0,
                        glow: 0.5 + crack * 0.5,
                        bump: [0.0; 3],
                    },
                    false => Ground {
                        tint: crust,
                        albedo: 0.5,
                        glow: 0.0,
                        bump: slope(m, p, 4.0, 0.7),
                    },
                }
            })
        }
        RockLook::Dunes => {
            let lines = rng.range(9.0, 20.0) * near;
            let bend = rng.range(1.0, 4.0);
            Box::new(move |p| {
                let wave = (p[1] * lines + n.at(scale(p, 1.8)) * bend * 3.0).sin();
                Ground {
                    tint: blend(tint, other, step(0.0, 1.0, wave) * 0.8),
                    albedo: 0.72 + 0.28 * wave,
                    glow: 0.0,
                    bump: [0.0; 3],
                }
            })
        }
        RockLook::Rugged => Box::new(move |p| {
            let high = n.rough(scale(p, fine));
            Ground {
                tint: blend(other, tint, step(0.35, 0.65, high)),
                albedo: mix(0.55, 1.0, high),
                glow: 0.0,
                bump: slope(m, p, fine * 1.1, 2.6),
            }
        }),
    }
}

fn rock(rng: &mut Rng) -> Canvas {
    world(rng, &ANY_FRAME, rock_skin, |rng| match rng.chance(0.2) {
        true => Some(stone_tint(rng)),
        false => None,
    })
}

#[derive(Clone, Copy)]
enum IceLook {
    Veined,
    Plates,
    Capped,
    Striped,
    Snow,
}

fn ice_skin(rng: &mut Rng, near: f32) -> Skin {
    let hue = rng.pick(&[195.0, 205.0, 185.0, 220.0, 165.0, 255.0, 320.0]) + rng.range(-8.0, 8.0);
    let pale = hsl(hue, 0.7, 0.9);
    let deep = hsl(hue + rng.range(-10.0, 25.0), 0.75, 0.6);
    let (n, m) = (rng.noise(), rng.noise());
    let fine = rng.range(1.1, 2.4) * near;
    match rng.pick(&[
        IceLook::Veined,
        IceLook::Veined,
        IceLook::Plates,
        IceLook::Plates,
        IceLook::Capped,
        IceLook::Striped,
        IceLook::Snow,
    ]) {
        IceLook::Veined => {
            let stain = match rng.chance(0.5) {
                true => hsl(rng.pick(&[8.0, 22.0, 350.0, 280.0]), 0.6, 0.55),
                false => deep,
            };
            let width = rng.range(0.03, 0.06);
            Box::new(move |p| {
                let crack = n
                    .vein(scale(p, fine * 1.3), width)
                    .max(m.vein(scale(p, fine), width));
                Ground::plain(
                    blend(pale, stain, step(0.0, 0.3, crack)),
                    1.0 - 0.72 * step(0.1, 0.6, crack),
                )
            })
        }
        IceLook::Plates => {
            let count = (rng.whole(12, 44) as f32 * near * near) as i32;
            let seats: Vec<V3> = (0..count).map(|_| rng.direction()).collect();
            let shades: Vec<f32> = seats.iter().map(|_| rng.unit()).collect();
            let gap = rng.range(0.05, 0.1) / near;
            Box::new(move |p| {
                let (on, edge) = plate(&seats, p);
                match edge < gap {
                    true => Ground::plain(deep, 0.14),
                    false => Ground {
                        tint: blend(deep, pale, 0.35 + 0.65 * shades[on]),
                        albedo: 0.7 + 0.35 * shades[on],
                        glow: 0.0,
                        bump: scale(seats[on], 0.25),
                    },
                }
            })
        }
        IceLook::Capped => {
            let bare = stone_tint(rng);
            let reach = rng.range(0.15, 0.6);
            let offset = rng.range(-0.25, 0.25);
            Box::new(move |p| {
                let edge = (p[1] + offset).abs() + (n.rough(scale(p, 2.6)) - 0.5) * 0.7;
                match edge > reach {
                    true => Ground::plain(pale, 1.15 - 0.5 * m.rough(scale(p, 4.0 * near))),
                    false => Ground {
                        tint: blend(bare, deep, 0.5),
                        albedo: 0.45,
                        glow: 0.0,
                        bump: slope(m, p, 3.0, 0.9),
                    },
                }
            })
        }
        IceLook::Striped => {
            // Parallel fractures in a few directions, each on its own side.
            let cuts: Vec<(V3, f32, V3)> = (0..4)
                .map(|_| {
                    (
                        rng.direction(),
                        rng.range(7.0, 14.0) * near,
                        rng.direction(),
                    )
                })
                .collect();
            Box::new(move |p| {
                let mut albedo = 1.0;
                for (along, tight, side) in &cuts {
                    let wave = (dot(p, *along) * tight + n.at(scale(p, 2.0)) * 2.0).sin();
                    if wave > 0.72 && dot(p, *side) > 0.1 {
                        albedo = 0.25;
                    }
                }
                Ground::plain(blend(deep, pale, albedo), albedo)
            })
        }
        IceLook::Snow => Box::new(move |p| {
            let drift = n.rough(scale(p, fine));
            Ground {
                tint: blend(deep, pale, step(0.2, 0.55, drift)),
                albedo: mix(0.6, 1.05, drift),
                glow: 0.0,
                bump: slope(m, p, fine * 2.0, 1.1),
            }
        }),
    }
}

fn ice(rng: &mut Rng) -> Canvas {
    let mut c = world(rng, &ANY_FRAME, ice_skin, |rng| match rng.chance(0.45) {
        true => Some(hsl(rng.range(180.0, 230.0), 0.7, 0.75)),
        false => None,
    });
    // Ice catches the light: a few hard glints on the lit side.
    let glints = rng.whole(0, 5);
    for _ in 0..glints {
        let (x, y) = (rng.whole(0, DOTS_X - 1), rng.whole(0, DOTS_Y - 1));
        if let Dot::Matter { light, .. } = c.dots[(y * DOTS_X + x) as usize]
            && light > 0.6
        {
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                if Canvas::place(x + dx, y + dy).is_some() {
                    c.spark(x + dx, y + dy, WHITE);
                }
            }
        }
    }
    c
}

fn gas_tints(rng: &mut Rng) -> [Tint; 3] {
    let families = [
        [(32.0, 0.75, 0.8), (18.0, 0.7, 0.55), (45.0, 0.6, 0.88)],
        [(190.0, 0.6, 0.72), (215.0, 0.7, 0.55), (170.0, 0.5, 0.85)],
        [(275.0, 0.6, 0.72), (300.0, 0.55, 0.52), (250.0, 0.5, 0.85)],
        [(345.0, 0.75, 0.75), (325.0, 0.6, 0.52), (20.0, 0.8, 0.85)],
        [(85.0, 0.55, 0.65), (130.0, 0.4, 0.45), (60.0, 0.7, 0.82)],
        [(48.0, 0.85, 0.7), (225.0, 0.55, 0.55), (40.0, 0.6, 0.9)],
        [(5.0, 0.75, 0.6), (350.0, 0.7, 0.4), (30.0, 0.85, 0.75)],
        [(165.0, 0.6, 0.65), (290.0, 0.45, 0.55), (140.0, 0.5, 0.85)],
        [(210.0, 0.12, 0.8), (210.0, 0.15, 0.5), (40.0, 0.25, 0.92)],
    ];
    let shift = rng.range(-10.0, 10.0);
    rng.pick(&families)
        .map(|(hue, saturation, lightness)| hsl(hue + shift, saturation, lightness))
}

fn gas_skin(rng: &mut Rng, near: f32) -> Skin {
    let [body, belt, zone] = gas_tints(rng);
    let (bands, curl, fleck) = (rng.noise(), rng.noise(), rng.noise());
    let tight = rng.range(3.4, 10.0) * near;
    let churn = rng.pick(&[0.03, 0.1, 0.2, 0.34]);
    let contrast = rng.range(0.35, 0.8);
    let spots: Vec<(V3, f32, bool)> = (0..rng.pick(&[0, 0, 1, 1, 2, 5]))
        .map(|_| (rng.direction(), rng.range(0.14, 0.36), rng.chance(0.5)))
        .collect();
    let hood = rng.pick(&[2.0, 2.0, 0.8, 0.65]);
    Box::new(move |p| {
        let mut lat = p[1];
        let mut spot = None;
        for (at, r, bright) in &spots {
            let off = sub(p, *at);
            let d = (dot(off, off) + 3.0 * off[1] * off[1]).sqrt() / r;
            if d < 1.0 {
                spot = Some((d, *bright));
            } else if d < 1.8 {
                // The bands bend round the spot.
                lat += off[1] * (1.8 - d) * 0.9;
            }
        }
        if let Some((d, bright)) = spot {
            let ring = d > 0.72 || (0.3..0.5).contains(&d);
            return match (bright, ring) {
                (true, true) => Ground::plain(belt, 0.35),
                (true, false) => Ground::plain(zone, 1.1),
                (false, true) => Ground::plain(zone, 1.1),
                (false, false) => Ground::plain(belt, 0.5),
            };
        }
        let lat = lat + (curl.rough([p[0] * 2.6, p[1] * 7.0, p[2] * 2.6]) - 0.5) * churn;
        let level = step(0.32, 0.68, bands.at([lat * tight, 3.3, 0.5]));
        let wisp = fleck.at([p[0] * 3.0, lat * 26.0, p[2] * 3.0]) - 0.5;
        let hood = step(hood, hood + 0.12, p[1].abs());
        let tint = match level < 0.4 {
            true => blend(belt, body, level * 1.6),
            false => blend(body, zone, step(0.55, 0.9, level)),
        };
        Ground::plain(
            blend(tint, scale(belt, 0.8), hood),
            (1.0 - contrast * (1.0 - level) + wisp * 0.3) * (1.0 - 0.5 * hood),
        )
    })
}

fn gas(rng: &mut Rng) -> Canvas {
    let frames = [
        Framing::Whole,
        Framing::Whole,
        Framing::Whole,
        Framing::Close,
        Framing::Close,
        Framing::Close,
        Framing::Horizon,
        Framing::Far,
    ];
    world(rng, &frames, gas_skin, |rng| match rng.chance(0.3) {
        true => Some(gas_tints(rng)[0]),
        false => None,
    })
}

#[derive(Clone, Copy)]
enum Cloud {
    Streets,
    Swirls,
    Scraps,
    Clear,
}

/// Cloud cover at a point, 0 for open sky.
fn cloud(rng: &mut Rng, near: f32) -> Box<dyn Fn(V3) -> f32> {
    let (n, warp) = (rng.noise(), rng.noise());
    let cover = rng.range(0.46, 0.62);
    match rng.pick(&[
        Cloud::Streets,
        Cloud::Swirls,
        Cloud::Swirls,
        Cloud::Scraps,
        Cloud::Clear,
    ]) {
        Cloud::Streets => Box::new(move |p| {
            let bend = warp.at(scale(p, 1.7)) * 1.6;
            let v = n.rough([
                p[0] * 1.3 * near,
                p[1] * 5.5 * near + bend,
                p[2] * 1.3 * near,
            ]);
            step(cover, cover + 0.12, v)
        }),
        Cloud::Swirls => {
            let count = (rng.range(2.0, 6.0) * near * near) as i32;
            let eyes: Vec<(V3, f32, f32)> = (0..count)
                .map(|_| (rng.direction(), rng.range(0.3, 0.7) / near, rng.sign()))
                .collect();
            Box::new(move |p| {
                for (eye, r, hand) in &eyes {
                    let d = length(sub(p, *eye)) / r;
                    if d < 1.0 {
                        let arms = swirl(p, *eye, 2.0, 5.0 * hand);
                        return match d < 0.1 {
                            true => 0.0,
                            false => step(0.0, 0.5, arms + 0.5 - d),
                        };
                    }
                }
                step(cover + 0.06, cover + 0.2, n.rough(scale(p, 2.2 * near)))
            })
        }
        Cloud::Scraps => Box::new(move |p| step(cover, cover + 0.1, n.rough(scale(p, 3.4 * near)))),
        Cloud::Clear => Box::new(move |p| step(0.72, 0.8, n.rough(scale(p, 2.6 * near)))),
    }
}

/// Spiral arms around `eye`, in -1..1.
fn swirl(p: V3, eye: V3, arms: f32, twist: f32) -> f32 {
    let a = unit(cross(eye, [0.31, 0.2, 0.93]));
    let b = cross(eye, a);
    let away = length(sub(p, eye));
    (dot(p, b).atan2(dot(p, a)) * arms + (away + 0.08).ln() * twist).sin()
}

fn sea_skin(rng: &mut Rng, near: f32, sun: V3) -> Skin {
    let hue = rng.pick(&[205.0, 215.0, 225.0, 190.0, 178.0, 240.0, 165.0]) + rng.range(-8.0, 8.0);
    let deep = hsl(hue, 0.85, 0.5);
    let shoal = hsl(hue - 22.0, 0.8, 0.66);
    let sand = hsl(rng.range(30.0, 55.0), 0.6, 0.7);
    let (n, isles) = (rng.noise(), rng.noise());
    let cover = cloud(rng, near);
    let white = blend(WHITE, hsl(rng.range(0.0, 360.0), 0.6, 0.85), 0.35);
    let isle = rng.pick(&[2.0, 0.86, 0.78]);
    let swell = rng.range(14.0, 30.0);
    let shine = unit(add(sun, [0.0, 0.0, 1.0]));
    let tight = rng.range(18.0, 70.0);
    Box::new(move |p| {
        let glint = dot(p, shine).max(0.0).powf(tight);
        let covered = cover(p);
        if covered > 0.35 {
            return Ground {
                tint: white,
                albedo: 0.65 + 0.45 * covered,
                glow: 0.0,
                bump: slope(n, p, 5.0, 0.4),
            };
        }
        let land = isles.rough(scale(p, 3.2 * near));
        if land > isle {
            return Ground::plain(sand, 0.95);
        }
        if land > isle - 0.07 {
            return Ground::plain(shoal, 0.8);
        }
        let wave = (p[1] * swell + n.at(scale(p, 2.5)) * 7.0).sin() * 0.09;
        Ground::plain(
            blend(
                blend(deep, shoal, n.rough(scale(p, 1.5)) * 0.6),
                WHITE,
                glint,
            ),
            0.42 + wave + glint * 0.8,
        )
    })
}

/// A world whose skin has to know where the light is, for the glint.
fn wet_world(
    rng: &mut Rng,
    frames: &[Framing],
    skin: impl FnOnce(&mut Rng, f32, V3) -> Skin,
    sky_tint: Tint,
) -> (Canvas, Ball, Lamp) {
    let mut c = Canvas::new(Screen::any(rng));
    sky(&mut c, rng);
    let ball = frame(rng, frames);
    let sun = sun_for(rng, ball);
    let lamp = Lamp::new(rng, sun);
    let spin = ball.turned(rng, 0.9);
    let skin = skin(rng, ball.nearness(), spin.inward(sun));
    let depth = rng.range(1.5, 4.5);
    air(&mut c, ball, lamp, sky_tint, depth);
    globe(&mut c, ball, lamp, spin, &skin);
    (c, ball, lamp)
}

fn ocean(rng: &mut Rng) -> Canvas {
    let tint = hsl(rng.range(175.0, 225.0), 0.85, 0.7);
    // The skin's sun is in the skin's own axes; so is the viewer it glints to.
    let (mut c, ball, lamp) = wet_world(rng, &ANY_FRAME, sea_skin, tint);
    moons(&mut c, rng, ball, lamp);
    passing(&mut c, rng);
    c
}

fn garden_skin(rng: &mut Rng, near: f32) -> Skin {
    let (n, wet, hills) = (rng.noise(), rng.noise(), rng.noise());
    let sea = hsl(rng.range(195.0, 225.0), 0.85, 0.52);
    let shoal = hsl(rng.range(170.0, 195.0), 0.8, 0.64);
    let green_hue = rng.range(85.0, 150.0);
    let green = hsl(green_hue, 0.65, 0.45);
    let lush = hsl(green_hue + rng.range(-35.0, 20.0), 0.75, 0.6);
    let dry = hsl(rng.range(28.0, 55.0), 0.65, 0.66);
    let night = hsl(rng.pick(&[165.0, 48.0, 185.0, 300.0]), 0.95, 0.7);
    let alight = rng.chance(0.4);
    let level = rng.range(0.38, 0.58);
    let grain = rng.range(0.9, 2.3) * near;
    // Ice up close is a white card: the nearer, the less of it.
    let cap = rng.range(0.72, 1.05) + (near - 1.0) * 0.2;
    let cover = cloud(rng, near);
    let clouded = rng.chance(0.5);
    Box::new(move |p| {
        if clouded && cover(p) > 0.8 {
            return Ground::plain(WHITE, 1.1);
        }
        let high = n.rough(scale(p, grain));
        if p[1].abs() + (hills.at(scale(p, 4.0)) - 0.5) * 0.25 > cap {
            return Ground::plain(WHITE, 1.15 - 0.5 * n.rough(scale(p, 5.0 * near)));
        }
        if high < level - 0.05 {
            return Ground::plain(sea, 0.4);
        }
        if high < level {
            return Ground::plain(shoal, 0.62);
        }
        let moist = wet.rough(scale(p, 2.0)) + p[1].abs() * 0.25;
        let tint = match (moist < 0.36, moist < 0.6) {
            (true, _) => dry,
            (false, true) => green,
            (false, false) => lush,
        };
        let light = alight && hills.at(scale(p, 9.0)) > 0.74;
        Ground {
            tint: match light {
                true => night,
                false => tint,
            },
            albedo: 0.95,
            glow: match light {
                true => 0.9,
                false => 0.0,
            },
            bump: slope(hills, p, 5.0, 1.1),
        }
    })
}

fn garden(rng: &mut Rng) -> Canvas {
    let tint = hsl(rng.range(150.0, 215.0), 0.9, 0.72);
    // Never far off: this is the one people come to look at.
    let frames = [
        Framing::Whole,
        Framing::Whole,
        Framing::Close,
        Framing::Horizon,
    ];
    let (mut c, ball, lamp) = wet_world(rng, &frames, |rng, near, _| garden_skin(rng, near), tint);
    if rng.chance(0.35) {
        aurora(&mut c, rng, ball);
    }
    moons(&mut c, rng, ball, lamp);
    passing(&mut c, rng);
    c
}

/// Curtains of light standing on a world's rim.
fn aurora(c: &mut Canvas, rng: &mut Rng, ball: Ball) {
    let n = rng.noise();
    let tint = hsl(rng.pick(&[140.0, 160.0, 290.0]), 0.9, 0.65);
    let toward = (24.0 - ball.y).atan2(32.0 - ball.x);
    let middle = match ball.r > 40.0 {
        true => toward,
        false => rng.pick(&[-PI / 2.0, PI / 2.0]) + rng.range(-0.5, 0.5),
    };
    let span = 16.0 / ball.r;
    let tall = rng.range(4.0, 9.0);
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = (fx - ball.x, fy - ball.y);
        let out = (dx * dx + dy * dy).sqrt() - ball.r;
        let turn = dy.atan2(dx);
        let off = (turn - middle + PI).rem_euclid(TAU) - PI;
        if off.abs() < span && out > 0.0 {
            let ray = n.flat(turn * ball.r / 2.2, 0.0);
            let light = step(0.25, 0.8, ray) * (1.0 - out / (tall * (0.4 + ray)));
            c.haze(x, y, blend(tint, [0.8, 0.4, 1.0], out / tall * 0.6), light);
        }
    });
}

// A world under one storm

fn storm_skin(rng: &mut Rng, facing: V3) -> Skin {
    let hue = rng.pick(&[18.0, 45.0, 200.0, 265.0, 330.0, 130.0, 185.0, 0.0]);
    let bright = hsl(hue + rng.range(-12.0, 12.0), 0.7, 0.8);
    let dark = hsl(hue + rng.pick(&[0.0, 35.0, -40.0, 180.0]), 0.65, 0.46);
    let core = hsl(rng.pick(&[0.0, 50.0, 190.0, 300.0]), 1.0, 0.72);
    let arms = rng.pick(&[1.0, 2.0, 2.0, 3.0, 4.0, 6.0]);
    let twist = rng.sign() * rng.range(2.5, 11.0);
    let eye = rng.range(0.07, 0.24);
    let lit_eye = rng.chance(0.4);
    let (n, m) = (rng.noise(), rng.noise());
    let torn = rng.range(0.6, 2.2);
    let size = rng.range(0.9, 1.8);
    Box::new(move |p| {
        let away = length(sub(p, facing));
        if away < eye {
            return match lit_eye {
                true => Ground {
                    tint: core,
                    albedo: 1.0,
                    glow: 1.0,
                    bump: [0.0; 3],
                },
                false => Ground::plain(dark, 0.06),
            };
        }
        if away < eye * 1.6 {
            return Ground::plain(bright, 1.15);
        }
        let rag = (n.rough(scale(p, 3.2)) - 0.5) * torn;
        let arm = (swirl(p, facing, arms, twist) + rag).clamp(-1.0, 1.0);
        let plain = (p[1] * 9.0 + m.at(scale(p, 2.0)) * 4.0).sin() * 0.5;
        let v = mix(arm, plain, step(size * 0.8, size * 1.1, away)) * 0.5 + 0.5;
        Ground::plain(
            blend(dark, bright, step(0.25, 0.7, v)),
            0.16 + 0.95 * step(0.15, 0.85, v),
        )
    })
}

fn storm(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(Screen::any(rng));
    sky(&mut c, rng);
    let ball = frame(
        rng,
        &[
            Framing::Whole,
            Framing::Whole,
            Framing::Close,
            Framing::Close,
        ],
    );
    let sun = match rng.chance(0.6) {
        true => sunlight(rng, 10.0, 50.0),
        false => sun_for(rng, ball),
    };
    let lamp = Lamp::new(rng, sun);
    // The eye looks out of the card, wherever the body sits.
    let (ex, ey) = (
        (32.0 - ball.x) / ball.r * 0.7 + rng.range(-0.35, 0.35),
        (24.0 - ball.y) / ball.r * 0.7 + rng.range(-0.35, 0.35),
    );
    let spin = Spin::leaning(rng, 0.8);
    let facing = spin.inward(unit([ex, ey, (1.0 - ex * ex - ey * ey).max(0.1).sqrt()]));
    let skin = storm_skin(rng, facing);
    if rng.chance(0.5) {
        let tint = hsl(rng.range(0.0, 360.0), 0.5, 0.75);
        air(&mut c, ball, lamp, tint, 3.0);
    }
    globe(&mut c, ball, lamp, spin, &skin);
    if rng.chance(0.6) {
        for _ in 0..rng.whole(1, 3) {
            lightning(&mut c, rng, ball);
        }
    }
    moons(&mut c, rng, ball, lamp);
    c
}

/// A forked bolt somewhere on the disc.
fn lightning(c: &mut Canvas, rng: &mut Rng, ball: Ball) {
    let (s, co) = rng.range(0.0, TAU).sin_cos();
    let out = ball.r * rng.range(0.3, 0.75);
    let (mut x, mut y) = (ball.x + co * out, ball.y + s * out);
    let (dy, dx) = rng.range(0.0, TAU).sin_cos();
    let mut path = Vec::new();
    for _ in 0..rng.whole(5, 11) {
        if (x - ball.x).powi(2) + (y - ball.y).powi(2) < (ball.r - 1.0).powi(2) {
            shadow(c, x, y, 2.4);
            path.push((x as i32, y as i32));
        }
        x += dx + rng.range(-1.0, 1.0);
        y += dy + rng.range(-1.0, 1.0);
    }
    for (x, y) in path {
        c.spark(x, y, [0.85, 0.92, 1.0]);
    }
}

// Rings

fn any_skin(rng: &mut Rng, near: f32) -> Skin {
    match rng.whole(0, 4) {
        0 | 1 => gas_skin(rng, near),
        2 => ice_skin(rng, near),
        _ => rock_skin(rng, near),
    }
}

/// A flat ring system round a ball.
struct Rings {
    /// The turn of the long axis on the card.
    roll: f32,
    /// How open it lies: 0 is edge on, 1 faces the viewer.
    open: f32,
    inner: f32,
    outer: f32,
    /// Gaps, as a place between inner and outer and a half width.
    gaps: Vec<(f32, f32)>,
    grain: Noise,
    fine: f32,
    near: Tint,
    far: Tint,
}

impl Rings {
    fn new(rng: &mut Rng, open: f32, inner: f32, outer: f32) -> Self {
        let hue = rng.pick(&[35.0, 45.0, 200.0, 280.0, 340.0, 160.0, 15.0]);
        let hue_out = hue + rng.pick(&[0.0, 25.0, -30.0, 160.0]);
        Self {
            roll: rng.sign() * rng.range(0.0, 0.95),
            open,
            inner,
            outer,
            gaps: (0..rng.whole(0, 3))
                .map(|_| (rng.range(0.15, 0.85), rng.range(0.035, 0.1)))
                .collect(),
            grain: rng.noise(),
            fine: rng.range(3.0, 14.0),
            near: hsl(hue, rng.range(0.3, 0.8), 0.8),
            far: hsl(hue_out, rng.range(0.3, 0.8), 0.66),
        }
    }

    fn draw(&self, c: &mut Canvas, ball: Ball, lamp: Lamp, front: bool) {
        let (s, co) = self.roll.sin_cos();
        let reach = (1.0 - self.open * self.open).sqrt();
        c.each(|c, x, y, fx, fy| {
            let (dx, dy) = ((fx - ball.x) / ball.r, (fy - ball.y) / ball.r);
            let (u, v) = (dx * co + dy * s, dy * co - dx * s);
            let deep = v / self.open;
            if (deep > 0.0) != front {
                return;
            }
            let out = (u * u + deep * deep).sqrt();
            let at = (out - self.inner) / (self.outer - self.inner);
            if !(0.0..1.0).contains(&at) {
                // A dark line either side parts the ring from the face it crosses.
                let beside = (out - self.inner.max(out.min(self.outer))).abs() * ball.r * self.open;
                if let (true, true, Some(Dot::Matter { tint, .. })) = (
                    front,
                    beside < 1.0,
                    Canvas::place(x, y).map(|at| c.dots[at]),
                ) {
                    c.shade(x, y, tint, 0.0);
                }
                return;
            }
            if self.gaps.iter().any(|(gap, half)| (at - gap).abs() < *half) {
                return;
            }
            // The body's shadow falls across the ring behind it.
            let here = [dx, dy, deep * reach];
            let along = dot(here, lamp.sun);
            let dark = along < 0.0 && length(sub(here, scale(lamp.sun, along))) < 1.0;
            let band = self.grain.flat(at * self.fine, 9.0);
            let light = match dark {
                true => 0.0,
                false => 0.32 + 0.8 * step(0.15, 0.8, band),
            };
            c.shade(x, y, blend(self.near, self.far, at), light);
        });
    }
}

fn ringed(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(Screen::any(rng));
    sky(&mut c, rng);
    let close = rng.chance(0.25);
    let ball = match close {
        true => Ball {
            x: 32.0 + rng.sign() * rng.range(10.0, 24.0),
            y: 24.0 + rng.sign() * rng.range(4.0, 14.0),
            r: rng.range(17.0, 24.0),
        },
        false => Ball {
            x: 32.0 + rng.range(-7.0, 7.0),
            y: 24.0 + rng.range(-4.0, 4.0),
            r: rng.range(6.5, 14.0),
        },
    };
    let sun = sun_for(rng, ball);
    let lamp = Lamp::new(rng, sun);
    let inner = rng.range(1.2, 1.6);
    let open = rng.pick(&[0.12, 0.2, 0.3, 0.42, 0.6, 0.8]) + rng.range(0.0, 0.08);
    // The flatter it lies the wider it has to be to read as a ring.
    let outer = inner
        + match open < 0.35 {
            true => rng.range(0.75, 1.4),
            false => rng.range(0.4, 1.1),
        };
    let mut systems = vec![Rings::new(rng, open, inner, outer)];
    if rng.chance(0.12) {
        // A second ring the first one never made peace with.
        let mut second = Rings::new(rng, 0.36, outer + 0.1, outer + 0.5);
        second.roll = systems[0].roll + rng.sign() * rng.range(0.8, 1.5);
        systems.push(second);
    }
    let skin = any_skin(rng, ball.nearness());
    let pole = [-systems[0].roll.sin(), systems[0].roll.cos(), 0.3];
    let spin = Spin::about(unit(pole), rng.range(0.0, TAU));
    for rings in &systems {
        rings.draw(&mut c, ball, lamp, false);
    }
    globe(&mut c, ball, lamp, spin, &skin);
    for rings in &systems {
        rings.draw(&mut c, ball, lamp, true);
    }
    if !close {
        for _ in 0..rng.pick(&[0, 0, 1, 2]) {
            let turn = rng.range(0.0, TAU);
            let out = ball.r * (outer + rng.range(0.4, 1.2));
            let at = Ball {
                x: ball.x + turn.cos() * out,
                y: ball.y + turn.sin() * out,
                r: rng.range(1.2, 2.8),
            };
            globe(&mut c, at, lamp, spin, &rock_skin(rng, 1.0));
        }
    }
    c
}

// Two worlds

fn twin(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(Screen::any(rng));
    sky(&mut c, rng);
    let turn = rng.range(-0.55, 0.55) + rng.pick(&[0.0, PI]);
    let large = rng.range(10.0, 16.5);
    let small = large * rng.range(0.5, 1.0);
    let apart = large + small + rng.pick(&[-5.0, 0.5, 4.0, 10.0]);
    let (s, co) = turn.sin_cos();
    let share = small / (large + small);
    let (mx, my) = (
        32.0 + rng.range(-3.0, 3.0) - co * apart * (0.5 - share),
        24.0 + rng.range(-3.0, 3.0) - s * apart * (0.5 - share),
    );
    let first = Ball {
        x: mx - co * apart * share,
        y: my - s * apart * share,
        r: large,
    };
    let second = Ball {
        x: mx + co * apart * (1.0 - share),
        y: my + s * apart * (1.0 - share),
        r: small,
    };
    let sun = sunlight(rng, 25.0, 82.0);
    let lamp = Lamp::new(rng, sun);
    let bond = rng.whole(0, 3);
    if bond == 0 {
        orbit(&mut c, rng, (mx, my), apart, turn);
    }
    let (a, b) = (any_skin(rng, 1.0), any_skin(rng, 1.0));
    let (spin_a, spin_b) = (Spin::leaning(rng, 1.2), Spin::leaning(rng, 1.2));
    globe(&mut c, first, lamp, spin_a, &a);
    if apart < large + small {
        shadow(&mut c, second.x, second.y, small + 1.2);
    }
    globe(&mut c, second, lamp, spin_b, &b);
    if bond == 1 {
        stream(&mut c, rng, first, second);
    }
    if rng.chance(0.3) {
        let tint = hsl(rng.range(0.0, 360.0), 0.7, 0.75);
        air(&mut c, second, lamp, tint, 2.5);
    }
    passing(&mut c, rng);
    c
}

/// The dotted path two bodies keep round each other.
fn orbit(c: &mut Canvas, rng: &mut Rng, middle: (f32, f32), apart: f32, turn: f32) {
    let tint = hsl(rng.range(180.0, 260.0), 0.4, 0.6);
    let flat = rng.range(0.25, 0.6);
    let (s, co) = turn.sin_cos();
    for i in 0..44 {
        let (v, u) = (i as f32 / 44.0 * TAU).sin_cos();
        let (u, v) = (u * apart * 0.72, v * apart * flat);
        let (x, y) = (middle.0 + u * co - v * s, middle.1 + u * s + v * co);
        c.shade(x.floor() as i32, y.floor() as i32, tint, 1.0);
    }
}

/// Matter drawn off one body and winding onto the other.
fn stream(c: &mut Canvas, rng: &mut Rng, from: Ball, to: Ball) {
    let tint = hsl(rng.pick(&[25.0, 45.0, 190.0, 310.0]), 0.9, 0.68);
    let bow = rng.sign() * rng.range(4.0, 13.0);
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let span = (dx * dx + dy * dy).sqrt();
    for i in 0..420 {
        let t = mix(
            from.r * 0.6 / span,
            1.0 - to.r * 0.5 / span,
            i as f32 / 420.0,
        );
        let bend = (t * PI).sin() * bow;
        let loose = (rng.unit() - 0.5) * mix(5.0, 1.6, t);
        let x = mix(from.x, to.x, t) - dy / span * (bend + loose);
        let y = mix(from.y, to.y, t) + dx / span * (bend + loose);
        c.shade(x as i32, y as i32, tint, 1.0);
    }
}

// Drifting rock

/// A lump of rock, never round.
fn boulder(c: &mut Canvas, rng: &mut Rng, at: (f32, f32), r: f32, sun: V3, tint: Tint) {
    let (shape, pocks) = (rng.noise(), rng.noise());
    let (s, co) = rng.range(0.0, PI).sin_cos();
    let squash = rng.range(1.0, 1.75);
    let facets: Vec<V3> = (0..10).map(|_| rng.direction()).collect();
    let pits = craters(rng, 9, 0.25, 0.7);
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = ((fx - at.0) / r, (fy - at.1) / r);
        let (u, v) = (dx * co + dy * s, (dy * co - dx * s) * squash);
        let out = (u * u + v * v).sqrt();
        if out > 1.6 {
            return;
        }
        let round = [u / out.max(0.01), v / out.max(0.01), 0.0];
        let edge = 0.62 + 0.62 * shape.at(add(scale(round, 1.5), [4.0, 4.0, 0.5]));
        if out > edge {
            return;
        }
        let k = out / edge;
        let n = [dx / edge, dy / edge, (1.0 - (k * k).min(1.0)).sqrt()];
        let light = match r < 2.0 {
            true => 0.55 + 0.6 * dot(unit(add(n, [0.0, 0.0, 0.01])), sun),
            false => {
                let (on, _) = plate(&facets, n);
                let (bump, floor) = pocked(&pits, n);
                let face = unit(add(add(scale(n, 0.7), scale(facets[on], 0.6)), bump));
                let grit = 0.85 + 0.3 * pocks.at(scale(n, 5.0));
                (0.12 + step(-0.1, 0.8, dot(face, sun))) * floor * grit
            }
        };
        c.shade(x, y, tint, light);
    });
}

#[derive(Clone, Copy)]
enum Drift {
    /// A flat stream crossing the card.
    River,
    /// An arc of a belt seen from inside it.
    Arc,
    /// Loose, no direction to it.
    Swarm,
    /// One great rock and its crumbs.
    Giant,
    /// A body just now coming apart.
    Burst,
    /// Rows running away to a point.
    Deep,
}

fn belt(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(rng.pick(&[Screen::Even, Screen::Grain]));
    // Plain stars only: the drift is the picture.
    let count = rng.pick(&[5, 16, 45]);
    stars(&mut c, rng, count);
    let sun = sunlight(rng, 35.0, 75.0);
    let tints = [stone_tint(rng), stone_tint(rng)];
    let fleck = hsl(rng.pick(&[190.0, 48.0, 150.0, 300.0]), 0.85, 0.72);
    let (px, py) = (rng.range(12.0, 52.0), rng.range(12.0, 36.0));
    let turn = rng.range(-0.7, 0.7);
    let (s, co) = turn.sin_cos();
    let bow = rng.sign() * rng.range(30.0, 60.0);
    let style = rng.pick(&[
        Drift::River,
        Drift::Arc,
        Drift::Swarm,
        Drift::Giant,
        Drift::Burst,
        Drift::Deep,
    ]);
    let (count, large) = match style {
        Drift::River => (rng.whole(26, 48), rng.range(4.5, 9.0)),
        Drift::Arc => (rng.whole(40, 64), rng.range(3.5, 6.5)),
        Drift::Swarm => (rng.whole(16, 32), rng.range(7.0, 13.0)),
        Drift::Giant => (rng.whole(12, 34), 2.6),
        Drift::Burst => (rng.whole(30, 50), rng.range(5.0, 9.0)),
        Drift::Deep => (rng.whole(34, 54), rng.range(7.0, 12.0)),
    };
    let dusty = rng.chance(0.55);
    if dusty {
        let n = rng.noise();
        let dust = scale(tints[0], 0.75);
        c.each(|c, x, y, fx, fy| {
            let off = match style {
                Drift::River => (((fy - py) * co - (fx - px) * s) / 9.0).abs(),
                Drift::Arc => {
                    let d = ((fx - 32.0).powi(2) + (fy - 24.0 - bow).powi(2)).sqrt();
                    ((d - bow.abs()) / 6.0).abs()
                }
                Drift::Swarm | Drift::Giant => 0.2,
                Drift::Burst => ((fx - px).powi(2) + (fy - py).powi(2)).sqrt() / 16.0,
                Drift::Deep => ((fx - px).powi(2) + (fy - py).powi(2)).sqrt() / 12.0,
            };
            let patch = step(0.4, 0.95, n.rough([fx / 11.0, fy / 8.0, 0.5]));
            let light = (1.0 - off) * 0.7 * patch;
            c.haze(x, y, dust, light);
        });
    }
    if let Drift::Burst = style {
        let hot = hsl(rng.range(10.0, 50.0), 1.0, 0.7);
        sun_glow(&mut c, (px, py), 9.0, hot);
    }
    let mut rocks: Vec<((f32, f32), f32)> = (0..count)
        .map(|_| {
            let t = rng.unit();
            let r = 0.6 + (large - 0.6) * t * t * t.sqrt();
            match style {
                Drift::River => {
                    let along = rng.range(-46.0, 46.0);
                    let off = (rng.unit() + rng.unit() - 1.0) * 11.0;
                    ((px + along * co - off * s, py + along * s + off * co), r)
                }
                Drift::Arc => {
                    let at = rng.range(-32.0, 32.0);
                    let lift = (bow * bow - at * at).max(0.0).sqrt();
                    let y = 24.0 + bow - bow.signum() * (lift + rng.range(-3.5, 3.5));
                    ((32.0 + at, y), r)
                }
                Drift::Swarm | Drift::Giant => ((rng.range(0.0, 64.0), rng.range(0.0, 48.0)), r),
                Drift::Burst => {
                    let (sin, cos) = rng.range(0.0, TAU).sin_cos();
                    let out = 5.0 + 34.0 * rng.unit();
                    (
                        (px + cos * out, py + sin * out * 0.8),
                        r * mix(1.1, 0.6, out / 39.0),
                    )
                }
                Drift::Deep => {
                    let (sin, cos) = rng.range(0.0, TAU).sin_cos();
                    let out = rng.unit().powi(2) * 44.0;
                    let near = out / 44.0;
                    (
                        (px + cos * out, py + sin * out * 0.75),
                        0.6 + large * near * rng.range(0.4, 1.0),
                    )
                }
            }
        })
        .collect();
    rocks.sort_by(|a, b| a.1.total_cmp(&b.1));
    if let Drift::Giant = style {
        rocks.push(((px, py), rng.range(13.0, 21.0)));
    }
    let shine = rng.chance(0.35);
    for (at, r) in rocks {
        let tint = rng.pick(&tints);
        boulder(&mut c, rng, at, r, sun, tint);
        if shine && r > 1.8 && rng.chance(0.5) {
            // Something in the rock worth coming back for.
            c.spark(at.0 as i32, at.1 as i32, fleck);
            c.spark(at.0 as i32 + 1, at.1 as i32, fleck);
        }
    }
    c
}

fn sun_glow(c: &mut Canvas, at: (f32, f32), r: f32, tint: Tint) {
    c.each(|c, x, y, fx, fy| {
        let out = ((fx - at.0).powi(2) + (fy - at.1).powi(2)).sqrt() / r;
        if out < 0.28 {
            c.shade(x, y, blend(WHITE, tint, 0.3), 1.0);
        } else {
            c.haze(x, y, tint, 0.9 * (1.0 - out));
        }
    });
}

// A dead ship

/// One piece of a hull, in the ship's own frame: x runs aft to bow, y is
/// abeam, both in dots.
#[derive(Clone, Copy)]
enum Part {
    /// A plated body, `aft` and `bow` half as wide as it is there.
    Hull {
        from: f32,
        to: f32,
        y: f32,
        aft: f32,
        bow: f32,
    },
    /// A round body.
    Pod {
        x: f32,
        y: f32,
        long: f32,
        wide: f32,
    },
    /// An open wheel.
    Wheel { x: f32, y: f32, r: f32, thick: f32 },
    /// A flat panel, a grid of cells in a thin frame.
    Panel {
        from: f32,
        to: f32,
        low: f32,
        high: f32,
    },
}

/// How a point of a part looks: which way it faces abeam, and its make.
#[derive(Clone, Copy)]
enum Plate {
    Skin(f32),
    Grid(bool),
}

impl Part {
    fn at(self, x: f32, y: f32) -> Option<Plate> {
        match self {
            Part::Hull {
                from,
                to,
                y: middle,
                aft,
                bow,
            } => {
                let t = (x - from) / (to - from);
                let half = mix(aft, bow, t);
                let off = (y - middle) / half.max(0.1);
                match (0.0..=1.0).contains(&t) && off.abs() <= 1.0 {
                    true => Some(Plate::Skin(off)),
                    false => None,
                }
            }
            Part::Pod {
                x: px,
                y: py,
                long,
                wide,
            } => {
                let (u, v) = ((x - px) / long, (y - py) / wide);
                match u * u + v * v <= 1.0 {
                    true => Some(Plate::Skin(v)),
                    false => None,
                }
            }
            Part::Wheel {
                x: px,
                y: py,
                r,
                thick,
            } => {
                let (u, v) = (x - px, y - py);
                let out = (u * u + v * v).sqrt() - r;
                match out.abs() <= thick {
                    true => Some(Plate::Skin((out / thick) * (v / r).signum())),
                    false => None,
                }
            }
            Part::Panel {
                from,
                to,
                low,
                high,
            } => match (from..=to).contains(&x) && (low..=high).contains(&y) {
                true => Some(Plate::Grid(
                    (x - from) as i32 % 4 == 3 || (y - low) as i32 % 4 == 3,
                )),
                false => None,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum Class {
    Hauler,
    Dart,
    Wheel,
    Liner,
    Sailer,
    Whale,
    Fortress,
}

/// The parts of a ship about sixty dots long, topmost first.
fn ship(rng: &mut Rng) -> Vec<Part> {
    let hull = |from, to, y, aft, bow| Part::Hull {
        from,
        to,
        y,
        aft,
        bow,
    };
    let mut parts = Vec::new();
    match rng.pick(&[
        Class::Hauler,
        Class::Dart,
        Class::Wheel,
        Class::Liner,
        Class::Sailer,
        Class::Whale,
        Class::Fortress,
    ]) {
        Class::Hauler => {
            let pitch = rng.range(6.5, 10.0);
            let deep = rng.range(5.0, 9.0);
            let mut x = -17.0;
            while x + pitch < 17.0 {
                for side in [-1.0, 1.0] {
                    if rng.chance(0.85) {
                        parts.push(hull(
                            x,
                            x + pitch - 1.5,
                            side * (2.0 + deep / 2.0),
                            deep / 2.0,
                            deep / 2.0,
                        ));
                    }
                }
                x += pitch;
            }
            parts.push(hull(17.0, 28.0, 0.0, 6.0, 3.0));
            parts.push(hull(-26.0, -18.0, 0.0, 7.0, 5.0));
            parts.push(hull(-30.0, -26.0, -4.0, 2.8, 1.8));
            parts.push(hull(-30.0, -26.0, 4.0, 2.8, 1.8));
            parts.push(hull(-20.0, 20.0, 0.0, 1.3, 1.3));
        }
        Class::Dart => {
            let wide = rng.range(9.0, 16.0);
            let notch = rng.range(-14.0, 0.0);
            parts.push(hull(-8.0, 10.0, 0.0, 3.0, 1.0));
            parts.push(hull(-24.0, 30.0, 0.0, wide * 0.45, 0.4));
            parts.push(hull(-26.0, notch + 12.0, 0.0, wide, 1.0));
            for y in [-0.55, 0.0, 0.55] {
                parts.push(hull(-30.0, -26.0, wide * y, 2.4, 1.6));
            }
        }
        Class::Wheel => {
            let r = rng.range(13.0, 18.0);
            parts.push(Part::Pod {
                x: 0.0,
                y: 0.0,
                long: 5.0,
                wide: 5.0,
            });
            parts.push(Part::Wheel {
                x: 0.0,
                y: 0.0,
                r,
                thick: rng.range(1.8, 3.2),
            });
            parts.push(hull(-r, r, 0.0, 0.9, 0.9));
            parts.push(hull(-0.9, 0.9, 0.0, r, r));
            parts.push(hull(-29.0, -r, 0.0, 3.4, 1.4));
            if rng.chance(0.6) {
                parts.push(hull(r, 27.0, 0.0, 1.0, 1.0));
                parts.push(Part::Panel {
                    from: 21.0,
                    to: 28.0,
                    low: -10.0,
                    high: 10.0,
                });
            }
        }
        Class::Liner => {
            let r = rng.range(9.0, 14.0);
            let nacelle = rng.range(8.0, 12.0);
            parts.push(Part::Pod {
                x: 29.0 - r * 1.2,
                y: 0.0,
                long: 3.5,
                wide: 3.0,
            });
            parts.push(Part::Pod {
                x: 29.0 - r * 1.2,
                y: 0.0,
                long: r * 1.2,
                wide: r,
            });
            for side in [-1.0, 1.0] {
                parts.push(hull(-30.0, -4.0, side * nacelle, 2.2, 2.8));
                parts.push(hull(
                    -18.0,
                    -13.0,
                    side * nacelle / 2.0,
                    nacelle / 2.0,
                    nacelle / 2.0,
                ));
            }
            parts.push(hull(-22.0, 14.0, 0.0, 3.2, 4.4));
        }
        Class::Sailer => {
            parts.push(hull(22.0, 30.0, 0.0, 3.4, 0.6));
            parts.push(hull(-30.0, -22.0, 0.0, 3.6, 2.4));
            parts.push(hull(-24.0, 24.0, 0.0, 1.4, 1.4));
            let tall = rng.range(11.0, 18.0);
            let mut x = -19.0;
            for _ in 0..rng.whole(2, 3) {
                let wide = rng.range(9.0, 12.5);
                let shrink = rng.range(0.65, 1.0);
                for side in [-1.0f32, 1.0] {
                    let far = side * tall * shrink;
                    parts.push(Part::Panel {
                        from: x,
                        to: x + wide,
                        low: (side * 3.0).min(far),
                        high: (side * 3.0).max(far),
                    });
                }
                x += wide + 2.5;
            }
        }
        Class::Whale => {
            let wide = rng.range(8.0, 13.0);
            parts.push(Part::Pod {
                x: 14.0,
                y: -wide * 0.35,
                long: 6.0,
                wide: 3.0,
            });
            parts.push(Part::Pod {
                x: 4.0,
                y: 0.0,
                long: 26.0,
                wide,
            });
            parts.push(hull(-28.0, -14.0, 0.0, wide * 1.1, wide * 0.3));
        }
        Class::Fortress => {
            let mut x = -26.0;
            while x < 26.0 {
                let long = rng.range(6.0, 13.0);
                let half = rng.range(4.0, 11.0) * mix(1.0, 0.55, (x + 26.0) / 52.0);
                if rng.chance(0.6) {
                    parts.push(hull(x + long * 0.3, x + long * 0.7, -half - 2.0, 2.5, 1.5));
                }
                parts.push(hull(x, x + long, 0.0, half, half * rng.range(0.75, 1.0)));
                x += long;
            }
            parts.push(hull(-30.0, -26.0, 0.0, 5.0, 3.5));
        }
    }
    parts
}

/// Where a broken-off length of the ship has drifted to.
struct Fragment {
    from: f32,
    to: f32,
    dx: f32,
    dy: f32,
    turn: f32,
}

fn wreck(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(rng.pick(&[Screen::Even, Screen::Grain, Screen::Even]));
    sky(&mut c, rng);
    if rng.chance(0.4) {
        // It came to rest over somewhere.
        let ball = frame(rng, &[Framing::Horizon, Framing::Far, Framing::Horizon]);
        let sun = sun_for(rng, ball);
        let lamp = Lamp {
            sun,
            dusk: 0.0,
            soft: 0.1,
        };
        let skin = any_skin(rng, ball.nearness());
        let spin = ball.turned(rng, 1.0);
        let dim: Skin = Box::new(move |p| {
            let ground = skin(p);
            Ground {
                tint: scale(ground.tint, 0.6),
                albedo: ground.albedo * 0.5,
                glow: ground.glow * 0.5,
                ..ground
            }
        });
        globe(&mut c, ball, lamp, spin, &dim);
    }
    let parts = ship(rng);
    let paint = hsl(
        rng.pick(&[210.0, 30.0, 12.0, 190.0, 150.0, 48.0]),
        rng.range(0.08, 0.4),
        rng.range(0.66, 0.8),
    );
    let trim = hsl(rng.range(0.0, 360.0), 0.65, 0.6);
    // What it burned with or what grew on it since.
    let rust = rng.pick(&[
        [0.85, 0.42, 0.15],
        [0.76, 0.3, 0.2],
        [0.3, 0.62, 0.52],
        [0.45, 0.47, 0.55],
        [0.62, 0.38, 0.7],
        [0.72, 0.62, 0.25],
    ]);
    let ember = hsl(rng.range(8.0, 40.0), 1.0, 0.62);
    let hot = rng.chance(0.45);
    let (rip, holes, stain) = (rng.noise(), rng.noise(), rng.noise());
    let decay = rng.range(0.76, 1.0);
    let size = rng.range(0.85, 1.1);
    let turn = rng.range(-0.75, 0.75) + rng.pick(&[0.0, PI]);
    let middle = (32.0 + rng.range(-4.0, 4.0), 24.0 + rng.range(-4.0, 4.0));
    let first = rng.range(-13.0, 13.0);
    let mut cuts = vec![-60.0, first];
    if rng.chance(0.45) {
        cuts.push(first + rng.range(9.0, 17.0));
    }
    cuts.push(60.0);
    let gap = rng.range(3.0, 7.0);
    let fragments: Vec<Fragment> = cuts
        .windows(2)
        .enumerate()
        .map(|(i, cut)| Fragment {
            from: cut[0],
            to: cut[1],
            dx: (i as f32 - (cuts.len() - 2) as f32 / 2.0) * gap,
            dy: rng.range(-4.5, 4.5),
            turn: rng.sign() * rng.range(0.08, 0.42),
        })
        .collect();
    let overhead = rng.sign() * rng.range(0.35, 0.9);
    let (s, co) = turn.sin_cos();
    let mut hull = Vec::new();
    c.each(|_, x, y, fx, fy| {
        let (dx, dy) = ((fx - middle.0) / size, (fy - middle.1) / size);
        let (u, v) = (dx * co + dy * s, dy * co - dx * s);
        for piece in &fragments {
            // Each length turns about the end it broke at.
            let hinge = match piece.from < -50.0 {
                true => piece.to,
                false => piece.from,
            };
            let (ps, pc) = piece.turn.sin_cos();
            let (pu, pv) = (u - piece.dx - hinge, v - piece.dy);
            let (u, v) = (pu * pc + pv * ps + hinge, pv * pc - pu * ps);
            let tear = (rip.flat(v / 2.6, piece.to) - 0.5) * 7.0;
            let start = (rip.flat(v / 2.6, piece.from) - 0.5) * 7.0;
            let edge = (u - piece.from - start).min(piece.to + tear - u);
            if edge < 0.0 {
                continue;
            }
            let Some(plate) = parts.iter().find_map(|part| part.at(u, v)) else {
                continue;
            };
            let gone = holes.rough([u / 6.0, v / 4.5, 0.5]) > decay;
            let bare = edge < 2.5 || gone;
            let frame = u.floor() as i32 % 3 == 0;
            let burning = hot && edge < 1.6;
            if burning {
                hull.push((x, y, ember, 0.9));
                return;
            }
            let (tint, light) = match plate {
                Plate::Skin(off) => {
                    let round = (off * 1.35 - overhead).cos().max(0.0);
                    let seam = (u.floor() as i32).rem_euclid(7) == 0;
                    let stripe = (0.2..0.55).contains(&off) && stain.flat(u / 9.0, 4.0) > 0.55;
                    let worn = stain.rough([u / 8.0, v / 7.0, 2.5]);
                    let tint = match (worn > 0.7, stripe) {
                        (true, _) => rust,
                        (false, true) => trim,
                        (false, false) => paint,
                    };
                    match (bare, frame, seam) {
                        (true, true, _) => (rust, 0.8),
                        (true, false, _) => (rust, 0.12),
                        (false, _, true) => (tint, 0.25 * round),
                        (false, _, false) => (tint, 0.22 + 0.9 * round),
                    }
                }
                Plate::Grid(line) => match (gone, line) {
                    (true, _) => continue,
                    (false, true) => (paint, 1.0),
                    (false, false) => (trim, 0.4),
                },
            };
            hull.push((x, y, tint, light));
            return;
        }
    });
    // A dark edge first, so it stands clear of whatever is behind it.
    for (x, y, tint, _) in &hull {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            c.shade(x + dx, y + dy, *tint, 0.0);
        }
    }
    for (x, y, tint, light) in hull {
        c.shade(x, y, tint, light);
    }
    // What came out of it, thickest near the break.
    let (bx, by) = (middle.0 + first * size * co, middle.1 + first * size * s);
    for _ in 0..rng.whole(6, 22) {
        let (sin, cos) = rng.range(0.0, TAU).sin_cos();
        let out = 3.0 + 26.0 * rng.unit() * rng.unit();
        let (x, y) = ((bx + cos * out) as i32, (by + sin * out) as i32);
        let tint = rng.pick(&[paint, paint, rust, trim]);
        for _ in 0..rng.whole(1, 4) {
            c.shade(x + rng.whole(0, 1), y + rng.whole(0, 1), tint, 1.0);
        }
    }
    // Someone left a light on.
    let lamp = rng.pick(&[
        [1.0, 0.25, 0.2],
        [1.0, 0.82, 0.35],
        [0.35, 1.0, 0.6],
        [0.4, 0.85, 1.0],
    ]);
    let mut left = rng.whole(1, 4);
    for _ in 0..200 {
        let (x, y) = (rng.whole(8, 55), rng.whole(6, 41));
        let solid =
            matches!(c.dots[(y * DOTS_X + x) as usize], Dot::Matter { light, .. } if light > 0.3);
        if solid && left > 0 {
            c.spark(x, y, lamp);
            left -= 1;
        }
    }
    c
}

// Something built

/// The stone a ruin is made of and how the light falls on it.
struct Stone {
    lit: Tint,
    dark: Tint,
    /// 1 when the light comes from the right, -1 from the left.
    side: f32,
    wear: Noise,
}

impl Stone {
    /// Draws whatever `inside` covers, by the light it gives each point.
    fn carve(&self, c: &mut Canvas, inside: impl Fn(f32, f32) -> Option<f32>) {
        c.each(|c, x, y, fx, fy| {
            if let Some(light) = inside(fx, fy) {
                let grit = 0.78 + 0.4 * self.wear.flat(fx / 1.7, fy / 1.7);
                let tint = blend(self.dark, self.lit, step(0.2, 0.7, light));
                c.shade(x, y, tint, light * grit);
            }
        });
    }

    /// Light across a round or square face, `u` 0 at its left and 1 at its right.
    fn face(&self, u: f32) -> f32 {
        let toward = match self.side > 0.0 {
            true => u,
            false => 1.0 - u,
        };
        0.14 + 0.92 * step(0.15, 0.75, toward)
    }

    /// An upright block with a broken top.
    fn block(&self, c: &mut Canvas, from: f32, to: f32, top: f32, base: f32, broken: f32) {
        self.carve(c, |x, y| {
            let top = top + (self.wear.flat(x / 1.9, top) - 0.2) * broken;
            match (from..to).contains(&x) && (top..base).contains(&y) {
                true => Some(self.face((x - from) / (to - from))),
                false => None,
            }
        });
    }
}

#[derive(Clone, Copy)]
enum Built {
    Colonnade,
    Pyramids,
    Monoliths,
    Gate,
    Dome,
    City,
    Colossus,
    Aqueduct,
    Spire,
}

#[derive(Clone, Copy)]
enum Floor {
    Sand,
    Crags,
    Water,
    Paving,
}

fn ruin(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(rng.pick(&[Screen::Even, Screen::Even, Screen::Grain, Screen::Lines]));
    let level = rng.range(33.0, 40.0);
    let count = rng.whole(8, 40);
    stars(&mut c, rng, count);
    let side = rng.sign();
    let sun = [side * 0.75, -0.35, rng.range(-0.3, 0.55)];
    ruin_sky(&mut c, rng, level, unit(sun));
    let hue =
        rng.pick(&[32.0, 42.0, 18.0, 200.0, 265.0, 345.0, 150.0, 220.0]) + rng.range(-8.0, 8.0);
    let stone = Stone {
        lit: hsl(hue, rng.range(0.15, 0.6), rng.range(0.7, 0.82)),
        dark: hsl(hue + rng.pick(&[0.0, 30.0, 180.0]), 0.35, 0.5),
        side,
        wear: rng.noise(),
    };
    let glow = hsl(rng.pick(&[180.0, 45.0, 140.0, 300.0, 15.0]), 1.0, 0.68);
    let floor = rng.pick(&[
        Floor::Sand,
        Floor::Sand,
        Floor::Crags,
        Floor::Water,
        Floor::Water,
        Floor::Paving,
    ]);
    raise(&mut c, rng, &stone, level, glow);
    lay_floor(&mut c, rng, floor, level, &stone);
    c
}

/// What hangs over a ruin: a great moon, a low sun, a ringed neighbour.
fn ruin_sky(c: &mut Canvas, rng: &mut Rng, level: f32, sun: V3) {
    let lamp = Lamp {
        sun,
        dusk: 0.0,
        soft: 0.1,
    };
    let x = rng.range(6.0, 58.0);
    match rng.whole(0, 5) {
        0 | 1 => {
            let ball = Ball {
                x,
                y: rng.range(6.0, 24.0),
                r: rng.range(6.0, 17.0),
            };
            let skin = any_skin(rng, 1.0);
            let spin = Spin::leaning(rng, 1.0);
            globe(c, ball, lamp, spin, &skin);
        }
        2 => {
            let ball = Ball {
                x,
                y: rng.range(8.0, 18.0),
                r: rng.range(4.0, 8.0),
            };
            let open = rng.range(0.15, 0.4);
            let rings = Rings::new(rng, open, 1.35, 2.3);
            let skin = gas_skin(rng, 1.0);
            let spin = Spin::leaning(rng, 0.5);
            rings.draw(c, ball, lamp, false);
            globe(c, ball, lamp, spin, &skin);
            rings.draw(c, ball, lamp, true);
        }
        3 => {
            // A setting sun, sliced by the haze it sits in.
            let r = rng.range(8.0, 15.0);
            let y0 = level - r * rng.range(0.2, 0.9);
            let hot = hsl(rng.range(5.0, 50.0), 1.0, 0.65);
            c.each(|c, px, py, fx, fy| {
                let inside = (fx - x).powi(2) + (fy - y0).powi(2) < r * r;
                let cut = fy > y0 && (fy - y0) as i32 % 4 == 3;
                if inside && !cut {
                    c.shade(
                        px,
                        py,
                        blend(hot, [1.0, 0.95, 0.7], (y0 + r - fy) / r / 3.0),
                        0.95,
                    );
                }
            });
        }
        4 => {
            for _ in 0..rng.whole(2, 3) {
                let ball = Ball {
                    x: rng.range(4.0, 60.0),
                    y: rng.range(4.0, 18.0),
                    r: rng.range(2.0, 5.0),
                };
                let skin = rock_skin(rng, 1.0);
                let spin = Spin::any(rng);
                globe(c, ball, lamp, spin, &skin);
            }
        }
        _ => {
            let hue = rng.range(0.0, 360.0);
            nebula(c, rng, hsl(hue, 0.7, 0.45), hsl(hue + 60.0, 0.7, 0.45), 0.5);
        }
    }
    let dusk = hsl(
        rng.pick(&[20.0, 340.0, 200.0, 275.0, 160.0, 45.0]),
        0.75,
        0.5,
    );
    let tall = rng.range(5.0, 20.0);
    c.each(|c, x, y, _, fy| c.haze(x, y, dusk, 0.5 * (1.0 - (level - fy) / tall)));
}

fn raise(c: &mut Canvas, rng: &mut Rng, stone: &Stone, level: f32, glow: Tint) {
    let base = level + 3.0;
    match rng.pick(&[
        Built::Colonnade,
        Built::Pyramids,
        Built::Monoliths,
        Built::Gate,
        Built::Dome,
        Built::City,
        Built::Colossus,
        Built::Aqueduct,
        Built::Spire,
    ]) {
        Built::Colonnade => {
            let wide = rng.range(3.0, 5.0);
            let pitch = wide + rng.range(3.0, 5.5);
            let count = rng.whole(4, 7);
            let left = rng.range(3.0, (61.0 - count as f32 * pitch).max(4.0));
            let top = level - rng.range(17.0, 27.0);
            let whole: Vec<bool> = (0..count).map(|_| rng.chance(0.62)).collect();
            for (i, whole) in whole.iter().enumerate() {
                let x = left + i as f32 * pitch;
                match whole {
                    true => {
                        stone.block(c, x, x + wide, top, base, 0.0);
                        stone.block(c, x - 1.0, x + wide + 1.0, top, top + 2.0, 0.0);
                    }
                    false => {
                        let stump = level - rng.range(3.0, 15.0);
                        stone.block(c, x, x + wide, stump, base, 4.0);
                    }
                }
            }
            for (i, pair) in whole.windows(2).enumerate() {
                if pair[0] && pair[1] {
                    let x = left + i as f32 * pitch;
                    stone.block(
                        c,
                        x - 1.0,
                        x + pitch + wide + 1.0,
                        top - 4.0,
                        top - 1.0,
                        2.0,
                    );
                }
            }
            stone.block(
                c,
                left - 4.0,
                left + count as f32 * pitch,
                level - 2.0,
                base,
                0.0,
            );
        }
        Built::Pyramids => {
            let stepped = rng.chance(0.5);
            let door = rng.chance(0.6);
            let main = rng.range(16.0, 46.0);
            for i in 0..rng.whole(1, 3) {
                let (x, tall) = match i {
                    0 => (main, rng.range(18.0, 29.0)),
                    _ => (rng.range(4.0, 60.0), rng.range(7.0, 14.0)),
                };
                let slope = rng.range(0.75, 1.35);
                let apex = level - tall;
                let ridge = -stone.side * rng.range(0.1, 0.5);
                let blunt = rng.range(0.0, 4.0);
                stone.carve(c, |px, py| {
                    let deep = match stepped {
                        true => ((py - apex) / 4.0).floor() * 4.0 + 2.0,
                        false => py - apex,
                    };
                    let bite = stone.wear.flat(px / 3.0, py / 2.0) * 3.0;
                    let half = deep * slope - bite * 0.5;
                    let off = px - x;
                    if py > base || deep < blunt || off.abs() > half {
                        return None;
                    }
                    let lit = (off - ridge * half) * stone.side > 0.0;
                    let course = (py - apex) as i32 % 4 == 0;
                    Some(match (lit, course) {
                        (true, true) => 0.5,
                        (true, false) => 1.0,
                        (false, true) => 0.1,
                        (false, false) => 0.3,
                    })
                });
                if i == 0 && door {
                    for dy in 0..4 {
                        for dx in -1..=1 {
                            c.spark(x as i32 + dx, level as i32 - dy, glow);
                        }
                    }
                }
            }
        }
        Built::Monoliths => {
            let count = rng.whole(1, 6);
            let pitch = 58.0 / count as f32;
            let written = rng.chance(0.75);
            for i in 0..count {
                let x = 3.0 + (i as f32 + rng.range(0.25, 0.75)) * pitch;
                let tall = match count {
                    1 | 2 => rng.range(22.0, 32.0),
                    _ => rng.range(9.0, 26.0),
                };
                let half = (tall * rng.range(0.13, 0.24)).max(2.0);
                let lean = rng.range(-0.22, 0.22);
                stone.carve(c, |px, py| {
                    let up = level - py;
                    let off = (px - x - up * lean) / half;
                    let slant = tall - (off + 1.0) * half * 0.35;
                    match off.abs() <= 1.0 && up < slant && py < base {
                        true => Some(match off * stone.side > 0.45 {
                            true => 1.05,
                            false => 0.34,
                        }),
                        false => None,
                    }
                });
                if written {
                    let mut up = 5.0;
                    while up < tall - 5.0 {
                        for dx in [-1.0, 0.0, 1.0] {
                            if rng.chance(0.55) {
                                let at = x + up * lean + dx - stone.side * half * 0.3;
                                c.spark(at as i32, (level - up) as i32, glow);
                            }
                        }
                        up += 2.0;
                    }
                }
            }
        }
        Built::Gate => {
            let r = rng.range(11.0, 17.0);
            let thick = rng.range(2.2, 4.2);
            let (x, y) = (rng.range(20.0, 44.0), level - r * rng.range(0.55, 0.95));
            let lost = rng.range(0.0, TAU);
            let missing = rng.range(0.0, 0.7);
            let alive = rng.chance(0.55);
            let swirl = rng.noise();
            c.each(|c, px, py, fx, fy| {
                let (dx, dy) = (fx - x, fy - y);
                let out = (dx * dx + dy * dy).sqrt();
                if out < r - thick && alive {
                    let v = swirl.flat(out / 3.0 + dy.atan2(dx) * 1.3, out / 5.0);
                    c.haze(
                        px,
                        py,
                        blend(glow, WHITE, v * 0.4),
                        0.15 + 0.7 * v * out / r,
                    );
                }
            });
            stone.carve(c, |px, py| {
                let (dx, dy) = (px - x, py - y);
                let out = (dx * dx + dy * dy).sqrt();
                let turn = dy.atan2(dx);
                let off = ((turn - lost + PI).rem_euclid(TAU) - PI).abs();
                if (out - r).abs() > thick || off < missing || py > base {
                    return None;
                }
                let joint = (turn / TAU * 18.0).rem_euclid(1.0) < 0.12;
                Some(match joint {
                    true => 0.05,
                    false => stone.face(0.5 + (dx - dy * 0.6) / out * 0.5 * (out - r).signum()),
                })
            });
            let step_up = level - 3.0;
            stone.block(c, x - r - 5.0, x + r + 5.0, step_up, base, 1.0);
        }
        Built::Dome => {
            let r = rng.range(14.0, 23.0);
            let x = rng.range(20.0, 44.0);
            let squat = rng.range(0.8, 1.15);
            let shell = rng.range(0.3, 0.62);
            let inside = rng.chance(0.6);
            c.each(|c, px, py, fx, fy| {
                let out = (((fx - x) / 5.0).powi(2) + ((fy - level) / 6.0).powi(2)).sqrt();
                if inside && fy < level {
                    c.haze(px, py, glow, 0.9 - out * 0.6);
                }
            });
            stone.carve(c, |px, py| {
                let (u, v) = ((px - x) / r, (level - py) / (r * squat));
                let out = (u * u + v * v).sqrt();
                if out > 1.0 || py > base {
                    return None;
                }
                // Meridians bunch up toward the sides, as they do on a dome.
                let along = u / (1.0 - v * v).max(0.02).sqrt();
                let ribs = (along.clamp(-1.0, 1.0).asin() * 3.6).rem_euclid(1.0) < 0.22;
                let hoops = (v * 4.2).rem_euclid(1.0) < 0.16;
                let covered = stone.wear.rough([px / 8.0, py / 6.0, 4.0]) < shell;
                match (covered, ribs || hoops || out > 0.95) {
                    (true, true) => Some(stone.face(u * 0.5 + 0.5) * 0.45),
                    (true, false) => Some(stone.face(u * 0.5 + 0.5)),
                    (false, true) => Some(0.9),
                    (false, false) => None,
                }
            });
            for side in [-1.0, 1.0] {
                if rng.chance(0.6) {
                    let at = x + side * (r + 5.0);
                    let top = level - rng.range(8.0, 28.0);
                    stone.block(c, at - 2.0, at + 2.0, top, base, 4.0);
                }
            }
        }
        Built::City => {
            let peak = rng.range(12.0, 52.0);
            let lit = rng.chance(0.5);
            let distant = Stone {
                lit: scale(stone.dark, 0.8),
                dark: scale(stone.dark, 0.6),
                side: stone.side,
                wear: rng.noise(),
            };
            for (stone, count, low, high) in [(&distant, 13, 6.0, 20.0), (stone, 9, 6.0, 30.0)] {
                for _ in 0..count {
                    let x = rng.range(-2.0, 62.0);
                    let near = 1.0 - ((x - peak).abs() / 44.0).min(0.85);
                    let tall = low + (high - low) * near * rng.range(0.55, 1.0);
                    let wide = rng.range(3.0, 7.5);
                    let (top, broken) = (level - tall, rng.range(0.0, 8.0));
                    stone.block(c, x, x + wide, top, base, broken);
                    let mut y = top + broken + 2.0;
                    while y < level - 1.0 {
                        for dx in (1..wide as i32).step_by(2) {
                            match lit && rng.chance(0.06) {
                                true => c.spark(x as i32 + dx, y as i32, glow),
                                false => c.shade(x as i32 + dx, y as i32, stone.dark, 0.0),
                            }
                        }
                        y += 3.0;
                    }
                }
            }
        }
        Built::Colossus => {
            let tall = rng.range(16.0, 20.0);
            let wide = tall * rng.range(0.66, 0.8);
            let (x, y) = (rng.range(18.0, 46.0), level - tall * rng.range(0.6, 0.85));
            let (s, co) = rng.range(-0.38, 0.38).sin_cos();
            let crown = rng.chance(0.6);
            let gaze = rng.chance(0.4);
            let crack = rng.noise();
            stone.carve(c, |px, py| {
                let (dx, dy) = (px - x, py - y);
                let (u, v) = ((dx * co + dy * s) / wide, (dy * co - dx * s) / tall);
                let jaw = 1.0 - 0.3 * step(0.2, 1.0, v);
                let k = (u / jaw).powi(2) + v * v;
                if k > 1.0 || py > base {
                    return None;
                }
                let round = stone.face(0.5 + u / jaw * 0.55);
                let eye = ((u.abs() - 0.42) / 0.24).powi(2) + ((v + 0.08) / 0.13).powi(2) < 1.0;
                let brow = (u.abs() - 0.4).abs() < 0.28 && (-0.3..-0.2).contains(&v);
                let nose = (-0.2..0.32).contains(&v) && u.abs() < 0.07 + (v + 0.2) * 0.2;
                let mouth = (0.5..0.58).contains(&v) && u.abs() < 0.3;
                let lip = (0.58..0.68).contains(&v) && u.abs() < 0.22;
                let band = crown && v < -0.52;
                if crack.vein([px / 14.0, py / 14.0, 0.5], 0.02) > 0.3 {
                    return Some(0.0);
                }
                Some(if eye || mouth {
                    0.0
                } else if nose {
                    match u * stone.side > -0.02 {
                        true => 1.1,
                        false => 0.05,
                    }
                } else if brow || lip {
                    1.0
                } else if band {
                    match ((u * 9.0).floor() as i32).rem_euclid(2) == 0 {
                        true => 1.0,
                        false => 0.15,
                    }
                } else {
                    0.25 + round * 0.65
                })
            });
            if gaze {
                for side in [-0.4, 0.4] {
                    let (u, v) = (side * wide, -0.08 * tall);
                    let (ex, ey) = ((x + u * co - v * s) as i32, (y + u * s + v * co) as i32);
                    c.spark(ex, ey, glow);
                    c.spark(ex + 1, ey, glow);
                }
            }
        }
        Built::Aqueduct => {
            let span = rng.range(9.0, 15.0);
            let pier = rng.range(2.5, 4.0);
            let top = level - rng.range(14.0, 25.0);
            let deck = rng.range(2.5, 4.0);
            let storeys = rng.pick(&[1.0, 2.0]);
            let high = (level - top) / storeys;
            let (gap, lost) = (rng.range(12.0, 52.0), rng.range(3.0, 9.0));
            let shift = rng.range(0.0, span);
            stone.carve(c, |px, py| {
                let ragged = lost + (stone.wear.flat(9.0, py / 2.5) - 0.5) * 8.0;
                let sunk = (py - top) / (level - top);
                if py < top || py > base || (px - gap).abs() < ragged * (1.3 - sunk) {
                    return None;
                }
                let up = (py - top) % high;
                let u = (px + shift).rem_euclid(span);
                let half = (span - pier) / 2.0;
                let off = (u - pier - half) / half;
                let rise = deck + half * (1.0 - (1.0 - off * off).max(0.0).sqrt());
                if u > pier && up > rise {
                    return None;
                }
                Some(match (up < 1.0, u <= pier) {
                    (true, _) => 1.05,
                    (false, true) => stone.face(u / pier),
                    (false, false) => 0.5,
                })
            });
        }
        Built::Spire => {
            let x = rng.range(16.0, 48.0);
            let foot = rng.range(6.0, 11.0);
            let tall = level - rng.range(1.0, 7.0);
            let tight = rng.range(3.5, 7.0);
            let lean = rng.range(-0.12, 0.12);
            let snapped = rng.range(0.1, 0.45);
            let lamp = rng.chance(0.5);
            stone.carve(c, |px, py| {
                let up = (level - py) / tall;
                let half = foot * (1.0 - up * 0.93).max(0.0).powf(1.3);
                let off = (px - x - up * tall * lean) / half.max(0.6);
                let jagged = 1.0 - snapped * 0.4 - stone.wear.flat(px, 2.0) * 0.12;
                if off.abs() > 1.0 || up > jagged || py > base {
                    return None;
                }
                // One long ramp winds up the outside.
                let ramp = ((level - py) / tight + off * 0.4).rem_euclid(1.0) < 0.3;
                Some(match ramp {
                    true => 0.05,
                    false => stone.face(0.5 + off * 0.5),
                })
            });
            if lamp {
                let up = tall * rng.range(0.4, 0.55);
                for dy in 0..2 {
                    c.spark((x + up * lean) as i32, (level - up) as i32 + dy, glow);
                }
            }
            for _ in 0..rng.whole(0, 5) {
                let at = rng.range(2.0, 62.0);
                let half = rng.range(1.5, 4.0);
                let top = level - rng.range(2.0, 9.0);
                stone.block(c, at - half, at + half, top, base, 3.0);
            }
        }
    }
}

fn lay_floor(c: &mut Canvas, rng: &mut Rng, floor: Floor, level: f32, stone: &Stone) {
    let n = rng.noise();
    let tint = match rng.chance(0.5) {
        true => blend(stone.lit, stone.dark, 0.4),
        false => stone_tint(rng),
    };
    let bow = rng.range(0.0, 3.5);
    let curve = move |x: f32| level + bow * ((x - 32.0) / 32.0).powi(2);
    match floor {
        Floor::Sand => {
            let tight = rng.range(0.7, 1.5);
            c.each(|c, x, y, fx, fy| {
                let top = curve(fx) - n.flat(fx / 11.0, 0.0) * 3.0;
                if fy > top {
                    let deep = (fy - top) / (48.0 - top);
                    let wave = (fy * tight + n.flat(fx / 9.0, fy / 5.0) * 7.0).sin();
                    c.shade(x, y, tint, (0.62 + 0.3 * wave) * (1.0 - 0.55 * deep));
                }
            });
        }
        Floor::Crags => c.each(|c, x, y, fx, fy| {
            let top = curve(fx) - n.flat(fx / 4.0, 0.0) * 6.0;
            if fy > top {
                let slab = n.flat(fx / 3.5, fy / 1.8);
                let rim = match fy - top < 1.5 {
                    true => 0.5,
                    false => 0.0,
                };
                c.shade(x, y, tint, step(0.3, 0.8, slab) * 0.8 + rim);
            }
        }),
        Floor::Water => {
            let sea = hsl(rng.range(180.0, 260.0), 0.6, 0.6);
            let above = c.dots.clone();
            c.each(|c, x, y, fx, fy| {
                if fy <= level {
                    return;
                }
                let deep = fy - level;
                let sway = (n.flat(3.0, fy / 1.4) - 0.5) * deep * 0.5;
                let (sx, sy) = ((fx + sway).floor() as i32, (level - deep * 1.6) as i32);
                let mirrored = Canvas::place(sx, sy).map(|at| above[at]);
                let calm = n.flat(fx / 9.0, fy / 1.1) > 0.72;
                match mirrored {
                    Some(Dot::Matter { tint, light, .. }) => {
                        c.shade(x, y, blend(tint, sea, 0.35), light.min(1.0) * 0.6)
                    }
                    Some(Dot::Glow { tint }) => c.shade(x, y, tint, 0.5),
                    Some(Dot::Sky) | None => c.shade(
                        x,
                        y,
                        sea,
                        match calm || deep < 1.0 {
                            true => 0.6,
                            false => 0.05,
                        },
                    ),
                }
            });
        }
        Floor::Paving => {
            let vanish = 32.0 + rng.range(-20.0, 20.0);
            c.each(|c, x, y, fx, fy| {
                if fy > level {
                    let deep = (fy - level + 1.0) / 6.0;
                    let across =
                        ((fx - vanish) / deep / 9.0).rem_euclid(1.0) < 0.14 / deep.min(1.0);
                    let down = (6.0 / deep).rem_euclid(1.0) < 0.18;
                    let lost = n.flat(fx / 5.0, fy / 3.0) > 0.68;
                    c.shade(
                        x,
                        y,
                        tint,
                        match (lost, across || down) {
                            (true, _) => 0.08,
                            (false, true) => 0.15,
                            (false, false) => 0.72,
                        },
                    );
                }
            });
        }
    }
}

// A thing that should not be there

#[derive(Clone, Copy)]
enum Wrong {
    Hole,
    Solid,
    Sliced,
    Eye,
    Letters,
    Lattice,
    Triangle,
    Torn,
    Ripples,
    Door,
}

fn anomaly(rng: &mut Rng) -> Canvas {
    let mut c = Canvas::new(Screen::any(rng));
    let hue =
        rng.pick(&[300.0, 280.0, 325.0, 120.0, 165.0, 185.0, 0.0, 55.0]) + rng.range(-10.0, 10.0);
    let near = hsl(hue, 0.95, 0.68);
    let far = hsl(hue + rng.pick(&[60.0, 120.0, 180.0, -60.0]), 0.9, 0.62);
    match rng.pick(&[
        Wrong::Hole,
        Wrong::Solid,
        Wrong::Solid,
        Wrong::Solid,
        Wrong::Sliced,
        Wrong::Eye,
        Wrong::Letters,
        Wrong::Lattice,
        Wrong::Triangle,
        Wrong::Torn,
        Wrong::Ripples,
        Wrong::Door,
    ]) {
        Wrong::Hole => hole(&mut c, rng, near, far),
        Wrong::Solid => {
            let count = rng.whole(5, 50);
            stars(&mut c, rng, count);
            solid(&mut c, rng, near, far);
        }
        Wrong::Sliced => sliced(&mut c, rng, near),
        Wrong::Eye => eye(&mut c, rng, near, far),
        Wrong::Letters => letters(&mut c, rng, near, far),
        Wrong::Lattice => lattice(&mut c, rng, near, far),
        Wrong::Triangle => {
            stars(&mut c, rng, 18);
            triangle(&mut c, rng, near, far);
        }
        Wrong::Torn => torn(&mut c, rng, near, far),
        Wrong::Ripples => ripples(&mut c, rng, near, far),
        Wrong::Door => door(&mut c, rng, near, far),
    }
    c
}

/// A black hole: the far side of its disc is bent up over the top.
fn hole(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    stars(c, rng, 40);
    let r = rng.range(6.0, 10.5);
    let (px, py) = (32.0 + rng.range(-8.0, 8.0), 24.0 + rng.range(-3.0, 3.0));
    let (s, co) = rng.range(-0.6, 0.6).sin_cos();
    let reach = rng.range(2.3, 3.6);
    let flat = rng.range(0.09, 0.26);
    let n = rng.noise();
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = ((fx - px) / r, (fy - py) / r);
        let (u, v) = (dx * co + dy * s, dy * co - dx * s);
        let out = (u * u + v * v).sqrt();
        let disc = (u * u + (v / flat).powi(2)).sqrt();
        let beam = 0.62 - 0.32 * (u / reach);
        if (1.15..reach).contains(&disc) && (v > 0.0 || out > 1.0) {
            let band = n.flat(disc * 5.0, 1.0);
            let heat = 1.0 - (disc - 1.15) / (reach - 1.15);
            c.shade(
                x,
                y,
                blend(far, near, heat),
                (0.35 + heat * 0.6 + band * 0.4) * beam * 1.5,
            );
        } else if out < 1.0 {
            c.shade(x, y, near, 0.0);
        } else if out < 1.16 {
            c.shade(x, y, blend(near, WHITE, 0.7), 1.0);
        } else if out < 1.75 {
            let heat = 1.0 - (out - 1.16) / 0.59;
            let band = n.flat(out * 9.0, 4.0);
            c.haze(
                x,
                y,
                blend(far, near, heat),
                (heat * 0.8 + band * 0.25) * beam * 1.4,
            );
        }
    });
}

#[derive(Clone, Copy)]
enum Form {
    Ring,
    Links,
    Cube,
    Cage,
    Spindle,
    Shell,
    Stack,
}

impl Form {
    /// Distance to the surface, for a thing about one unit across.
    fn distance(self, p: V3) -> f32 {
        let [x, y, z] = p;
        let torus = |x: f32, y: f32, z: f32, wide: f32, thick: f32| {
            (((x * x + y * y).sqrt() - wide).powi(2) + z * z).sqrt() - thick
        };
        let cuboid = |x: f32, y: f32, z: f32, half: V3| {
            let q = [x.abs() - half[0], y.abs() - half[1], z.abs() - half[2]];
            length(q.map(|v| v.max(0.0))) + q[0].max(q[1]).max(q[2]).min(0.0)
        };
        match self {
            Form::Ring => torus(x, y, z, 0.72, 0.27),
            Form::Links => torus(x + 0.38, y, z, 0.48, 0.13).min(torus(x - 0.38, z, y, 0.48, 0.13)),
            Form::Cube => cuboid(x, y, z, [0.6, 0.6, 0.6]),
            Form::Cage => {
                let bar = 0.09;
                let hollow = 0.62 - bar;
                let beams = |a: f32, b: f32| {
                    ((a.abs() - hollow).abs() - bar).max((b.abs() - hollow).abs() - bar)
                };
                let edges = beams(x, y).min(beams(y, z)).min(beams(z, x));
                edges
                    .max(cuboid(x, y, z, [0.62, 0.62, 0.62]))
                    .min(length(p) - 0.26)
            }
            Form::Spindle => (x.abs() + z.abs() + y.abs() * 0.5 - 0.5) * 0.6,
            Form::Shell => {
                let skin = (length(p) - 0.86).abs() - 0.05;
                let pore = |v: f32| (v * 5.2).sin();
                let holes = (pore(x) * pore(y) + pore(y) * pore(z) + pore(z) * pore(x)) * 0.16;
                skin.max(holes - 0.03).min(length(p) - 0.36)
            }
            Form::Stack => (0..4).fold(9.0, |least, i| {
                let level = i as f32 * 0.42 - 0.63;
                let half = 0.52 - 0.09 * i as f32;
                let (s, c) = (i as f32 * 0.5).sin_cos();
                let slab = cuboid(x * c - z * s, y - level, x * s + z * c, [half, 0.12, half]);
                slab.min(least)
            }),
        }
    }

    /// What burns inside, for the forms that hold something.
    fn core(self) -> f32 {
        match self {
            Form::Cage => 0.3,
            Form::Shell => 0.42,
            Form::Ring | Form::Links | Form::Cube | Form::Spindle | Form::Stack => 0.0,
        }
    }
}

/// A made shape hanging in the open, far too regular to be there.
fn solid(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    let form = rng.pick(&[
        Form::Ring,
        Form::Links,
        Form::Cube,
        Form::Cage,
        Form::Spindle,
        Form::Shell,
        Form::Stack,
    ]);
    let spin = Spin::any(rng);
    let sun = spin.inward(sunlight(rng, 25.0, 65.0));
    let size = rng.range(18.0, 25.0);
    let (px, py) = (32.0 + rng.range(-10.0, 10.0), 24.0 + rng.range(-3.0, 3.0));
    // Half of them wear a world's skin, which is worse.
    let worn = rng.chance(0.5);
    let skin = any_skin(rng, 1.0);
    let marks = rng.noise();
    let toward = spin.inward([0.0, 0.0, -1.0]);
    c.each(|c, x, y, fx, fy| {
        let start = spin.inward([(fx - px) / size, (fy - py) / size, 1.6]);
        let mut gone = 0.0;
        for _ in 0..40 {
            let p = add(start, scale(toward, gone));
            let d = form.distance(p);
            if d < 0.012 {
                if length(p) < form.core() {
                    c.put(
                        x,
                        y,
                        Dot::Matter {
                            tint: blend(far, WHITE, 0.45),
                            light: 1.0,
                            pull: 3.0,
                        },
                    );
                    return;
                }
                let e = 0.01;
                let normal = unit([
                    form.distance(add(p, [e, 0.0, 0.0])) - d,
                    form.distance(add(p, [0.0, e, 0.0])) - d,
                    form.distance(add(p, [0.0, 0.0, e])) - d + 1e-6,
                ]);
                let day = 0.12 + 0.95 * step(-0.1, 0.95, dot(normal, sun));
                let (tint, albedo) = match worn {
                    true => {
                        let ground = skin(unit(p));
                        (ground.tint, ground.albedo.max(ground.glow))
                    }
                    false => (
                        blend(far, near, step(0.2, 0.7, day)),
                        match marks.vein(scale(p, 3.0), 0.05) > 0.4 {
                            true => 0.3,
                            false => 1.0,
                        },
                    ),
                };
                c.shade(x, y, tint, day * albedo);
                return;
            }
            gone += d * 0.8;
            if gone > 3.4 {
                return;
            }
        }
    });
}

/// A world cut into slabs, the slabs pulled apart.
fn sliced(c: &mut Canvas, rng: &mut Rng, near: Tint) {
    stars(c, rng, 20);
    let count = rng.whole(2, 6);
    let r = rng.range(14.0, 18.0);
    let gap = rng.range(2.0, 4.5);
    let shear = rng.range(-5.0, 5.0);
    let (s, co) = rng.pick(&[0.0, 0.4, -0.4, 0.9, PI / 2.0]).sin_cos();
    let sun = sunlight(rng, 20.0, 60.0);
    let lamp = Lamp::new(rng, sun);
    let spin = Spin::leaning(rng, 1.0);
    let skin = any_skin(rng, 1.0);
    let inner = spin.inward(lamp.sun);
    let lamp = Lamp { sun: inner, ..lamp };
    let slab = r * 2.0 / count as f32;
    let full = r * 2.0 + gap * (count - 1) as f32;
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = (fx - 32.0, fy - 24.0);
        let (u, v) = (dx * co + dy * s, dy * co - dx * s);
        let down = v + full / 2.0;
        let on = (down / (slab + gap)).floor();
        if !(0.0..count as f32).contains(&on) {
            return;
        }
        let within = down - on * (slab + gap);
        if within > slab {
            // Light leaks between the slabs.
            let edge = r * r - (on * slab + slab - r).powi(2);
            if u.abs() < edge.max(0.0).sqrt() * 0.8 {
                c.haze(x, y, near, 0.75);
            }
            return;
        }
        let v = (on * slab + within - r) / r;
        let u = (u - (on - (count - 1) as f32 / 2.0) * shear) / r;
        let flat = u * u + v * v;
        if flat <= 1.0 {
            let n = [u * co - v * s, u * s + v * co, (1.0 - flat).sqrt()];
            let p = spin.inward(n);
            let ground = skin(p);
            let light = ground.albedo * lamp.on(unit(add(p, ground.bump)));
            c.shade(x, y, ground.tint, light.max(ground.glow).max(0.12));
        }
    });
}

/// It is looking back.
fn eye(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    stars(c, rng, 24);
    let r = rng.range(15.0, 21.0);
    let (px, py) = (32.0 + rng.range(-8.0, 8.0), 24.0);
    let (gx, gy) = (rng.range(-0.32, 0.32) * r, rng.range(-0.22, 0.22) * r);
    let iris = r * rng.range(0.42, 0.6);
    let slit = rng.pick(&[0.18, 0.3, 1.0, 1.0]);
    let pupil = iris * rng.range(0.38, 0.6);
    let lids = rng.pick(&[2.0, 0.62, 0.42]);
    let rays = rng.noise();
    let white = blend(WHITE, near, 0.15);
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = (fx - px, fy - py);
        let out = (dx * dx + dy * dy).sqrt() / r;
        let lid = lids * (1.0 - (dx / r).powi(2));
        if out > 1.0 {
            return;
        }
        if (dy / r).abs() > lid {
            let fold = ((dy / r).abs() - lid) * r;
            let light = match (fold as i32) % 4 == 1 {
                true => 0.7,
                false => 0.24,
            };
            c.shade(x, y, far, light * (1.1 - out * 0.5));
            return;
        }
        let (ix, iy) = (dx - gx, dy - gy);
        let from = (ix * ix + iy * iy).sqrt();
        let hollow = ((ix / slit).powi(2) + iy * iy).sqrt() < pupil;
        let gleam = (ix + iris * 0.42).powi(2) + (iy + iris * 0.42).powi(2) < 2.2;
        if gleam {
            c.spark(x, y, WHITE);
        } else if from < iris {
            let turn = iy.atan2(ix);
            let ray = rays.at([turn.cos() * 5.0, turn.sin() * 5.0, from / 5.0]);
            let light = match hollow {
                true => 0.0,
                false => 0.6 + 0.5 * step(0.3, 0.7, ray),
            };
            c.shade(x, y, blend(near, far, step(0.4, 1.0, from / iris)), light);
        } else if from < iris + 1.3 {
            c.shade(x, y, far, 0.1);
        } else {
            let vein = rays.vein([dx / 8.0, dy / 8.0, 7.0], 0.05) > 0.3 && out > 0.6;
            let light = 0.95 - 0.6 * out * out;
            match vein {
                true => c.shade(x, y, [1.0, 0.3, 0.3], 1.0),
                false => c.shade(x, y, white, light),
            }
        }
    });
}

/// What the writing is laid out as.
#[derive(Clone, Copy)]
enum Page {
    Ball,
    Hoop,
    Lozenge,
    Ringed,
}

/// A world made of writing.
fn letters(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    stars(c, rng, 10);
    let ball = Ball {
        x: 32.0 + rng.range(-12.0, 12.0),
        y: 24.0 + rng.range(-2.0, 2.0),
        r: rng.range(17.0, 22.0),
    };
    let sun = sunlight(rng, 25.0, 85.0);
    let script: &[u8] = rng.pick(&[
        b"01".as_slice(),
        b"0123456789".as_slice(),
        b"abcdefghijklmnopqrstuvwxyz".as_slice(),
        b"<>[]{}()/\\|=+-".as_slice(),
        b"lateLATE".as_slice(),
        b"XOXOxo".as_slice(),
        b"?".as_slice(),
    ]);
    let n = rng.noise();
    let form = rng.pick(&[Page::Ball, Page::Hoop, Page::Lozenge, Page::Ringed]);
    let lean = rng.range(-0.5, 0.5);
    for row in 0..HEIGHT as i32 {
        for column in 0..WIDTH as i32 {
            let (nx, ny) = (
                (column as f32 * 2.0 + 1.0 - ball.x) / ball.r,
                (row as f32 * 4.0 + 2.0 - ball.y) / ball.r,
            );
            let flat = nx * nx + ny * ny;
            let written = match form {
                Page::Ball => flat < 1.0,
                Page::Hoop => (0.3..1.0).contains(&flat),
                Page::Lozenge => nx.abs() + ny.abs() < 1.05,
                Page::Ringed => {
                    let across = ((ny - nx * lean) / 0.3).powi(2) + nx * nx;
                    flat < 0.42 || (0.75..1.45).contains(&across)
                }
            };
            if !written {
                continue;
            }
            let normal = unit([nx, ny, (1.0 - flat).max(0.05).sqrt()]);
            let day = step(-0.25, 0.8, dot(normal, sun));
            let land = n.rough(scale(normal, 1.9));
            let ch = match day < 0.08 {
                true => '.',
                false => rng.pick(script) as char,
            };
            let tint = blend(far, near, step(0.4, 0.6, land));
            c.mark(column, row, ch, scale(tint, 0.35 + 0.75 * day));
        }
    }
}

/// The stars themselves, in a pattern no sky ever had.
fn lattice(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    let ch = rng.pick(&['+', '*', 'x', 'o']);
    let (px, py) = (rng.range(9.0, 23.0), rng.range(3.5, 8.5));
    let shape = rng.whole(0, 3);
    let (across, down) = (rng.whole(2, 4), rng.whole(1, 2));
    let r = rng.range(3.0, 5.0);
    for row in 0..HEIGHT as i32 {
        for column in 0..WIDTH as i32 {
            let (dx, dy) = ((column as f32 - px) / 2.0, row as f32 - py);
            let out = (dx * dx + dy * dy).sqrt();
            let (on, special) = match shape {
                // A perfect grid with something round standing in front of it.
                0 => (
                    column % across == 0 && row % down == 0 && out > r,
                    out < r + 1.0,
                ),
                // Rings about a point.
                1 => ((out % 2.0) < 0.55, out < 2.0),
                // A spiral.
                2 => {
                    let turn = dy.atan2(dx) / TAU * across as f32;
                    ((out / 3.0 + turn).rem_euclid(1.0) < 0.3, out < 2.0)
                }
                // Rays.
                _ => {
                    let turn = dy.atan2(dx) / TAU * (across * 4) as f32;
                    (turn.rem_euclid(1.0) < 0.3 && out > 1.4, out < 3.0)
                }
            };
            if on {
                let tint = match special {
                    true => near,
                    false => scale(far, (1.1 - out / 20.0).max(0.45)),
                };
                c.mark(column, row, ch, tint);
            }
        }
    }
    if shape != 0 {
        let at = Ball {
            x: px * 2.0 + 1.0,
            y: py * 4.0 + 2.0,
            r: 2.6,
        };
        c.each(|c, x, y, fx, fy| {
            if (fx - at.x).powi(2) + (fy - at.y).powi(2) < at.r * at.r {
                c.shade(x, y, WHITE, 1.0);
            }
        });
    }
}

/// Three beams that cannot meet the way they meet.
fn triangle(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    let outer = rng.range(12.0, 14.5);
    let beam = outer * rng.range(0.27, 0.33);
    let (half, inner) = (outer - beam, outer - 2.0 * beam);
    let turn = rng.range(0.0, TAU);
    let hand = rng.sign();
    let middle = (32.0 + rng.range(-7.0, 7.0), 24.0 + rng.range(-1.0, 1.0));
    let tints = [blend(near, WHITE, 0.3), near, far];
    let lights = [1.0, 0.7, 0.5];
    // Which beam covers a point. Each runs along one side, turns a corner and
    // goes on as the inner half of the next.
    let beam_at = |fx: f32, fy: f32| {
        let (dx, dy) = ((fx - middle.0) * hand, fy - middle.1);
        let d = [0.0, 1.0, 2.0].map(|i| {
            let (s, co) = (turn + i * TAU / 3.0).sin_cos();
            dx * co + dy * s
        });
        if d.iter().any(|v| *v > outer || *v < -outer - half) {
            return None;
        }
        (0..3)
            .find(|i| d[*i] > half && d[(i + 1) % 3] <= half)
            .or_else(|| {
                (0..3)
                    .find(|i| d[*i] > inner && d[(i + 2) % 3] <= inner)
                    .map(|i| (i + 1) % 3)
            })
    };
    c.each(|c, x, y, fx, fy| {
        if let Some(on) = beam_at(fx, fy) {
            let seam = [beam_at(fx + 1.0, fy), beam_at(fx, fy + 1.0)]
                .iter()
                .any(|next| next.is_some_and(|next| next != on));
            let light = match seam {
                true => 0.0,
                false => lights[on],
            };
            c.shade(x, y, tints[on], light);
        }
    });
}

/// An ordinary world, badly received.
fn torn(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    stars(c, rng, 14);
    let ball = Ball {
        x: 32.0 + rng.range(-8.0, 8.0),
        y: 24.0,
        r: rng.range(15.0, 20.0),
    };
    let sun = sunlight(rng, 20.0, 60.0);
    let lamp = Lamp::new(rng, sun);
    let skin = any_skin(rng, 1.0);
    let spin = Spin::leaning(rng, 1.0);
    globe(c, ball, lamp, spin, &skin);
    let whole = c.dots.clone();
    let mut y = 0;
    while y < DOTS_Y {
        let tall = rng.whole(1, 7);
        let slip = match rng.chance(0.55) {
            true => rng.whole(-16, 16),
            false => 0,
        };
        let wash = match rng.whole(0, 3) {
            0 => Some(near),
            1 => Some(far),
            _ => None,
        };
        for row in y..(y + tall).min(DOTS_Y) {
            for x in 0..DOTS_X {
                let from = (x - slip).rem_euclid(DOTS_X);
                let dot = match (whole[(row * DOTS_X + from) as usize], slip, wash) {
                    (Dot::Matter { light, pull, .. }, 1.., Some(tint))
                    | (Dot::Matter { light, pull, .. }, ..=-1, Some(tint)) => Dot::Matter {
                        tint,
                        light: (light * 1.3).max(0.2),
                        pull,
                    },
                    (dot, _, _) => dot,
                };
                c.put(x, row, dot);
            }
        }
        y += tall;
    }
}

/// Perfect rings running out from two points and crossing.
fn ripples(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    let first = (rng.range(8.0, 30.0), rng.range(10.0, 38.0));
    let second = (rng.range(34.0, 58.0), rng.range(10.0, 38.0));
    let (tight, other) = (rng.range(0.7, 1.7), rng.range(0.7, 1.7));
    let single = rng.chance(0.4);
    c.each(|c, x, y, fx, fy| {
        let from = |(px, py): (f32, f32)| ((fx - px).powi(2) + (fy - py).powi(2)).sqrt();
        let (a, b) = (from(first), from(second));
        let wave = match single {
            true => (a * tight).sin(),
            false => ((a * tight).sin() + (b * other).sin()) * 0.6,
        };
        let core = match single {
            true => a,
            false => a.min(b),
        };
        if core < 2.6 {
            c.shade(x, y, WHITE, 1.0);
        } else {
            let light = step(0.05, 0.9, wave) * (1.15 - core / 40.0);
            c.haze(x, y, blend(near, far, step(4.0, 30.0, core)), light);
        }
    });
}

/// A way out of the sky, standing open.
fn door(c: &mut Canvas, rng: &mut Rng, near: Tint, far: Tint) {
    let count = rng.whole(30, 80);
    stars(c, rng, count);
    let (px, py) = (rng.range(20.0, 44.0), rng.range(20.0, 24.0));
    let (half, tall) = (rng.range(5.0, 9.0), rng.range(12.0, 17.0));
    let skew = rng.range(-0.35, 0.35);
    let arched = rng.chance(0.4);
    let spill = rng.range(0.5, 1.3);
    let within = rng.noise();
    let lit = rng.chance(0.5);
    let toward = rng.sign();
    c.each(|c, x, y, fx, fy| {
        let (dx, dy) = (fx - px, fy - py - (fx - px) * skew);
        let top = match arched {
            true => -tall + half * (1.0 - (1.0 - (dx / half).powi(2)).max(0.0).sqrt()),
            false => -tall,
        };
        if dx.abs() < half && (top..tall).contains(&dy) {
            let rim = half - dx.abs() < 1.3 || dy - top < 1.3;
            let deep = within.rough([dx / 5.0, dy / 9.0, 0.5]);
            match (rim, lit) {
                (true, _) => c.shade(x, y, blend(near, WHITE, 0.5), 1.0),
                (false, true) => c.shade(x, y, blend(far, near, deep), 0.5 + 0.5 * deep),
                (false, false) => c.shade(x, y, far, 0.0),
            }
        } else if dy >= tall {
            // Its light falls on a floor that is not there.
            let down = dy - tall;
            let from = dx - down * spill * toward;
            if from.abs() < half + down * 0.4 {
                c.haze(x, y, near, 0.85 * (1.0 - down / 16.0));
            }
        }
    });
}
