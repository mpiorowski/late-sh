use late_core::models::tetris::{Game, GameParams};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::svc::LaterisService;

pub const BOARD_WIDTH: usize = 10;
pub const BOARD_HEIGHT: usize = 20;

pub type Board = [[Option<PieceKind>; BOARD_WIDTH]; BOARD_HEIGHT];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PieceKind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

impl PieceKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::I => "I",
            Self::O => "O",
            Self::T => "T",
            Self::S => "S",
            Self::Z => "Z",
            Self::J => "J",
            Self::L => "L",
        }
    }

    fn from_name(name: &str) -> Self {
        match name {
            "O" => Self::O,
            "T" => Self::T,
            "S" => Self::S,
            "Z" => Self::Z,
            "J" => Self::J,
            "L" => Self::L,
            _ => Self::I,
        }
    }
}

/// One rendered board cell. The ghost is the landing preview for the piece
/// in play, drawn only where nothing else is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Ghost(PieceKind),
    Block(PieceKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivePiece {
    pub kind: PieceKind,
    pub rotation: usize,
    pub row: i32,
    pub col: i32,
}

/// Ticks a piece rests on the floor before it locks: about half a second
/// at the Arcade's 15fps, the guideline's lock delay.
pub const LOCK_DELAY_TICKS: u32 = 8;
/// Moves on the floor that restart the delay, per piece (the guideline's
/// move reset), so sliding back and forth cannot stall the board.
pub const MAX_LOCK_RESETS: u32 = 15;

pub struct State {
    pub user_id: Uuid,
    pub board: Board,
    pub current: ActivePiece,
    pub next: PieceKind,
    /// The parked piece, empty until the first hold.
    pub hold: Option<PieceKind>,
    /// One hold per piece: set on hold, cleared when the next piece locks, so
    /// hold cannot be spammed to stall the board indefinitely.
    pub hold_used: bool,
    pub score: i32,
    pub best_score: i32,
    pub lines: u32,
    pub level: u32,
    pub is_game_over: bool,
    pub is_paused: bool,
    pub svc: LaterisService,
    fall_ticks: u32,
    /// Ticks the piece has rested on the floor; it locks at
    /// `LOCK_DELAY_TICKS`.
    lock_ticks: u32,
    /// Floor moves this piece has spent restarting the delay.
    lock_resets: u32,
    rng: OsRng,
    bag: Vec<PieceKind>,
}

impl State {
    pub fn new(user_id: Uuid, svc: LaterisService, best_score: i32) -> Self {
        let mut state = Self {
            user_id,
            board: [[None; BOARD_WIDTH]; BOARD_HEIGHT],
            current: ActivePiece {
                kind: PieceKind::I,
                rotation: 0,
                row: 0,
                col: 3,
            },
            next: PieceKind::O,
            hold: None,
            hold_used: false,
            score: 0,
            best_score,
            lines: 0,
            level: 1,
            is_game_over: false,
            is_paused: false,
            svc,
            fall_ticks: 0,
            lock_ticks: 0,
            lock_resets: 0,
            rng: OsRng,
            bag: Vec::new(),
        };
        let first = state.draw_from_bag();
        state.next = state.draw_from_bag();
        state.current = spawn_piece(first);
        if state.collides(state.current) {
            state.is_game_over = true;
        }
        state.persist_progress();
        state
    }

    pub fn restore(user_id: Uuid, svc: LaterisService, best_score: i32, game: Game) -> Self {
        let board =
            serde_json::from_value(game.board).unwrap_or([[None; BOARD_WIDTH]; BOARD_HEIGHT]);
        let current = ActivePiece {
            kind: PieceKind::from_name(&game.current_kind),
            rotation: game.current_rotation.max(0) as usize % 4,
            row: game.current_row,
            col: game.current_col,
        };

        Self {
            user_id,
            board,
            current,
            next: PieceKind::from_name(&game.next_kind),
            hold: game.hold_kind.as_deref().map(PieceKind::from_name),
            hold_used: game.hold_used,
            score: game.score,
            best_score: best_score.max(game.score),
            lines: game.lines.max(0) as u32,
            level: game.level.max(1) as u32,
            is_game_over: game.is_game_over,
            is_paused: false,
            svc,
            fall_ticks: 0,
            lock_ticks: 0,
            lock_resets: 0,
            rng: OsRng,
            bag: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        let user_id = self.user_id;
        let svc = self.svc.clone();
        let best_score = self.best_score;
        *self = Self::new(user_id, svc, best_score);
    }

    pub fn tick(&mut self) -> bool {
        if self.is_game_over || self.is_paused {
            return false;
        }

        if self.is_grounded() {
            self.lock_ticks = self.lock_ticks.saturating_add(1);
            if self.lock_ticks < LOCK_DELAY_TICKS {
                return false;
            }
            self.lock_piece();
            return true;
        }
        // Off the floor the delay keeps what it has run; only a row gained
        // (`step_down`) clears it. A turn that lifts a piece and the next
        // that sets it back would otherwise buy a fresh delay past
        // `MAX_LOCK_RESETS`.

        self.fall_ticks = self.fall_ticks.saturating_add(1);
        if self.fall_ticks < self.gravity_ticks() {
            return false;
        }

        self.fall_ticks = 0;
        self.step_down(false)
    }

    fn is_grounded(&self) -> bool {
        self.collides(ActivePiece {
            row: self.current.row + 1,
            ..self.current
        })
    }

    /// A move or turn that landed restarts a running lock delay, up to
    /// `MAX_LOCK_RESETS` times a piece.
    fn restart_lock_delay(&mut self) {
        if self.lock_ticks > 0 && self.lock_resets < MAX_LOCK_RESETS {
            self.lock_ticks = 0;
            self.lock_resets += 1;
        }
    }

    pub fn move_left(&mut self) -> bool {
        self.try_shift(0, -1)
    }

    pub fn move_right(&mut self) -> bool {
        self.try_shift(0, 1)
    }

    pub fn soft_drop(&mut self) -> bool {
        if self.step_down(true) {
            self.add_score(1);
            self.persist_progress();
            true
        } else {
            false
        }
    }

    pub fn rotate_cw(&mut self) -> bool {
        if self.is_game_over || self.is_paused {
            return false;
        }

        let mut rotated = self.current;
        rotated.rotation = (rotated.rotation + 1) % 4;

        for kick in [0, -1, 1, -2, 2] {
            let candidate = ActivePiece {
                col: rotated.col + kick,
                ..rotated
            };
            if !self.collides(candidate) {
                self.current = candidate;
                self.restart_lock_delay();
                self.persist_progress();
                return true;
            }
        }

        false
    }

    pub fn hard_drop(&mut self) -> bool {
        if self.is_game_over || self.is_paused {
            return false;
        }

        let mut dropped = 0;
        while self.step_down(true) {
            dropped += 1;
        }
        self.add_score(dropped * 2);
        // Locking submits the score and saves the board.
        self.lock_piece();
        true
    }

    /// Park the piece in play and bring back whatever was parked before (or
    /// the next piece, the first time). Refused when this piece has already
    /// held: without that rule, hold/hold/hold swaps forever and gravity never
    /// gets a turn.
    ///
    /// The swapped-in piece respawns at the top in its default rotation, so
    /// holding can never squeeze a piece into a gap it could not otherwise
    /// reach, and it fails rather than half-swapping when the spawn is blocked.
    pub fn hold_piece(&mut self) -> bool {
        if self.is_game_over || self.is_paused || self.hold_used {
            return false;
        }

        let parked = self.current.kind;
        let incoming = match self.hold {
            Some(held) => held,
            None => self.next,
        };
        let spawned = spawn_piece(incoming);
        if self.collides(spawned) {
            return false;
        }

        if self.hold.is_none() {
            self.next = self.draw_from_bag();
        }
        self.hold = Some(parked);
        self.current = spawned;
        self.hold_used = true;
        self.fall_ticks = 0;
        self.lock_ticks = 0;
        self.lock_resets = 0;
        self.persist_progress();
        true
    }

    pub fn toggle_pause(&mut self) {
        if !self.is_game_over {
            self.is_paused = !self.is_paused;
            self.persist_progress();
        }
    }

    /// What each cell shows: settled blocks, then the ghost where a hard drop
    /// would land the piece, then the piece itself on top (so a ghost that
    /// overlaps the piece, i.e. it is already resting, never shows).
    pub fn view_cells(&self) -> [[Cell; BOARD_WIDTH]; BOARD_HEIGHT] {
        let mut cells = self.board.map(|row| {
            row.map(|cell| match cell {
                Some(kind) => Cell::Block(kind),
                None => Cell::Empty,
            })
        });
        if self.is_game_over {
            return cells;
        }
        let mut paint = |piece: ActivePiece, cell: Cell| {
            for (row, col) in piece_cells(piece) {
                if row >= 0 && row < BOARD_HEIGHT as i32 && col >= 0 && col < BOARD_WIDTH as i32 {
                    cells[row as usize][col as usize] = cell;
                }
            }
        };
        paint(self.ghost_piece(), Cell::Ghost(self.current.kind));
        paint(self.current, Cell::Block(self.current.kind));
        cells
    }

    /// Where the current piece would lock if hard-dropped right now.
    pub fn ghost_piece(&self) -> ActivePiece {
        let mut ghost = self.current;
        loop {
            let below = ActivePiece {
                row: ghost.row + 1,
                ..ghost
            };
            if self.collides(below) {
                return ghost;
            }
            ghost = below;
        }
    }

    pub fn gravity_ticks(&self) -> u32 {
        let level = self.level.saturating_sub(1);
        12u32.saturating_sub(level.min(9)).max(2)
    }

    fn try_shift(&mut self, dr: i32, dc: i32) -> bool {
        if self.is_game_over || self.is_paused {
            return false;
        }

        let candidate = ActivePiece {
            row: self.current.row + dr,
            col: self.current.col + dc,
            ..self.current
        };

        if self.collides(candidate) {
            return false;
        }

        self.current = candidate;
        self.restart_lock_delay();
        self.persist_progress();
        true
    }

    /// One row down, or false on the floor: landing never locks here, the
    /// lock delay in `tick` and a hard drop do.
    fn step_down(&mut self, manual: bool) -> bool {
        if self.is_game_over || self.is_paused || self.is_grounded() {
            return false;
        }
        self.current.row += 1;
        self.lock_ticks = 0;
        if manual {
            self.fall_ticks = 0;
        }
        true
    }

    fn lock_piece(&mut self) {
        for (row, col) in piece_cells(self.current) {
            if row < 0 {
                self.is_game_over = true;
                self.submit_score();
                self.persist_progress();
                return;
            }
            if row >= 0 && row < BOARD_HEIGHT as i32 && col >= 0 && col < BOARD_WIDTH as i32 {
                self.board[row as usize][col as usize] = Some(self.current.kind);
            }
        }

        let cleared = self.clear_lines();
        if cleared > 0 {
            self.lines += cleared;
            self.level = (self.lines / 10) + 1;
            self.add_score(line_clear_score(cleared, self.level));
        }

        self.current = spawn_piece(self.next);
        self.next = self.draw_from_bag();
        self.fall_ticks = 0;
        self.lock_ticks = 0;
        self.lock_resets = 0;
        // A locked piece hands the hold back to the next one.
        self.hold_used = false;

        if self.collides(self.current) {
            self.is_game_over = true;
        }

        self.submit_score();
        self.persist_progress();
    }

    fn clear_lines(&mut self) -> u32 {
        let mut new_board = [[None; BOARD_WIDTH]; BOARD_HEIGHT];
        let mut write_row = BOARD_HEIGHT as i32 - 1;
        let mut cleared = 0;

        for row in (0..BOARD_HEIGHT).rev() {
            let full = self.board[row].iter().all(Option::is_some);
            if full {
                cleared += 1;
            } else {
                new_board[write_row as usize] = self.board[row];
                write_row -= 1;
            }
        }

        self.board = new_board;
        cleared
    }

    fn collides(&self, piece: ActivePiece) -> bool {
        for (row, col) in piece_cells(piece) {
            if !(0..BOARD_WIDTH as i32).contains(&col) || row >= BOARD_HEIGHT as i32 {
                return true;
            }
            if row >= 0 && self.board[row as usize][col as usize].is_some() {
                return true;
            }
        }
        false
    }

    fn draw_from_bag(&mut self) -> PieceKind {
        if self.bag.is_empty() {
            self.refill_bag();
        }
        self.bag.pop().unwrap_or(PieceKind::I)
    }

    fn refill_bag(&mut self) {
        self.bag = vec![
            PieceKind::I,
            PieceKind::O,
            PieceKind::T,
            PieceKind::S,
            PieceKind::Z,
            PieceKind::J,
            PieceKind::L,
        ];

        for idx in (1..self.bag.len()).rev() {
            let swap_idx = (self.rng.next_u32() as usize) % (idx + 1);
            self.bag.swap(idx, swap_idx);
        }
    }

    fn add_score(&mut self, points: i32) {
        self.score += points;
        self.best_score = self.best_score.max(self.score);
    }

    fn persist_progress(&self) {
        self.svc.save_game_task(GameParams {
            user_id: self.user_id,
            score: self.score,
            lines: self.lines as i32,
            level: self.level as i32,
            board: self.board_to_value(),
            current_kind: self.current.kind.name().to_string(),
            current_rotation: self.current.rotation as i32,
            current_row: self.current.row,
            current_col: self.current.col,
            next_kind: self.next.name().to_string(),
            hold_kind: self.hold.map(|kind| kind.name().to_string()),
            hold_used: self.hold_used,
            is_game_over: self.is_game_over,
        });
    }

    fn submit_score(&self) {
        if self.score > 0 {
            self.svc
                .submit_score_task(self.user_id, self.score, self.is_game_over);
        }
    }

    fn board_to_value(&self) -> Value {
        serde_json::to_value(self.board).unwrap_or_default()
    }
}

fn spawn_piece(kind: PieceKind) -> ActivePiece {
    ActivePiece {
        kind,
        rotation: 0,
        row: 0,
        col: 3,
    }
}

fn line_clear_score(cleared: u32, level: u32) -> i32 {
    let base = match cleared {
        1 => 100,
        2 => 300,
        3 => 500,
        4 => 800,
        _ => 0,
    };
    base * level as i32
}

pub fn piece_cells(piece: ActivePiece) -> [(i32, i32); 4] {
    let coords = piece_offsets(piece.kind, piece.rotation);
    coords.map(|(dr, dc)| (piece.row + dr, piece.col + dc))
}

fn piece_offsets(kind: PieceKind, rotation: usize) -> [(i32, i32); 4] {
    match kind {
        PieceKind::I => match rotation % 4 {
            0 | 2 => [(0, 0), (0, 1), (0, 2), (0, 3)],
            _ => [(0, 1), (1, 1), (2, 1), (3, 1)],
        },
        PieceKind::O => [(0, 1), (0, 2), (1, 1), (1, 2)],
        PieceKind::T => match rotation % 4 {
            0 => [(0, 1), (1, 0), (1, 1), (1, 2)],
            1 => [(0, 1), (1, 1), (1, 2), (2, 1)],
            2 => [(1, 0), (1, 1), (1, 2), (2, 1)],
            _ => [(0, 1), (1, 0), (1, 1), (2, 1)],
        },
        PieceKind::S => match rotation % 4 {
            0 | 2 => [(0, 1), (0, 2), (1, 0), (1, 1)],
            _ => [(0, 1), (1, 1), (1, 2), (2, 2)],
        },
        PieceKind::Z => match rotation % 4 {
            0 | 2 => [(0, 0), (0, 1), (1, 1), (1, 2)],
            _ => [(0, 2), (1, 1), (1, 2), (2, 1)],
        },
        PieceKind::J => match rotation % 4 {
            0 => [(0, 0), (1, 0), (1, 1), (1, 2)],
            1 => [(0, 1), (0, 2), (1, 1), (2, 1)],
            2 => [(1, 0), (1, 1), (1, 2), (2, 2)],
            _ => [(0, 1), (1, 1), (2, 0), (2, 1)],
        },
        PieceKind::L => match rotation % 4 {
            0 => [(0, 2), (1, 0), (1, 1), (1, 2)],
            1 => [(0, 1), (1, 1), (2, 1), (2, 2)],
            2 => [(1, 0), (1, 1), (1, 2), (2, 0)],
            _ => [(0, 0), (0, 1), (1, 1), (2, 1)],
        },
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
