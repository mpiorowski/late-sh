//! The atlas on screen: the map with the sector and the ship beside it, as a
//! page (`draw`), and the card a find is shown on over it (`card_ui.rs`).
//! Everything here draws from a view the session fills and answers with
//! where it landed, for the mouse. What a plan comes to is asked of
//! `expedition.rs` with the same inputs a launch uses, so the panel cannot
//! say one thing and the launch do another.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::Line,
    widgets::{Block, Borders, Paragraph},
};

use super::expedition::{Bases, Chart, Outpost, Reach, Salvage, ShipPoints};
use super::site::Rarity;
use super::world::{Coord, Signal, Site, World};
use super::{map_ui, panel_ui};
use crate::app::common::primitives::{draw_too_small, hint_line};
use crate::app::common::theme;

/// Everything the page draws from.
pub struct AtlasView<'a> {
    pub world: &'a World,
    pub chart: &'a Chart,
    pub bases: &'a Bases,
    /// Outposts still being built.
    pub rising: &'a [Rising],
    /// What was found, by sector, the main find first.
    pub finds: &'a HashMap<Coord, Vec<Find>>,
    /// The player's own ship, while it is out.
    pub mine: Option<&'a Trip>,
    /// Everybody else's ships in flight, as many as the player may see.
    pub others: &'a [Trip],
    pub reach: Reach,
    pub cursor: Coord,
    pub ship: ShipPoints,
    pub draft: Draft,
    /// The gauge the keys change; `None` while they move the cursor.
    pub focus: Option<Gauge>,
    pub salvage: Salvage,
    pub now: DateTime<Utc>,
    /// The page's keys and what they do, from whoever handles them.
    pub keys: &'a [(&'a str, &'a str)],
}

impl AtlasView<'_> {
    /// Past the wall for a player who may not go there: nothing of it is
    /// shown, whoever has been.
    pub(super) fn is_static(&self, at: Coord) -> bool {
        match self.reach {
            Reach::Near => at.is_deep(),
            Reach::Deep => false,
        }
    }

    pub(super) fn finds_at(&self, at: Coord) -> &[Find] {
        match self.finds.get(&at) {
            Some(finds) => finds,
            None => &[],
        }
    }

    pub(super) fn rising_at(&self, at: Coord) -> Option<&Rising> {
        self.rising.iter().find(|rising| rising.at == at)
    }
}

/// A site somebody found.
#[derive(Clone, Debug)]
pub struct Find {
    pub site: Site,
    /// `None` until its finder names it.
    pub name: Option<String>,
    pub finder: String,
    pub found_on: NaiveDate,
}

/// An outpost still being built.
#[derive(Clone, Copy, Debug)]
pub struct Rising {
    pub at: Coord,
    pub outpost: Outpost,
}

/// A ship in flight.
#[derive(Clone, Debug)]
pub struct Trip {
    pub captain: String,
    pub from: Coord,
    pub target: Coord,
    pub launched_at: DateTime<Utc>,
    pub lands_at: DateTime<Utc>,
}

/// The packing as the player has it now, which need not add up yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draft {
    pub fuel: u8,
    pub scanner: u8,
    pub hold: u8,
}

/// One of the three numbers a ship is packed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gauge {
    Fuel,
    Scanner,
    Hold,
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

/// The least the page is drawn in. An 80 by 24 terminal leaves it 78 by 22.
const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 20;
/// The panel's columns, and what it takes when the page is this wide.
const PANEL_COLS: u16 = 32;
const PANEL_COLS_ROOMY: u16 = 40;
const ROOMY: u16 = 120;

/// The page: the map, the panel at its right and the keys under both.
/// `None` when there is no room for a map.
pub fn draw(frame: &mut Frame, area: Rect, view: &AtlasView<'_>) -> Option<MapGrid> {
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        draw_too_small(frame, area, "The atlas", MIN_WIDTH, MIN_HEIGHT);
        return None;
    }
    let body = Rect {
        height: area.height - 1,
        ..area
    };
    let panel_cols = match area.width >= ROOMY {
        true => PANEL_COLS_ROOMY,
        false => PANEL_COLS,
    };
    let map = Rect {
        width: area.width - panel_cols - 1,
        ..body
    };
    let side = Rect {
        x: area.x + area.width - panel_cols,
        width: panel_cols,
        ..body
    };
    let rule = Block::default()
        .borders(Borders::LEFT)
        .border_style(Style::default().fg(theme::BORDER_DIM()));
    let inner = rule.inner(side);
    frame.render_widget(rule, side);
    let grid = map_ui::draw(frame, map, view);
    // A column of air beside the rule.
    let panel = Rect {
        x: inner.x + 1,
        width: inner.width - 1,
        ..inner
    };
    let lines = panel_ui::lines(view, usize::from(panel.width), usize::from(panel.height));
    frame.render_widget(Paragraph::new(lines), panel);
    draw_keys(frame, area, area.height - 1, view.keys);
    Some(grid)
}

/// The keys on one row of `area`, `down` from its top.
pub(super) fn draw_keys(frame: &mut Frame, area: Rect, down: u16, keys: &[(&str, &str)]) {
    let row = Rect {
        y: area.y + down,
        height: 1,
        ..area
    };
    frame.render_widget(Paragraph::new(hint_line(keys)), row);
}

// What the surfaces share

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

/// How long until `at`, its two largest units, rounded up to the minute.
pub(super) fn time_left(now: DateTime<Utc>, at: DateTime<Utc>) -> String {
    let minutes = (at - now + Duration::seconds(59)).num_minutes().max(0);
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours, minutes) {
        (0, 0, 0) => "a moment".to_string(),
        (0, 0, m) => format!("{m}m"),
        (0, h, m) => format!("{h}h {m}m"),
        (d, h, _) => format!("{d}d {h}h"),
    }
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
