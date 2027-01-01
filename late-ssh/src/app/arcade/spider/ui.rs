use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::state::{
    COLUMNS, Card, FOUNDATIONS, Focus, Mode, State, Suit, TableauCard, to_playing_card,
};
use crate::app::arcade::ui::{
    GameBottomBar, draw_game_frame, draw_game_overlay, game_content_area, keys_line, status_line,
    tip_line,
};
use crate::app::common::theme;
use crate::app::games::cards::AsciiCardTheme;

/// Ten columns will not fit at Solitaire's five-line outline size, and a
/// Spider pile runs twenty cards deep, so the board is drawn one line per
/// card: `|A S|`, five cells, one column of gap between piles.
const SPIDER_CARD_THEME: AsciiCardTheme = AsciiCardTheme::Boxed;
const CARD_WIDTH: usize = 5;
const COLUMN_STRIDE: usize = CARD_WIDTH + 1;
/// The `ST ` label in front of the stock card, so a click on the word
/// counts as a click on the pile.
const STOCK_LABEL_WIDTH: usize = 3;
/// Rows above the tableau: the stock line, a blank, the column header.
const TABLEAU_TOP: usize = 3;
const BOARD_WIDTH: u16 = (COLUMNS * COLUMN_STRIDE - 1) as u16;
const BOARD_HEIGHT: u16 = 44;

pub fn draw_game(frame: &mut Frame, area: Rect, state: &State, show_bottom_bar: bool) {
    let mode_str = match state.mode {
        Mode::Daily => "daily".to_string(),
        Mode::Personal => "personal".to_string(),
    };

    let bottom = GameBottomBar {
        status: status_line(vec![
            ("mode", mode_str, theme::AMBER_GLOW()),
            ("diff", state.difficulty_key().to_string(), theme::SUCCESS()),
            (
                "runs",
                format!("{}/{FOUNDATIONS}", state.runs_complete()),
                theme::SUCCESS(),
            ),
            (
                "score",
                format!("{}/104", state.score()),
                theme::TEXT_BRIGHT(),
            ),
            (
                "deals",
                state.deals_left().to_string(),
                theme::TEXT_BRIGHT(),
            ),
            ("sel", state.selection_label(), theme::TEXT_BRIGHT()),
        ]),
        keys: keys_line(
            vec![
                ("h/j/k/l", "move"),
                ("Space", "select/place"),
                ("f", "deal row"),
                ("a", "auto"),
                ("u", "undo"),
                ("d/p/n", "new"),
                ("[ ]", "suits"),
                ("r", "reset"),
                ("g", "reroll"),
                ("!", "rules"),
                ("`", "dashboard"),
                ("Esc", "exit"),
            ]
            .into_iter()
            .chain(crate::app::arcade::ui::share_hints(super::share::is_ready(
                state,
            )))
            .collect(),
        ),
        tip: Some(tip_line(tip(state))),
    };

    let board_area = draw_game_frame(frame, area, "Spider", bottom, show_bottom_bar);
    let board_rect = spider_board_rect(board_area);
    let lines: Vec<_> = board_lines(state)
        .into_iter()
        .skip(state.scroll_offset as usize)
        .collect();
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Left), board_rect);

    if state.is_game_over {
        let subtext = match state.mode {
            Mode::Daily => "Change suits via [ ]",
            Mode::Personal => "n for new",
        };
        draw_game_overlay(frame, board_area, "YOU WON!", subtext, theme::SUCCESS());
    }
}

/// The one line of guidance under the board. A pending confirm always wins;
/// after that the most useful thing to say is why the stock refused.
fn tip(state: &State) -> &'static str {
    if let Some(kind) = state.reset_pending {
        return kind.confirm_tip();
    }
    if state.stock.len() >= COLUMNS && state.tableau.iter().any(Vec::is_empty) {
        return "Fill every empty column before the stock will deal another row.";
    }
    "Build down by rank in any suit; a run lifts only when it is one suit in order."
}

pub fn hit_test(area: Rect, state: &State, x: u16, y: u16) -> Option<Focus> {
    let board_rect = spider_board_rect(game_content_area(area, true, true));
    if !rect_contains(board_rect, x, y) {
        return None;
    }

    let local_x = x.saturating_sub(board_rect.x) as usize;
    let local_y = y.saturating_sub(board_rect.y) as usize + state.scroll_offset as usize;

    if local_y == 0 {
        return (local_x < STOCK_LABEL_WIDTH + CARD_WIDTH).then_some(Focus::Stock);
    }
    let col = tableau_col_from_x(local_x)?;
    if local_y + 1 == TABLEAU_TOP {
        // The column header: a click there means "the end of this pile".
        return Some(Focus::Tableau(col, max_row(state, col)));
    }
    if local_y < TABLEAU_TOP {
        return None;
    }
    let row = local_y - TABLEAU_TOP;
    Some(Focus::Tableau(col, row.min(max_row(state, col))))
}

pub fn hit_area(area: Rect) -> Rect {
    spider_board_rect(game_content_area(area, true, true))
}

fn spider_board_rect(board_area: Rect) -> Rect {
    let board_width = BOARD_WIDTH.min(board_area.width);
    let board_height = BOARD_HEIGHT.min(board_area.height);
    Rect {
        x: board_area.x + (board_area.width.saturating_sub(board_width)) / 2,
        y: board_area.y,
        width: board_width,
        height: board_height,
    }
}

fn rect_contains(rect: Rect, x: u16, y: u16) -> bool {
    x >= rect.x
        && x < rect.x.saturating_add(rect.width)
        && y >= rect.y
        && y < rect.y.saturating_add(rect.height)
}

fn tableau_col_from_x(x: usize) -> Option<usize> {
    let col = x / COLUMN_STRIDE;
    let within = x % COLUMN_STRIDE;
    (col < COLUMNS && within < CARD_WIDTH).then_some(col)
}

fn max_row(state: &State, col: usize) -> usize {
    state
        .tableau
        .get(col)
        .map_or(0, |pile| pile.len().saturating_sub(1))
}

fn board_lines(state: &State) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(vec![
            stock_span(state),
            Span::raw("   "),
            Span::styled("runs ", Style::default().fg(theme::TEXT_DIM())),
            runs_span(state),
        ]),
        Line::from(""),
        Line::from(vec![Span::styled(
            tableau_header_line(),
            Style::default().fg(theme::TEXT_DIM()),
        )]),
    ];

    for row in 0..state.max_tableau_height() {
        let mut spans = Vec::with_capacity(COLUMNS * 2);
        for col in 0..COLUMNS {
            spans.push(tableau_span(
                state,
                col,
                row,
                state.visible_tableau_card(col, row),
            ));
            if col + 1 < COLUMNS {
                spans.push(Span::raw(" "));
            }
        }
        lines.push(Line::from(spans));
    }
    lines
}

fn tableau_header_line() -> String {
    (1..=COLUMNS)
        .map(|idx| format!("{:^width$}", format!("T{idx}"), width = CARD_WIDTH))
        .collect::<Vec<_>>()
        .join(" ")
}

fn stock_span(state: &State) -> Span<'static> {
    let text = format!(
        "ST {}",
        SPIDER_CARD_THEME.render_stock_count_compact(state.stock.len())
    );
    Span::styled(
        text,
        block_style(matches!(state.cursor, Focus::Stock), false, None),
    )
}

/// The eight run slots: the suit of each run collected, a dot for each one
/// still out on the table.
fn runs_span(state: &State) -> Span<'static> {
    let collected = state.completed_suits();
    let mut text = String::with_capacity(FOUNDATIONS * 2);
    for slot in 0..FOUNDATIONS {
        if slot > 0 {
            text.push(' ');
        }
        text.push(collected.get(slot).map_or('·', |suit| suit.glyph()));
    }
    Span::styled(text, Style::default().fg(theme::SUCCESS()))
}

fn tableau_span(state: &State, col: usize, row: usize, card: Option<TableauCard>) -> Span<'static> {
    let focused = matches!(state.cursor, Focus::Tableau(cursor_col, cursor_row) if cursor_col == col && cursor_row == row);
    let selected = state.is_in_selection(col, row);
    match card {
        Some(TableauCard {
            card,
            face_up: true,
        }) => Span::styled(
            top_card_text(card),
            block_style(focused, selected, Some(card.suit)),
        ),
        Some(_) => Span::styled(
            SPIDER_CARD_THEME.render_back_compact().to_string(),
            muted_block_style(focused, selected, theme::TEXT_DIM()),
        ),
        None => Span::styled(
            SPIDER_CARD_THEME.render_empty_compact().to_string(),
            muted_block_style(focused, selected, theme::TEXT_FAINT()),
        ),
    }
}

fn top_card_text(card: Card) -> String {
    SPIDER_CARD_THEME.render_face_compact(to_playing_card(card))
}

fn block_style(focused: bool, selected: bool, suit: Option<Suit>) -> Style {
    let fg = match suit {
        Some(suit) if suit.is_red() => theme::ERROR(),
        Some(_) => theme::TEXT_BRIGHT(),
        None => theme::TEXT(),
    };

    // Focus beats selection, as Solitaire's board does it: both are solid
    // accent fills with the card punched through, amber for the cursor and
    // green for the picked-up run.
    if focused {
        theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD)
    } else if selected {
        theme::punch_through(theme::SUCCESS()).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(fg)
    }
}

/// A card back or an empty slot: drawn in `muted` until the cursor or the
/// selection fills it, where the fill must keep its own accent.
fn muted_block_style(focused: bool, selected: bool, muted: Color) -> Style {
    match focused || selected {
        true => block_style(focused, selected, None),
        false => Style::default().fg(muted),
    }
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
