use super::{handle_arrow, handle_key};
use crate::app::arcade::spider::state::state_test::test_state;
use crate::app::arcade::spider::state::{COLUMNS, Focus};

#[tokio::test]
async fn f_deals_a_row_from_anywhere_on_the_board() {
    let mut state = test_state();
    state.cursor = Focus::Tableau(3, 0);
    let before: usize = state.tableau.iter().map(Vec::len).sum();

    assert!(handle_key(&mut state, b'f'));

    let after: usize = state.tableau.iter().map(Vec::len).sum();
    assert_eq!(after, before + COLUMNS);
}

#[tokio::test]
async fn space_on_the_stock_deals_and_space_on_a_column_picks_up() {
    let mut state = test_state();
    state.cursor = Focus::Stock;
    let stock_before = state.stock.len();
    assert!(handle_key(&mut state, b' '));
    assert_eq!(state.stock.len(), stock_before - COLUMNS);

    // On a column the same key picks the run up instead.
    state.cursor = Focus::Tableau(0, state.tableau[0].len() - 1);
    assert!(handle_key(&mut state, b' '));
    assert!(state.selection.is_some());
}

#[tokio::test]
async fn c_and_escape_drop_the_picked_up_run() {
    for key in [b'c', 0x1B] {
        let mut state = test_state();
        state.cursor = Focus::Tableau(0, state.tableau[0].len() - 1);
        assert!(handle_key(&mut state, b' '));
        assert!(state.selection.is_some());

        assert!(handle_key(&mut state, key));
        assert_eq!(state.selection, None);
    }
}

#[tokio::test]
async fn brackets_walk_the_two_suit_counts() {
    let mut state = test_state();
    assert_eq!(state.difficulty_key(), "2-suit");
    assert!(handle_key(&mut state, b']'));
    assert_eq!(state.difficulty_key(), "4-suit");
    assert!(handle_key(&mut state, b'['));
    assert_eq!(state.difficulty_key(), "2-suit");
}

#[tokio::test]
async fn arrows_and_hjkl_move_the_same_cursor() {
    let mut state = test_state();
    state.cursor = Focus::Tableau(0, 0);

    assert!(handle_key(&mut state, b'l'));
    assert!(matches!(state.cursor, Focus::Tableau(1, _)));
    assert!(handle_arrow(&mut state, b'C'));
    assert!(matches!(state.cursor, Focus::Tableau(2, _)));
    assert!(handle_arrow(&mut state, b'D'));
    assert!(matches!(state.cursor, Focus::Tableau(1, _)));

    // Up off the top row of a column reaches the stock.
    state.cursor = Focus::Tableau(1, 0);
    assert!(handle_key(&mut state, b'k'));
    assert_eq!(state.cursor, Focus::Stock);
}

#[tokio::test]
async fn the_cursor_stays_on_the_board() {
    let mut state = test_state();
    state.cursor = Focus::Tableau(0, 0);
    for _ in 0..COLUMNS * 2 {
        handle_key(&mut state, b'h');
    }
    assert!(matches!(state.cursor, Focus::Tableau(0, _)));
    for _ in 0..COLUMNS * 2 {
        handle_key(&mut state, b'l');
    }
    assert!(matches!(state.cursor, Focus::Tableau(col, _) if col == COLUMNS - 1));
}

/// `n`, `r` and `g` all throw a board away, so each one asks twice.
#[tokio::test]
async fn the_destructive_keys_need_a_second_press() {
    for key in [b'n', b'r', b'g'] {
        let mut state = test_state();
        let seed = state.seed;
        assert!(handle_key(&mut state, key));
        assert!(
            state.reset_pending.is_some(),
            "{} armed nothing",
            key as char
        );
        assert_eq!(state.seed, seed, "{} fired on one press", key as char);
    }
}

#[tokio::test]
async fn an_unbound_key_is_not_swallowed() {
    let mut state = test_state();
    assert!(!handle_key(&mut state, b'z'));
}
