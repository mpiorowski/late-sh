//! The box, in the tour's own frame: one row per choice, the picked one
//! marked, the keys on the breaker.

use late_core::models::field::FieldGame;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::app::clubhouse::ui::TourHeader;
use crate::app::common::theme;

use super::state::{Choice, HouseBoard, Menu};

/// Columns the names take, so what they say lines up beside them. On an
/// 80-column terminal that leaves a pitch 51 columns before it is cut.
const NAME_COLS: usize = 17;

fn name(choice: Choice) -> &'static str {
    match choice {
        Choice::HouseBoard(_) => "The house board",
        Choice::Puzzle { .. } => "Another puzzle",
        Choice::Dungeon => "A real dungeon",
        Choice::SayHi => "Say hi",
    }
}

fn pitch(choice: Choice) -> String {
    match choice {
        Choice::HouseBoard(HouseBoard { game, moves_left }) => {
            let board = match game {
                FieldGame::Minefield => "one minefield",
                FieldGame::Mural => "one hidden picture",
                FieldGame::Quilt => "one giant sudoku",
            };
            let moves = match moves_left {
                1 => "1 move".to_string(),
                moves => format!("{moves} moves"),
            };
            format!("{board} we all work on, {moves} today")
        }
        Choice::Puzzle { .. } => "today's Minesweeper, a few minutes".to_string(),
        Choice::Dungeon => "DCSS, NetHack or Brogue, right in this terminal".to_string(),
        Choice::SayHi => "#lounge, tell us how you found the place".to_string(),
    }
}

pub(crate) fn draw(frame: &mut Frame, area: Rect, menu: &Menu) {
    let key = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());
    let dim = Style::default().fg(theme::TEXT_DIM());
    let bright = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);

    let rows = menu.choices().iter().enumerate().map(|(index, choice)| {
        let (marker, name_style, pitch_style) = match index == menu.cursor() {
            true => ("> ", key, bright),
            false => ("  ", text, dim),
        };
        Line::from(vec![
            Span::styled(marker, key),
            Span::styled(format!("{:<NAME_COLS$}", name(*choice)), name_style),
            Span::styled(pitch(*choice), pitch_style),
        ])
    });
    // A short terminal gives up the breathing row, then shows the rows that
    // end on the picked one, so the cursor is never on a row not drawn.
    let room = TourHeader::box_pitch_rows(area).max(1);
    let lines: Vec<Line> = match room > menu.choices().len() {
        true => std::iter::once(Line::default()).chain(rows).collect(),
        false => rows
            .skip((menu.cursor() + 1).saturating_sub(room))
            .take(room)
            .collect(),
    };
    TourHeader {
        title: "✦ that was the tour. what next?",
        lines,
        keys: vec![
            Span::styled("[↑↓] ", key),
            Span::styled("pick · ", text),
            Span::styled("[Enter] ", key),
            Span::styled("go · ", text),
            Span::styled("[Esc] ", key),
            Span::styled("just look around", text),
        ],
    }
    .draw_box(frame, area);
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
