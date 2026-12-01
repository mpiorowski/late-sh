use std::collections::HashMap;

use chrono::NaiveDate;
use rand_core::{OsRng, RngCore};
use uuid::Uuid;

use super::svc::MinesweeperService;
use crate::metrics::{ArcadeDifficulty, ArcadeFinish, ArcadeMode};
use late_core::models::minesweeper::{Game, GameParams};

/// What the player has done to a cell. The saved board holds each as its
/// number (`saved`, `from_saved`); everything in the session holds the enum.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cell {
    Hidden,
    Revealed,
    Flagged,
    MineHit,
}

impl Cell {
    /// The number a cell is saved as in `minesweeper_games.player_grid`.
    const fn saved(self) -> u8 {
        match self {
            Self::Hidden => 0,
            Self::Revealed => 1,
            Self::Flagged => 2,
            Self::MineHit => 3,
        }
    }

    /// A saved number read back. A number no cell is saved as reads as a
    /// cell nobody touched.
    const fn from_saved(saved: u64) -> Self {
        match saved {
            1 => Self::Revealed,
            2 => Self::Flagged,
            3 => Self::MineHit,
            _ => Self::Hidden,
        }
    }
}

/// One click as the share card tells it. Session-local, never saved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Click {
    Safe,
    Flag,
    Boom,
}

pub const MAX_LIVES: u8 = 3;

pub const DIFFICULTIES: [DifficultyConfig; 3] = [
    DifficultyConfig {
        key: "easy",
        rows: 9,
        cols: 9,
        mines: 10,
    },
    DifficultyConfig {
        key: "medium",
        rows: 13,
        cols: 13,
        mines: 30,
    },
    DifficultyConfig {
        key: "hard",
        rows: 16,
        cols: 16,
        mines: 40,
    },
];
/// The metric label of each row of `DIFFICULTIES`, in the same order.
/// Sized by the table, so a new difficulty must be labeled to build.
const DIFFICULTY_METRICS: [ArcadeDifficulty; DIFFICULTIES.len()] = [
    ArcadeDifficulty::Easy,
    ArcadeDifficulty::Medium,
    ArcadeDifficulty::Hard,
];

#[derive(Clone, Copy)]
pub struct DifficultyConfig {
    pub key: &'static str,
    pub rows: usize,
    pub cols: usize,
    pub mines: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Daily,
    Personal,
}

impl Mode {
    fn as_str(&self) -> &'static str {
        match self {
            Mode::Daily => "daily",
            Mode::Personal => "personal",
        }
    }
}

#[derive(Clone, Debug)]
struct BoardSnapshot {
    seed: u64,
    mine_map: Vec<Vec<bool>>,
    player_grid: Vec<Vec<Cell>>,
    lives: u8,
    is_game_over: bool,
    click_log: Vec<Click>,
}

pub struct State {
    pub user_id: Uuid,
    pub mode: Mode,
    pub selected_difficulty: usize,
    pub cursor: (usize, usize),
    seed: u64,
    mine_map: Vec<Vec<bool>>,
    player_grid: Vec<Vec<Cell>>,
    pub lives: u8,
    pub is_game_over: bool,
    click_log: Vec<Click>,
    pub use_dot_style: bool,
    pub scroll_offset: u16,
    pub reset_pending: bool,
    daily_snapshots: HashMap<String, BoardSnapshot>,
    /// The UTC date `daily_snapshots` was built for. A session that never
    /// disconnects has to notice midnight itself; see `ensure_current_daily`.
    daily_date: NaiveDate,
    personal_snapshots: HashMap<String, BoardSnapshot>,
    pub svc: MinesweeperService,
}

impl State {
    pub fn new(user_id: Uuid, svc: MinesweeperService, saved_games: Vec<Game>) -> Self {
        let today = svc.today();
        let mut daily_snapshots = HashMap::new();
        let mut personal_snapshots = HashMap::new();

        for diff in &DIFFICULTIES {
            let daily_snapshot = saved_games
                .iter()
                .find(|g| {
                    g.mode == "daily"
                        && g.difficulty_key == diff.key
                        && is_current_daily_game(g.puzzle_date, today)
                })
                .map(|g| snapshot_from_game(g, diff))
                .unwrap_or_else(|| generate_snapshot(Mode::Daily, diff, &svc));
            daily_snapshots.insert(diff.key.to_string(), daily_snapshot);

            if let Some(snapshot) = saved_games
                .iter()
                .find(|g| g.mode == "personal" && g.difficulty_key == diff.key)
                .map(|g| snapshot_from_game(g, diff))
            {
                personal_snapshots.insert(diff.key.to_string(), snapshot);
            }
        }

        let mut state = Self {
            user_id,
            mode: Mode::Daily,
            selected_difficulty: 1,
            cursor: (0, 0),
            seed: 0,
            mine_map: Vec::new(),
            player_grid: Vec::new(),
            lives: MAX_LIVES,
            is_game_over: false,
            click_log: Vec::new(),
            use_dot_style: true,
            scroll_offset: 0,
            reset_pending: false,
            daily_snapshots,
            daily_date: today,
            personal_snapshots,
            svc,
        };
        state.load_mode_snapshot_for_selected_difficulty();
        state
    }

    /// Roll the daily boards forward when the UTC date changes under a live
    /// session. Reconnecting rebuilds them in `new`, so a client left running
    /// overnight was the only one still being handed yesterday's boards, and
    /// saving one wrote yesterday's progress under today's puzzle date.
    /// Returns true when the boards moved.
    pub fn ensure_current_daily(&mut self) -> bool {
        let today = self.svc.today();
        if self.daily_date == today {
            return false;
        }
        self.daily_date = today;
        for diff in &DIFFICULTIES {
            self.daily_snapshots.insert(
                diff.key.to_string(),
                generate_snapshot(Mode::Daily, diff, &self.svc),
            );
        }
        if self.mode == Mode::Daily {
            self.reset_pending = false;
            self.load_mode_snapshot_for_selected_difficulty();
        }
        true
    }

    pub fn difficulty(&self) -> &DifficultyConfig {
        &DIFFICULTIES[self.selected_difficulty]
    }

    pub fn difficulty_key(&self) -> &'static str {
        DIFFICULTIES[self.selected_difficulty].key
    }

    pub fn daily_date(&self) -> NaiveDate {
        self.daily_date
    }

    /// This session's clicks on the active board, oldest first.
    pub fn click_log(&self) -> &[Click] {
        &self.click_log
    }

    pub fn mine_map(&self) -> &[Vec<bool>] {
        &self.mine_map
    }

    pub fn player_grid(&self) -> &[Vec<Cell>] {
        &self.player_grid
    }

    pub fn revealed_count(&self) -> usize {
        self.player_grid
            .iter()
            .flatten()
            .filter(|&&c| c == Cell::Revealed)
            .count()
    }

    pub fn safe_cell_count(&self) -> usize {
        let diff = self.difficulty();
        diff.rows * diff.cols - diff.mines
    }

    pub fn flag_count(&self) -> usize {
        self.player_grid
            .iter()
            .flatten()
            .filter(|&&c| c == Cell::Flagged)
            .count()
    }

    pub fn hit_mine_count(&self) -> usize {
        self.player_grid
            .iter()
            .flatten()
            .filter(|&&c| c == Cell::MineHit)
            .count()
    }

    pub fn accounted_mine_count(&self) -> usize {
        accounted_mine_count(&self.player_grid, self.mine_count())
    }

    pub fn mine_count(&self) -> usize {
        self.difficulty().mines
    }

    fn first_click_done(&self) -> bool {
        self.player_grid
            .iter()
            .flatten()
            .any(|&c| c == Cell::Revealed || c == Cell::MineHit)
    }

    // --- Mode / difficulty switching ---

    /// Index of the first daily difficulty with revealed or flagged cells and
    /// no finish yet: the live board when it is the active daily, the stored
    /// snapshot otherwise.
    pub fn first_unfinished_daily(&self) -> Option<usize> {
        DIFFICULTIES.iter().enumerate().find_map(|(index, diff)| {
            let started = if self.mode == Mode::Daily && index == self.selected_difficulty {
                !self.is_game_over && grid_has_player_marks(&self.player_grid)
            } else {
                self.daily_snapshots.get(diff.key).is_some_and(|snapshot| {
                    !snapshot.is_game_over && grid_has_player_marks(&snapshot.player_grid)
                })
            };
            started.then_some(index)
        })
    }

    /// True while the active board is a daily (not a personal board). The
    /// backtick workspace cycle only counts daily boards as stops.
    pub fn is_daily_active(&self) -> bool {
        self.mode == Mode::Daily
    }

    /// Jump straight to a daily board: the backtick workspace entry path.
    pub fn open_daily(&mut self, difficulty_index: usize) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.mode = Mode::Daily;
        self.selected_difficulty = difficulty_index.min(DIFFICULTIES.len() - 1);
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn show_personal(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.mode = Mode::Personal;
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn show_daily(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.mode = Mode::Daily;
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn next_difficulty(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.selected_difficulty = (self.selected_difficulty + 1) % DIFFICULTIES.len();
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn prev_difficulty(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.selected_difficulty =
            (self.selected_difficulty + DIFFICULTIES.len() - 1) % DIFFICULTIES.len();
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn new_personal_board(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        let dk = self.difficulty_key().to_string();
        let diff = *self.difficulty();
        let snapshot = generate_snapshot(Mode::Personal, &diff, &self.svc);
        self.personal_snapshots.insert(dk, snapshot.clone());
        self.mode = Mode::Personal;
        self.apply_snapshot(snapshot);
        self.save_async();
    }

    pub fn scroll_up(&mut self) {
        self.clear_reset_pending();
        self.scroll_offset = self.scroll_offset.saturating_sub(3);
    }

    pub fn scroll_down(&mut self) {
        self.clear_reset_pending();
        self.scroll_offset = self.scroll_offset.saturating_add(3);
    }

    // --- Interaction ---

    pub fn move_cursor(&mut self, dr: isize, dc: isize) {
        if self.is_game_over {
            return;
        }
        self.clear_reset_pending();
        let diff = self.difficulty();
        let r = (self.cursor.0 as isize + dr).clamp(0, diff.rows as isize - 1) as usize;
        let c = (self.cursor.1 as isize + dc).clamp(0, diff.cols as isize - 1) as usize;
        self.cursor = (r, c);
    }

    pub fn reveal(&mut self) {
        if self.is_game_over {
            return;
        }
        self.clear_reset_pending();
        let (row, col) = self.cursor;
        let diff = *self.difficulty();
        if row >= diff.rows || col >= diff.cols {
            return;
        }
        match self.player_grid[row][col] {
            Cell::Revealed => {
                let lives_before = self.lives;
                let revealed_before = self.revealed_count();
                self.chord_reveal(row, col, &diff);
                if self.lives < lives_before {
                    self.click_log.push(Click::Boom);
                } else if self.revealed_count() > revealed_before {
                    self.click_log.push(Click::Safe);
                }
                self.store_active_snapshot();
                self.save_async();
                return;
            }
            Cell::MineHit | Cell::Flagged => return,
            Cell::Hidden => {}
        }

        // First click safety: relocate mines away from clicked cell + neighbors
        if !self.first_click_done() {
            ensure_safe_first_click(&mut self.mine_map, row, col, self.seed);
        }

        if self.mine_map[row][col] {
            // Hit a mine
            self.click_log.push(Click::Boom);
            self.player_grid[row][col] = Cell::MineHit;
            self.lives = self.lives.saturating_sub(1);
            if self.lives == 0 {
                self.is_game_over = true;
                self.record_finish(ArcadeFinish::Lost);
                // Reveal all mines on game over
                for r in 0..diff.rows {
                    for c in 0..diff.cols {
                        if self.mine_map[r][c] && self.player_grid[r][c] == Cell::Hidden {
                            self.player_grid[r][c] = Cell::MineHit;
                        }
                    }
                }
            }
        } else {
            flood_reveal(&self.mine_map, &mut self.player_grid, row, col);
            self.click_log.push(Click::Safe);
            self.check_win();
        }

        self.store_active_snapshot();
        self.save_async();
    }

    fn chord_reveal(&mut self, row: usize, col: usize, diff: &DifficultyConfig) {
        let number = adjacent_mine_count(&self.mine_map, row, col);
        if number == 0 {
            return;
        }
        if adjacent_accounted_mine_count(&self.player_grid, row, col) != number {
            return;
        }

        let mut neighbors = Vec::with_capacity(8);
        for dr in -1..=1i32 {
            for dc in -1..=1i32 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let r = row as i32 + dr;
                let c = col as i32 + dc;
                if r < 0 || r >= diff.rows as i32 || c < 0 || c >= diff.cols as i32 {
                    continue;
                }
                neighbors.push((r as usize, c as usize));
            }
        }

        for (r, c) in neighbors {
            if self.player_grid[r][c] != Cell::Hidden {
                continue;
            }
            if self.mine_map[r][c] {
                self.player_grid[r][c] = Cell::MineHit;
                self.lives = self.lives.saturating_sub(1);
                if self.lives == 0 {
                    self.is_game_over = true;
                    self.record_finish(ArcadeFinish::Lost);
                    for rr in 0..diff.rows {
                        for cc in 0..diff.cols {
                            if self.mine_map[rr][cc] && self.player_grid[rr][cc] == Cell::Hidden {
                                self.player_grid[rr][cc] = Cell::MineHit;
                            }
                        }
                    }
                    return;
                }
            } else {
                flood_reveal(&self.mine_map, &mut self.player_grid, r, c);
            }
        }
        self.check_win();
    }

    pub fn toggle_flag(&mut self) {
        if self.is_game_over {
            return;
        }
        self.clear_reset_pending();
        let (row, col) = self.cursor;
        let diff = self.difficulty();
        if row >= diff.rows || col >= diff.cols {
            return;
        }

        if self.player_grid[row][col] == Cell::Hidden {
            self.click_log.push(Click::Flag);
        }
        self.player_grid[row][col] = match self.player_grid[row][col] {
            Cell::Hidden => Cell::Flagged,
            Cell::Flagged => Cell::Hidden,
            Cell::Revealed => Cell::Revealed,
            Cell::MineHit => Cell::MineHit,
        };
        self.store_active_snapshot();
        self.save_async();
    }

    pub fn request_reset(&mut self) -> bool {
        if self.reset_pending {
            self.reset_pending = false;
            return true;
        }
        self.reset_pending = true;
        false
    }

    pub fn clear_reset_pending(&mut self) {
        self.reset_pending = false;
    }

    /// Tell the dashboard this board ended.
    fn record_finish(&self, finish: ArcadeFinish) {
        let mode = match self.mode {
            Mode::Daily => ArcadeMode::Daily,
            Mode::Personal => ArcadeMode::Personal,
        };
        let difficulty = DIFFICULTY_METRICS[self.selected_difficulty];
        self.svc.record_finish(mode, difficulty, finish);
    }

    fn check_win(&mut self) {
        if self.is_game_over {
            return;
        }
        if self.revealed_count() == self.safe_cell_count() {
            self.is_game_over = true;
            self.record_finish(ArcadeFinish::Won);
            if self.mode == Mode::Daily {
                self.svc.record_win_task(
                    self.user_id,
                    self.difficulty_key().to_string(),
                    self.daily_date,
                    self.lives as i32,
                );
            }
        }
    }

    // --- Snapshot management ---

    fn apply_snapshot(&mut self, snapshot: BoardSnapshot) {
        self.seed = snapshot.seed;
        self.mine_map = snapshot.mine_map;
        self.player_grid = snapshot.player_grid;
        self.lives = snapshot.lives;
        self.is_game_over = snapshot.is_game_over;
        self.click_log = snapshot.click_log;
        self.cursor = (0, 0);
        self.scroll_offset = 0;
    }

    fn store_active_snapshot(&mut self) {
        let snapshot = BoardSnapshot {
            seed: self.seed,
            mine_map: self.mine_map.clone(),
            player_grid: self.player_grid.clone(),
            lives: self.lives,
            is_game_over: self.is_game_over,
            click_log: self.click_log.clone(),
        };
        let dk = self.difficulty_key().to_string();
        match self.mode {
            Mode::Daily => {
                self.daily_snapshots.insert(dk, snapshot);
            }
            Mode::Personal => {
                self.personal_snapshots.insert(dk, snapshot);
            }
        }
    }

    fn load_mode_snapshot_for_selected_difficulty(&mut self) {
        let dk = self.difficulty_key().to_string();
        let diff = *self.difficulty();

        let mut generated = false;
        let snapshot = match self.mode {
            Mode::Daily => self.daily_snapshots.get(&dk).cloned(),
            Mode::Personal => self.personal_snapshots.get(&dk).cloned(),
        }
        .or_else(|| {
            let snapshot = generate_snapshot(self.mode, &diff, &self.svc);
            match self.mode {
                Mode::Daily => {
                    self.daily_snapshots.insert(dk.clone(), snapshot.clone());
                }
                Mode::Personal => {
                    self.personal_snapshots.insert(dk.clone(), snapshot.clone());
                    generated = true;
                }
            }
            Some(snapshot)
        });

        if let Some(snapshot) = snapshot {
            self.apply_snapshot(snapshot);
            if self.mode == Mode::Personal && generated {
                self.save_async();
            }
        }
    }

    fn save_async(&self) {
        self.svc.save_game_task(GameParams {
            user_id: self.user_id,
            mode: self.mode.as_str().to_string(),
            difficulty_key: self.difficulty_key().to_string(),
            // The loaded board's own date, not the wall clock: past UTC
            // midnight the two disagree until the rollover lands, and a stale
            // board must save as its own (then ignored) day.
            puzzle_date: puzzle_date_for_mode(self.mode, self.daily_date),
            puzzle_seed: self.seed as i64,
            mine_map: serde_json::to_value(&self.mine_map).unwrap_or_default(),
            player_grid: serde_json::to_value(
                self.player_grid
                    .iter()
                    .map(|row| row.iter().map(|cell| cell.saved()).collect::<Vec<u8>>())
                    .collect::<Vec<_>>(),
            )
            .unwrap_or_default(),
            lives: self.lives as i32,
            is_game_over: self.is_game_over,
            score: self.lives as i32,
        });
    }
}

// --- Board generation ---

fn generate_snapshot(
    mode: Mode,
    diff: &DifficultyConfig,
    svc: &MinesweeperService,
) -> BoardSnapshot {
    let seed = match mode {
        Mode::Daily => svc.get_daily_seed(diff.key),
        Mode::Personal => OsRng.next_u64(),
    };
    let mine_map = generate_mine_map(seed, diff.rows, diff.cols, diff.mines);
    let player_grid = vec![vec![Cell::Hidden; diff.cols]; diff.rows];

    BoardSnapshot {
        seed,
        mine_map,
        player_grid,
        lives: MAX_LIVES,
        is_game_over: false,
        click_log: Vec::new(),
    }
}

fn generate_mine_map(seed: u64, rows: usize, cols: usize, mine_count: usize) -> Vec<Vec<bool>> {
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

/// Ensure the first-clicked cell and its neighbors are mine-free.
fn ensure_safe_first_click(mine_map: &mut [Vec<bool>], row: usize, col: usize, seed: u64) {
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

pub fn adjacent_mine_count(mine_map: &[Vec<bool>], row: usize, col: usize) -> u8 {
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

fn flood_reveal(mine_map: &[Vec<bool>], player_grid: &mut [Vec<Cell>], row: usize, col: usize) {
    let rows = mine_map.len();
    let cols = mine_map[0].len();
    let mut stack = vec![(row, col)];

    while let Some((r, c)) = stack.pop() {
        if player_grid[r][c] != Cell::Hidden {
            continue;
        }
        player_grid[r][c] = Cell::Revealed;

        if adjacent_mine_count(mine_map, r, c) == 0 {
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
}

fn snapshot_from_game(game: &Game, diff: &DifficultyConfig) -> BoardSnapshot {
    let mut mine_map = vec![vec![false; diff.cols]; diff.rows];
    if let Some(arr) = game.mine_map.as_array() {
        for (r, row_val) in arr.iter().enumerate().take(diff.rows) {
            if let Some(row_arr) = row_val.as_array() {
                for (c, cell_val) in row_arr.iter().enumerate().take(diff.cols) {
                    mine_map[r][c] = cell_val.as_bool().unwrap_or(false);
                }
            }
        }
    }

    let mut player_grid = vec![vec![Cell::Hidden; diff.cols]; diff.rows];
    if let Some(arr) = game.player_grid.as_array() {
        for (r, row_val) in arr.iter().enumerate().take(diff.rows) {
            if let Some(row_arr) = row_val.as_array() {
                for (c, cell_val) in row_arr.iter().enumerate().take(diff.cols) {
                    player_grid[r][c] = Cell::from_saved(cell_val.as_u64().unwrap_or(0));
                }
            }
        }
    }

    BoardSnapshot {
        seed: game.puzzle_seed as u64,
        mine_map,
        player_grid,
        lives: game.lives as u8,
        is_game_over: game.is_game_over,
        click_log: Vec::new(),
    }
}

/// Simple LCG (Knuth) for deterministic mine placement.
fn lcg_next(state: u64) -> u64 {
    state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}

fn grid_has_player_marks(grid: &[Vec<Cell>]) -> bool {
    grid.iter()
        .any(|row| row.iter().any(|cell| *cell != Cell::Hidden))
}

fn is_current_daily_game(puzzle_date: Option<NaiveDate>, today: NaiveDate) -> bool {
    puzzle_date == Some(today)
}

fn puzzle_date_for_mode(mode: Mode, today: NaiveDate) -> Option<NaiveDate> {
    match mode {
        Mode::Daily => Some(today),
        Mode::Personal => None,
    }
}

pub(super) fn adjacent_accounted_mine_count(
    player_grid: &[Vec<Cell>],
    row: usize,
    col: usize,
) -> u8 {
    let mut count = 0u8;
    for dr in -1..=1i32 {
        for dc in -1..=1i32 {
            if dr == 0 && dc == 0 {
                continue;
            }
            let r = row as i32 + dr;
            let c = col as i32 + dc;
            if r < 0 || c < 0 {
                continue;
            }
            if matches!(
                player_grid
                    .get(r as usize)
                    .and_then(|line| line.get(c as usize))
                    .copied(),
                Some(Cell::Flagged | Cell::MineHit)
            ) {
                count = count.saturating_add(1);
            }
        }
    }
    count
}

fn accounted_mine_count(player_grid: &[Vec<Cell>], mine_count: usize) -> usize {
    player_grid
        .iter()
        .flatten()
        .filter(|&&c| c == Cell::Flagged || c == Cell::MineHit)
        .count()
        .min(mine_count)
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
