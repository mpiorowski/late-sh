use super::mines::*;

// ── Generation ──

#[test]
fn same_seed_generates_same_mines() {
    let a = generate(42, 9, 9, 10);
    let b = generate(42, 9, 9, 10);
    assert_eq!(a, b);
}

#[test]
fn different_seeds_generate_different_mines() {
    let a = generate(42, 9, 9, 10);
    let b = generate(43, 9, 9, 10);
    assert_ne!(a, b);
}

#[test]
fn zero_mines_produces_empty_map() {
    let map = generate(42, 5, 5, 0);
    assert!(map.iter().flatten().all(|&m| !m));
}

#[test]
fn map_dimensions_match_requested() {
    let map = generate(42, 13, 16, 30);
    assert_eq!(map.len(), 13);
    assert!(map.iter().all(|row| row.len() == 16));
}

// ── First-click safety ──

#[test]
fn first_click_safety_clears_center_and_neighbors() {
    let mut map = generate(42, 9, 9, 10);
    clear_first_click(&mut map, 4, 4, 42);
    for dr in -1..=1i32 {
        for dc in -1..=1i32 {
            assert!(
                !map[(4i32 + dr) as usize][(4i32 + dc) as usize],
                "cell ({}, {}) should be safe",
                4i32 + dr,
                4i32 + dc
            );
        }
    }
    let count: usize = map.iter().flatten().filter(|&&m| m).count();
    assert_eq!(count, 10);
}

#[test]
fn first_click_safety_at_corner() {
    let mut map = generate(42, 9, 9, 10);
    clear_first_click(&mut map, 0, 0, 42);
    // Corner has only 3 neighbors + itself = 4 safe cells
    for &(r, c) in &[(0, 0), (0, 1), (1, 0), (1, 1)] {
        assert!(!map[r][c], "cell ({r}, {c}) should be safe");
    }
    let count: usize = map.iter().flatten().filter(|&&m| m).count();
    assert_eq!(count, 10);
}

#[test]
fn first_click_safety_noop_when_already_safe() {
    // 5x5 grid, mines only in bottom row
    let mut map = vec![
        vec![false, false, false, false, false],
        vec![false, false, false, false, false],
        vec![false, false, false, false, false],
        vec![false, false, false, false, false],
        vec![true, true, true, false, false],
    ];
    let before = map.clone();
    clear_first_click(&mut map, 1, 1, 42);
    assert_eq!(map, before, "no mines near click, map should be unchanged");
}

#[test]
fn first_click_safety_preserves_count_with_dense_mines() {
    // 5x5 with 15 mines: very dense, click in center
    let mut map = generate(77, 5, 5, 15);
    clear_first_click(&mut map, 2, 2, 77);
    let count: usize = map.iter().flatten().filter(|&&m| m).count();
    assert_eq!(count, 15, "mine count must be preserved");
    // Center + 8 neighbors all safe
    for dr in -1..=1i32 {
        for dc in -1..=1i32 {
            assert!(!map[(2 + dr) as usize][(2 + dc) as usize]);
        }
    }
}

// ── Adjacent mine count ──

#[test]
fn adjacent_count_correct() {
    let mine_map = vec![
        vec![true, false, false],
        vec![false, false, false],
        vec![false, false, true],
    ];
    assert_eq!(adjacent(&mine_map, 1, 1), 2);
    assert_eq!(adjacent(&mine_map, 0, 0), 0); // mine itself not counted
    assert_eq!(adjacent(&mine_map, 0, 1), 1);
    assert_eq!(adjacent(&mine_map, 2, 2), 0);
}

#[test]
fn adjacent_count_corner_cell() {
    // Mine at every position except (0,0)
    let mine_map = vec![
        vec![false, true, true],
        vec![true, true, true],
        vec![true, true, true],
    ];
    // (0,0) has 3 neighbors, all mines
    assert_eq!(adjacent(&mine_map, 0, 0), 3);
}

#[test]
fn adjacent_count_surrounded_by_mines() {
    let mine_map = vec![
        vec![true, true, true],
        vec![true, false, true],
        vec![true, true, true],
    ];
    assert_eq!(adjacent(&mine_map, 1, 1), 8);
}

#[test]
fn adjacent_count_no_mines() {
    let mine_map = vec![
        vec![false, false, false],
        vec![false, false, false],
        vec![false, false, false],
    ];
    for r in 0..3 {
        for c in 0..3 {
            assert_eq!(adjacent(&mine_map, r, c), 0);
        }
    }
}

// ── Flood ──

#[test]
fn a_flood_opens_the_empty_region_and_its_numbered_edge() {
    let mine_map = vec![
        vec![true, false, false],
        vec![false, false, false],
        vec![false, false, false],
    ];
    let mut opened = flood(&mine_map, 2, 2, |_, _| true);
    opened.sort_unstable();
    // Every cell but the mine: the numbered cells beside it are opened,
    // and nothing is passed through them.
    assert_eq!(
        opened,
        vec![
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, 0),
            (2, 1),
            (2, 2)
        ]
    );
}

#[test]
fn a_flood_from_a_numbered_cell_opens_that_cell_alone() {
    let mine_map = vec![vec![true, false], vec![false, false]];
    assert_eq!(flood(&mine_map, 0, 1, |_, _| true), vec![(0, 1)]);
}

#[test]
fn a_flood_neither_opens_nor_passes_a_cell_that_is_not_hidden() {
    // A wall of already-open cells down the middle column of an empty
    // board: the flood from the left never reaches the right.
    let mine_map = vec![vec![false; 3]; 3];
    let mut opened = flood(&mine_map, 0, 0, |_, c| c != 1);
    opened.sort_unstable();
    assert_eq!(opened, vec![(0, 0), (1, 0), (2, 0)]);
}
