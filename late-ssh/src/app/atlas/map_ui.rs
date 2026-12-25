//! The atlas' map. A sector is two columns by one row, which is square in a
//! terminal, so the wall is round: the left column says what stands there or
//! what the way in is like, the right one what moves over it or that it has
//! a name. A lit sector is filled with the heat of its best signal.
//!
//! The map is 128 by 32 and the page seldom is, so it follows the cursor, as
//! near the middle as the edges allow.

use std::collections::HashMap;

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::expedition::{Fuel, Sky, Survey, fuel_needed};
use super::ui::{AtlasView, MapGrid, Trip, heat, heat_at};
use super::world::{Coord, Danger, HEIGHT, HOME, WALL_RADIUS, WIDTH};
use crate::app::common::theme;

pub(super) const SECTOR_COLS: u16 = 2;
/// The rows under the map that say what the marks are.
const LEGEND_ROWS: u16 = 2;

/// What is drawn over a sector's right column.
#[derive(Clone, Copy)]
enum Over {
    /// A ship, as the way it points.
    Ship { heading: char, mine: bool },
    /// Where one is going.
    Target { mine: bool },
    /// The way the player's own ship still has to go.
    Course,
}

pub(super) fn draw(frame: &mut Frame, area: Rect, view: &AtlasView<'_>) -> MapGrid {
    let across = (area.width / SECTOR_COLS).min(u16::from(WIDTH));
    let down = (area.height - LEGEND_ROWS).min(u16::from(HEIGHT));
    let first = Coord::new(
        first(view.cursor.x(), WIDTH, across),
        first(view.cursor.y(), HEIGHT, down),
    )
    .expect("a viewport starts on the map");
    let grid = MapGrid {
        area: Rect {
            x: area.x + (area.width - across * SECTOR_COLS) / 2,
            y: area.y + (area.height - LEGEND_ROWS - down) / 2,
            width: across * SECTOR_COLS,
            height: down,
        },
        first,
    };
    let over = traffic(view);
    let rows: Vec<Line<'static>> = (0..down)
        .map(|dy| {
            Line::from_iter((0..across).flat_map(|dx| {
                let at = Coord::new(
                    i32::from(first.x()) + i32::from(dx),
                    i32::from(first.y()) + i32::from(dy),
                )
                .expect("a viewport stays on the map");
                sector(view, at, over.get(&at).copied())
            }))
        })
        .collect();
    frame.render_widget(Paragraph::new(rows), grid.area);
    // In line with the keys under it.
    let legend = Rect {
        x: area.x + 1,
        width: area.width - 1,
        y: area.y + area.height - LEGEND_ROWS,
        height: LEGEND_ROWS,
        ..area
    };
    frame.render_widget(Paragraph::new(legend_lines(legend.width)), legend);
    grid
}

/// The first sector to draw along one side, so the cursor is on screen.
fn first(cursor: u8, total: u8, visible: u16) -> i32 {
    let last = i32::from(total) - i32::from(visible);
    (i32::from(cursor) - i32::from(visible) / 2).clamp(0, last)
}

/// Every ship in flight, the player's own on top.
fn traffic(view: &AtlasView<'_>) -> HashMap<Coord, Over> {
    let mut over = HashMap::new();
    for trip in view.others {
        over.insert(trip.target, Over::Target { mine: false });
    }
    for trip in view.others {
        let (at, heading) = position(view, trip);
        over.insert(
            at,
            Over::Ship {
                heading,
                mine: false,
            },
        );
    }
    if let Some(trip) = view.mine {
        let (at, heading) = position(view, trip);
        let steps = at.distance(trip.target).0;
        for step in 1..=steps {
            let way = between(at, trip.target, f64::from(step) / f64::from(steps));
            over.insert(way, Over::Course);
        }
        over.insert(trip.target, Over::Target { mine: true });
        over.insert(
            at,
            Over::Ship {
                heading,
                mine: true,
            },
        );
    }
    over
}

/// Where a ship is now, and the way it points.
fn position(view: &AtlasView<'_>, trip: &Trip) -> (Coord, char) {
    let whole = (trip.lands_at - trip.launched_at).num_seconds() as f64;
    let gone = (view.now - trip.launched_at).num_seconds() as f64;
    let at = between(trip.from, trip.target, (gone / whole).clamp(0.0, 1.0));
    let dx = i32::from(trip.target.x()) - i32::from(trip.from.x());
    let dy = i32::from(trip.target.y()) - i32::from(trip.from.y());
    let heading = match (dx.abs() >= dy.abs(), dx >= 0, dy >= 0) {
        (true, true, _) => '>',
        (true, false, _) => '<',
        (false, _, true) => 'v',
        (false, _, false) => '^',
    };
    (at, heading)
}

/// The sector `part` of the way from one to another.
fn between(from: Coord, to: Coord, part: f64) -> Coord {
    let along = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round() as i32;
    Coord::new(along(from.x(), to.x()), along(from.y(), to.y()))
        .expect("between two sectors is on the map")
}

/// A sector's two columns.
fn sector(view: &AtlasView<'_>, at: Coord, over: Option<Over>) -> [Span<'static>; 2] {
    let (fill, left, right) = match view.is_static(at) {
        true => {
            let [left, right] = snow(at).map(|ch| (ch, theme::TEXT_FAINT()));
            (None, left, right)
        }
        false => {
            let (fill, left, right) = ground(view, at);
            let right = match over {
                Some(over) => mark(over),
                None => right,
            };
            (fill, left, right)
        }
    };
    let cursor = at == view.cursor;
    [left, right].map(|(ch, ink)| {
        let style = match (cursor, fill) {
            (true, _) => theme::punch_through(theme::AMBER_GLOW()),
            (false, Some(fill)) => Style::default().bg(fill).fg(ink_on(fill)),
            (false, None) => Style::default().fg(ink),
        };
        Span::styled(ch.to_string(), style.add_modifier(Modifier::BOLD))
    })
}

type Mark = (char, Color);

/// A sector without what moves over it: its fill, and its two marks.
fn ground(view: &AtlasView<'_>, at: Coord) -> (Option<Color>, Mark, Mark) {
    let none = (' ', theme::TEXT());
    if at == HOME {
        return (None, ('⌂', theme::AMBER()), none);
    }
    let built = match (view.bases.outposts().contains(&at), view.rising_at(at)) {
        (true, _) => Some(('▲', theme::SUCCESS())),
        (false, Some(_)) => Some(('△', theme::SUCCESS())),
        (false, None) => None,
    };
    let (_, distance) = view.bases.nearest(at);
    let in_range = fuel_needed(distance, Danger::Quiet) <= Fuel(view.draft.fuel);
    match (view.chart.survey(at), Sky::over(view.world, view.chart, at)) {
        (Survey::Lit { .. }, _) | (_, Sky::Lit) => {
            let finds = view.finds_at(at);
            let loudest = finds.iter().map(|find| find.site.signal).max();
            let fill = match loudest {
                Some(signal) => heat(signal),
                None => theme::BORDER_DIM(),
            };
            let named = match finds.iter().any(|find| find.name.is_some()) {
                true => ('*', theme::TEXT()),
                false => none,
            };
            (Some(fill), built.unwrap_or(none), named)
        }
        (Survey::Scouted, Sky::Dark { forecast, .. }) => {
            let ink = match in_range {
                true => theme::ERROR(),
                false => theme::TEXT_FAINT(),
            };
            (None, ('x', ink), (danger_mark(forecast), ink))
        }
        (Survey::Dark, Sky::Dark { forecast, .. }) => match in_range {
            true => (None, (danger_mark(forecast), theme::TEXT_DIM()), none),
            // The wall, for those who may cross it.
            false if at.distance(HOME).0 == WALL_RADIUS.0 + 1 => {
                (None, (':', theme::TEXT_FAINT()), none)
            }
            false => (None, none, none),
        },
    }
}

fn danger_mark(danger: Danger) -> char {
    match danger {
        Danger::Quiet => '·',
        Danger::Rough => '~',
        Danger::Storm => '!',
    }
}

fn mark(over: Over) -> Mark {
    let whose = |mine| match mine {
        true => theme::AMBER_GLOW(),
        false => theme::CHAT_AUTHOR(),
    };
    match over {
        Over::Ship { heading, mine } => (heading, whose(mine)),
        Over::Target { mine } => ('o', whose(mine)),
        Over::Course => ('•', theme::AMBER_DIM()),
    }
}

/// Black or white, whichever reads better on a fill.
fn ink_on(fill: Color) -> Color {
    let against = |ink| theme::contrast_ratio(ink, fill).unwrap_or(0.0);
    let (black, white) = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
    match against(black) > against(white) {
        true => black,
        false => white,
    }
}

/// The static past the wall: the same for a sector every time it is drawn,
/// so it costs nothing on the wire.
fn snow(at: Coord) -> [char; 2] {
    let mut mix = (u32::from(at.y()) << 8 | u32::from(at.x())).wrapping_mul(0x9e37_79b1);
    [0, 1].map(|_| {
        mix = (mix ^ (mix >> 13)).wrapping_mul(0x5bd1_e995);
        ['░', ' ', '▒', '░', ' '][(mix >> 16) as usize % 5]
    })
}

/// What the marks are, and the heat from no signal to the source.
fn legend_lines(width: u16) -> Vec<Line<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    let ink = |color| Style::default().fg(color).add_modifier(Modifier::BOLD);
    let mut marks = Vec::new();
    for danger in [Danger::Quiet, Danger::Rough, Danger::Storm] {
        marks.push(Span::styled(
            danger_mark(danger).to_string(),
            ink(theme::TEXT_DIM()),
        ));
        marks.push(Span::styled(format!(" {}  ", danger.label()), dim));
    }
    marks.push(Span::styled("x", ink(theme::ERROR())));
    marks.push(Span::styled(" turned back", dim));

    let mut built = vec![
        Span::styled("▲", ink(theme::SUCCESS())),
        Span::styled(" outpost  ", dim),
        Span::styled("△", ink(theme::SUCCESS())),
        Span::styled(" building  ", dim),
        Span::styled("*", ink(theme::TEXT())),
        Span::styled(" named  signal ", dim),
    ];
    let used: usize = built.iter().map(Span::width).sum();
    let cells = usize::from(width).saturating_sub(used).min(20);
    built.extend((0..cells).map(|i| {
        let reading = i * 100 / cells.saturating_sub(1).max(1);
        Span::styled("█", Style::default().fg(heat_at(reading as u8)))
    }));
    vec![Line::from(marks), Line::from(built)]
}
