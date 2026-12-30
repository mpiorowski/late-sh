//! The two vessels on their stage: the captain's ship with its rooms, crew
//! and static, the foe as far as the scanner sees it, and what flies between
//! them. Everything is laid over the drawings of the blueprints, a character
//! a tile.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};

use super::state::{self, Desk, Flare, Picked, Row, Spark};
use super::ui::{Drawn, Pen, Spot, art_width, health_color, share};
use super::{input, letters, noise, words};
use crate::app::atlas::content::model::{Air, Guard, GunAction};
use crate::app::atlas::fight::model::{Aim, Dial, Person, RoomState, Side, Static, Who};
use crate::app::atlas::fight::view::{
    FightView, FoeInside, FoeParts, FoeShape, FoeSight, PartSight, PartState, ShotSight,
};
use crate::app::atlas::fight::{numbers, strike};
use crate::app::atlas::ship::blueprint::{Area, RoomId, RoomPlan, RoomUse, System, Tile};
use crate::app::atlas::ui::heat_at;
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Power};
use crate::app::common::theme;

// The names over the vessels

/// Both names, hulls and shields on one row, each over its own half.
pub(super) fn titles(
    buf: &mut Buffer,
    area: Rect,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    /// The foe's half begins here, whatever is drawn under it.
    const FOE_HALF: u16 = 34;
    let foe_columns = (area.width * 2 / 5).max(FOE_HALF);
    let ours = Rect {
        width: area.width - foe_columns - 1,
        ..area
    };
    let theirs = Rect {
        x: area.right() - foe_columns,
        width: foe_columns,
        ..area
    };
    let bright = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);
    let mut pen = Pen::new(buf, ours);
    pen.write(" ", bright);
    pen.write(words::vessel_name(view.ours), bright);
    pen.skip(1);
    hull(&mut pen, view.ours.hull.0, view.ours.hull_max.0, 14);
    pen.skip(2);
    shield(&mut pen, view.ours.shields.up, view.gauges.layers_max);

    let shape = words::shape(&view.foe);
    let mut pen = Pen::new(buf, theirs);
    let key = match aim_in_hand(view, desk) {
        Some(Aim::Body) => theme::punch_through(theme::AMBER()),
        Some(Aim::Room(_) | Aim::Line { .. }) | None => Style::default().fg(theme::AMBER()),
    };
    let body = pen.write(&letters::BODY.to_string(), key.add_modifier(Modifier::BOLD));
    let name = pen.write(&format!(" {}", shape.name), bright);
    drawn.mark(
        Rect {
            width: body.width + name.width,
            ..body
        },
        Spot::Body,
    );
    pen.skip(1);
    hull(&mut pen, shape.hull.0, shape.hull_max.0, 9);
    if let Some(parts) = words::parts(&view.foe) {
        pen.skip(1);
        shield(&mut pen, parts.layers, parts.layers_max);
    }
}

fn hull(pen: &mut Pen<'_>, left: u16, whole: u16, columns: u16) {
    let color = health_color(share(left, whole));
    pen.bar(share(left, whole), columns, color);
    pen.write(&format!(" {left}/{whole}"), Style::default().fg(color));
}

/// One bracket a layer, as they stand round the ship.
fn shield(pen: &mut Pen<'_>, up: Layers, most: Layers) {
    const WORD: &str = "shield ";
    if most.0.max(up.0) == 0 {
        return;
    }
    // The brackets say it alone beside a long name.
    if pen.room() > WORD.len() as u16 + u16::from(most.0.max(up.0)) {
        pen.write(WORD, Style::default().fg(theme::TEXT_DIM()));
    }
    pen.write(&")".repeat(usize::from(up.0)), layer_style(true));
    pen.write(
        &"·".repeat(usize::from(most.0.saturating_sub(up.0))),
        layer_style(false),
    );
}

fn layer_style(up: bool) -> Style {
    match up {
        true => Style::default()
            .fg(theme::CHAT_AUTHOR())
            .add_modifier(Modifier::BOLD),
        false => Style::default().fg(theme::TEXT_FAINT()),
    }
}

// The stage

/// Where the two drawings sit.
struct Stage {
    area: Rect,
    ours: Rect,
    foe: Rect,
}

impl Stage {
    /// Half of what is left over goes between the two, for the shots.
    fn of(area: Rect, view: &FightView<'_>) -> Stage {
        let our_art = view.ours.design.blueprint().art;
        let foe_art = words::shape(&view.foe).art;
        let (our_width, foe_width) = (art_width(our_art), art_width(foe_art));
        let spare = area.width.saturating_sub(our_width + foe_width);
        let place = |x: u16, width: u16, rows: usize| {
            let height = u16::try_from(rows).unwrap_or(u16::MAX).min(area.height);
            Rect {
                x,
                y: area.y + (area.height - height) / 2,
                width,
                height,
            }
        };
        Stage {
            area,
            ours: place(area.x + spare / 4, our_width, our_art.len()),
            foe: place(
                area.right().saturating_sub(foe_width + spare / 4),
                foe_width,
                foe_art.len(),
            ),
        }
    }

    /// The columns between the two.
    fn gap(&self) -> Rect {
        Rect {
            x: self.ours.right(),
            width: self.foe.x.saturating_sub(self.ours.right()),
            ..self.area
        }
    }
}

/// A drawing and where its top left character is on the screen.
struct Sheet<'a> {
    buf: &'a mut Buffer,
    at: Rect,
    art: Vec<Vec<char>>,
}

impl<'a> Sheet<'a> {
    fn new(buf: &'a mut Buffer, at: Rect, art: &[&str]) -> Sheet<'a> {
        Sheet {
            buf,
            at,
            art: art.iter().map(|row| row.chars().collect()).collect(),
        }
    }

    /// What the drawing has there; a space outside of it.
    fn drawn(&self, tile: Tile) -> char {
        self.art
            .get(usize::from(tile.y))
            .and_then(|row| row.get(usize::from(tile.x)))
            .copied()
            .unwrap_or(' ')
    }

    /// Where a tile is on the screen.
    fn spot(&self, tile: Tile) -> Option<(u16, u16)> {
        let (x, y) = (self.at.x + u16::from(tile.x), self.at.y + u16::from(tile.y));
        self.at.contains((x, y).into()).then_some((x, y))
    }

    fn put(&mut self, tile: Tile, ch: char, style: Style) {
        if let Some(at) = self.spot(tile)
            && let Some(cell) = self.buf.cell_mut(at)
        {
            cell.set_char(ch).set_style(style);
        }
    }

    /// A tint behind whatever is there.
    fn shade(&mut self, tile: Tile, color: Color) {
        if let Some(at) = self.spot(tile)
            && let Some(cell) = self.buf.cell_mut(at)
        {
            cell.set_bg(color);
        }
    }

    fn write(&mut self, tile: Tile, words: &str, style: Style) {
        for (i, ch) in words.chars().enumerate() {
            if let Ok(i) = u8::try_from(i) {
                let x = tile.x.saturating_add(i);
                self.put(Tile { x, y: tile.y }, ch, style);
            }
        }
    }

    /// Every tile of the drawing from the first to the last character of its
    /// row: the body, holes in it included.
    fn body(&self) -> Vec<(Tile, char)> {
        let mut tiles = Vec::new();
        for (y, row) in self.art.iter().enumerate() {
            let first = row.iter().position(|ch| *ch != ' ');
            let last = row.iter().rposition(|ch| *ch != ' ');
            let (Some(first), Some(last)) = (first, last) else {
                continue;
            };
            for (x, ch) in row.iter().enumerate().take(last + 1).skip(first) {
                if let (Ok(x), Ok(y)) = (u8::try_from(x), u8::try_from(y)) {
                    tiles.push((Tile { x, y }, *ch));
                }
            }
        }
        tiles
    }

    fn mark(&self, floor: Area, drawn: &mut Drawn, spot: Spot) {
        if let Some((x, y)) = self.spot(Tile {
            x: floor.x,
            y: floor.y,
        }) {
            drawn.mark(
                Rect {
                    x,
                    y,
                    width: u16::from(floor.columns),
                    height: u16::from(floor.rows),
                }
                .intersection(self.at),
                spot,
            );
        }
    }

    /// Whether a room is drawn as a ship's are, empty between walls, and not
    /// as a part of a body.
    fn is_cabin(&self, floor: Area) -> bool {
        floor.tiles().all(|tile| self.drawn(tile) == ' ')
    }

    /// The longest unbroken wall right over or under a floor, where its name
    /// goes. Doors are gaps in it.
    fn lintel(&self, floor: Area) -> Option<(Tile, u8)> {
        let over = floor.y.checked_sub(1);
        let under = Some(floor.y + floor.rows);
        let mut best: Option<(Tile, u8)> = None;
        for y in [over, under].into_iter().flatten() {
            let mut run = 0;
            for x in floor.x..floor.x + floor.columns {
                run = match self.drawn(Tile { x, y }) {
                    ' ' => 0,
                    _ => run + 1,
                };
                if run > best.map_or(0, |(_, longest)| longest) {
                    best = Some((Tile { x: x + 1 - run, y }, run));
                }
            }
        }
        best
    }

    /// `d medbay` on the wall of its room, or as much of it as fits, or the
    /// letter alone.
    fn label(&mut self, floor: Area, letter: char, name: &str, key: Style, rest: Style) {
        /// Under this the name says nothing.
        const FEWEST: usize = 3;
        let Some((at, columns)) = self.lintel(floor) else {
            // No wall to write on: the floor's corner.
            let at = Tile {
                x: floor.x,
                y: floor.y,
            };
            self.put(at, letter, key);
            return;
        };
        self.put(at, letter, key);
        let room = usize::from(columns).saturating_sub(2);
        if room >= FEWEST.min(name.chars().count()) {
            let name: String = name.chars().take(room).collect();
            self.write(Tile { x: at.x + 1, ..at }, &format!(" {name}"), rest);
        }
    }
}

pub(super) fn draw(
    buf: &mut Buffer,
    area: Rect,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    let stage = Stage::of(area, view);
    let air = view.phase.map_or(Air::Clear, |phase| phase.now().air);
    sky(buf, area, desk, air);
    our_ship(buf, stage.ours, desk, view, drawn);
    foe(buf, stage.foe, desk, view, drawn);
    shields(buf, &stage, desk, view);
    shell(buf, &stage, desk, state::guard(view));
    for shot in &view.shots {
        draw_shot(buf, &stage, desk, view, shot);
    }
    misses(buf, &stage, desk);
}

/// A few faint stars, slipping past while time runs, and in thick air the
/// static between them.
fn sky(buf: &mut Buffer, area: Rect, desk: &Desk, air: Air) {
    /// Ticks to one column.
    const SLOW: u64 = 12;
    let slipped = (desk.drift() / SLOW) as u16;
    let style = Style::default().fg(theme::TEXT_FAINT());
    for at in area.positions() {
        let sky = noise::roll(at.x.wrapping_add(slipped), at.y, 7);
        if sky % 53 == 0
            && let Some(cell) = buf.cell_mut(at)
        {
            let star = match (sky >> 8) % 3 {
                0 => '.',
                1 => '\'',
                _ => '·',
            };
            cell.set_char(star).set_style(style);
        }
        let thick = match air {
            Air::Clear => false,
            Air::Thick => noise::falls(noise::roll(at.x, at.y, shimmer(desk) ^ 0x3c), 12),
        };
        if thick && let Some(cell) = buf.cell_mut(at) {
            let (speck, _) = noise::speck(noise::roll(at.x, at.y, shimmer(desk)));
            cell.set_char(speck).set_style(style);
        }
    }
}

/// The step static is drawn at. It moves a few times a second and stands
/// still with the clock.
fn shimmer(desk: &Desk) -> u64 {
    desk.drift() / 3
}

fn static_cell(x: u16, y: u16, seed: u64) -> (char, Style) {
    let (ch, bright) = noise::speck(noise::roll(x, y, seed));
    let color = theme::blend_toward(theme::TEXT_FAINT(), theme::TEXT_BRIGHT(), bright);
    (ch, Style::default().fg(color))
}

/// A faint `color` behind a floor.
fn tint(color: Color, strength: f32) -> Color {
    theme::blend_toward(theme::BG_CANVAS(), color, strength)
}

// The captain's ship

fn our_ship(buf: &mut Buffer, at: Rect, desk: &Desk, view: &FightView<'_>, drawn: &mut Drawn) {
    let plan = view.ours.design.blueprint();
    let mut sheet = Sheet::new(buf, at, plan.art);
    let gone = 1.0 - share(view.ours.hull.0, view.ours.hull_max.0);
    let walls = theme::blend_toward(theme::TEXT(), theme::ERROR(), gone * 0.5);
    for (tile, ch) in sheet.body() {
        let worn = noise::falls(
            noise::roll(tile.x.into(), tile.y.into(), 11),
            (gone * 60.0) as u8,
        );
        // Solid parts are the ship's outside, and quieter than its walls.
        let color = match ch {
            '▀'..='▟' => theme::blend_toward(walls, theme::TEXT_FAINT(), 0.55),
            _ => walls,
        };
        let ch = if worn { worn_wall(ch) } else { ch };
        sheet.put(tile, ch, Style::default().fg(color));
    }
    let dealt = letters::ours(plan.rooms);
    let targets = their_aims(view);
    for (i, room) in plan.rooms.iter().enumerate() {
        let Ok(id) = u8::try_from(i).map(RoomId) else {
            continue;
        };
        our_room(&mut sheet, desk, view, id, room, dealt[i]);
        if targets.contains(&id) {
            // Where the foe's next shot is going, in the far corner.
            let corner = Tile {
                x: room.floor.x + room.floor.columns - 1,
                y: room.floor.y,
            };
            sheet.put(
                corner,
                '!',
                theme::punch_through(theme::ERROR()).add_modifier(Modifier::BOLD),
            );
        }
        sheet.mark(room.floor, drawn, Spot::Room(id));
    }
    for person in &view.ours.people {
        sent(&mut sheet, plan.rooms, person);
    }
    for person in &view.ours.people {
        stand(&mut sheet, desk, person, drawn);
    }
    for spark in desk
        .sparks()
        .iter()
        .filter(|spark| spark.on == Side::Captain)
    {
        let floor = spark.room.map(|room| plan.rooms[usize::from(room.0)].floor);
        flash(&mut sheet, *spark, floor);
    }
}

/// A wall that has seen better days.
fn worn_wall(ch: char) -> char {
    match ch {
        '─' | '═' => '╌',
        '│' | '║' => '╎',
        '█' => '▉',
        '▐' => '▕',
        '▌' => '▏',
        other => other,
    }
}

fn our_room(
    sheet: &mut Sheet<'_>,
    desk: &Desk,
    view: &FightView<'_>,
    id: RoomId,
    room: &RoomPlan,
    letter: char,
) {
    let state = &view.ours.rooms[usize::from(id.0)];
    let power = room_power(view, room.holds);
    let hurt = state.damage > Level(0);
    let (color, name) = match (&power, hurt) {
        (_, true) => (theme::ERROR(), theme::ERROR()),
        (Some(power), false) if power.works > 0 => (theme::SUCCESS(), theme::TEXT()),
        (Some(_), false) => (theme::TEXT_FAINT(), theme::TEXT_FAINT()),
        (None, false) => (theme::TEXT_FAINT(), theme::TEXT_DIM()),
    };
    let lit = match (&power, hurt) {
        (Some(power), false) if power.works > 0 => 0.12,
        (Some(_) | None, true) => 0.14,
        (Some(_) | None, false) => 0.05,
    };
    for tile in room.floor.tiles() {
        sheet.shade(tile, tint(color, lit));
    }
    debris(sheet, room.floor, state.damage);
    if let Some(power) = &power {
        let y = room.floor.y + room.floor.rows - 1;
        for (x, pip) in (room.floor.x..room.floor.x + room.floor.columns).zip(power.pips()) {
            sheet.put(Tile { x, y }, pip.ch(), pip.style());
        }
    }
    let key = Style::default().add_modifier(Modifier::BOLD);
    let key = match (desk.picked(), is_row(desk.row(), room.holds)) {
        // Every letter is a place to go.
        (Picked::Crew(_), _) => key.patch(theme::punch_through(theme::AMBER())),
        (Picked::Nothing | Picked::LineFrom(_) | Picked::Alarms, true) => key
            .fg(theme::AMBER_GLOW())
            .add_modifier(Modifier::UNDERLINED),
        (Picked::Nothing | Picked::LineFrom(_) | Picked::Alarms, false) => key.fg(theme::AMBER()),
    };
    if let Some(noise) = state.noise {
        room_static(sheet, room.floor, noise, shimmer(desk));
    }
    sheet.label(
        room.floor,
        letter,
        room.name,
        key,
        Style::default().fg(name),
    );
}

/// Wreckage on the floor of a damaged room.
fn debris(sheet: &mut Sheet<'_>, floor: Area, damage: Level) {
    // The last row is the power's.
    let rows = floor.rows.max(2) - 1;
    let tiles = Area { rows, ..floor };
    let mut order: Vec<_> = tiles
        .tiles()
        .map(|tile| (noise::roll(tile.x.into(), tile.y.into(), 23), tile))
        .collect();
    order.sort_unstable_by_key(|(roll, _)| *roll);
    let style = Style::default().fg(theme::ERROR());
    for (_, tile) in order.into_iter().take(usize::from(damage.0)) {
        sheet.put(tile, '╳', style);
    }
}

/// Noise over a floor, thicker the stronger it is, and spilling into the
/// walls: the picture itself comes apart there.
fn room_static(sheet: &mut Sheet<'_>, floor: Area, noise: Static, step: u64) {
    let thick = 30 + noise.strength.0.min(100) / 5 * 3;
    let around = Area {
        x: floor.x.saturating_sub(1),
        y: floor.y.saturating_sub(1),
        columns: floor.columns + 2,
        rows: floor.rows + 2,
    };
    for tile in around.tiles() {
        let inside = floor.contains(tile);
        // A wall goes, a door or the sky outside stays what it is.
        if !inside && sheet.drawn(tile) == ' ' {
            continue;
        }
        let share = if inside { thick } else { thick / 2 };
        let (x, y) = (u16::from(tile.x), u16::from(tile.y));
        if noise::falls(noise::roll(x, y, step ^ 0x5a), share) {
            let (ch, style) = static_cell(x, y, step);
            sheet.put(tile, ch, style);
        }
    }
}

/// A small number where somebody is headed, so an order given to a stopped
/// clock shows.
fn sent(sheet: &mut Sheet<'_>, rooms: &[RoomPlan], person: &Person) {
    let (Some(to), Side::Captain) = (person.going, person.side) else {
        return;
    };
    let small = match person.id.0 {
        0 => '¹',
        1 => '²',
        2 => '³',
        3 => '⁴',
        4 => '⁵',
        5 => '⁶',
        6 => '⁷',
        7 => '⁸',
        _ => '⁹',
    };
    let floor = rooms[usize::from(to.0)].floor;
    let at = Tile {
        x: floor.x + (person.id.0 + 1).min(floor.columns - 1),
        y: floor.y,
    };
    sheet.put(
        at,
        small,
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD),
    );
}

fn stand(sheet: &mut Sheet<'_>, desk: &Desk, person: &Person, drawn: &mut Drawn) {
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let (ch, style) = match (&person.who, person.side) {
        (Who::Crew { .. }, Side::Captain) => {
            let style = match desk.picked() == Picked::Crew(person.id) {
                true => theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD),
                false => bold.fg(person_color(person.health)),
            };
            sheet.mark(
                Area::new(person.at.x, person.at.y, 1, 1),
                drawn,
                Spot::Person(person.id),
            );
            (input::digit(person.id), style)
        }
        (Who::Mote, _) | (Who::Crew { .. }, Side::Foe) => (MOTE, bold.fg(mote_color())),
    };
    sheet.put(person.at, ch, style);
}

const MOTE: char = '*';

fn mote_color() -> Color {
    heat_at(62)
}

/// White while well: the ship is full of green already.
fn person_color(health: Health) -> Color {
    match share(health.0.into(), Health::FULL.0.into()) {
        well if well > 0.6 => theme::TEXT_BRIGHT(),
        poorly => health_color(poorly),
    }
}

fn is_row(row: Row, holds: RoomUse) -> bool {
    match (row, holds) {
        (Row::Gun(_), RoomUse::System(System::Guns))
        | (Row::Dial(Dial::Shields), RoomUse::System(System::Shields))
        | (Row::Dial(Dial::Engines), RoomUse::System(System::Engines))
        | (Row::Dial(Dial::Scanner), RoomUse::System(System::Scanner))
        | (Row::Dial(Dial::Medbay), RoomUse::System(System::Medbay)) => true,
        (Row::Gun(_), _) | (Row::Dial(_), _) => false,
    }
}

// Power, in the rooms and on the board alike

/// A system's steps of power.
pub(super) struct RoomPower {
    pub level: u8,
    pub damage: u8,
    pub works: u8,
    /// Fed and still coming up, which engines alone take time for.
    pub coming: u8,
    pub asked: u8,
}

/// One step of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pip {
    Works,
    Coming,
    /// Asked for, and nothing comes of it: a jam, static, no power left.
    Starved,
    Unfed,
    Broken,
}

impl RoomPower {
    pub(super) fn pips(&self) -> impl Iterator<Item = Pip> {
        let (works, asked) = (self.works, self.asked);
        let coming = works + self.coming;
        let sound = self.level.saturating_sub(self.damage);
        (0..self.level).map(move |step| {
            if step >= sound {
                Pip::Broken
            } else if step < works {
                Pip::Works
            } else if step < coming {
                Pip::Coming
            } else if step < asked {
                Pip::Starved
            } else {
                Pip::Unfed
            }
        })
    }
}

impl Pip {
    pub(super) fn ch(self) -> char {
        match self {
            Pip::Works => '▮',
            Pip::Coming => '+',
            Pip::Starved => '▯',
            Pip::Unfed => '·',
            Pip::Broken => 'x',
        }
    }

    pub(super) fn style(self) -> Style {
        Style::default().fg(match self {
            Pip::Works | Pip::Coming => theme::SUCCESS(),
            Pip::Starved => theme::AMBER(),
            Pip::Unfed => theme::TEXT_DIM(),
            Pip::Broken => theme::ERROR(),
        })
    }
}

pub(super) fn dial_power(view: &FightView<'_>, dial: Dial) -> RoomPower {
    let (holds, works) = match dial {
        Dial::Shields => (System::Shields, view.gauges.shields),
        Dial::Engines => (System::Engines, view.gauges.engines),
        Dial::Scanner => (System::Scanner, view.gauges.scanner),
        Dial::Medbay => (System::Medbay, view.gauges.medbay),
    };
    let fed = state::fed(&view.ours.systems, dial);
    let state = room_of(view, holds);
    let damage = state.map_or(0, |state| state.damage.0);
    let is_held = state.is_some_and(|state| state.noise.is_some() || state.jam.is_some());
    let coming = match dial {
        Dial::Engines if !is_held => {
            let gets = fed.asked.0.min(fed.level.0.saturating_sub(damage));
            gets.saturating_sub(view.ours.turning.0)
        }
        Dial::Engines | Dial::Shields | Dial::Scanner | Dial::Medbay => 0,
    };
    RoomPower {
        level: fed.level.0,
        damage,
        works: works.0,
        coming,
        asked: fed.asked.0,
    }
}

fn gun_power(view: &FightView<'_>) -> RoomPower {
    let asked = view
        .ours
        .guns
        .iter()
        .filter(|gun| gun.on)
        .map(|gun| gun.gun.spec().power.0)
        .sum::<u8>();
    RoomPower {
        level: view.ours.systems.guns.0,
        damage: room_of(view, System::Guns).map_or(0, |state| state.damage.0),
        works: asked.min(view.gauges.guns.0),
        coming: 0,
        asked,
    }
}

fn room_of<'a>(view: &FightView<'a>, system: System) -> Option<&'a RoomState> {
    view.ours
        .design
        .blueprint()
        .rooms
        .iter()
        .zip(&view.ours.rooms)
        .find(|(room, _)| room.holds == RoomUse::System(system))
        .map(|(_, state)| state)
}

/// `None` for a room that takes no power.
fn room_power(view: &FightView<'_>, holds: RoomUse) -> Option<RoomPower> {
    match holds {
        RoomUse::System(System::Guns) => Some(gun_power(view)),
        RoomUse::System(System::Shields) => Some(dial_power(view, Dial::Shields)),
        RoomUse::System(System::Engines) => Some(dial_power(view, Dial::Engines)),
        RoomUse::System(System::Scanner) => Some(dial_power(view, Dial::Scanner)),
        RoomUse::System(System::Medbay) => Some(dial_power(view, Dial::Medbay)),
        RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => None,
    }
}

// The foe

fn foe(buf: &mut Buffer, at: Rect, desk: &Desk, view: &FightView<'_>, drawn: &mut Drawn) {
    let (shape, parts, inside) = match &view.foe {
        FoeSight::Shape(shape) => (shape, None, None),
        FoeSight::Parts { shape, parts }
        | FoeSight::Guns {
            shape,
            parts,
            guns: _,
        } => (shape, Some(parts), None),
        FoeSight::Whole {
            shape,
            parts,
            guns: _,
            inside,
        } => (shape, Some(parts), Some(inside)),
    };
    let mut sheet = Sheet::new(buf, at, shape.art);
    let whole = Area::new(
        0,
        0,
        u8::try_from(at.width).unwrap_or(u8::MAX),
        u8::try_from(at.height).unwrap_or(u8::MAX),
    );
    sheet.mark(whole, drawn, Spot::Body);
    match parts {
        None => silhouette(&mut sheet, desk),
        Some(parts) => foe_body(&mut sheet, desk, view, shape, parts, inside, drawn),
    }
    for spark in desk.sparks().iter().filter(|spark| spark.on == Side::Foe) {
        let floor = spark.room.and_then(|room| {
            parts?
                .parts
                .iter()
                .find(|part| part.room == room)
                .map(|part| part.floor)
        });
        flash(&mut sheet, *spark, floor);
    }
}

/// Where the gun in hand points.
pub(super) fn aim_in_hand(view: &FightView<'_>, desk: &Desk) -> Option<Aim> {
    view.ours
        .guns
        .get(usize::from(desk.hand().0))
        .map(|gun| gun.aim)
}

/// Whether the gun in hand points at a part, or the line being drawn starts
/// there.
pub(super) fn is_aimed(view: &FightView<'_>, desk: &Desk, part: RoomId) -> bool {
    match (desk.picked(), aim_in_hand(view, desk)) {
        (Picked::LineFrom(from), _) => from == part,
        (_, Some(Aim::Room(room))) => room == part,
        (_, Some(Aim::Line { from, to })) => from == part || to == part,
        (_, Some(Aim::Body) | None) => false,
    }
}

/// No scanner: a shape, and static where the rest of it should be. Holes in
/// the body are filled, or the rooms of a dead ship would show.
fn silhouette(sheet: &mut Sheet<'_>, desk: &Desk) {
    let step = shimmer(desk);
    for (tile, _) in sheet.body() {
        let (ch, style) = static_cell(tile.x.into(), tile.y.into(), step);
        sheet.put(tile, ch, style);
    }
}

fn foe_body(
    sheet: &mut Sheet<'_>,
    desk: &Desk,
    view: &FightView<'_>,
    shape: &FoeShape,
    parts: &FoeParts,
    inside: Option<&FoeInside>,
    drawn: &mut Drawn,
) {
    let gone = 1.0 - share(shape.hull.0, shape.hull_max.0);
    for (tile, ch) in sheet.body() {
        // A hurt body loses pieces of itself.
        let lost = noise::falls(
            noise::roll(tile.x.into(), tile.y.into(), 41),
            (gone * 40.0) as u8,
        );
        let ch = if lost { ' ' } else { ch };
        let color = foe_color(tile, desk, state::guard(view));
        sheet.put(tile, ch, Style::default().fg(color));
    }
    for part in &parts.parts {
        foe_part(sheet, desk, part);
        sheet.mark(part.floor, drawn, Spot::Part(part.room));
    }
    let aim = aim_in_hand(view, desk);
    let middle = |room: RoomId| {
        parts
            .parts
            .iter()
            .find(|part| part.room == room)
            .map(|part| middle_of(part.floor))
    };
    let line = match (desk.picked(), aim) {
        (Picked::LineFrom(_), _) => None,
        (_, Some(Aim::Line { from, to })) => middle(from).zip(middle(to)),
        (_, Some(Aim::Body | Aim::Room(_)) | None) => None,
    };
    if let Some((from, to)) = line {
        cut(sheet, from, to);
    }
    for (part, letter) in parts.parts.iter().zip(letters::theirs(&parts.parts)) {
        let aimed = is_aimed(view, desk, part.room);
        part_label(sheet, part, letter, aimed);
    }
    if let Some(inside) = inside {
        let style = Style::default()
            .fg(mote_color())
            .add_modifier(Modifier::BOLD);
        for person in &inside.people {
            sheet.put(person.at, MOTE, style);
        }
    }
}

/// Warm, and warmer in slow waves along the body while time runs. Cold while
/// it is shut, and glowing while it is open.
fn foe_color(tile: Tile, desk: &Desk, guard: Guard) -> Color {
    let wave = (f32::from(tile.x) * 0.35 + f32::from(tile.y) * 0.5
        - (desk.drift() / 4) as f32 * 0.4)
        .sin();
    match guard {
        Guard::Shut => theme::blend_toward(heat_at(40), theme::CHAT_AUTHOR(), 0.45 + wave * 0.1),
        Guard::Sound => heat_at((66.0 + wave * 9.0) as u8),
        Guard::Open => heat_at((86.0 + wave * 7.0) as u8),
    }
}

fn foe_part(sheet: &mut Sheet<'_>, desk: &Desk, part: &PartSight) {
    let (share, color) = match part.state {
        PartState::Whole => (0, None),
        PartState::Damaged => (35, Some(theme::AMBER())),
        PartState::Down => (75, Some(theme::TEXT_DIM())),
    };
    let cabin = sheet.is_cabin(part.floor);
    for tile in part.floor.tiles() {
        let (x, y) = (u16::from(tile.x), u16::from(tile.y));
        let ch = sheet.drawn(tile);
        let broken = noise::falls(noise::roll(x, y, 59), share);
        let ch = match (broken, cabin) {
            (true, true) if noise::falls(noise::roll(x, y, 61), 30) => '╳',
            (true, false) if ch != ' ' => ['.', ',', '\'', ' '][usize::from(tile.x % 4)],
            (true | false, _) => ch,
        };
        if let Some(color) = color {
            sheet.put(tile, ch, Style::default().fg(color));
        }
        if part.noisy {
            let step = shimmer(desk);
            if noise::falls(noise::roll(x, y, step ^ 0x5a), 65) {
                let (ch, style) = static_cell(x, y, step);
                sheet.put(tile, ch, style);
            }
        }
    }
}

/// On the wall of a dead ship's room, or on the corner of a part of a body.
fn part_label(sheet: &mut Sheet<'_>, part: &PartSight, letter: char, aimed: bool) {
    let key = match aimed {
        true => theme::punch_through(theme::AMBER()),
        false => Style::default().fg(theme::AMBER_GLOW()),
    }
    .add_modifier(Modifier::BOLD);
    let corner = Tile {
        x: part.floor.x,
        y: part.floor.y,
    };
    match sheet.is_cabin(part.floor) {
        true => {
            let name = Style::default().fg(theme::TEXT());
            sheet.label(part.floor, letter, part.name, key, name);
        }
        false => sheet.put(corner, letter, key),
    }
    // In the open, a mark that does not lean on colour.
    if aimed && let Some(x) = part.floor.x.checked_sub(1) {
        sheet.put(
            Tile { x, y: corner.y },
            '▸',
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        );
    }
}

fn middle_of(floor: Area) -> Tile {
    Tile {
        x: floor.x + floor.columns / 2,
        y: floor.y + floor.rows / 2,
    }
}

/// The line a cutter will take.
fn cut(sheet: &mut Sheet<'_>, from: Tile, to: Tile) {
    let steps = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y)).max(1);
    let style = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    for step in 0..=steps {
        let along = f32::from(step) / f32::from(steps);
        let slide =
            |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * along).round() as u8;
        sheet.put(
            Tile {
                x: slide(from.x, to.x),
                y: slide(from.y, to.y),
            },
            '•',
            style,
        );
    }
}

// What flares up

/// A flash over a room, or over the middle of the vessel where nobody knows
/// the room.
fn flash(sheet: &mut Sheet<'_>, spark: Spark, floor: Option<Area>) {
    let (words, color) = match spark.what {
        Flare::Hit(HullPoints(0)) => ("hit".to_string(), theme::ERROR()),
        Flare::Hit(hull) => (format!("-{}", hull.0), theme::ERROR()),
        Flare::Jammed => ("jam".to_string(), theme::CHAT_AUTHOR()),
        Flare::Noise => (String::new(), theme::TEXT_BRIGHT()),
        // In the open between the two.
        Flare::Missed | Flare::Stopped | Flare::Glanced | Flare::Turned => return,
    };
    let middle = Area::new(
        u8::try_from(sheet.at.width / 2)
            .unwrap_or(0)
            .saturating_sub(2),
        u8::try_from(sheet.at.height / 2).unwrap_or(0),
        4,
        1,
    );
    let floor = floor.unwrap_or(middle);
    for tile in floor.tiles() {
        sheet.shade(tile, tint(color, 0.15 + spark.heat() * 0.6));
    }
    let style = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);
    let half = u8::try_from(words.len() / 2).unwrap_or(0);
    sheet.write(
        Tile {
            x: (floor.x + floor.columns / 2).saturating_sub(half),
            y: floor.y,
        },
        &words,
        style,
    );
}

/// Why a shot came to nothing, rising off the vessel: `miss` where it slipped
/// away, `shut` where the shell is and `back` where it was turned.
fn misses(buf: &mut Buffer, stage: &Stage, desk: &Desk) {
    let gap = stage.gap();
    for spark in desk.sparks() {
        let why = match spark.what {
            Flare::Missed => "miss",
            Flare::Glanced => "shut",
            Flare::Turned => "back",
            Flare::Hit(_) | Flare::Stopped | Flare::Jammed | Flare::Noise => continue,
        };
        let width = why.len() as u16;
        if gap.width < width + 2 {
            return;
        }
        let (x, at) = match spark.on {
            Side::Captain => (gap.x + 1, stage.ours),
            Side::Foe => (gap.right() - width - 1, stage.foe),
        };
        let y = at.y + (at.height / 2).saturating_sub(u16::from(Spark::TICKS - spark.left) / 4);
        buf.set_string(
            x,
            y,
            why,
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        );
    }
}

// Between the two

/// A curved wall in front of each vessel, one a layer. The title counts them
/// where there is no room to draw them.
fn shields(buf: &mut Buffer, stage: &Stage, desk: &Desk, view: &FightView<'_>) {
    let gap = stage.gap();
    // Leave the shots a way across.
    let room = gap.width.saturating_sub(4) / 4;
    let struck = |side: Side| {
        desk.sparks()
            .iter()
            .any(|spark| spark.on == side && spark.what == Flare::Stopped)
    };
    let mut wall = |at: Rect, x: u16, up: bool, struck: bool, curve: [char; 3]| {
        let style = match (up, struck) {
            (_, true) => Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
            (up, false) => layer_style(up),
        };
        for y in at.y..at.bottom() {
            let ch = match (up, y) {
                (_, y) if y == at.y => curve[0],
                (_, y) if y + 1 == at.bottom() => curve[2],
                (true, _) => curve[1],
                // A layer that is down is a trace of one.
                (false, y) if (y - at.y) % 2 == 0 => '┊',
                (false, _) => continue,
            };
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_char(ch).set_style(style);
            }
        }
    };
    let ours = (view.ours.shields.up, view.gauges.layers_max);
    for layer in 0..u16::from(ours.0.0.max(ours.1.0)).min(room) {
        wall(
            stage.ours,
            gap.x + 1 + layer * 2,
            layer < u16::from(ours.0.0),
            struck(Side::Captain),
            ['╮', '│', '╯'],
        );
    }
    if let Some(parts) = words::parts(&view.foe) {
        for layer in 0..u16::from(parts.layers.0.max(parts.layers_max.0)).min(room) {
            wall(
                stage.foe,
                gap.right() - 2 - layer * 2,
                layer < u16::from(parts.layers.0),
                struck(Side::Foe),
                ['╭', '│', '╰'],
            );
        }
    }
}

/// The shell of a foe with a rhythm, for whoever times a volley against it. A
/// heavy wall all round while it is shut, and only its corners while it is
/// open. The side that faces the ship is always there; the others are drawn
/// where the stage has room.
fn shell(buf: &mut Buffer, stage: &Stage, desk: &Desk, guard: Guard) {
    let (is_whole, color) = match guard {
        Guard::Sound => return,
        Guard::Shut => (true, theme::CHAT_AUTHOR()),
        Guard::Open => (false, theme::SUCCESS()),
    };
    let glanced = desk
        .sparks()
        .iter()
        .any(|spark| spark.what == Flare::Glanced);
    let color = if glanced { theme::TEXT_BRIGHT() } else { color };
    let style = Style::default().fg(color).add_modifier(Modifier::BOLD);
    let (area, foe) = (stage.area, stage.foe);
    let ring = Rect {
        x: foe.x.saturating_sub(1),
        y: foe.y.saturating_sub(1),
        width: foe.width + 2,
        height: foe.height + 2,
    };
    let (left, right) = (ring.x, ring.right() - 1);
    // Beside a drawing as tall as the stage the ends move in.
    let (top, bottom) = (ring.y.max(area.y), ring.bottom().min(area.bottom()) - 1);
    let mut put = |x: u16, y: u16, ch: char| {
        let is_free = !foe.contains((x, y).into()) && area.contains((x, y).into());
        if is_free && let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_char(ch).set_style(style);
        }
    };
    /// Columns and rows of a corner's arms.
    const ARM: (u16, u16) = (3, 1);
    for x in left + 1..right {
        if is_whole || x - left <= ARM.0 || right - x <= ARM.0 {
            put(x, ring.y, '━');
            put(x, ring.bottom() - 1, '━');
        }
    }
    for y in top + 1..bottom {
        if is_whole || y - top <= ARM.1 || bottom - y <= ARM.1 {
            put(left, y, '┃');
            put(right, y, '┃');
        }
    }
    for (x, y, ch) in [
        (left, top, '┏'),
        (right, top, '┓'),
        (left, bottom, '┗'),
        (right, bottom, '┛'),
    ] {
        put(x, y, ch);
    }
}

/// Beats a shot takes across. One nobody can tell apart is drawn as a pulse.
fn flight(shot: &ShotSight) -> u32 {
    match shot.gun {
        Some(gun) => strike::flight(gun.spec().action).1,
        None => numbers::FLIGHT_PULSE,
    }
}

fn draw_shot(buf: &mut Buffer, stage: &Stage, desk: &Desk, view: &FightView<'_>, shot: &ShotSight) {
    let gap = stage.gap();
    let hangs = shot.lands_in == Beats(0);
    let along = match hangs {
        true => 1.0,
        false => 1.0 - (shot.lands_in.0 as f32 - desk.between()) / flight(shot) as f32,
    };
    // The second of a volley has not left the muzzle yet.
    if gap.width == 0 || along < 0.0 {
        return;
    }
    let ours = |room: Option<RoomId>| {
        row_of(
            stage.ours,
            room.map(|room| view.ours.design.blueprint().rooms[usize::from(room.0)].floor),
        )
    };
    let theirs = |room: Option<RoomId>| {
        let floor = room.and_then(|room| {
            words::parts(&view.foe)?
                .parts
                .iter()
                .find(|part| part.room == room)
                .map(|part| part.floor)
        });
        row_of(stage.foe, floor)
    };
    let target = shot.aim.and_then(|aim| match aim {
        Aim::Body => None,
        Aim::Room(room) => Some(room),
        Aim::Line { from, to: _ } => Some(from),
    });
    let guns = view
        .ours
        .design
        .blueprint()
        .rooms
        .iter()
        .position(|room| room.holds == RoomUse::System(System::Guns))
        .and_then(|at| u8::try_from(at).ok())
        .map(RoomId);
    let columns = f32::from(gap.width - 1);
    let (x, from, to) = match shot.from {
        Side::Captain => (along * columns, ours(guns), theirs(target)),
        Side::Foe => ((1.0 - along) * columns, theirs(None), ours(target)),
    };
    let x = gap.x + x.round() as u16;
    let y = (f32::from(from) + (f32::from(to) - f32::from(from)) * along).round() as u16;
    if hangs {
        hanging(buf, gap, (x, y), shot.from, desk);
        return;
    }
    let (body, tail) = shot_look(shot);
    let color = match shot.from {
        Side::Captain => theme::SUCCESS(),
        Side::Foe => theme::ERROR(),
    };
    let behind = match shot.from {
        Side::Captain => x.checked_sub(1),
        Side::Foe => x.checked_add(1),
    };
    if let Some(behind) = behind.filter(|x| (gap.x..gap.right()).contains(x))
        && let Some(cell) = buf.cell_mut((behind, y))
    {
        cell.set_char(tail).set_style(Style::default().fg(color));
    }
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_char(body)
            .set_style(Style::default().fg(color).add_modifier(Modifier::BOLD));
    }
}

/// A shot that hangs outside a shell, with nothing behind it: it stands still,
/// a step off the wall, and says so where there is room.
fn hanging(buf: &mut Buffer, gap: Rect, (x, y): (u16, u16), from: Side, desk: &Desk) {
    const WORD: &str = "waits";
    let width = WORD.len() as u16;
    if gap.width < 3 {
        return;
    }
    let (x, word) = match from {
        Side::Captain => (x - 2, x.saturating_sub(3 + width)),
        Side::Foe => (x + 2, x + 4),
    };
    let ch = if shimmer(desk).is_multiple_of(2) {
        '●'
    } else {
        '○'
    };
    let style = Style::default().fg(theme::AMBER());
    if gap.width > width + 4 {
        buf.set_string(word, y, WORD, style);
    }
    buf.set_string(x, y, ch.to_string(), style.add_modifier(Modifier::BOLD));
}

/// The middle row of a room, or of the vessel.
fn row_of(vessel: Rect, floor: Option<Area>) -> u16 {
    match floor {
        Some(floor) => vessel.y + u16::from(middle_of(floor).y),
        None => vessel.y + vessel.height / 2,
    }
}

/// A shot and what it trails, by the gun it came from.
fn shot_look(shot: &ShotSight) -> (char, char) {
    match shot.gun.map(|gun| gun.spec().action) {
        Some(GunAction::Pulse { .. }) => ('━', '─'),
        Some(GunAction::Spike { .. }) => match shot.from {
            Side::Captain => ('>', '-'),
            Side::Foe => ('<', '-'),
        },
        Some(GunAction::Cutter { .. }) => ('=', '='),
        Some(GunAction::Jammer { .. }) => ('~', '~'),
        Some(GunAction::Scatter { .. }) => (':', '.'),
        Some(GunAction::Brood { .. }) => (MOTE, '.'),
        // The scanner does not say what it is.
        None => ('?', '─'),
    }
}

/// The rooms of the captain's ship the foe's guns point at, where the
/// scanner tells.
fn their_aims(view: &FightView<'_>) -> Vec<RoomId> {
    let inside = match &view.foe {
        FoeSight::Shape(_) | FoeSight::Parts { .. } | FoeSight::Guns { .. } => return Vec::new(),
        FoeSight::Whole { inside, .. } => inside,
    };
    inside
        .aims
        .iter()
        .flat_map(|(_, aim)| match aim {
            Aim::Body => vec![],
            Aim::Room(room) => vec![*room],
            Aim::Line { from, to } => vec![*from, *to],
        })
        .collect()
}

/// Power on a part. None where the scanner does not tell, or the part takes
/// none.
pub(super) fn part_power(view: &FightView<'_>, room: RoomId) -> Power {
    match &view.foe {
        FoeSight::Shape(_) | FoeSight::Parts { .. } | FoeSight::Guns { .. } => Power(0),
        FoeSight::Whole { inside, .. } => inside
            .power
            .get(usize::from(room.0))
            .copied()
            .unwrap_or(Power(0)),
    }
}
