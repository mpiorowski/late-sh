//! The atlas' card on the Games hub: what it is, how a trip goes, and the
//! keys. Laid out like the other landings (`door/landing.rs`).

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use super::expedition::{OUTPOST_COST, ShipPoints};
use super::world::WALL_RADIUS;
use crate::app::common::theme;
use crate::app::door::landing;

const LABEL_PAD: usize = 9;

/// Draw the card into `area`, scrolled `scroll` rows; returns how far it
/// could scroll, which the hub clamps input to.
pub fn draw_landing(frame: &mut Frame, area: Rect, scroll: u16) -> u16 {
    let [_, inner, _] = Layout::horizontal([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    landing::render_scrolled(
        frame,
        inner,
        Paragraph::new(lines()).wrap(Wrap { trim: false }),
        scroll,
    )
}

fn lines() -> Vec<Line<'static>> {
    let stat = |label, words: &str| landing::stat(label, words, LABEL_PAD);
    let hint = |key, words| landing::hint(key, words, LABEL_PAD);
    let mut lines = vec![Line::raw("")];
    lines.extend(logo());
    lines.extend([
        Line::raw(""),
        Line::from(Span::styled(
            "One dark map, and the whole house lights it up",
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Send your ship out, come back when it lands, and name what it found.",
            Style::default().fg(theme::TEXT_DIM()),
        )),
        Line::raw(""),
        landing::heading("A trip"),
        stat(
            "pack",
            &format!(
                "{} points to split: fuel to get there, a scanner for what is hidden, a hold for salvage",
                ShipPoints::START.get()
            ),
        ),
        stat("fly", "6 hours, a day or three days, by how far it is"),
        stat(
            "danger",
            "the forecast can be wrong; short on fuel, the ship turns back empty",
        ),
        stat(
            "report",
            "the first ship to a sector gets its picture and its name",
        ),
        Line::raw(""),
        landing::heading("The map"),
        stat("shared", "a sector anybody lights is lit for everyone"),
        stat(
            "outposts",
            &format!(
                "{} salvage from anybody's ship, and every ship can launch from there",
                OUTPOST_COST.0
            ),
        ),
        stat(
            "signal",
            "every find has a reading, and it rises toward the source",
        ),
        stat(
            "wall",
            &format!("{} sectors out the map turns to static", WALL_RADIUS.0),
        ),
        Line::raw(""),
        landing::heading("Launch"),
        landing::action(">", "Enter", "open the atlas", theme::SUCCESS()),
        Line::raw(""),
        landing::heading("Once Inside"),
        hint("arrows", "pick a sector (a click works too)"),
        hint("Tab", "pack the ship"),
        hint("Enter", "launch"),
        hint("o", "open the report of a ship that is back"),
        hint("f", "see what was found in a sector"),
        hint("b  s", "start an outpost, give salvage to one"),
        hint("u", "buy the ship another point"),
        hint("Esc", "back to the hub; the ship flies on"),
    ]);
    lines
}

fn logo() -> Vec<Line<'static>> {
    [
        " █████╗ ████████╗██╗      █████╗ ███████╗",
        "██╔══██╗╚══██╔══╝██║     ██╔══██╗██╔════╝",
        "███████║   ██║   ██║     ███████║███████╗",
        "██╔══██║   ██║   ██║     ██╔══██║╚════██║",
        "██║  ██║   ██║   ███████╗██║  ██║███████║",
        "╚═╝  ╚═╝   ╚═╝   ╚══════╝╚═╝  ╚═╝╚══════╝",
    ]
    .into_iter()
    .map(|line| {
        Line::from(Span::styled(
            line,
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        ))
    })
    .collect()
}
