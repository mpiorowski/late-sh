use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::Color,
    text::Span,
    widgets::Paragraph,
};

use crate::app::arcade::ui::{
    GameBottomBar, OverlayAnchor, centered_rect, draw_game_frame, draw_game_overlay,
    draw_game_overlay_anchored, keys_line, status_line, tip_line,
};

use crate::app::common::theme;

use super::state::{self, Cell, Mode, State, adjacent_accounted_mine_count};
use crate::app::games::mines;
use crate::app::games::mines_grid::{self, CellLook, FlagLook};

pub fn draw_game(frame: &mut Frame, area: Rect, state: &State, show_bottom_bar: bool) {
    let diff = state.difficulty();
    let mode_str = match state.mode {
        Mode::Daily => "daily",
        Mode::Personal => "personal",
    };

    let lives_str = (0..state::MAX_LIVES)
        .map(|i| if i < state.lives { '#' } else { '.' })
        .collect::<String>();

    let bottom = GameBottomBar {
        status: status_line(vec![
            ("mode", mode_str.to_string(), theme::AMBER_GLOW()),
            ("diff", state.difficulty_key().to_string(), theme::SUCCESS()),
            ("lives", lives_str, lives_color(state.lives)),
            (
                "revealed",
                format!("{}/{}", state.revealed_count(), state.safe_cell_count()),
                theme::TEXT_BRIGHT(),
            ),
            (
                "mines",
                state
                    .mine_count()
                    .saturating_sub(state.flag_count() + state.hit_mine_count())
                    .to_string(),
                theme::AMBER(),
            ),
        ]),
        keys: keys_line(
            vec![
                ("h/j/k/l", "move"),
                ("Space", "reveal/chord"),
                ("f", "flag"),
                ("d/p/n", "daily/pers/new"),
                ("[ ]", "diff"),
                ("o", "cell style"),
                ("{ }", "scroll"),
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
        tip: Some(tip_line(if state.reset_pending {
            "Press again to reset"
        } else {
            "On a revealed cell, press Space to open all adjacent unflagged cells."
        })),
    };

    let board_area = draw_game_frame(frame, area, "Minesweeper", bottom, show_bottom_bar);

    let board_rect = centered_rect(
        board_area,
        mines_grid::width(diff.cols).min(board_area.width),
        mines_grid::height(diff.rows).min(board_area.height),
    );

    frame.render_widget(
        Paragraph::new(
            mines_grid::lines(diff.rows, diff.cols, |row, col| cell_span(state, row, col))
                .into_iter()
                .skip(state.scroll_offset as usize)
                .collect::<Vec<_>>(),
        )
        .alignment(Alignment::Center),
        board_rect,
    );

    if state.is_game_over {
        let won = state.revealed_count() == state.safe_cell_count();
        if won {
            let subtext = match state.mode {
                Mode::Daily => "Change diff via [ ]",
                Mode::Personal => "n for new",
            };
            draw_game_overlay_anchored(
                frame,
                board_area,
                "FIELD CLEARED!",
                subtext,
                theme::SUCCESS(),
                OverlayAnchor::Top,
            );
        } else {
            let subtext = match state.mode {
                Mode::Daily => "Try another diff via [ ]",
                Mode::Personal => "n for new board",
            };
            draw_game_overlay(frame, board_area, "GAME OVER", subtext, Color::Red);
        }
    }
}

/// How the player's cell at (`row`, `col`) is drawn.
fn cell_span(state: &State, row: usize, col: usize) -> Span<'static> {
    let cell = state
        .player_grid()
        .get(row)
        .and_then(|r| r.get(col))
        .copied()
        .unwrap_or(Cell::Hidden);
    let mine_map = state.mine_map();
    let look = match cell {
        Cell::Revealed => CellLook::Open(mines::adjacent(mine_map, row, col)),
        Cell::Flagged => {
            let is_mine = mine_map
                .get(row)
                .and_then(|line| line.get(col))
                .copied()
                .unwrap_or(false);
            CellLook::Flag(match (state.is_game_over, is_mine) {
                (false, _) => FlagLook::Standing,
                (true, true) => FlagLook::Right,
                (true, false) => FlagLook::Wrong,
            })
        }
        Cell::MineHit => CellLook::Mine,
        Cell::Hidden => match is_chord_preview_target(state, row, col) {
            true => CellLook::ChordTarget,
            false => CellLook::Hidden {
                dots: state.use_dot_style,
            },
        },
    };
    mines_grid::cell_span(look, state.cursor == (row, col))
}

fn is_chord_preview_target(state: &State, row: usize, col: usize) -> bool {
    if state.is_game_over {
        return false;
    }

    let (cursor_row, cursor_col) = state.cursor;
    if row == cursor_row && col == cursor_col {
        return false;
    }

    let Some(cursor_cell) = state
        .player_grid()
        .get(cursor_row)
        .and_then(|line| line.get(cursor_col))
        .copied()
    else {
        return false;
    };
    if cursor_cell != Cell::Revealed {
        return false;
    }

    let Some(cell) = state
        .player_grid()
        .get(row)
        .and_then(|line| line.get(col))
        .copied()
    else {
        return false;
    };
    if cell != Cell::Hidden {
        return false;
    }

    let row_delta = row.abs_diff(cursor_row);
    let col_delta = col.abs_diff(cursor_col);
    if row_delta > 1 || col_delta > 1 {
        return false;
    }

    let number = mines::adjacent(state.mine_map(), cursor_row, cursor_col);
    number > 0
        && adjacent_accounted_mine_count(state.player_grid(), cursor_row, cursor_col) == number
}

fn lives_color(lives: u8) -> Color {
    match lives {
        3 => Color::Green,
        2 => Color::Yellow,
        1 => Color::Red,
        _ => Color::DarkGray,
    }
}

pub fn hit_area(area: Rect, diff: &state::DifficultyConfig) -> Rect {
    let board_area = crate::app::arcade::ui::game_content_area(area, true, true);
    centered_rect(
        board_area,
        mines_grid::width(diff.cols).min(board_area.width),
        mines_grid::height(diff.rows).min(board_area.height),
    )
}

pub fn hit_test(
    area: Rect,
    diff: &state::DifficultyConfig,
    scroll_offset: u16,
    x: u16,
    y: u16,
) -> Option<(usize, usize)> {
    mines_grid::hit_test(
        hit_area(area, diff),
        diff.rows,
        diff.cols,
        scroll_offset,
        x,
        y,
    )
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
