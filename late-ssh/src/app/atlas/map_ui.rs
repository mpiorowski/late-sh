//! The atlas' map as a grid. A sector is two columns by one row, which is
//! square in a terminal, so a circle of sectors is round; what stands in the
//! two is asked of the page that draws it (`pages/chart_ui.rs`).
//!
//! The map is 128 by 32 and the page seldom is, so it follows the cursor, as
//! near the middle as the edges allow.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Paragraph,
};

use super::ui::MapGrid;
use super::world::{Coord, Danger, HEIGHT, WIDTH};
use crate::app::common::theme;

/// The columns of a sector.
pub(super) const SECTOR_COLS: u16 = 2;

/// A sector as it is to be drawn: its fill and its two columns.
#[derive(Clone, Copy)]
pub(super) struct Cell {
    pub fill: Option<Color>,
    pub left: Mark,
    pub right: Mark,
}

/// The map with every sector asked of `cell`, following the cursor, and
/// `legend` under it.
pub(super) fn paint(
    frame: &mut Frame,
    area: Rect,
    cursor: Coord,
    legend: Vec<Line<'static>>,
    cell: impl Fn(Coord) -> Cell,
) -> MapGrid {
    let under = legend.len() as u16;
    let across = (area.width / SECTOR_COLS).min(u16::from(WIDTH));
    let down = area.height.saturating_sub(under).min(u16::from(HEIGHT));
    let first = Coord::new(
        first(cursor.x(), WIDTH, across),
        first(cursor.y(), HEIGHT, down),
    )
    .expect("a viewport starts on the map");
    let grid = MapGrid {
        area: Rect {
            x: area.x + (area.width - across * SECTOR_COLS) / 2,
            y: area.y,
            width: across * SECTOR_COLS,
            height: down,
        },
        first,
    };
    // Straight into the buffer: a wide terminal has thousands of sectors, and
    // a span for each column of them is most of what a frame would cost.
    let buffer = frame.buffer_mut();
    for (dx, dy) in (0..down).flat_map(|dy| (0..across).map(move |dx| (dx, dy))) {
        let at = Coord::new(
            i32::from(first.x()) + i32::from(dx),
            i32::from(first.y()) + i32::from(dy),
        )
        .expect("a viewport stays on the map");
        let Cell { fill, left, right } = cell(at);
        let x = grid.area.x + dx * SECTOR_COLS;
        for (x, (ch, ink)) in (x..).zip([left, right]) {
            let style = match (at == cursor, fill) {
                (true, _) => theme::punch_through(theme::AMBER_GLOW()),
                (false, Some(fill)) => Style::default().bg(fill).fg(ink),
                (false, None) => Style::default().fg(ink),
            };
            buffer[(x, grid.area.y + dy)]
                .set_char(ch)
                .set_style(style.add_modifier(Modifier::BOLD));
        }
    }
    let below = Rect {
        y: area.y + area.height - under,
        height: under,
        ..area
    };
    frame.render_widget(Paragraph::new(legend), below);
    grid
}

/// The first sector to draw along one side, so the cursor is on screen.
fn first(cursor: u8, total: u8, visible: u16) -> i32 {
    let last = i32::from(total) - i32::from(visible);
    (i32::from(cursor) - i32::from(visible) / 2).clamp(0, last)
}

/// The sector `part` of the way from one to another.
pub(super) fn between(from: Coord, to: Coord, part: f64) -> Coord {
    let along = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as i32;
    Coord::new(along(from.x(), to.x()), along(from.y(), to.y()))
        .expect("between two sectors is on the map")
}

/// What stands in one of a sector's two columns.
pub(super) type Mark = (char, Color);

pub(super) fn danger_mark(danger: Danger) -> char {
    match danger {
        Danger::Quiet => '·',
        Danger::Rough => '~',
        Danger::Storm => '!',
    }
}

/// Black or white, whichever reads better on a fill.
pub(super) fn ink_on(fill: Color) -> Color {
    let against = |ink| theme::contrast_ratio(ink, fill).unwrap_or(0.0);
    let (black, white) = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
    match against(black) > against(white) {
        true => black,
        false => white,
    }
}

/// The static past the wall: the same for a sector every time it is drawn,
/// so it costs nothing on the wire.
pub(super) fn snow(at: Coord) -> [char; 2] {
    let mut mix = (u32::from(at.y()) << 8 | u32::from(at.x())).wrapping_mul(0x9e37_79b1);
    [0, 1].map(|_| {
        mix = (mix ^ (mix >> 13)).wrapping_mul(0x5bd1_e995);
        ['░', ' ', '▒', '░', ' '][(mix >> 16) as usize % 5]
    })
}
