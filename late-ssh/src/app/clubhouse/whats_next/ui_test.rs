use ratatui::layout::Rect;

use super::draw;
use crate::app::clubhouse::whats_next::state::{Menu, Offer};

/// On a terminal too short for every row, the rows drawn follow the cursor.
#[test]
fn a_short_terminal_keeps_the_picked_row_on_screen() {
    let mut menu = Menu::new(Offer {
        house_board: None,
        puzzle: Some(0),
    });
    menu.down();
    menu.down();

    let backend = ratatui::backend::TestBackend::new(80, 12);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| draw(frame, Rect::new(1, 1, 78, 10), &menu))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let rows: Vec<String> = (0..12)
        .map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    let joined = rows.join("\n");

    assert!(joined.contains("> Say hi"), "{rows:#?}");
    assert!(joined.contains("A real dungeon"), "{rows:#?}");
    assert!(!joined.contains("Another puzzle"), "{rows:#?}");
    assert!(joined.contains("[Esc] just look around"), "{rows:#?}");
}
