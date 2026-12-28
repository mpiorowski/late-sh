use super::*;

// ── Generation ──

#[test]
fn mine_count_matches_requested() {
    for diff in &DIFFICULTIES {
        let map = mines::generate(99, diff.rows, diff.cols, diff.mines);
        let count: usize = map.iter().flatten().filter(|&&m| m).count();
        assert_eq!(count, diff.mines, "difficulty: {}", diff.key);
    }
}

// ── Flood reveal ──

#[test]
fn flood_reveal_opens_empty_region() {
    let mine_map = vec![
        vec![true, false, false],
        vec![false, false, false],
        vec![false, false, false],
    ];
    let mut player_grid = vec![vec![Cell::Hidden; 3]; 3];
    flood_reveal(&mine_map, &mut player_grid, 2, 2);
    assert_eq!(player_grid[2][2], Cell::Revealed);
    assert_eq!(player_grid[2][1], Cell::Revealed);
    assert_eq!(player_grid[2][0], Cell::Revealed);
    assert_eq!(player_grid[1][2], Cell::Revealed);
    assert_eq!(player_grid[1][1], Cell::Revealed);
    assert_eq!(player_grid[0][1], Cell::Revealed);
    // Mine itself stays hidden
    assert_eq!(player_grid[0][0], Cell::Hidden);
}

#[test]
fn flood_reveal_stops_at_numbered_cells() {
    // Mines at (0,0) and (0,4) — row 1 has numbers, row 2+ is open
    let mine_map = vec![
        vec![true, false, false, false, true],
        vec![false, false, false, false, false],
        vec![false, false, false, false, false],
    ];
    let mut player_grid = vec![vec![Cell::Hidden; 5]; 3];
    flood_reveal(&mine_map, &mut player_grid, 2, 2);
    // Row 2 should all be revealed (0 adjacent mines for center cells)
    for (c, cell) in player_grid[2].iter().enumerate() {
        assert_eq!(*cell, Cell::Revealed, "row 2, col {c}");
    }
    // Row 1 cells adjacent to mines are numbered → revealed but don't propagate
    assert_eq!(player_grid[1][0], Cell::Revealed); // adj=1, reached from flood
    assert_eq!(player_grid[1][1], Cell::Revealed); // adj=1
    assert_eq!(player_grid[1][2], Cell::Revealed); // adj=0, floods
    assert_eq!(player_grid[1][3], Cell::Revealed); // adj=1
    assert_eq!(player_grid[1][4], Cell::Revealed); // adj=1
    // Row 0 numbered cells next to mines — reached via row 1
    assert_eq!(player_grid[0][1], Cell::Revealed); // adj=1
    assert_eq!(player_grid[0][2], Cell::Revealed); // adj=0
    assert_eq!(player_grid[0][3], Cell::Revealed); // adj=1
    // Mines stay hidden
    assert_eq!(player_grid[0][0], Cell::Hidden);
    assert_eq!(player_grid[0][4], Cell::Hidden);
}

#[test]
fn flood_reveal_skips_flagged_cells() {
    let mine_map = vec![
        vec![false, false, false],
        vec![false, false, false],
        vec![false, false, false],
    ];
    let mut player_grid = vec![vec![Cell::Hidden; 3]; 3];
    player_grid[1][1] = Cell::Flagged;
    flood_reveal(&mine_map, &mut player_grid, 0, 0);
    // All cells revealed except the flagged one
    for (r, row) in player_grid.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if r == 1 && c == 1 {
                assert_eq!(*cell, Cell::Flagged);
            } else {
                assert_eq!(*cell, Cell::Revealed, "({r},{c})");
            }
        }
    }
}

#[test]
fn flood_reveal_no_mines_reveals_entire_board() {
    let mine_map = vec![vec![false; 5]; 5];
    let mut player_grid = vec![vec![Cell::Hidden; 5]; 5];
    flood_reveal(&mine_map, &mut player_grid, 0, 0);
    assert!(
        player_grid.iter().flatten().all(|&c| c == Cell::Revealed),
        "entire board should be revealed when there are no mines"
    );
}

#[test]
fn flood_reveal_single_cell_with_adjacent_mine() {
    // Click on a cell with adjacent mines — only that cell revealed
    let mine_map = vec![vec![true, false], vec![false, false]];
    let mut player_grid = vec![vec![Cell::Hidden; 2]; 2];
    flood_reveal(&mine_map, &mut player_grid, 0, 1);
    assert_eq!(player_grid[0][1], Cell::Revealed);
    // Others not flood-revealed since (0,1) has adj=1
    assert_eq!(player_grid[1][0], Cell::Hidden);
    assert_eq!(player_grid[1][1], Cell::Hidden);
}

// ── Snapshot round-trip ──

#[test]
fn snapshot_from_game_round_trip() {
    let diff = &DIFFICULTIES[0]; // easy 9x9
    let mine_map = mines::generate(123, diff.rows, diff.cols, diff.mines);
    // The saved board holds each cell as its number.
    let mut player_grid = vec![vec![0u8; diff.cols]; diff.rows];
    player_grid[0][0] = 1;
    player_grid[1][1] = 2;
    player_grid[2][2] = 3;

    let game = Game {
        id: Uuid::nil(),
        created: chrono::Utc::now(),
        updated: chrono::Utc::now(),
        user_id: Uuid::nil(),
        mode: "daily".to_string(),
        difficulty_key: "easy".to_string(),
        puzzle_date: None,
        puzzle_seed: 123,
        mine_map: serde_json::to_value(&mine_map).unwrap(),
        player_grid: serde_json::to_value(&player_grid).unwrap(),
        lives: 2,
        is_game_over: false,
        score: 2,
    };

    let snapshot = snapshot_from_game(&game, diff);
    assert_eq!(snapshot.seed, 123);
    assert_eq!(snapshot.lives, 2);
    assert!(!snapshot.is_game_over);
    assert_eq!(snapshot.mine_map, mine_map);
    assert_eq!(snapshot.player_grid[0][0], Cell::Revealed);
    assert_eq!(snapshot.player_grid[1][1], Cell::Flagged);
    assert_eq!(snapshot.player_grid[2][2], Cell::MineHit);
    assert_eq!(snapshot.player_grid[3][3], Cell::Hidden);
}

// ── Date helpers ──

#[test]
fn puzzle_date_only_exists_for_daily() {
    let today = NaiveDate::from_ymd_opt(2026, 4, 2).expect("date");
    assert_eq!(puzzle_date_for_mode(Mode::Daily, today), Some(today));
    assert_eq!(puzzle_date_for_mode(Mode::Personal, today), None);
}

#[test]
fn current_daily_game_must_match_today() {
    let today = NaiveDate::from_ymd_opt(2026, 4, 2).expect("date");
    assert!(is_current_daily_game(Some(today), today));
    assert!(!is_current_daily_game(
        NaiveDate::from_ymd_opt(2026, 4, 1),
        today
    ));
    assert!(!is_current_daily_game(None, today));
}

// ── Daily rollover ──

fn daily_state() -> State {
    use late_core::db::{Db, DbConfig};
    let (activity_feed, _) = tokio::sync::broadcast::channel(1);
    let svc = MinesweeperService::new(
        Db::new(&DbConfig::default()).expect("test db pool"),
        activity_feed,
    );
    State::new(Uuid::now_v7(), svc, Vec::new())
}

/// A session that stays connected across UTC midnight kept yesterday's daily
/// boards until it reconnected, while the quest strip beside them had already
/// rolled over.
#[test]
fn daily_boards_roll_over_when_the_utc_date_changes() {
    let mut state = daily_state();
    // Stand in for a played board without going through `reveal`, whose
    // fire-and-forget save wants a runtime this pure test does not have.
    state.player_grid[0][0] = Cell::Revealed;
    state.is_game_over = true;

    // Same day: the board in front of the player is left alone.
    assert!(!state.ensure_current_daily());
    assert_eq!(state.revealed_count(), 1);

    // Pretend the boards were built yesterday.
    state.daily_date = state.daily_date.pred_opt().expect("yesterday");

    assert!(
        state.ensure_current_daily(),
        "the date change should roll the boards"
    );
    assert_eq!(
        state.revealed_count(),
        0,
        "yesterday's board was still on screen"
    );
    assert!(!state.is_game_over);
}

#[test]
fn accounted_mines_include_hit_mines() {
    let mut player_grid = vec![vec![Cell::Hidden; 13]; 13];
    player_grid[0][0] = Cell::Flagged;
    player_grid[0][1] = Cell::Flagged;
    player_grid[1][0] = Cell::MineHit;
    player_grid[1][1] = Cell::MineHit;

    assert_eq!(accounted_mine_count(&player_grid, 30), 4);
}
