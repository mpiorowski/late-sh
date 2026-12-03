//! A mines board on screen: the ruled grid, how each cell looks, and the
//! click that finds a cell. The Arcade's Minesweeper and the minefield
//! (`app/field`) both draw through it, so one board's tweak is the other's.

use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

use crate::app::common::theme;

/// Columns a cell takes with the rule on its right.
pub const CELL_COLS: u16 = 4;
/// Columns the row letters and the grid's left rule take.
pub const GUTTER_COLS: u16 = 4;
/// Rows over the first board row: the column numbers and the top rule.
const HEAD_ROWS: u16 = 2;

const CHORD_GLYPH: &str = "\u{2591}\u{2591}\u{2591}";
const MARK_INK: Color = Color::Rgb(20, 16, 10);

/// Columns a board `cols` cells wide is drawn in.
pub fn width(cols: usize) -> u16 {
    cols as u16 * CELL_COLS + GUTTER_COLS
}

/// Rows a board `rows` cells tall is drawn in: a rule between every two
/// rows.
pub fn height(rows: usize) -> u16 {
    rows as u16 * 2 + HEAD_ROWS
}

/// The line of `lines` that draws board row `row`.
pub fn line_of_row(row: usize) -> u16 {
    HEAD_ROWS + row as u16 * 2
}

/// A row's letter down the grid's left side: `A` for the first.
pub fn row_label(row: usize) -> char {
    (b'A' + row as u8) as char
}

/// A flag while the board is played, and what it turned out to be once
/// the board is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagLook {
    Standing,
    Right,
    Wrong,
}

/// How one cell is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellLook {
    /// Not opened. `dots` draws it as a dot, else as a solid block.
    Hidden { dots: bool },
    /// Opened, showing how many mines touch it.
    Open(u8),
    Flag(FlagLook),
    /// A hidden cell somebody marked as a guess.
    Question,
    /// A mine somebody opened.
    Mine,
    /// A hidden cell the open under the cursor would uncover.
    ChordTarget,
}

/// One cell, three columns wide. The cursor is Solitaire's solid amber
/// fill with the glyph punched through, so it reads on every palette; a
/// background tint did not.
pub fn cell_span(look: CellLook, selected: bool) -> Span<'static> {
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let (glyph, style) = match look {
        // Full blocks would punch the cursor's whole fill out, so under the
        // cursor a hidden cell draws blank: solid amber.
        CellLook::Hidden { dots } => {
            let glyph = match (dots, selected) {
                (true, _) => " \u{00b7} ",
                (false, true) => "   ",
                (false, false) => "\u{2588}\u{2588}\u{2588}",
            };
            (glyph.to_string(), faint)
        }
        CellLook::Open(0) => ("   ".to_string(), faint),
        CellLook::Open(count) => (
            format!(" {count} "),
            Style::default()
                .fg(number_color(count))
                .add_modifier(Modifier::BOLD),
        ),
        CellLook::Flag(flag) => (
            " F ".to_string(),
            Style::default()
                .fg(MARK_INK)
                .bg(match flag {
                    FlagLook::Standing => theme::AMBER_GLOW(),
                    FlagLook::Right => theme::SUCCESS(),
                    FlagLook::Wrong => theme::ERROR(),
                })
                .add_modifier(Modifier::BOLD),
        ),
        CellLook::Question => (
            " ? ".to_string(),
            Style::default()
                .fg(MARK_INK)
                .bg(theme::TEXT_DIM())
                .add_modifier(Modifier::BOLD),
        ),
        CellLook::Mine => (
            " * ".to_string(),
            Style::default()
                .fg(Color::Rgb(30, 10, 10))
                .bg(Color::Rgb(180, 56, 48))
                .add_modifier(Modifier::BOLD),
        ),
        CellLook::ChordTarget => (
            CHORD_GLYPH.to_string(),
            Style::default().fg(theme::BORDER_DIM()),
        ),
    };
    match selected {
        true => Span::styled(
            glyph,
            theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD),
        ),
        false => Span::styled(glyph, style),
    }
}

fn number_color(count: u8) -> Color {
    match count {
        1 => Color::Blue,
        2 => Color::Green,
        3 => Color::Red,
        4 => Color::Magenta,
        5 => Color::Yellow,
        6 => Color::Cyan,
        7 => Color::Gray,
        _ => Color::DarkGray,
    }
}

/// The whole board, `height(rows)` lines of `width(cols)` columns: the
/// column numbers, then every row between its rules with its letter, each
/// cell as `cell(row, col)` draws it.
pub fn lines(
    rows: usize,
    cols: usize,
    cell: impl Fn(usize, usize) -> Span<'static>,
) -> Vec<Line<'static>> {
    let dim = Style::default().fg(theme::BORDER_DIM());
    let mut lines = Vec::with_capacity(usize::from(height(rows)));
    lines.push(column_numbers(cols));
    lines.push(rule(cols, '\u{250c}', '\u{252c}', '\u{2510}'));
    for row in 0..rows {
        let mut spans = vec![
            Span::styled(
                format!(" {} ", row_label(row)),
                Style::default().fg(theme::TEXT_DIM()),
            ),
            Span::styled("\u{2502}", dim),
        ];
        for col in 0..cols {
            spans.push(cell(row, col));
            spans.push(Span::styled("\u{2502}", dim));
        }
        lines.push(Line::from(spans));
        if row + 1 < rows {
            lines.push(rule(cols, '\u{251c}', '\u{253c}', '\u{2524}'));
        }
    }
    lines.push(rule(cols, '\u{2514}', '\u{2534}', '\u{2518}'));
    lines
}

fn column_numbers(cols: usize) -> Line<'static> {
    let mut spans = vec![Span::raw("    ")];
    for col in 0..cols {
        spans.push(Span::styled(
            format!("{:>2} ", col + 1),
            Style::default().fg(theme::TEXT_DIM()),
        ));
        if col + 1 < cols {
            spans.push(Span::raw(" "));
        }
    }
    Line::from(spans)
}

/// One horizontal rule of the grid, between the corners or tees given.
fn rule(cols: usize, left: char, tee: char, right: char) -> Line<'static> {
    let mut text = format!("   {left}");
    for col in 0..cols {
        text.push_str("\u{2500}\u{2500}\u{2500}");
        text.push(if col + 1 < cols { tee } else { right });
    }
    Line::from(Span::styled(
        text,
        Style::default().fg(theme::BORDER_DIM()),
    ))
}

/// The cell drawn at (`x`, `y`), when the board's lines were drawn centred
/// in `board` from line `scroll` on. `None` on a rule, a label, or a board
/// cut narrower than it is.
pub fn hit_test(
    board: Rect,
    rows: usize,
    cols: usize,
    scroll: u16,
    x: u16,
    y: u16,
) -> Option<(usize, usize)> {
    if x < board.x || x >= board.x + board.width {
        return None;
    }
    if y < board.y || y >= board.y.saturating_add(board.height) {
        return None;
    }
    let content_width = width(cols);
    if board.width < content_width {
        return None;
    }
    let text_start_x = board.x + (board.width - content_width) / 2;
    if x < text_start_x {
        return None;
    }
    let local_x = x - text_start_x;
    if local_x < GUTTER_COLS {
        return None;
    }
    let cell_offset = local_x - GUTTER_COLS;
    let col = usize::from(cell_offset / CELL_COLS);
    let in_cell = cell_offset % CELL_COLS < CELL_COLS - 1;
    if !in_cell || col >= cols {
        return None;
    }

    let line = y.saturating_sub(board.y).saturating_add(scroll);
    if line < HEAD_ROWS || line >= HEAD_ROWS + rows as u16 * 2 {
        return None;
    }
    let board_line = usize::from(line - HEAD_ROWS);
    if !board_line.is_multiple_of(2) {
        return None;
    }
    Some((board_line / 2, col))
}
