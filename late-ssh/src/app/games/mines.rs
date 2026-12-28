//! The Minesweeper kernel: where the mines are, what a cell counts, and
//! what one open uncovers. Pure and seeded, so a board is a function of
//! its seed and its first open. The Arcade's Minesweeper
//! (`arcade/minesweeper`) and the house field (`app/field`) both play on
//! it; each owns its own cells, saves and screens.

/// A board's mines, by row then column.
pub type MineMap = Vec<Vec<bool>>;

/// Lay `mine_count` mines on a `rows` by `cols` board. The same seed lays
/// the same board forever: saved games and standing boards are rebuilt
/// from it on every load.
pub fn generate(seed: u64, rows: usize, cols: usize, mine_count: usize) -> MineMap {
    let total = rows * cols;
    let mut positions: Vec<usize> = (0..total).collect();

    // Fisher-Yates shuffle using a simple LCG seeded PRNG
    let mut rng_state = seed;
    for i in (1..total).rev() {
        rng_state = lcg_next(rng_state);
        let j = (rng_state >> 33) as usize % (i + 1);
        positions.swap(i, j);
    }

    let mut map = vec![vec![false; cols]; rows];
    for &pos in &positions[..mine_count] {
        map[pos / cols][pos % cols] = true;
    }
    map
}

/// Make the first-opened cell and its neighbours mine-free, moving each
/// mine found there to a seeded cell outside them, so the count holds.
pub fn clear_first_click(mine_map: &mut [Vec<bool>], row: usize, col: usize, seed: u64) {
    let rows = mine_map.len();
    let cols = mine_map[0].len();

    let mut safe_cells = Vec::with_capacity(9);
    for dr in -1..=1i32 {
        for dc in -1..=1i32 {
            let r = row as i32 + dr;
            let c = col as i32 + dc;
            if r >= 0 && r < rows as i32 && c >= 0 && c < cols as i32 {
                safe_cells.push((r as usize, c as usize));
            }
        }
    }

    let mut rng_state = seed.wrapping_add(0xdeadbeef);
    for &(sr, sc) in &safe_cells {
        if mine_map[sr][sc] {
            mine_map[sr][sc] = false;
            loop {
                rng_state = lcg_next(rng_state);
                let pos = (rng_state >> 33) as usize % (rows * cols);
                let r = pos / cols;
                let c = pos % cols;
                if !mine_map[r][c] && !safe_cells.contains(&(r, c)) {
                    mine_map[r][c] = true;
                    break;
                }
            }
        }
    }
}

/// How many of a cell's neighbours hold a mine. The cell itself is not
/// counted.
pub fn adjacent(mine_map: &[Vec<bool>], row: usize, col: usize) -> u8 {
    let rows = mine_map.len();
    let cols = mine_map[0].len();
    let mut count = 0u8;
    for dr in -1..=1i32 {
        for dc in -1..=1i32 {
            if dr == 0 && dc == 0 {
                continue;
            }
            let r = row as i32 + dr;
            let c = col as i32 + dc;
            if r >= 0
                && r < rows as i32
                && c >= 0
                && c < cols as i32
                && mine_map[r as usize][c as usize]
            {
                count += 1;
            }
        }
    }
    count
}

/// Every cell one open at (`row`, `col`) uncovers, in the order it
/// reaches them: the cell itself, and through each cell with no mine
/// beside it, its neighbours. `hidden` says which cells are still there to
/// open; one that is not (already open, or held back by the caller, as the
/// Arcade holds a flagged cell) is neither opened nor passed through. The
/// caller opens only a cell with no mine in it, so no mine is ever
/// uncovered here.
pub fn flood(
    mine_map: &[Vec<bool>],
    row: usize,
    col: usize,
    hidden: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let rows = mine_map.len();
    let cols = mine_map[0].len();
    let mut seen = vec![vec![false; cols]; rows];
    let mut opened = Vec::new();
    let mut stack = vec![(row, col)];

    while let Some((r, c)) = stack.pop() {
        if seen[r][c] || !hidden(r, c) {
            continue;
        }
        seen[r][c] = true;
        opened.push((r, c));

        if adjacent(mine_map, r, c) == 0 {
            for dr in -1..=1i32 {
                for dc in -1..=1i32 {
                    if dr == 0 && dc == 0 {
                        continue;
                    }
                    let nr = r as i32 + dr;
                    let nc = c as i32 + dc;
                    if nr >= 0 && nr < rows as i32 && nc >= 0 && nc < cols as i32 {
                        stack.push((nr as usize, nc as usize));
                    }
                }
            }
        }
    }
    opened
}

/// Simple LCG (Knuth) for deterministic mine placement.
fn lcg_next(state: u64) -> u64 {
    state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}
