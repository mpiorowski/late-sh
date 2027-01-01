use ratatui::{Terminal, backend::TestBackend};

use super::{draw_game, hit_test};
use crate::app::arcade::spider::state::state_test::{test_state, won_state};
use crate::app::arcade::spider::state::{COLUMNS, Focus, State};

const WIDTH: u16 = 100;
const HEIGHT: u16 = 40;

fn rendered(state: &State) -> String {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal");
    terminal
        .draw(|frame| draw_game(frame, frame.area(), state, true))
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

/// Ten columns at the boxed card size, which is why Spider does not use
/// Solitaire's five-line cards: the header has to fit on one terminal row.
#[tokio::test]
async fn the_board_names_all_ten_columns() {
    let text = rendered(&test_state());
    for col in 1..=COLUMNS {
        assert!(text.contains(&format!("T{col}")), "no T{col} in:\n{text}");
    }
}

#[tokio::test]
async fn the_status_line_counts_runs_and_deals() {
    let text = rendered(&test_state());
    assert!(text.contains("0/8"), "no run count in:\n{text}");
    assert!(text.contains("0/104"), "no score in:\n{text}");
}

/// Winning says so, and an open board does not.
#[tokio::test]
async fn the_win_card_shows_once_the_last_run_lands() {
    assert!(!rendered(&test_state()).contains("YOU WON!"));

    let won = rendered(&won_state());
    assert!(won.contains("YOU WON!"), "{won}");
}

/// Cells drawn as the cursor: the amber fill `block_style` gives the
/// focused card or slot.
fn cursor_cells(state: &State) -> usize {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal");
    terminal
        .draw(|frame| draw_game(frame, frame.area(), state, true))
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .filter(|cell| {
            cell.fg == crate::app::common::theme::AMBER()
                && cell.modifier.contains(ratatui::style::Modifier::REVERSED)
        })
        .count()
}

#[tokio::test]
async fn the_cursor_is_drawn_somewhere() {
    let mut state = test_state();
    state.cursor = Focus::Tableau(0, 0);
    assert!(cursor_cells(&state) > 0);
}

/// A click has to land on the card the frame drew, so the hit test walks
/// back through the same geometry the renderer used.
#[tokio::test]
async fn a_click_lands_on_the_column_it_looks_like() {
    let state = test_state();
    let area = ratatui::layout::Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    };
    let board = super::hit_area(area);

    for col in 0..COLUMNS {
        let x = board.x + (col * 6) as u16;
        let y = board.y + 3;
        assert_eq!(
            hit_test(area, &state, x, y),
            Some(Focus::Tableau(col, 0)),
            "column {col} at x={x}"
        );
    }

    // The top-left slot is the stock.
    assert_eq!(hit_test(area, &state, board.x, board.y), Some(Focus::Stock));
}

#[tokio::test]
async fn a_click_outside_the_board_hits_nothing() {
    let state = test_state();
    let area = ratatui::layout::Rect {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    };
    assert_eq!(hit_test(area, &state, WIDTH - 1, HEIGHT - 1), None);
}
