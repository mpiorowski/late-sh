//! What one session holds of the field: the shared board as it last read
//! it, where its cursor is, and a cleared board it paged back to. It
//! decides nothing about the board: every key becomes a call on the
//! service, and the answer comes back as an event.

use std::cell::Cell;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use late_core::models::field::{FieldGame, FieldMarkKind};
use ratatui::layout::Rect;
use tokio::sync::{broadcast, mpsc, watch};
use uuid::Uuid;

use super::board::{BoardView, CellView, FieldRules, FieldSnapshot, Ration, Size};
use super::mural_ui::MuralGrid;
use super::svc::{FieldEvent, FieldService, MarkIntent, OpenedWhat, PastLoad};
use crate::app::common::primitives::Banner;
use crate::app::games::mines_grid;

/// Where the board was last drawn, so a click finds its cell. Written by
/// the renderer every frame the board is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Minefield(Grid),
    Mural(MuralGrid),
}

/// What a click on the board landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    /// A cell that can be opened or filled from here.
    Cell(u32),
    /// Somewhere on the mural's small picture, which only moves the cursor
    /// there.
    Map(u32),
}

impl Drawn {
    fn hit(self, x: u16, y: u16) -> Option<Hit> {
        match self {
            Self::Minefield(grid) => grid.cell_at(x, y).map(Hit::Cell),
            Self::Mural(grid) => grid.hit(x, y),
        }
    }
}

/// Where a minefield was drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    /// The rect the board's lines were drawn in: centred, or from its left
    /// edge when the board is wider than it (`pan`).
    pub board: Rect,
    /// The first of its lines on screen.
    pub scroll: u16,
    /// `Some` on a board wider than `board`: the row letters stay at the
    /// left edge and the cells beside them start this many columns in.
    pub pan: Option<u16>,
    pub size: Size,
}

impl Grid {
    /// The cell under (`x`, `y`), if a cell is drawn there.
    pub fn cell_at(self, x: u16, y: u16) -> Option<u32> {
        let (rows, cols) = (usize::from(self.size.rows), usize::from(self.size.cols));
        let (row, col) = match self.pan {
            None => mines_grid::hit_test(self.board, rows, cols, self.scroll, x, y)?,
            // The row letters are not cells, and neither is anything past
            // the rect's right edge; the rest is the whole board drawn from
            // the left, `pan` columns further along.
            Some(pan) => {
                let cells_from = self.board.x + mines_grid::GUTTER_COLS;
                if x < cells_from || x >= self.board.x + self.board.width {
                    return None;
                }
                let whole = Rect {
                    width: mines_grid::width(cols),
                    ..self.board
                };
                mines_grid::hit_test(whole, rows, cols, self.scroll, x + pan, y)?
            }
        };
        Some(self.size.cell(row as u16, col as u16))
    }
}

/// What one tick of the field did to the session.
pub struct FieldTick {
    pub banner: Option<Banner>,
    /// Load-bearing: the board changes with nobody pressing a key (another
    /// hand's open, a board paged to), and without this the frame would
    /// wait for the next one.
    pub changed: bool,
}

pub struct FieldState {
    svc: FieldService,
    user_id: Uuid,
    snapshot_rx: watch::Receiver<Arc<FieldSnapshot>>,
    events_rx: Option<broadcast::Receiver<FieldEvent>>,
    past_tx: mpsc::UnboundedSender<PastLoad>,
    past_rx: mpsc::UnboundedReceiver<PastLoad>,
    snapshot: Arc<FieldSnapshot>,
    /// The cursor's cell, on the board `cursor_board` names.
    cursor: u32,
    cursor_board: Option<Uuid>,
    /// The cell a first click landed on: a second click there opens it.
    armed: Option<u32>,
    /// A cleared board paged back to. While it is up nothing can be opened.
    past: Option<BoardView>,
    drawn: Cell<Option<Drawn>>,
}

impl FieldState {
    pub fn new(svc: FieldService, user_id: Uuid) -> Self {
        let (past_tx, past_rx) = mpsc::unbounded_channel();
        Self {
            snapshot_rx: svc.subscribe_snapshot(),
            events_rx: Some(svc.subscribe_events()),
            svc,
            user_id,
            past_tx,
            past_rx,
            snapshot: Arc::new(FieldSnapshot::default()),
            cursor: 0,
            cursor_board: None,
            armed: None,
            past: None,
            drawn: Cell::new(None),
        }
    }

    /// The board comes up: the standing one, the cursor where it was on
    /// it, no click armed.
    pub fn enter(&mut self) {
        self.past = None;
        // A board asked for before this has nowhere to arrive.
        (self.past_tx, self.past_rx) = mpsc::unbounded_channel();
        self.armed = None;
        self.place_cursor();
    }

    pub fn rules(&self) -> FieldRules {
        self.svc.rules()
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn snapshot(&self) -> &FieldSnapshot {
        &self.snapshot
    }

    /// The board the box shows: the one paged back to, else the standing
    /// one.
    pub fn shown(&self) -> Option<&BoardView> {
        self.past.as_ref().or(self.snapshot.board.as_ref())
    }

    /// Which game the box shows. `None` until the first read lands.
    pub fn game(&self) -> Option<FieldGame> {
        self.shown().map(BoardView::kind)
    }

    /// Which game stands, whatever board the box was left on: what the
    /// lobby and Home call it.
    pub fn standing_game(&self) -> Option<FieldGame> {
        self.snapshot.board.as_ref().map(BoardView::kind)
    }

    /// The standing board, while it is the one on screen: the only board
    /// a key can change.
    fn playing(&self) -> Option<&BoardView> {
        match self.past {
            Some(_) => None,
            None => self.snapshot.board.as_ref(),
        }
    }

    pub fn cursor(&self) -> u32 {
        self.cursor
    }

    pub fn ration(&self, today: NaiveDate) -> Ration {
        self.snapshot
            .ration(self.user_id, today, self.rules().daily_opens)
    }

    /// The opens the standing board still holds for this person today,
    /// while it waits on them: it is open, they are one of its players (an
    /// open within the rules' lapse) and have some of today's left. This
    /// is what puts the board among the backtick stops.
    pub fn opens_waiting(&self, now: DateTime<Utc>) -> Option<u8> {
        let rules = self.rules();
        let today = now.date_naive();
        if !self.snapshot.board.as_ref()?.is_open(now) {
            return None;
        }
        if !self.snapshot.plays(self.user_id, today, rules.lapse_days) {
            return None;
        }
        match self.ration(today).opens_left {
            0 => None,
            left => Some(left),
        }
    }

    pub fn set_drawn(&self, drawn: Option<Drawn>) {
        self.drawn.set(drawn);
    }

    /// Put the cursor on the shown board: where it was when that is the
    /// board it was last on, else the board's middle. Another board is not
    /// where the last one was drawn, so until it is, no click finds a cell.
    fn place_cursor(&mut self) {
        let Some(board) = self.shown() else {
            return;
        };
        let (id, size) = (board.id, board.size);
        if self.cursor_board != Some(id) || self.cursor >= size.area() {
            self.cursor = size.cell(size.rows / 2, size.cols / 2);
            self.cursor_board = Some(id);
            self.armed = None;
            self.drawn.set(None);
        }
    }

    pub fn move_cursor(&mut self, rows: i32, cols: i32) {
        let Some(size) = self.shown().map(|board| board.size) else {
            return;
        };
        let (row, col) = size.row_col(self.cursor);
        let row = (i32::from(row) + rows).clamp(0, i32::from(size.rows) - 1) as u16;
        let col = (i32::from(col) + cols).clamp(0, i32::from(size.cols) - 1) as u16;
        self.cursor = size.cell(row, col);
        self.armed = None;
    }

    /// A capital movement key: a whole panel on a mural, a cell on a
    /// minefield, where the capital is only caps lock.
    pub fn stride(&mut self, rows: i32, cols: i32) {
        let Some(stride) = self.shown().map(BoardView::stride) else {
            return;
        };
        self.move_cursor(rows * stride, cols * stride);
    }

    /// Jump to the last cell anybody opened: where the board is moving.
    pub fn jump_to_latest(&mut self) {
        if let Some(cell) = self
            .shown()
            .and_then(|board| board.log.first())
            .map(|line| line.cell)
        {
            self.cursor = cell;
            self.armed = None;
        }
    }

    /// Open the cell under the cursor. The service decides everything; a
    /// cell this session already sees open is not worth asking about.
    pub fn open_cursor(&mut self) {
        self.armed = None;
        let Some(board) = self.playing() else {
            return;
        };
        match board.cell(self.cursor) {
            // A slip on a mural's finished line is as plain as one on a
            // cell already open.
            CellView::Hidden if board.shows_blank(self.cursor) => {}
            CellView::Hidden => self.svc.open_task(self.user_id, board.id, self.cursor),
            CellView::Open { .. } | CellView::Crater { .. } => {}
        }
    }

    /// Step the mark on the cell under the cursor: none, a flag, a
    /// question, none. The step is taken from the mark this session sees.
    pub fn cycle_mark(&mut self) {
        self.armed = None;
        let Some(board) = self.playing() else {
            return;
        };
        let intent = match board.cell(self.cursor) {
            CellView::Open { .. } | CellView::Crater { .. } => return,
            CellView::Hidden if board.shows_blank(self.cursor) => return,
            CellView::Hidden => match board.mark(self.cursor).map(|mark| mark.kind) {
                None => MarkIntent::Set(FieldMarkKind::Flag),
                Some(FieldMarkKind::Flag) => MarkIntent::Set(FieldMarkKind::Question),
                Some(FieldMarkKind::Question) => MarkIntent::Clear,
            },
        };
        self.svc
            .mark_task(self.user_id, board.id, self.cursor, intent);
    }

    /// A left click on the board: the first moves the cursor there, a
    /// second on the same cell opens it, so one slip never spends an open.
    pub fn click(&mut self, x: u16, y: u16) -> bool {
        match self.drawn.get().and_then(|drawn| drawn.hit(x, y)) {
            None => return false,
            Some(Hit::Map(cell)) => {
                self.cursor = cell;
                self.armed = None;
            }
            Some(Hit::Cell(cell)) if self.armed == Some(cell) && self.cursor == cell => {
                self.open_cursor();
            }
            Some(Hit::Cell(cell)) => {
                self.cursor = cell;
                self.armed = Some(cell);
            }
        }
        true
    }

    /// A right click on the board steps that cell's mark.
    pub fn right_click(&mut self, x: u16, y: u16) -> bool {
        match self.drawn.get().and_then(|drawn| drawn.hit(x, y)) {
            None => return false,
            Some(Hit::Map(cell)) => {
                self.cursor = cell;
                self.armed = None;
            }
            Some(Hit::Cell(cell)) => {
                self.cursor = cell;
                self.cycle_mark();
            }
        }
        true
    }

    /// Page through the boards: `-1` to the one before the shown board,
    /// `1` to the one after. Past the last cleared board is the standing
    /// one again.
    pub fn page(&mut self, step: i64) {
        let (Some(shown), Some(standing)) = (
            self.shown().map(|board| board.number),
            self.snapshot.board.as_ref().map(|board| board.number),
        ) else {
            return;
        };
        let target = shown + step;
        if target < 1 {
            return;
        }
        match target >= standing {
            true => {
                self.past = None;
                // A past board still loading would land after this and
                // take the standing one off the screen again.
                (self.past_tx, self.past_rx) = mpsc::unbounded_channel();
                self.place_cursor();
            }
            false => self.svc.load_board_task(target, self.past_tx.clone()),
        }
    }

    /// Drain the board, the answers addressed to this session and any
    /// board it asked to page to.
    pub fn tick(&mut self) -> FieldTick {
        let mut tick = FieldTick {
            banner: None,
            changed: false,
        };
        if self.snapshot_rx.has_changed().unwrap_or(false) {
            self.snapshot = self.snapshot_rx.borrow_and_update().clone();
            tick.changed = true;
            self.place_cursor();
        }

        while let Ok(load) = self.past_rx.try_recv() {
            tick.changed = true;
            match load {
                PastLoad::Board(board) => {
                    self.past = Some(*board);
                    self.place_cursor();
                }
                PastLoad::Gone => {
                    tick.banner = Some(Banner::error("That board is not on record"));
                }
                PastLoad::Failed => {
                    tick.banner = Some(Banner::error("The field could not be reached"));
                }
            }
        }

        let mut events = Vec::new();
        if let Some(rx) = &mut self.events_rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(broadcast::error::TryRecvError::Empty) => break,
                    Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                    Err(broadcast::error::TryRecvError::Closed) => {
                        self.events_rx = None;
                        break;
                    }
                }
            }
        }
        for event in events {
            match event {
                FieldEvent::Opened { user_id, opened } if user_id == self.user_id => {
                    tick.changed = true;
                    tick.banner = Some(match opened.what {
                        OpenedWhat::Cells(_) => Banner::success(&opened.message()),
                        OpenedWhat::Crater => Banner::error(&opened.message()),
                    });
                }
                FieldEvent::Refused { user_id, refusal } if user_id == self.user_id => {
                    tick.changed = true;
                    tick.banner = Some(Banner::error(&refusal.message(self.rules())));
                }
                FieldEvent::Failed { user_id } if user_id == self.user_id => {
                    tick.changed = true;
                    tick.banner = Some(Banner::error(
                        "The field could not be reached, nothing was spent",
                    ));
                }
                FieldEvent::Opened { .. }
                | FieldEvent::Refused { .. }
                | FieldEvent::Failed { .. } => {}
            }
        }
        tick
    }
}
