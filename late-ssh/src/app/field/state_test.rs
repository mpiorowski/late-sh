use chrono::Utc;
use late_core::db::Db;
use late_core::models::field::{FieldBoard, FieldMarkKind};
use late_core::test_utils::create_test_user;
use ratatui::layout::Rect;
use uuid::Uuid;

use super::board::{CellView, FieldRules, Size};
use super::state::{Drawn, FieldState, Grid};
use super::svc::FieldService;
use crate::app::common::primitives::BannerKind;
use crate::app::games::mines_grid;
use crate::test_helpers::{new_test_db, wait_until};

const RULES: FieldRules = FieldRules {
    rows: 6,
    cols: 8,
    mines: 12,
    quilt: super::quilt::Layout { across: 1, down: 1 },
    daily_opens: 3,
    daily_marks: 2,
    mural_marks: 4,
    lapse_days: 7,
    reward_chips: 1_000,
    reward_opens: 2,
    opens_time: FieldRules::HOUSE.opens_time,
};

/// The whole 6 by 8 board drawn from the screen's corner, unscrolled:
/// cell (row, col) is at column `4 + 4 * col`, line `2 + 2 * row`.
const GRID: Grid = Grid {
    board: Rect {
        x: 0,
        y: 0,
        width: 36,
        height: 14,
    },
    scroll: 0,
    pan: None,
    size: Size { rows: 6, cols: 8 },
};

/// A service with a board standing under a fixed seed.
async fn raised(db: &Db) -> FieldService {
    let mut client = db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    FieldBoard::raise_in_tx(
        &tx,
        RULES.minefield_params(42),
        chrono::DateTime::UNIX_EPOCH,
    )
    .await
    .expect("raise a board");
    tx.commit().await.expect("commit");
    let svc = FieldService::new(db.clone(), RULES);
    svc.refresh().await.expect("refresh");
    svc
}

/// A session on that board.
async fn open_board(db: &Db, user_id: Uuid) -> FieldState {
    session(raised(db).await, user_id)
}

fn session(svc: FieldService, user_id: Uuid) -> FieldState {
    let mut state = FieldState::new(svc, user_id);
    state.tick();
    state.enter();
    state.set_drawn(Some(Drawn::Minefield(GRID)));
    state
}

#[test]
fn a_click_finds_the_cell_drawn_under_it_however_far_the_board_is_scrolled() {
    let size = Size { rows: 16, cols: 16 };
    // A page too short for the board: ten of its lines, from the seventh.
    let grid = Grid {
        board: Rect::new(10, 5, mines_grid::width(16), 10),
        scroll: 6,
        pan: None,
        size,
    };
    // All three columns of a cell are the cell.
    assert_eq!(grid.cell_at(14, 5), Some(size.cell(2, 0)));
    assert_eq!(grid.cell_at(16, 5), Some(size.cell(2, 0)));
    assert_eq!(grid.cell_at(18, 7), Some(size.cell(3, 1)));
    // The rule under a row, the rule beside a cell, the row letters and
    // everything past the page's last line are not.
    assert_eq!(grid.cell_at(14, 6), None);
    assert_eq!(grid.cell_at(17, 5), None);
    assert_eq!(grid.cell_at(11, 5), None);
    assert_eq!(grid.cell_at(14, 15), None);

    // A page too narrow as well: the letters and five cells, from the
    // board's fourth column.
    let narrow = Grid {
        board: Rect::new(10, 5, 24, 10),
        scroll: 6,
        pan: Some(12),
        size,
    };
    assert_eq!(narrow.cell_at(14, 5), Some(size.cell(2, 3)));
    assert_eq!(narrow.cell_at(32, 7), Some(size.cell(3, 7)));
    // The row letters stay where they are and are still not a cell, and
    // the board ends at the page's edge.
    assert_eq!(narrow.cell_at(11, 5), None);
    assert_eq!(narrow.cell_at(34, 5), None);
}

/// The next board may be another size, so a click that beats its first
/// frame must not land where the last one was drawn.
#[tokio::test]
async fn a_click_finds_nothing_until_the_next_board_is_drawn() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let svc = raised(db).await;
    let mut state = session(svc.clone(), kira.id);
    assert!(state.click(12, 4));

    let mut client = db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let cleared = state.shown().expect("a board").id;
    FieldBoard::clear_in_tx(&tx, cleared, Utc::now())
        .await
        .expect("clear the board");
    let smaller = FieldRules { rows: 5, ..RULES };
    FieldBoard::raise_in_tx(
        &tx,
        smaller.minefield_params(43),
        chrono::DateTime::UNIX_EPOCH,
    )
    .await
    .expect("raise the next");
    tx.commit().await.expect("commit");
    svc.refresh().await.expect("refresh");
    state.tick();

    let size = state.shown().expect("the next board").size;
    // The last row of the board before, which this one does not have.
    assert!(!state.click(4, 12));
    assert!(!state.right_click(4, 12));
    assert!(state.cursor() < size.area());
}

#[tokio::test]
async fn the_cursor_starts_mid_board_and_stops_at_the_edges() {
    let test_db = new_test_db().await;
    let kira = create_test_user(&test_db.db, "kira").await;
    let mut state = open_board(&test_db.db, kira.id).await;
    let size = state.shown().expect("a board").size;

    assert_eq!(size.row_col(state.cursor()), (3, 4));
    state.move_cursor(-9, -9);
    assert_eq!(size.row_col(state.cursor()), (0, 0));
    state.move_cursor(1, 2);
    assert_eq!(size.row_col(state.cursor()), (1, 2));
    state.move_cursor(9, 9);
    assert_eq!(size.row_col(state.cursor()), (5, 7));
}

#[tokio::test]
async fn a_click_moves_the_cursor_and_a_second_on_the_same_cell_opens_it() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mut state = open_board(db, kira.id).await;
    let now = Utc::now();
    let today = now.date_naive();

    // Row 1, column 2: cell 10.
    assert!(state.click(12, 4));
    assert_eq!(state.cursor(), 10);
    // A click somewhere else first is a move, not the second click.
    assert!(state.click(8, 2));
    assert!(state.click(12, 4));
    assert_eq!(state.cursor(), 10);
    assert_eq!(state.ration(today).opens_left, 3, "nothing was opened yet");
    assert_eq!(
        state.opens_waiting(now),
        None,
        "the board waits on nobody who has not opened a cell"
    );

    assert!(state.click(13, 4));
    let mut banner = None;
    wait_until(
        || {
            let tick = state.tick();
            banner = banner.take().or(tick.banner);
            let answered = banner.is_some();
            async move { answered }
        },
        "the open's answer",
    )
    .await;

    let banner = banner.expect("an answer");
    assert!(matches!(banner.kind, BannerKind::Success));
    assert!(
        banner.message.ends_with("2 opens left today"),
        "{}",
        banner.message
    );
    assert!(matches!(
        state.shown().expect("a board").cell(10),
        CellView::Open { hand: 0, .. }
    ));
    assert_eq!(state.ration(today).opens_left, 2);
    // Having opened a cell they are a player: the board holds the rest of
    // today's opens for them, and a week on it has stopped waiting.
    assert_eq!(state.opens_waiting(now), Some(2));
    assert_eq!(state.opens_waiting(now + chrono::Days::new(7)), Some(3));
    assert_eq!(state.opens_waiting(now + chrono::Days::new(8)), None);
    // A click off the board is not the field's.
    assert!(!state.click(40, 1));
}

#[tokio::test]
async fn the_mark_key_steps_a_cell_through_a_flag_a_question_and_nothing() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mut state = open_board(db, kira.id).await;
    let cell = state.cursor();

    for expected in [
        Some(FieldMarkKind::Flag),
        Some(FieldMarkKind::Question),
        None,
    ] {
        state.cycle_mark();
        wait_until(
            || {
                state.tick();
                let kind = state
                    .shown()
                    .and_then(|board| board.mark(cell))
                    .map(|mark| mark.kind);
                async move { kind == expected }
            },
            "the mark to land",
        )
        .await;
    }
    assert_eq!(
        state.ration(Utc::now().date_naive()).opens_left,
        3,
        "marks spend no opens"
    );
}
