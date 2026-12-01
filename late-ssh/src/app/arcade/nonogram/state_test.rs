use super::*;
use late_core::nonogram::{derive_clues, solve_by_lines};

fn sample_library() -> Library {
    let solution = vec![
        vec![0, 1, 1, 1, 0],
        vec![1, 0, 0, 0, 1],
        vec![1, 0, 1, 0, 1],
        vec![1, 0, 0, 0, 1],
        vec![0, 1, 1, 1, 0],
    ];
    let (row_clues, col_clues) = derive_clues(&solution);
    Library {
        packs: Arc::new(vec![NonogramPack {
            size_key: "5x5".to_string(),
            width: 5,
            height: 5,
            puzzles: vec![NonogramPuzzle {
                id: "5x5-000000".to_string(),
                width: 5,
                height: 5,
                row_clues,
                col_clues,
                solution,
                difficulty: "easy".to_string(),
                source: Some("test".to_string()),
                seed: Some(1),
            }],
        }]),
    }
}

fn test_state() -> State {
    let db = late_core::db::Db::new(&late_core::db::DbConfig::default()).expect("lazy db");
    State::new(
        Uuid::nil(),
        NonogramService::new(db, tokio::sync::broadcast::channel(4).0),
        sample_library(),
        Vec::new(),
    )
}

#[test]
fn reset_confirmation_is_per_action_kind() {
    let mut state = test_state();

    // Two presses of the same key confirm and fire.
    assert!(!state.request_reset(ResetKind::Reset));
    assert!(state.request_reset(ResetKind::Reset));
    assert_eq!(state.reset_pending, None);

    // A press for a different kind re-arms for that kind instead of firing
    // the originally-armed action.
    assert!(!state.request_reset(ResetKind::NewBoard));
    assert!(!state.request_reset(ResetKind::Reset));
    assert_eq!(state.reset_pending, Some(ResetKind::Reset));
}

/// The hazard this guard exists for: `r` pressed by accident, play continues,
/// and a later unrelated key must not become the confirming second press.
#[test]
fn playing_on_disarms_a_pending_reset() {
    let mut state = test_state();

    assert!(!state.request_reset(ResetKind::Reset));
    state.move_cursor(0, 1);
    assert_eq!(state.reset_pending, None);

    assert!(!state.request_reset(ResetKind::Reset));
    state.toggle_cell();
    assert_eq!(state.reset_pending, None);
}

#[test]
fn puzzle_date_only_exists_for_daily() {
    let today = NaiveDate::from_ymd_opt(2026, 3, 29).expect("date");
    assert_eq!(puzzle_date_for_mode(Mode::Daily, today), Some(today));
    assert_eq!(puzzle_date_for_mode(Mode::Personal, today), None);
}

#[test]
fn pack_navigation_is_stable_on_empty_library() {
    let state = Library::default();
    assert!(state.pack(0).is_none());
}

#[test]
fn sample_library_has_deterministic_daily_pick() {
    let library = sample_library();
    let date = NaiveDate::from_ymd_opt(2026, 3, 29).expect("date");
    assert_eq!(
        library
            .pack(0)
            .expect("pack")
            .select_for_date(date)
            .expect("puzzle")
            .id,
        "5x5-000000"
    );
}

/// A player grid written the way it is saved: 0 untouched, 1 filled, 2
/// marked empty.
fn saved_grid(rows: Vec<Vec<u8>>) -> Vec<Vec<Cell>> {
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .map(|saved| cell_from_saved(u64::from(saved)))
                .collect()
        })
        .collect()
}

#[test]
fn board_matches_clues_treats_marks_as_empty() {
    let puzzle = &sample_library().packs[0].puzzles[0];
    let player_grid = saved_grid(vec![
        vec![2, 1, 1, 1, 2],
        vec![1, 2, 0, 0, 1],
        vec![1, 0, 1, 2, 1],
        vec![1, 2, 0, 0, 1],
        vec![0, 1, 1, 1, 2],
    ]);

    assert!(board_matches_clues(puzzle, &player_grid));
}

#[test]
fn board_matches_clues_rejects_wrong_filled_pattern() {
    let puzzle = &sample_library().packs[0].puzzles[0];
    let player_grid = saved_grid(vec![
        vec![1, 1, 1, 0, 0],
        vec![1, 0, 0, 0, 1],
        vec![1, 0, 1, 0, 1],
        vec![1, 0, 0, 0, 1],
        vec![0, 1, 1, 1, 0],
    ]);

    assert!(!board_matches_clues(puzzle, &player_grid));
}

#[test]
fn row_col_satisfaction_all_true_on_solution() {
    let puzzle = &sample_library().packs[0].puzzles[0];
    let (rows, cols) = row_col_satisfaction(puzzle, &saved_grid(puzzle.solution.clone()));
    assert!(rows.iter().all(|&r| r), "all rows should be satisfied");
    assert!(cols.iter().all(|&c| c), "all cols should be satisfied");
}

#[test]
fn row_col_satisfaction_empty_grid_is_all_false() {
    let puzzle = &sample_library().packs[0].puzzles[0];
    let empty = empty_player_grid(puzzle);
    let (rows, cols) = row_col_satisfaction(puzzle, &empty);
    let any_empty_row_in_solution = puzzle.row_clues.iter().any(|c| c.is_empty());
    let any_empty_col_in_solution = puzzle.col_clues.iter().any(|c| c.is_empty());
    assert_eq!(
        rows.iter().any(|&r| r),
        any_empty_row_in_solution,
        "only empty-clue rows can be satisfied by an empty grid"
    );
    assert_eq!(
        cols.iter().any(|&c| c),
        any_empty_col_in_solution,
        "only empty-clue cols can be satisfied by an empty grid"
    );
}

#[test]
fn row_col_satisfaction_partial_only_matching_lines_true() {
    let puzzle = &sample_library().packs[0].puzzles[0];
    let mut grid = empty_player_grid(puzzle);
    grid[0] = saved_grid(vec![vec![0, 1, 1, 1, 0]]).remove(0);

    let (rows, cols) = row_col_satisfaction(puzzle, &grid);
    assert!(rows[0], "row 0 matches its clue");
    assert!(!rows[1..].iter().any(|&r| r), "other rows not satisfied");
    assert_eq!(rows.len(), puzzle.height as usize);
    assert_eq!(cols.len(), puzzle.width as usize);
}

#[test]
fn row_col_satisfaction_treats_marks_as_empty() {
    let puzzle = &sample_library().packs[0].puzzles[0];
    let marked_grid = saved_grid(vec![
        vec![2, 1, 1, 1, 2],
        vec![1, 2, 0, 0, 1],
        vec![1, 0, 1, 2, 1],
        vec![1, 2, 0, 0, 1],
        vec![0, 1, 1, 1, 2],
    ]);
    let (rows, cols) = row_col_satisfaction(puzzle, &marked_grid);
    assert!(
        rows.iter().all(|&r| r),
        "marks treated as empty → all rows satisfied"
    );
    assert!(
        cols.iter().all(|&c| c),
        "marks treated as empty → all cols satisfied"
    );
}

#[test]
fn line_status_reports_impossible_when_mark_splits_required_run() {
    let cells = vec![Cell::Filled, Cell::Empty, Cell::Filled, Cell::Unknown];
    assert_eq!(line_status(false, &cells, &[3]), LineStatus::Impossible);
}

#[test]
fn line_status_stays_pending_when_unknowns_can_complete_run() {
    let cells = vec![Cell::Filled, Cell::Unknown, Cell::Filled, Cell::Unknown];
    assert_eq!(line_status(false, &cells, &[3]), LineStatus::Pending);
}

/// Every shipped puzzle can be finished by line logic alone: each row and
/// column on its own forces cells until the grid is full. That is what makes
/// a puzzle fair (no guessing) and its answer the only one, since every cell
/// was forced.
#[test]
fn every_shipped_puzzle_solves_by_line_logic() {
    let library = load_default_library().expect("embedded packs");
    let mut needs_a_guess = Vec::new();
    for pack in library.packs.iter() {
        for puzzle in &pack.puzzles {
            if solve_by_lines(&puzzle.row_clues, &puzzle.col_clues).as_ref()
                != Some(&puzzle.solution)
            {
                needs_a_guess.push(puzzle.id.clone());
            }
        }
    }
    assert_eq!(needs_a_guess, Vec::<String>::new());
}
