//! The rows under the two vessels: the foe's parts and guns, then the board
//! with the ship's power, its guns and its crew side by side.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};

use super::state::{self, Alarm, Desk, Picked, Row};
use super::ui::{Drawn, Pen, Spot, health_color, share};
use super::vessel_ui::{Pip, RoomPower, aim_in_hand, dial_power, is_aimed, part_power};
use super::words::{self, Blind};
use super::{input, letters};
use crate::app::atlas::content::model::{Air, Fire, Guard, Knack, Phase};
use crate::app::atlas::fight::model::{
    Aim, Dial, Doing, GunSlot, GunState, Person, Side, Trigger, Who,
};
use crate::app::atlas::fight::view::{
    FightView, FoeGun, FoeSight, GunCharge, HelmState, PartSight, PartState, PhaseSight,
    RhythmSight,
};
use crate::app::atlas::fight::{gauge, numbers};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::unit::{Health, Percent, Power};
use crate::app::common::{text_layout, theme};

/// The fewest rows of the board: a heading and four, one a system.
pub(super) const ROWS: u16 = 5;

/// The rows it would have with a row for everybody and every gun. The dead
/// keep theirs, so the board never moves in a fight.
pub(super) fn wants(view: &FightView<'_>) -> u16 {
    let ours = view.ours;
    let crew = ours
        .people
        .iter()
        .filter(|person| words::crew_name(ours, person.id).is_some())
        .count()
        + ours.lost.len();
    let rows = 1 + crew.max(ours.guns.len());
    u16::try_from(rows).unwrap_or(ROWS).max(ROWS)
}
/// From here on the board has room for whole words.
const ROOMY: u16 = 110;

fn fg(color: Color) -> Style {
    Style::default().fg(color)
}

fn bold(color: Color) -> Style {
    fg(color).add_modifier(Modifier::BOLD)
}

/// A key and what it does, in the headings.
fn key_words(pen: &mut Pen<'_>, key: char, does: &str) -> Rect {
    let key = pen.write(&key.to_string(), bold(theme::AMBER_DIM()));
    let does = pen.write(&format!(" {does}"), fg(theme::TEXT_DIM()));
    Rect {
        width: key.width + does.width,
        ..key
    }
}

pub(super) fn rule(buf: &mut Buffer, area: Rect) {
    Pen::new(buf, area).write(
        &"─".repeat(usize::from(area.width)),
        fg(theme::BORDER_DIM()),
    );
}

// The foe

/// Its parts by letter, with what is wrong with each and the power it takes.
pub(super) fn parts_row(
    buf: &mut Buffer,
    area: Rect,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    let mut pen = Pen::new(buf, area);
    let aim = aim_in_hand(view, desk);
    pen.write(" aim ", fg(theme::TEXT_DIM()));
    let body = part_words(
        &mut pen,
        letters::BODY,
        "body",
        aim == Some(Aim::Body),
        None,
    );
    drawn.mark(body, Spot::Body);
    let Some(foe) = words::parts(&view.foe) else {
        pen.skip(3);
        let why = Blind::why(view).instead_of_parts();
        pen.write(why, fg(theme::TEXT_DIM()));
        return;
    };
    let dealt = letters::theirs(&foe.parts);
    let listed: Vec<_> = foe
        .parts
        .iter()
        .zip(dealt)
        .map(|(part, letter)| (part, letter, trouble(part)))
        .collect();
    // Whole words if every part gets them. Or else a mark for what is wrong,
    // and names as long as they can all be.
    let columns = |name_most: usize, whole: bool| -> usize {
        listed
            .iter()
            .map(|(part, _, trouble)| {
                let name = text_layout::width(part.name).min(name_most);
                let trouble = trouble.map_or(0, |(words, mark, _)| {
                    1 + if whole { words.len() } else { mark.len() }
                });
                let gap = if whole { 3 } else { 2 };
                gap + 2 + name + trouble + power_words(view, part.room, whole).chars().count()
            })
            .sum()
    };
    let room = usize::from(pen.room());
    let longest = usize::from(area.width);
    let whole = columns(longest, true) <= room;
    let name_most = match whole {
        true => longest,
        false => (1..=longest)
            .rev()
            .find(|most| columns(*most, false) <= room)
            .unwrap_or(1),
    };
    for (part, letter, trouble) in listed {
        pen.skip(if whole { 3 } else { 2 });
        let trouble = trouble.map(|(words, mark, color)| (if whole { words } else { mark }, color));
        let aimed = is_aimed(view, desk, part.room);
        let name = text_layout::clip(part.name, name_most);
        let at = part_words(&mut pen, letter, &name, aimed, trouble);
        pen.write(&power_words(view, part.room, whole), fg(theme::ERROR()));
        drawn.mark(at, Spot::Part(part.room));
    }
}

/// The power a part takes, a step each or as a number, with the space before
/// it. Nothing where there is none to tell of.
fn power_words(view: &FightView<'_>, part: RoomId, whole: bool) -> String {
    match (part_power(view, part), whole) {
        (Power(0), _) => String::new(),
        (Power(n), true) => format!(" {}", Pip::Works.ch().to_string().repeat(n.into())),
        (Power(n), false) => format!(" {n}"),
    }
}

/// What is wrong with a part, in a word and in a mark.
fn trouble(part: &PartSight) -> Option<(&'static str, &'static str, Color)> {
    match (part.noisy, part.state) {
        (_, PartState::Down) => Some(("down", "x", theme::ERROR())),
        (true, PartState::Whole | PartState::Damaged) => {
            Some(("static", "%", theme::TEXT_BRIGHT()))
        }
        (false, PartState::Damaged) => Some(("hurt", "~", theme::AMBER())),
        (false, PartState::Whole) => None,
    }
}

fn part_words(
    pen: &mut Pen<'_>,
    letter: char,
    name: &str,
    aimed: bool,
    trouble: Option<(&str, Color)>,
) -> Rect {
    let (key, text) = match aimed {
        true => (
            theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD),
            bold(theme::TEXT_BRIGHT()),
        ),
        false => (bold(theme::AMBER()), fg(theme::TEXT())),
    };
    let start = pen.write(&letter.to_string(), key);
    let name = pen.write(&format!(" {name}"), text);
    let trouble = match trouble {
        Some((words, color)) => pen.write(&format!(" {words}"), fg(color)).width,
        None => 0,
    };
    Rect {
        width: start.width + name.width + trouble,
        ..start
    }
}

// Its rhythm

/// A stretch of the row about its rhythm.
enum Piece {
    Words(String, Style),
    /// How far a phase is, over so many columns.
    Bar(f32, u16),
}

impl Piece {
    fn columns(&self) -> usize {
        match self {
            Piece::Words(words, _) => text_layout::width(words),
            Piece::Bar(_, columns) => usize::from(*columns),
        }
    }
}

fn columns(pieces: &[Piece]) -> usize {
    pieces.iter().map(Piece::columns).sum()
}

fn lay(pen: &mut Pen<'_>, pieces: &[Piece]) {
    for piece in pieces {
        match piece {
            Piece::Words(words, style) => pen.write(words, *style),
            Piece::Bar(share, columns) => pen.bar(*share, *columns, theme::AMBER()),
        };
    }
}

/// How much there is room to say.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Say {
    Whole,
    Short,
    /// The first thing alone.
    Least,
}

/// What a phase does, in the colour of who it is good for. What is as ever is
/// not said.
fn does(phase: &Phase, say: Say) -> Vec<Piece> {
    let guard = match phase.guard {
        Guard::Shut => Some(("shell shut", "shut", theme::CHAT_AUTHOR())),
        Guard::Sound => None,
        Guard::Open => Some(("shell open", "open", theme::SUCCESS())),
    };
    let fire = match phase.fire {
        Fire::Holds => Some(("holding its fire", "holds fire", theme::TEXT_BRIGHT())),
        Fire::Fires => None,
        Fire::Pours => Some(("pouring", "pours", theme::ERROR())),
    };
    let air = match phase.air {
        Air::Clear => None,
        Air::Thick => Some(("the air is thick", "thick air", theme::ERROR())),
    };
    let mut told: Vec<_> = [guard, fire, air].into_iter().flatten().collect();
    if told.is_empty() {
        told.push(("firing", "fires", theme::TEXT()));
    }
    let most = match say {
        Say::Whole | Say::Short => told.len(),
        Say::Least => 1,
    };
    let mut pieces = Vec::new();
    for (whole, short, color) in told.into_iter().take(most) {
        if !pieces.is_empty() {
            pieces.push(Piece::Words(", ".to_string(), fg(theme::TEXT_DIM())));
        }
        let words = match say {
            Say::Whole => whole,
            Say::Short | Say::Least => short,
        };
        pieces.push(Piece::Words(words.to_string(), bold(color)));
    }
    pieces
}

/// The rhythm in every length it can be told in, the longest first.
fn tellings(sight: RhythmSight) -> Vec<Vec<Piece>> {
    let now = sight.now();
    let name = || Piece::Words(format!("{}  ", now.name), fg(theme::TEXT()));
    let named = |say: Say| {
        let mut pieces = vec![name()];
        pieces.extend(does(now, say));
        pieces
    };
    let PhaseSight { left, next, .. } = match sight {
        RhythmSight::Now(_) => {
            return vec![named(Say::Whole), named(Say::Short), does(now, Say::Short)];
        }
        RhythmSight::Timed(sight) => sight,
    };
    let gone = 1.0 - left.0 as f32 / now.lasts.0.max(1) as f32;
    let timer = |bar: u16| {
        let space = || Piece::Words(" ".to_string(), fg(theme::TEXT()));
        let seconds = format!("{:>3}", words::seconds(left));
        let seconds = Piece::Words(seconds, bold(theme::TEXT_BRIGHT()));
        match bar {
            0 => vec![space(), seconds],
            bar => vec![space(), Piece::Bar(gone, bar), space(), seconds],
        }
    };
    let then = |words: String| Piece::Words(words, fg(theme::TEXT_DIM()));
    let timed = |mut pieces: Vec<Piece>, bar: u16, lead: String, say: Say| {
        pieces.extend(timer(bar));
        pieces.push(then(lead));
        pieces.extend(does(next, say));
        pieces
    };
    let after = || "  then ".to_string();
    let tight = || " > ".to_string();
    vec![
        timed(
            named(Say::Whole),
            8,
            format!("  then {}: ", next.name),
            Say::Whole,
        ),
        timed(named(Say::Whole), 8, after(), Say::Whole),
        timed(named(Say::Whole), 8, after(), Say::Short),
        timed(named(Say::Short), 8, after(), Say::Short),
        timed(does(now, Say::Short), 4, tight(), Say::Short),
        timed(does(now, Say::Short), 4, tight(), Say::Least),
        timed(does(now, Say::Short), 0, tight(), Say::Least),
    ]
}

/// The longest telling that fits, or the shortest there is.
fn telling(sight: RhythmSight, room: usize) -> Vec<Piece> {
    let mut all = tellings(sight);
    let fits = all.iter().position(|pieces| columns(pieces) <= room);
    all.swap_remove(fits.unwrap_or(all.len() - 1))
}

/// As much of it as the row has room for.
fn tell(pen: &mut Pen<'_>, sight: RhythmSight) {
    let room = usize::from(pen.room());
    lay(pen, &telling(sight, room));
}

/// What a foe with a rhythm is at, how long for and what comes next.
pub(super) fn rhythm_row(buf: &mut Buffer, area: Rect, sight: RhythmSight) {
    const HOW_LONG: &str = "  More scanner power tells how long.";
    let mut pen = Pen::new(buf, area);
    pen.write(" rhythm     ", fg(theme::TEXT_DIM()));
    tell(&mut pen, sight);
    match sight {
        RhythmSight::Now(_) if usize::from(pen.room()) >= HOW_LONG.len() => {
            pen.write(HOW_LONG, fg(theme::TEXT_DIM()));
        }
        RhythmSight::Now(_) | RhythmSight::Timed(_) => {}
    }
}

// Its guns

/// How the row of its guns is written, from what says most to what takes the
/// least room.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GunsSay {
    /// The room each points at by name.
    RoomNames,
    RoomLetters,
    /// The picture of the ship alone says where they point.
    NoRooms,
    /// Nor that, and guns alike that stand together share a name, with a bar
    /// each.
    NameOnce,
}

impl GunsSay {
    const ALL: [GunsSay; 4] = [
        GunsSay::RoomNames,
        GunsSay::RoomLetters,
        GunsSay::NoRooms,
        GunsSay::NameOnce,
    ];

    fn bar(self) -> u16 {
        match self {
            GunsSay::RoomNames => 8,
            GunsSay::RoomLetters | GunsSay::NoRooms | GunsSay::NameOnce => 4,
        }
    }
}

/// Its guns and how charged each is, and where they point. `rhythm` is what
/// it is at where that has no row of its own.
pub(super) fn foe_guns_row(
    buf: &mut Buffer,
    area: Rect,
    view: &FightView<'_>,
    rhythm: Option<RhythmSight>,
) {
    let mut pen = Pen::new(buf, area);
    let dim = fg(theme::TEXT_DIM());
    let lead = match rhythm {
        Some(_) => " ",
        None => " its guns ",
    };
    let (guns, inside) = match &view.foe {
        FoeSight::Shape(_) => {
            if let Some(sight) = rhythm {
                pen.write(lead, dim);
                tell(&mut pen, sight);
            }
            return;
        }
        FoeSight::Parts { .. } => {
            pen.write(lead, dim);
            if let Some(sight) = rhythm {
                tell(&mut pen, sight);
            }
            pen.write("  More scanner power shows its guns.", dim);
            return;
        }
        FoeSight::Guns { guns, .. } => (guns, None),
        FoeSight::Whole { guns, inside, .. } => (guns, Some(inside)),
    };
    pen.write(lead, dim);
    let letters = letters::ours(view.ours.design.blueprint().rooms);
    let aim_at = |slot: usize, say: GunsSay| -> String {
        let room = |room: RoomId| match say {
            GunsSay::RoomNames => words::room_name(view.ours, room).to_string(),
            GunsSay::RoomLetters | GunsSay::NoRooms | GunsSay::NameOnce => {
                letters[usize::from(room.0)].to_string()
            }
        };
        let aims = inside.map_or(&[][..], |inside| &inside.aims);
        let aim = aims.iter().find(|(at, _)| usize::from(at.0) == slot);
        match (aim, say) {
            (None, _) | (_, GunsSay::NoRooms | GunsSay::NameOnce) => String::new(),
            (Some((_, Aim::Body)), GunsSay::RoomNames) => " at the ship".to_string(),
            (Some((_, Aim::Body)), GunsSay::RoomLetters) => " at ship".to_string(),
            (Some((_, Aim::Room(at))), _) => format!(" at {}", room(*at)),
            (Some((_, Aim::Line { from, to })), _) => {
                format!(" {} to {}", room(*from), room(*to))
            }
        }
    };
    let is_named = |slot: usize, say: GunsSay| match say {
        GunsSay::RoomNames | GunsSay::RoomLetters | GunsSay::NoRooms => true,
        GunsSay::NameOnce => slot == 0 || guns[slot - 1].gun != guns[slot].gun,
    };
    let wide = |say: GunsSay| -> usize {
        guns.iter()
            .enumerate()
            .map(|(slot, foe)| {
                let name = match is_named(slot, say) {
                    true => 2 + text_layout::width(foe.gun.spec().name),
                    false => 0,
                };
                name + 1 + usize::from(say.bar()) + text_layout::width(&aim_at(slot, say))
            })
            .sum()
    };
    let room = usize::from(pen.room());
    let least = rhythm.map_or(0, |sight| columns(&telling(sight, 0)));
    let say = GunsSay::ALL
        .into_iter()
        .find(|say| wide(*say) + least <= room)
        .unwrap_or(GunsSay::NameOnce);
    if let Some(sight) = rhythm {
        let left = room.saturating_sub(wide(say));
        lay(&mut pen, &telling(sight, left));
    }
    for (slot, FoeGun { gun, charge }) in guns.iter().enumerate() {
        if is_named(slot, say) {
            pen.skip(2);
            pen.write(gun.spec().name, fg(theme::TEXT()));
        }
        pen.skip(1);
        charge_bar(&mut pen, *charge, true, say.bar(), theme::ERROR());
        pen.write(&aim_at(slot, say), bold(theme::ERROR()));
    }
}

/// `columns` wide whatever it says.
fn charge_bar(pen: &mut Pen<'_>, charge: GunCharge, on: bool, columns: u16, color: Color) -> Rect {
    let width = usize::from(columns);
    match (charge, on) {
        (GunCharge::Charging(Percent(n)), _) => {
            pen.bar(f32::from(n.min(99)) / 100.0, columns, color)
        }
        (GunCharge::Ready, _) => {
            let words = match width < "READY".len() {
                true => "FULL",
                false => "READY",
            };
            pen.write(
                &text_layout::pad_center(words, width),
                theme::punch_through(color).add_modifier(Modifier::BOLD),
            )
        }
        (GunCharge::Dark, false) => pen.write(
            &text_layout::pad_right("off", width),
            fg(theme::TEXT_FAINT()),
        ),
        (GunCharge::Dark, true) => pen.write(
            &text_layout::pad_right("dark", width),
            fg(theme::AMBER_DIM()),
        ),
    }
}

// The board

/// How wide the columns of the board are, and what is in them.
struct Widths {
    power: u16,
    guns: u16,
    gun_name: usize,
    charge: u16,
    aim: usize,
    health: u16,
    crew_name: usize,
}

impl Widths {
    fn of(width: u16) -> Widths {
        match width >= ROOMY {
            true => Widths {
                power: 30,
                guns: 50,
                gun_name: 15,
                charge: 12,
                aim: 11,
                health: 8,
                crew_name: 9,
            },
            false => Widths {
                power: 23,
                guns: 34,
                gun_name: 11,
                charge: 6,
                aim: 7,
                health: 3,
                crew_name: 6,
            },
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
    let widths = Widths::of(area.width);
    let power = Rect {
        width: widths.power,
        ..area
    };
    let guns = Rect {
        x: power.right() + 1,
        width: widths.guns,
        ..area
    };
    let crew = Rect {
        x: guns.right() + 1,
        width: area.right() - guns.right() - 1,
        ..area
    };
    for x in [power.right(), guns.right()] {
        for y in area.y..area.bottom() {
            buf.set_string(x, y, "│", fg(theme::BORDER_DIM()));
        }
    }
    power_column(buf, power, desk, view, drawn);
    guns_column(buf, guns, &widths, desk, view, drawn);
    match desk.picked() {
        Picked::Alarms => alarms_column(buf, crew, desk, drawn),
        Picked::Nothing | Picked::Crew(_) | Picked::LineFrom(_) => {
            crew_column(buf, crew, &widths, desk, view, drawn)
        }
    }
}

/// The mark of the row the arrows are on.
fn cursor(pen: &mut Pen<'_>, here: bool) {
    pen.write(if here { "▸" } else { " " }, bold(theme::AMBER_GLOW()));
}

fn power_column(
    buf: &mut Buffer,
    area: Rect,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    let mut rows = area.rows();
    if let Some(row) = rows.next() {
        let mut pen = Pen::new(buf, row);
        free_power(&mut pen, view);
    }
    let rooms = view.ours.design.blueprint().rooms;
    let dealt = letters::ours(rooms);
    for (row, dial) in rows.zip(state::dials(&view.ours.systems)) {
        let system = match dial {
            Dial::Shields => System::Shields,
            Dial::Engines => System::Engines,
            Dial::Scanner => System::Scanner,
            Dial::Medbay => System::Medbay,
        };
        let here = desk.row() == Row::Dial(dial);
        drawn.mark(row, Spot::Dial(dial));
        let mut pen = Pen::new(buf, row);
        cursor(&mut pen, here);
        let room = rooms
            .iter()
            .position(|room| room.holds == RoomUse::System(system));
        let (letter, name) = match room {
            Some(at) => (dealt[at], rooms[at].name),
            None => (' ', "no room"),
        };
        let name_style = match here {
            true => bold(theme::TEXT_BRIGHT()),
            false => fg(theme::TEXT()),
        };
        pen.write(&letter.to_string(), bold(theme::AMBER()));
        pen.write(&format!(" {}", text_layout::fit(name, 7)), name_style);
        pen.skip(1);
        let power = dial_power(view, dial);
        for (step, pip) in (1..=u8::MAX).zip(power.pips()) {
            let at = pen.write(&pip.ch().to_string(), pip.style());
            drawn.mark(
                at,
                Spot::Pip {
                    dial,
                    to: Power(step),
                },
            );
        }
        pen.skip(1);
        let state = room.map(|at| &view.ours.rooms[at]);
        let (note, color) = match state {
            Some(state) if state.noise.is_some() => ("static".to_string(), theme::ERROR()),
            Some(state) if state.jam.is_some() => ("jammed".to_string(), theme::ERROR()),
            Some(state) if state.damage.0 >= power.level => ("down".to_string(), theme::ERROR()),
            Some(_) | None => (
                note(view, dial, &power, usize::from(pen.room())),
                theme::TEXT_DIM(),
            ),
        };
        pen.write(&note, fg(color));
    }
}

/// Power nothing has asked for, and what the guns make of it.
fn free_power(pen: &mut Pen<'_>, view: &FightView<'_>) {
    let ours = view.ours;
    let Power(free) = view.gauges.free;
    let color = match free {
        0 => theme::TEXT_DIM(),
        // More than the guns can use.
        free if free > numbers::SPARE_MOST => theme::AMBER(),
        _ => theme::SUCCESS(),
    };
    let reading = gauge::read(ours, view.condition);
    let faster = gauge::spare(ours, &reading);
    let whole = reading.gives;
    let guns = format!("guns +{faster}%");
    let long = [" power ".to_string(), format!("{free} free of {whole}, ")];
    let short = [" free ".to_string(), format!("{free}/{whole}, ")];
    let fits = |words: &[String; 2]| {
        let columns: usize = words.iter().map(|words| text_layout::width(words)).sum();
        // Short of the border, not up to it.
        columns + text_layout::width(&guns) < usize::from(pen.room())
    };
    let [lead, count] = if fits(&long) { long } else { short };
    pen.write(&lead, fg(theme::TEXT_DIM()));
    pen.write(&count, bold(color));
    pen.write(&guns, bold(color));
}

/// What a system's power comes to now, in `room` columns.
fn note(view: &FightView<'_>, dial: Dial, power: &RoomPower, room: usize) -> String {
    let gauges = &view.gauges;
    match dial {
        Dial::Shields if gauges.shields == Power(0) => "off".to_string(),
        Dial::Shields => match gauges.layers_max.0.saturating_sub(view.ours.shields.up.0) {
            0 => "full".to_string(),
            _ => format!("+{}%", gauges.layer.0),
        },
        Dial::Engines => match gauges.helm {
            HelmState::Worked => {
                let dodge = format!("dodge {}%", gauges.dodge.0);
                let turning = format!("{}%, turning up", gauges.dodge.0);
                // Half a number would be another one.
                let fits = |words: &String| text_layout::width(words) <= room;
                match power.coming {
                    0 if fits(&dodge) => dodge,
                    0 => format!("{}%", gauges.dodge.0),
                    _ if fits(&turning) => turning,
                    _ => "turning".to_string(),
                }
            }
            HelmState::Empty => "no helm".to_string(),
            HelmState::Down => "helm down".to_string(),
        },
        Dial::Scanner => match &view.foe {
            FoeSight::Shape(_) => Blind::why(view).note(),
            FoeSight::Parts { .. } => "parts",
            FoeSight::Guns { .. } => "guns",
            FoeSight::Whole { .. } => "all",
        }
        .to_string(),
        Dial::Medbay if gauges.medbay == Power(0) => "off".to_string(),
        Dial::Medbay => "heals".to_string(),
    }
}

fn guns_column(
    buf: &mut Buffer,
    area: Rect,
    widths: &Widths,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    let mut rows = area.rows();
    if let Some(row) = rows.next() {
        let mut pen = Pen::new(buf, row);
        pen.write(" ", fg(theme::TEXT_DIM()));
        let volley = key_words(&mut pen, 'f', "fire all");
        drawn.mark(volley, Spot::Volley);
        if view.ours.spikes.0 > 0 {
            pen.skip(2);
            pen.write(&format!("{} spikes", view.ours.spikes.0), fg(theme::TEXT()));
        }
        let drive = view.gauges.drive;
        let start = area.right().saturating_sub(17);
        pen.to(start);
        let words = key_words(&mut pen, 'j', "jump");
        pen.skip(1);
        let bar = match (view.ours.drive.leaving, drive) {
            (true, _) => pen.write(
                " LEAVING ",
                theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD),
            ),
            (false, Percent(100)) => pen.write(
                "  READY  ",
                theme::punch_through(theme::SUCCESS()).add_modifier(Modifier::BOLD),
            ),
            (false, Percent(n)) => {
                let bar = pen.bar(f32::from(n) / 100.0, 5, theme::CHAT_AUTHOR());
                pen.write(&format!("{n:>3}%"), fg(theme::TEXT()));
                bar
            }
        };
        drawn.mark(
            Rect {
                width: bar.right() - words.x,
                ..words
            },
            Spot::Jump,
        );
    }
    let slots = (0..view.ours.guns.len())
        .filter_map(|at| u8::try_from(at).ok())
        .map(GunSlot);
    for ((row, slot), gun) in rows.zip(slots).zip(&view.ours.guns) {
        drawn.mark(row, Spot::Gun(slot));
        let in_hand = desk.hand() == slot;
        let mut pen = Pen::new(buf, row);
        match (desk.row() == Row::Gun(slot), in_hand) {
            (true, _) => cursor(&mut pen, true),
            // In hand for the capitals, with the arrows somewhere else.
            (false, true) => {
                pen.write("▹", fg(theme::AMBER()));
            }
            (false, false) => cursor(&mut pen, false),
        }
        let spec = gun.gun.spec();
        let name = match in_hand {
            true => bold(theme::TEXT_BRIGHT()),
            false => fg(theme::TEXT()),
        };
        pen.write(&text_layout::fit(spec.name, widths.gun_name), name);
        pen.skip(1);
        let cost = pen.write(
            &spec.power.0.to_string(),
            fg(match gun.on {
                true => theme::SUCCESS(),
                false => theme::TEXT_FAINT(),
            }),
        );
        pen.skip(1);
        let charge = view
            .gauges
            .charges
            .get(usize::from(slot.0))
            .copied()
            .unwrap_or(GunCharge::Dark);
        let bar = match told_charge(view, gun, charge, usize::from(widths.charge)) {
            Some((words, style)) => pen.write(
                &text_layout::pad_center(&words, widths.charge.into()),
                style,
            ),
            None => charge_bar(&mut pen, charge, gun.on, widths.charge, theme::SUCCESS()),
        };
        drawn.mark(
            Rect {
                width: bar.right() - cost.x,
                ..cost
            },
            Spot::Switch(slot),
        );
        pen.skip(1);
        let aim = match in_hand && matches!(desk.picked(), Picked::LineFrom(_)) {
            true => "to where".to_string(),
            false => aim_words(view, gun.aim),
        };
        pen.write(&text_layout::fit(&aim, widths.aim), fg(theme::AMBER()));
        pen.skip(1);
        let (words, style) = match gun.trigger {
            Trigger::Free => ("auto", fg(theme::SUCCESS())),
            Trigger::Held => ("hold", fg(theme::TEXT_DIM())),
            Trigger::Once => ("once", bold(theme::AMBER())),
        };
        let trigger = pen.write(words, style);
        drawn.mark(trigger, Spot::Trigger(slot));
    }
}

/// What a charge comes to where more is to be said of it than how full it is,
/// in `room` columns: how many shots a gun has saved up, and what one with no
/// power has all the same.
fn told_charge(
    view: &FightView<'_>,
    gun: &GunState,
    charge: GunCharge,
    room: usize,
) -> Option<(String, Style)> {
    let spec = gun.gun.spec();
    let shortest = |long: String, short: String| match text_layout::width(&long) <= room {
        true => long,
        false => short,
    };
    let saved = match spec.knack {
        Knack::SavesUp { most } => {
            let saved = (gun.charge.0 / spec.charge.0).min(most.into());
            Some(format!("{saved}/{most}"))
        }
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => None,
    };
    match charge {
        GunCharge::Ready => saved.map(|saved| {
            let style = theme::punch_through(theme::SUCCESS()).add_modifier(Modifier::BOLD);
            (shortest(format!("READY {saved}"), saved), style)
        }),
        GunCharge::Dark => {
            let keeps = gauge::read(view.ours, view.condition)
                .bends
                .guns_keep_charge;
            let kept = u64::from(gun.charge.0) * 100 / u64::from(spec.charge.0);
            let words = match saved {
                Some(saved) if kept >= 100 => saved,
                Some(_) | None => format!("{}%", kept.min(100)),
            };
            (keeps && kept > 0).then(|| {
                let words = shortest(format!("dark {words}"), words);
                (words, fg(theme::AMBER_DIM()))
            })
        }
        GunCharge::Charging(_) => None,
    }
}

/// Where a gun points. A part the scanner has lost sight of keeps its aim
/// and not its name.
fn aim_words(view: &FightView<'_>, aim: Aim) -> String {
    let name = |room| words::part_name(&view.foe, room).unwrap_or("unseen");
    match aim {
        Aim::Body => "body".to_string(),
        Aim::Room(room) => name(room).to_string(),
        Aim::Line { from, to } => format!("{}>{}", name(from), name(to)),
    }
}

fn crew_column(
    buf: &mut Buffer,
    area: Rect,
    widths: &Widths,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    let aboard: Vec<(&Person, &str)> = view
        .ours
        .people
        .iter()
        .filter_map(|person| match (&person.who, person.side) {
            (Who::Crew { name, .. }, Side::Captain) => Some((person, name.0.as_str())),
            (Who::Crew { .. }, Side::Foe) | (Who::Mote, _) => None,
        })
        .collect();
    let motes = view
        .ours
        .people
        .iter()
        .filter(|person| person.side == Side::Foe)
        .count();
    let mut rows = area.rows();
    if let Some(row) = rows.next() {
        let mut pen = Pen::new(buf, row);
        pen.write(" crew", fg(theme::TEXT_DIM()));
        if motes > 0 {
            pen.skip(1);
            pen.write(&format!("* {motes}"), bold(theme::ERROR()));
        }
        pen.to(area.right().saturating_sub(8));
        let alarms = key_words(&mut pen, 'a', "alarms");
        drawn.mark(alarms, Spot::Alarms);
    }
    // Whoever there is no row for is told of in the last.
    let room = usize::from(area.height) - 1;
    let shown = match aboard.len() > room {
        true => room - 1,
        false => aboard.len(),
    };
    // The crew first: a zip takes a row before it finds nobody left for it.
    for ((person, name), row) in aboard.iter().take(shown).zip(rows.by_ref()) {
        crew_row(buf, row, widths, desk, view, person, name);
        drawn.mark(row, Spot::Person(person.id));
    }
    if let (true, Some(row)) = (aboard.len() > shown, rows.next()) {
        let digits: String = aboard[shown..]
            .iter()
            .map(|(person, _)| format!(" {}", input::digit(person.id)))
            .collect();
        Pen::new(buf, row).write(&format!(" and{digits}"), fg(theme::TEXT_DIM()));
    }
}

fn crew_row(
    buf: &mut Buffer,
    row: Rect,
    widths: &Widths,
    desk: &Desk,
    view: &FightView<'_>,
    person: &Person,
    name: &str,
) {
    let picked = desk.picked() == Picked::Crew(person.id);
    let well = share(person.health.0.into(), Health::FULL.0.into());
    let mut pen = Pen::new(buf, row);
    let (key, text) = match picked {
        true => (
            theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD),
            bold(theme::TEXT_BRIGHT()),
        ),
        false => (bold(theme::AMBER()), fg(theme::TEXT())),
    };
    pen.write(" ", text);
    pen.write(&input::digit(person.id).to_string(), key);
    pen.write(
        &format!(" {}", text_layout::fit(name, widths.crew_name)),
        text,
    );
    pen.skip(1);
    pen.bar(well, widths.health, health_color(well));
    pen.skip(1);
    let rooms = view.ours.design.blueprint().rooms;
    let left = usize::from(pen.room());
    // A room by name, or by its letter where the name does not fit.
    let place = |lead: &str, short: &str, room: usize| {
        let long = format!("{lead}{}", rooms[room].name);
        match text_layout::width(&long) <= left {
            true => long,
            false => format!("{short}{}", letters::ours(rooms)[room]),
        }
    };
    let (doing, color) = match (person.going, person.doing) {
        (Some(to), _) => (place(">", ">", usize::from(to.0)), theme::AMBER()),
        (None, Doing::Walking) => ("walks".to_string(), theme::TEXT_DIM()),
        (None, Doing::Fighting) => ("fights".to_string(), theme::ERROR()),
        (None, Doing::Clearing) => ("clears".to_string(), theme::AMBER()),
        (None, Doing::Repairing) => ("mends".to_string(), theme::AMBER()),
        (None, Doing::Healing) => ("heals".to_string(), theme::SUCCESS()),
        (None, Doing::Wrecking) => ("wrecks".to_string(), theme::ERROR()),
        (None, Doing::Idle) => ("idle".to_string(), theme::TEXT_FAINT()),
        (None, Doing::Working) => (
            match rooms.iter().position(|room| room.floor.contains(person.at)) {
                Some(at) => place("", "at ", at),
                None => "works".to_string(),
            },
            theme::TEXT_DIM(),
        ),
    };
    pen.write(&doing, fg(color));
}

/// Which alarms stop the clock, in the crew's place while it is open.
fn alarms_column(buf: &mut Buffer, area: Rect, desk: &Desk, drawn: &mut Drawn) {
    let mut rows = area.rows();
    if let Some(row) = rows.next() {
        let mut pen = Pen::new(buf, row);
        pen.write(" stop the clock on", fg(theme::TEXT_DIM()));
        drawn.mark(row, Spot::Alarms);
    }
    for (row, (key, alarm)) in rows.zip(('1'..).zip(Alarm::ALL)) {
        let mut pen = Pen::new(buf, row);
        pen.write(&format!(" {key}"), bold(theme::AMBER()));
        pen.write(
            &format!(" {}", text_layout::fit(alarm.words(), 11)),
            fg(theme::TEXT()),
        );
        pen.skip(1);
        match desk.alarms().is_on(alarm) {
            true => pen.write("on", bold(theme::SUCCESS())),
            false => pen.write("off", fg(theme::TEXT_FAINT())),
        };
        drawn.mark(row, Spot::Alarm(alarm));
    }
}
