//! What everything the atlas draws shares: the row of keys, where the map
//! landed for the mouse, how a sector, a span of time and a number of things
//! are written, and the colours of a rarity and of a signal.

use chrono::{DateTime, Days, Duration, NaiveTime, Utc};
use ratatui::{Frame, layout::Rect, style::Color, text::Line, widgets::Paragraph};

use super::map_ui;
use super::site::Rarity;
use super::world::{Coord, Signal};
use crate::app::common::primitives::hint_line;
use crate::app::common::theme;

/// A key and what it does, for the row under the page or a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint {
    pub key: &'static str,
    pub words: &'static str,
    pub stays: Stays,
}

/// Which hints a narrow row keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays {
    Always,
    /// The highest goes first.
    WithRoom(u8),
}

/// Where the map landed, for the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapGrid {
    /// The cells the sectors are drawn in, whole sectors only.
    pub(super) area: Rect,
    /// The sector in its top left corner.
    pub(super) first: Coord,
}

impl MapGrid {
    /// The sector drawn at a column and row of the terminal.
    pub fn sector_at(&self, column: u16, row: u16) -> Option<Coord> {
        match self.area.contains((column, row).into()) {
            true => Coord::new(
                i32::from(self.first.x()) + i32::from((column - self.area.x) / map_ui::SECTOR_COLS),
                i32::from(self.first.y()) + i32::from(row - self.area.y),
            ),
            false => None,
        }
    }
}

/// The keys on one row of `area`, `down` from its top, as many as fit.
pub(super) fn draw_keys(frame: &mut Frame, area: Rect, down: u16, keys: &[Hint]) {
    let row = Rect {
        y: area.y + down,
        height: 1,
        ..area
    };
    frame.render_widget(Paragraph::new(keys_line(keys, area.width)), row);
}

fn keys_line(keys: &[Hint], width: u16) -> Line<'static> {
    let mut keys = keys.to_vec();
    loop {
        let shown: Vec<_> = keys.iter().map(|hint| (hint.key, hint.words)).collect();
        let line = hint_line(&shown);
        let first_to_go = keys
            .iter()
            .enumerate()
            .filter_map(|(i, hint)| match hint.stays {
                Stays::Always => None,
                Stays::WithRoom(rank) => Some((rank, i)),
            })
            .max();
        match first_to_go {
            Some((_, i)) if line.width() > usize::from(width) => keys.remove(i),
            Some(_) | None => return line,
        };
    }
}

/// A player by name, for as long as they have an account.
pub(super) fn player_name(name: Option<&str>) -> &str {
    name.unwrap_or("someone")
}

/// A sector as it is written everywhere: column, then row.
pub(super) fn sector_name(at: Coord) -> String {
    format!("{},{}", at.x(), at.y())
}

/// `1 sector`, `3 sectors`.
pub(super) fn count(n: u32, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// How close to landing a ship is counted down by the second.
const LAST_MINUTES: Duration = Duration::minutes(10);

/// How long until `at`: its two largest units, rounded up to the minute, and
/// by the second at the end.
pub(super) fn time_left(now: DateTime<Utc>, at: DateTime<Utc>) -> String {
    let left = at - now;
    if left <= Duration::zero() {
        return "a moment".to_string();
    }
    if left < LAST_MINUTES {
        let seconds = left.num_seconds() + 1;
        return match (seconds / 60, seconds % 60) {
            (0, s) => format!("{s}s"),
            (m, s) => format!("{m}m {s}s"),
        };
    }
    let minutes = (left + Duration::seconds(59)).num_minutes();
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, h) => format!("{h}h {minutes}m"),
        (d, h) => format!("{d}d {h}h"),
    }
}

/// The midnight the next night of the dark falls at (`house/night.rs`).
pub(super) fn next_night(now: DateTime<Utc>) -> DateTime<Utc> {
    (now.date_naive() + Days::new(1))
        .and_time(NaiveTime::MIN)
        .and_utc()
}

/// A rarity's own colour, on the card's frame and in the panel.
pub(super) fn rarity_color(rarity: Rarity) -> Color {
    match rarity {
        Rarity::Common => theme::TEXT_MUTED(),
        Rarity::Uncommon => theme::SUCCESS(),
        Rarity::Rare => theme::CHAT_AUTHOR(),
        Rarity::Singular => theme::BADGE_GOLD(),
    }
}

/// The heat a signal is drawn in, from a cold blue far from the source to
/// near white on it. The theme has no scale to read these from, and a map
/// has to mean the same in every theme, so they are the atlas' own; the
/// steps are closest in the readings found before the wall.
const HEAT: [(u8, Color); 7] = [
    (0, Color::Rgb(30, 36, 78)),
    (30, Color::Rgb(44, 66, 140)),
    (45, Color::Rgb(92, 70, 168)),
    (60, Color::Rgb(168, 62, 140)),
    (75, Color::Rgb(222, 92, 66)),
    (90, Color::Rgb(246, 178, 62)),
    (100, Color::Rgb(255, 246, 214)),
];

pub(super) fn heat(signal: Signal) -> Color {
    heat_at(signal.get())
}

/// The heat of a reading of `reading` out of 100.
pub(super) fn heat_at(reading: u8) -> Color {
    let mut color = HEAT[0].1;
    for pair in HEAT.windows(2) {
        let [(low, cold), (high, hot)] = [pair[0], pair[1]];
        if reading >= low {
            let part = f32::from(reading - low) / f32::from(high - low);
            color = theme::blend_toward(cold, hot, part.min(1.0));
        }
    }
    color
}

/// A label at the left and a value at the right of a row `width` wide.
pub(super) fn row(left: Line<'static>, right: Line<'static>, width: usize) -> Line<'static> {
    crate::app::common::primitives::row_with_hint(left.spans, right.spans, width)
}
