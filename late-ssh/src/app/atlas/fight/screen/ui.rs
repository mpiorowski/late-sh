//! The fight on screen: the captain's ship on the left, cut open, the foe on
//! the right as far as the scanner sees, and the gauges, guns and lines under
//! them. It draws a `FightView` and has no way to a `Fight`.
//!
//! The rest of the atlas calls [`draw`] and hands the [`Drawn`] back to
//! `input::handle` for clicks. This file is the page: what goes where. The
//! two vessels are `vessel_ui.rs`, the rows under them `board_ui.rs`.
//!
//! Both drawings fit side by side in 80 columns by the sizes in
//! `ship/blueprint.rs`. A bigger terminal gives them air, not more facts.

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use super::state::{Alarm, Clock, Desk, Why};
use super::words::{self, Advice, Blind, LOOK_FIRST, Tone};
use super::{board_ui, input, vessel_ui};
use crate::app::atlas::fight::model::{Dial, GunSlot, PersonId};
use crate::app::atlas::fight::view::FightView;
use crate::app::atlas::ship::blueprint::RoomId;
use crate::app::atlas::ui::draw_keys;
use crate::app::atlas::unit::Power;
use crate::app::common::primitives::draw_too_small;
use crate::app::common::{text_layout, theme};

/// Something on the screen a click means something on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Clock,
    Person(PersonId),
    Room(RoomId),
    Part(RoomId),
    /// Anywhere on the foe that is not a part of it.
    Body,
    Dial(Dial),
    /// One step of a system's power.
    Pip {
        dial: Dial,
        to: Power,
    },
    Gun(GunSlot),
    /// A gun's power.
    Switch(GunSlot),
    Trigger(GunSlot),
    Volley,
    Jump,
    Alarms,
    Alarm(Alarm),
}

/// Where things were drawn, for clicks.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    /// The later ones lie on top.
    spots: Vec<(Rect, Spot)>,
}

impl Drawn {
    pub(super) fn mark(&mut self, area: Rect, spot: Spot) {
        self.spots.push((area, spot));
    }

    pub(super) fn spot_at(&self, x: u16, y: u16) -> Option<Spot> {
        self.at(x, y).next()
    }

    /// The room of the captain's ship there, whoever stands in it.
    pub(super) fn room_at(&self, x: u16, y: u16) -> Option<RoomId> {
        self.at(x, y).find_map(|spot| match spot {
            Spot::Room(room) => Some(room),
            Spot::Clock
            | Spot::Person(_)
            | Spot::Part(_)
            | Spot::Body
            | Spot::Dial(_)
            | Spot::Pip { .. }
            | Spot::Gun(_)
            | Spot::Switch(_)
            | Spot::Trigger(_)
            | Spot::Volley
            | Spot::Jump
            | Spot::Alarms
            | Spot::Alarm(_) => None,
        })
    }

    fn at(&self, x: u16, y: u16) -> impl Iterator<Item = Spot> {
        self.spots
            .iter()
            .rev()
            .filter(move |(area, _)| area.contains((x, y).into()))
            .map(|(_, spot)| *spot)
    }
}

/// The least a fight is drawn in: what the page leaves of an 80 by 24
/// terminal.
const MIN_WIDTH: u16 = 78;
const MIN_HEIGHT: u16 = 22;

/// Whether there is room to draw a fight at all.
pub fn fits(area: Rect) -> bool {
    area.width >= MIN_WIDTH && area.height >= MIN_HEIGHT
}

pub fn draw(frame: &mut Frame, area: Rect, desk: &Desk, view: &FightView<'_>) -> Drawn {
    let mut drawn = Drawn::default();
    if !fits(area) {
        draw_too_small(frame, area, "A fight", MIN_WIDTH, MIN_HEIGHT);
        return drawn;
    }
    let rows = Rows::of(
        area,
        tallest(view),
        u16::from(view.phase.is_some()),
        board_ui::wants(view),
    );
    let buf = frame.buffer_mut();
    clock_row(
        buf,
        rows.clock,
        rows.log.height == 0,
        desk,
        view,
        &mut drawn,
    );
    vessel_ui::titles(buf, rows.titles, desk, view, &mut drawn);
    vessel_ui::draw(buf, rows.stage, desk, view, &mut drawn);
    if let Some(row) = rows.parts {
        board_ui::parts_row(buf, row, desk, view, &mut drawn);
    }
    // With no row to itself the rhythm shares the one of the guns.
    let beside = match (rows.rhythm, view.phase) {
        (Some(row), Some(phase)) => {
            board_ui::rhythm_row(buf, row, phase);
            None
        }
        (Some(_), None) => None,
        (None, phase) => phase,
    };
    board_ui::foe_guns_row(buf, rows.foe_guns, view, beside);
    if let Some(row) = rows.rule {
        board_ui::rule(buf, row);
    }
    board_ui::draw(buf, rows.board, desk, view, &mut drawn);
    log_rows(buf, rows.log, desk);
    match view.end {
        None => draw_keys(frame, rows.keys, 0, &input::hints(desk)),
        Some(end) => {
            let foe = words::shape(&view.foe).name;
            let words = words::ending(end, foe);
            end_box(frame, rows.stage, &words, words::end_tone(end));
        }
    }
    drawn
}

/// Rows both drawings fit in.
fn tallest(view: &FightView<'_>) -> u16 {
    let ours = view.ours.design.blueprint().art.len();
    let foe = words::shape(&view.foe).art.len();
    u16::try_from(ours.max(foe)).unwrap_or(u16::MAX)
}

/// The page from top to bottom. What there is no room for is `None` or no
/// rows high, and what is left over goes to the stage. It depends on what
/// does not change in a fight, so no row moves while it runs.
struct Rows {
    clock: Rect,
    titles: Rect,
    stage: Rect,
    parts: Option<Rect>,
    /// For a foe that has one.
    rhythm: Option<Rect>,
    foe_guns: Rect,
    rule: Option<Rect>,
    board: Rect,
    log: Rect,
    keys: Rect,
}

impl Rows {
    fn of(area: Rect, art: u16, rhythm: u16, board: u16) -> Rows {
        let fixed = 1 + 1 + 1 + board_ui::ROWS + 1;
        let mut spare = area.height.saturating_sub(fixed + art);
        let mut take = |rows: u16| {
            let taken = rows.min(spare);
            spare -= taken;
            taken
        };
        // What matters most first.
        let board = board_ui::ROWS + take(board - board_ui::ROWS);
        let rhythm = take(rhythm);
        let mut log = take(1);
        let parts = take(1);
        log += take(2);
        let rule = take(1);
        log += take(2);
        let air = take(1);
        let mut down = area.y;
        let mut next = |rows: u16| {
            let row = Rect {
                y: down,
                height: rows,
                ..area
            };
            down += rows;
            row
        };
        let some = |row: Rect| (row.height > 0).then_some(row);
        Rows {
            clock: next(1),
            titles: next(1),
            stage: next(art + spare),
            parts: some(next(parts)),
            rhythm: some(next(rhythm)),
            foe_guns: next(1),
            rule: some(next(rule)),
            board: next(board),
            log: {
                next(air);
                next(log)
            },
            keys: next(1),
        }
    }
}

/// Whether time runs, and beside it the one thing that has to be read now:
/// a refusal, or why the clock stopped.
fn clock_row(
    buf: &mut Buffer,
    area: Rect,
    no_log: bool,
    desk: &Desk,
    view: &FightView<'_>,
    drawn: &mut Drawn,
) {
    let (badge, badge_style, rule) = match desk.clock() {
        Clock::Running => (
            " ▸▸ RUNNING ",
            theme::punch_through(theme::SUCCESS()),
            theme::BORDER_DIM(),
        ),
        Clock::Stopped(Why::Over) => (
            "    OVER    ",
            theme::punch_through(theme::TEXT_MUTED()),
            theme::BORDER_DIM(),
        ),
        Clock::Stopped(Why::Opened | Why::Asked | Why::Alarm | Why::Leaving) => (
            " ▮▮ PAUSED  ",
            theme::punch_through(theme::AMBER()),
            theme::AMBER_DIM(),
        ),
    };
    let rule = Style::default().fg(rule);
    let mut pen = Pen::new(buf, area);
    let clock = pen.write(badge, badge_style.add_modifier(Modifier::BOLD));
    drawn.mark(clock, Spot::Clock);
    let bad = Style::default()
        .fg(theme::ERROR())
        .add_modifier(Modifier::BOLD);
    let plain = Style::default().fg(theme::TEXT());
    let newest = match no_log {
        true => desk
            .log()
            .next_back()
            .map(|line| (line.said.words.as_str(), tone_style(line.said.tone))),
        false => None,
    };
    let said = match (desk.said(), desk.clock()) {
        (Some(refusal), _) => Some((refusal, bad)),
        (None, Clock::Stopped(Why::Alarm)) => desk.trouble().map(|trouble| {
            let style = tone_style(trouble.said.tone).add_modifier(Modifier::BOLD);
            (trouble.said.words.as_str(), style)
        }),
        (None, Clock::Stopped(Why::Leaving)) => Some((
            "The ship jumps when the clock runs. j to stay after all.",
            Style::default().fg(theme::AMBER()),
        )),
        (None, Clock::Stopped(Why::Opened)) => {
            let words = match words::parts(&view.foe) {
                Some(_) => LOOK_FIRST,
                None => Blind::why(view).opening(),
            };
            Some((words, plain))
        }
        (None, Clock::Running | Clock::Stopped(Why::Asked | Why::Over)) => newest,
    };
    if let Some((words, style)) = said {
        pen.skip(1);
        pen.write(words, style);
    }
    // With no row for the log, what can be done stands here.
    if let (true, None, Some(advice)) = (no_log, desk.said(), advice(desk)) {
        pen.skip(1);
        pen.write(advice.short(), Style::default().fg(theme::AMBER()));
    }
    pen.skip(1);
    // The storm at the far end, while there is room for its name.
    let storm = view.condition.map(|id| {
        let spec = id.spec();
        let long = format!(" {}: {} ", spec.name, spec.blurb);
        match usize::from(pen.room()) > text_layout::width(&long) {
            true => long,
            false => format!(" {} ", spec.name),
        }
    });
    let storm_width = storm.as_deref().map_or(0, text_layout::width);
    let left = usize::from(pen.room());
    match storm {
        Some(storm) if left > storm_width => {
            pen.write(&"─".repeat(left - storm_width), rule);
            pen.write(&storm, Style::default().fg(theme::MENTION()));
        }
        Some(_) | None => {
            pen.write(&"─".repeat(left), rule);
        }
    }
}

fn advice(desk: &Desk) -> Option<Advice> {
    desk.trouble()?.advice
}

/// The last lines of what happened, the newest at the bottom, and under them
/// what can be done about an alarm.
fn log_rows(buf: &mut Buffer, area: Rect, desk: &Desk) {
    let advice = advice(desk);
    let most = usize::from(area.height).saturating_sub(usize::from(advice.is_some()));
    let shown: Vec<_> = desk.log().rev().take(most).collect();
    let mut rows = area.rows();
    for (line, row) in shown.into_iter().rev().zip(rows.by_ref()) {
        let mut pen = Pen::new(buf, row);
        let style = match line.fresh {
            true => tone_style(line.said.tone),
            false => Style::default().fg(theme::TEXT_FAINT()),
        };
        pen.write(if line.fresh { " ▸ " } else { "   " }, style);
        pen.write(&line.said.words, style);
        if line.times > 1 {
            pen.write(&format!(" x{}", line.times), style);
        }
    }
    if let (Some(advice), Some(row)) = (advice, rows.next()) {
        let style = Style::default().fg(theme::AMBER());
        Pen::new(buf, row).write(&format!(" ▸ {}", advice.whole()), style);
    }
}

fn tone_style(tone: Tone) -> Style {
    Style::default().fg(match tone {
        Tone::Good => theme::SUCCESS(),
        Tone::Bad => theme::ERROR(),
        Tone::Plain => theme::TEXT(),
    })
}

/// How it ended, over the two of them.
fn end_box(frame: &mut Frame, stage: Rect, words: &str, tone: Tone) {
    let width = u16::try_from(text_layout::width(words) + 6)
        .unwrap_or(u16::MAX)
        .min(stage.width);
    let height = 3.min(stage.height);
    let area = Rect {
        x: stage.x + (stage.width - width) / 2,
        y: stage.y + (stage.height - height) / 2,
        width,
        height,
    };
    let style = tone_style(tone);
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(words.to_string())
            .centered()
            .style(style.add_modifier(Modifier::BOLD))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Double)
                    .border_style(style),
            ),
        area,
    );
}

// What the files of the drawing share

/// Writes along one row and stops at its end.
pub(super) struct Pen<'a> {
    buf: &'a mut Buffer,
    x: u16,
    y: u16,
    end: u16,
}

impl<'a> Pen<'a> {
    pub(super) fn new(buf: &'a mut Buffer, row: Rect) -> Pen<'a> {
        Pen {
            buf,
            x: row.x,
            y: row.y,
            end: row.right(),
        }
    }

    pub(super) fn room(&self) -> u16 {
        self.end - self.x
    }

    pub(super) fn skip(&mut self, columns: u16) {
        self.x = (self.x + columns).min(self.end);
    }

    /// Go on at a column further along.
    pub(super) fn to(&mut self, x: u16) {
        self.x = x.clamp(self.x, self.end);
    }

    /// Where the words landed, as much of them as there was room for.
    pub(super) fn write(&mut self, words: &str, style: Style) -> Rect {
        let from = self.x;
        let (x, _) = self
            .buf
            .set_stringn(self.x, self.y, words, usize::from(self.room()), style);
        self.x = x;
        Rect {
            x: from,
            y: self.y,
            width: x - from,
            height: 1,
        }
    }

    /// A bar `columns` wide, `share` of it filled.
    pub(super) fn bar(&mut self, share: f32, columns: u16, full: Color) -> Rect {
        // Any charge at all shows, and only a whole one fills the bar.
        let columns = columns.min(self.room());
        let filled = match share {
            share if share <= 0.0 => 0,
            share if share >= 1.0 => columns,
            share => ((share * f32::from(columns)) as u16)
                .min(columns.saturating_sub(1))
                .max(1.min(columns)),
        };
        let start = self.write(&"━".repeat(usize::from(filled)), Style::default().fg(full));
        self.write(
            &"─".repeat(usize::from(columns - filled)),
            Style::default().fg(theme::TEXT_FAINT()),
        );
        Rect {
            width: columns,
            ..start
        }
    }
}

/// `part` of `whole`, 0 to 1.
pub(super) fn share(part: u16, whole: u16) -> f32 {
    f32::from(part) / f32::from(whole.max(1))
}

/// How a hull or somebody's health is doing.
pub(super) fn health_color(share: f32) -> Color {
    if share > 0.6 {
        theme::SUCCESS()
    } else if share > 0.3 {
        theme::AMBER()
    } else {
        theme::ERROR()
    }
}

/// The columns a drawing takes.
pub(super) fn art_width(art: &[&str]) -> u16 {
    art.iter()
        .map(|row| u16::try_from(row.chars().count()).unwrap_or(u16::MAX))
        .max()
        .unwrap_or(0)
}
