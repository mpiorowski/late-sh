use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use late_core::models::field::{
    FieldBoard, FieldCell, FieldGame, FieldHand, FieldLogRow, FieldMark, FieldMarkKind,
    FieldOutcome, FieldSetup, FieldStatus,
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    text::{Line, Span},
};
use uuid::Uuid;

use super::board::{BoardView, Spec};
use super::ui::{
    NowCard, board_cols, cell_look, cell_story, draw_grid, pan, picture_lines, scroll, side_lines,
};
use crate::app::games::mines_grid::{self, CellLook, FlagLook};

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 3, 12, 0, 0).unwrap()
}

fn texts(lines: &[Line<'_>]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect()
        })
        .collect()
}

/// A 4 by 8 board, 6 mines: kira opened the left half's top two rows,
/// mo two cells and a mine on the right, and mo flagged a cell.
fn fixture(cleared: bool) -> (BoardView, Uuid, Uuid) {
    let (kira, mo) = (Uuid::now_v7(), Uuid::now_v7());
    let mut cells = Vec::new();
    for cell in [0, 1, 2, 3, 8, 9, 10, 11] {
        cells.push(FieldCell {
            cell,
            adjacent: match cell {
                3 => 1,
                11 => 2,
                _ => 0,
            },
            crater: false,
            user_id: Some(kira),
        });
    }
    for (cell, crater) in [(6, false), (7, false), (15, true)] {
        cells.push(FieldCell {
            cell,
            adjacent: match crater {
                true => 0,
                false => 3,
            },
            crater,
            user_id: Some(mo),
        });
    }
    let board = FieldBoard {
        id: Uuid::now_v7(),
        number: 3,
        rows: 4,
        cols: 8,
        setup: FieldSetup::Minefield {
            mines: 6,
            seed: 1,
            safe_cell: Some(0),
        },
        status: match cleared {
            true => FieldStatus::Cleared,
            false => FieldStatus::Standing,
        },
        created: at() - Duration::hours(52),
        opens_at: at() - Duration::hours(52),
        announced_at: Some(at() - Duration::hours(52)),
        cleared_at: cleared.then(at),
    };
    let hand = |user_id, name: &str, opens, good, craters| FieldHand {
        user_id: Some(user_id),
        username: Some(name.to_string()),
        opens,
        good,
        craters,
    };
    let log = |user_id, name: &str, cell, outcome, cells, minutes| FieldLogRow {
        user_id: Some(user_id),
        username: Some(name.to_string()),
        cell,
        outcome,
        cells,
        created: at() - Duration::minutes(minutes),
    };
    let view = BoardView::build(
        &board,
        &Spec::minefield(&board, 6, 1, Some(0)).expect("spec"),
        &cells,
        vec![hand(kira, "kira", 1, 1, 0), hand(mo, "mo", 3, 2, 1)],
        vec![
            log(mo, "mo", 15, FieldOutcome::Crater, 0, 4),
            log(kira, "kira", 0, FieldOutcome::Opened, 8, 180),
        ],
        vec![FieldMark {
            cell: 20,
            kind: FieldMarkKind::Flag,
            user_id: mo,
            username: "mo".to_string(),
            day: NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
        }],
        &[],
    )
    .expect("view");
    (view, kira, mo)
}

#[test]
fn the_cursor_line_says_whose_cell_it_is() {
    let (board, _, _) = fixture(false);

    assert_eq!(cell_story(&board, 3), "A4: opened by kira");
    assert_eq!(cell_story(&board, 15), "B8: mo blew up here");
    assert_eq!(cell_story(&board, 20), "C5: mo says it's a mine");
    assert_eq!(cell_story(&board, 31), "D8: still hidden");
}

#[test]
fn the_cells_are_the_arcades_and_a_cleared_board_shows_its_flags_were_right() {
    let (standing, _, _) = fixture(false);
    assert_eq!(cell_look(&standing, 3), CellLook::Open(1));
    assert_eq!(cell_look(&standing, 15), CellLook::Mine);
    assert_eq!(cell_look(&standing, 20), CellLook::Flag(FlagLook::Standing));
    assert_eq!(cell_look(&standing, 31), CellLook::Hidden { dots: false });

    // Every cell still hidden on a cleared board is a mine.
    let (cleared, _, _) = fixture(true);
    assert_eq!(cell_look(&cleared, 20), CellLook::Flag(FlagLook::Right));
    assert_eq!(cell_story(&cleared, 16), "C1: a mine nobody hit");
}

/// kira's one open flooded 8 cells; mo made two good opens and hit a
/// mine. The flood is one move, so mo ranks first.
#[test]
fn the_side_column_ranks_the_hands_by_good_moves_and_lists_the_last_opens() {
    let (board, _, mo) = fixture(false);

    let lines = texts(&side_lines(&board, board.hand_of(mo), 12, at()));

    assert_eq!(
        lines,
        [
            "hands".to_string(),
            // A crater is a star beside the good moves, and in the log.
            format!("{:<28} * 2", "mo"),
            format!("{:<30} 1", "kira"),
            String::new(),
            "latest".to_string(),
            format!("{:<29} 4m", "mo * B8"),
            format!("{:<29} 3h", "kira A1 +7"),
        ]
    );
}

#[test]
fn the_board_scrolls_to_keep_the_cursor_on_screen_and_stops_at_its_edges() {
    assert_eq!(scroll(0, 48, 20), 0);
    assert_eq!(scroll(9, 48, 20), 0);
    assert_eq!(scroll(24, 48, 20), 14);
    assert_eq!(scroll(47, 48, 20), 28);
    // A board that fits never scrolls.
    assert_eq!(scroll(20, 24, 24), 0);
}

/// A board wider than the page follows the cursor sideways a whole cell at
/// a time, the row letters staying put.
#[test]
fn a_board_wider_than_the_page_pans_to_the_cursors_column() {
    // 16 columns in a room for the letters and five cells.
    assert_eq!(pan(0, 16, 24), Some(0));
    assert_eq!(pan(8, 16, 24), Some(24));
    assert_eq!(pan(15, 16, 24), Some(44));
    assert_eq!(pan(8, 16, mines_grid::width(16)), None, "it fits");

    // The house's 96 columns: a wide page keeps the hands beside as many
    // whole cells as are left, a narrow one gives the board everything.
    assert_eq!(board_cols(400, 96), mines_grid::width(96));
    assert_eq!(board_cols(170, 96), 4 + 32 * 4);
    assert_eq!(board_cols(90, 96), 90);

    let lines = mines_grid::lines(1, 8, |_, col| Span::raw(format!(" {col} ")));
    let mut terminal = Terminal::new(TestBackend::new(20, 4)).expect("terminal");
    terminal
        .draw(|frame| draw_grid(frame, frame.area(), lines, Some(8)))
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let drawn: Vec<String> = (0..4)
        .map(|y| (0..20).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    assert_eq!(
        drawn,
        [
            "     3   4   5   6  ",
            "   ┌───┬───┬───┬───┬",
            " A │ 2 │ 3 │ 4 │ 5 │",
            "   └───┴───┴───┴───┴",
        ]
    );
}

/// Home's card: the board in small with what is hidden solid, what is open
/// gone and a star on a crater, and beside it the numbers that matter from
/// Home. A tile too narrow for the words keeps its one-row stop.
#[test]
fn the_now_card_is_the_board_in_small_beside_what_is_left_and_the_moves() {
    let (board, _, _) = fixture(false);
    // One character a cell on a board this small.
    let picture = picture_lines(&board);
    assert_eq!(
        texts(&picture),
        ["    ██  ", "    ███*", "████████", "████████"]
    );

    let card = NowCard {
        game: FieldGame::Minefield,
        picture,
        board: board.number,
        left: board.left(),
        moves: 1,
    };
    assert_eq!(
        texts(&card.lines(20).expect("wide enough")),
        [
            "    ██    minefield ",
            "    ███*  board 3   ",
            "████████  16 left   ",
            "████████  1 move    ",
        ]
    );
    // A column short, as in Home's stock column, the gap gives one up.
    assert_eq!(
        texts(&card.lines(18).expect("the stock column")),
        [
            "    ██   minefield",
            "    ███* board 3  ",
            "████████ 16 left  ",
            "████████ 1 move   ",
        ]
    );
    assert_eq!(card.lines(17), None);
}
