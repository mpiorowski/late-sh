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

use super::board::{BoardView, CellView, FieldRules, FieldSnapshot, Play, Ration, Size, Stage};
use super::mural_ui::MuralGrid;
use super::quilt::Digit;
use super::quilt_ui::QuiltGrid;
use super::svc::{FieldEvent, FieldService, MarkIntent, OpenedWhat, PastLoad};
use super::vote::VoteView;
use super::vote_ui::Ballot;
use crate::app::common::primitives::Banner;
use crate::app::games::mines_grid;

/// Where the board was last drawn, so a click finds its cell. Written by
/// the renderer every frame the board is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Minefield(Grid),
    Mural(MuralGrid),
    Quilt(QuiltGrid),
    Vote(Ballot),
}

/// What a click on the board landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    /// A cell that can be opened or filled from here.
    Cell(u32),
    /// Somewhere on the small board beside a mural or a quilt, which only
    /// moves the cursor there.
    Map(u32),
    /// A game on the ballot, by its place on it.
    Option(usize),
}

impl Drawn {
    fn hit(self, x: u16, y: u16) -> Option<Hit> {
        match self {
            Self::Minefield(grid) => grid.cell_at(x, y).map(Hit::Cell),
            Self::Mural(grid) => grid.hit(x, y),
            Self::Quilt(grid) => grid.hit(x, y),
            Self::Vote(ballot) => ballot.hit(x, y),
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

/// What the page shows.
#[derive(Clone, Copy, Debug)]
pub enum Screen<'a> {
    Unread,
    Board(&'a BoardView),
    Vote(&'a VoteView),
}

impl Screen<'_> {
    /// The game of the board on it, if it shows one.
    pub fn game(self) -> Option<FieldGame> {
        match self {
            Self::Board(board) => Some(board.kind()),
            Self::Unread | Self::Vote(_) => None,
        }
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
    /// The game the cursor is on while the house votes, by its place on
    /// the ballot.
    option: usize,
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
            option: 0,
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

    /// What the box shows: the board paged back to, else what the house is
    /// on.
    pub fn screen(&self) -> Screen<'_> {
        match &self.past {
            Some(past) => Screen::Board(past),
            None => self.standing(),
        }
    }

    /// What the house is on, whatever board the box was left on: what the
    /// lobby names.
    pub fn standing(&self) -> Screen<'_> {
        match &self.snapshot.stage {
            Stage::Board(board) => Screen::Board(board),
            Stage::Vote(vote) => Screen::Vote(vote),
            Stage::Unread => Screen::Unread,
        }
    }

    /// The board the box shows, if it shows one.
    pub fn shown(&self) -> Option<&BoardView> {
        match self.screen() {
            Screen::Board(board) => Some(board),
            Screen::Vote(_) | Screen::Unread => None,
        }
    }

    /// The vote, while it is what the box shows.
    fn voting(&self) -> Option<&VoteView> {
        match self.screen() {
            Screen::Vote(vote) => Some(vote),
            Screen::Board(_) | Screen::Unread => None,
        }
    }

    /// The game on the ballot the cursor is on.
    pub fn option(&self) -> usize {
        self.option
    }

    /// The standing board, while it is the one on screen: the only board
    /// a key can change.
    fn playing(&self) -> Option<&BoardView> {
        match self.past {
            Some(_) => None,
            None => self.snapshot.board(),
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
        let (_, left) = self.opens_left(now)?;
        self.snapshot
            .plays(self.user_id, now.date_naive(), self.rules().lapse_days)
            .then_some(left)
    }

    /// The standing board's game and the opens this person has left on it
    /// today, while it is open and they have some, whether or not they
    /// ever opened a cell: what the box the tour ends on offers.
    pub fn opens_left(&self, now: DateTime<Utc>) -> Option<(FieldGame, u8)> {
        let board = self.snapshot.board().filter(|board| board.is_open(now))?;
        match self.ration(now.date_naive()).opens_left {
            0 => None,
            left => Some((board.kind(), left)),
        }
    }

    pub fn set_drawn(&self, drawn: Option<Drawn>) {
        self.drawn.set(drawn);
    }

    /// Put the cursor on the shown board: where it was when that is the
    /// board it was last on, else the board's middle. Another board is not
    /// where the last one was drawn, so until it is, no click finds a cell.
    fn place_cursor(&mut self) {
        if let Some(options) = self.voting().map(|vote| vote.options.len()) {
            self.option = self.option.min(options - 1);
            self.drawn.set(None);
        }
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
        match self.screen() {
            Screen::Unread => {}
            Screen::Vote(vote) => {
                let last = vote.options.len() as i32 - 1;
                self.option = (self.option as i32 + rows).clamp(0, last) as usize;
            }
            Screen::Board(board) => {
                self.cursor = board.step(self.cursor, rows, cols);
                self.armed = None;
            }
        }
    }

    /// A capital movement key: a whole panel on a mural, to the next patch
    /// on a quilt, a cell on a minefield, where the capital is only caps
    /// lock.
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

    /// Space: open the cell under the cursor, or vote for the game it is
    /// on. The service decides everything; a cell this session already sees
    /// open is not worth asking about.
    pub fn open_cursor(&mut self) {
        self.armed = None;
        if let Some(vote) = self.voting() {
            if vote.decided().is_some() {
                return;
            }
            let game = vote.options[self.option].game;
            self.svc.vote_task(self.user_id, vote.after, game);
            return;
        }
        let Some(board) = self.playing() else {
            return;
        };
        match board.kind() {
            FieldGame::Minefield | FieldGame::Mural => {}
            // A quilt's move is the digit itself.
            FieldGame::Quilt => return,
        }
        match board.cell(self.cursor) {
            // A slip on a mural's finished line is as plain as one on a
            // cell already open.
            CellView::Hidden if board.shows_blank(self.cursor) => {}
            CellView::Hidden => {
                self.svc
                    .open_task(self.user_id, board.id, self.cursor, Play::Open);
            }
            CellView::Open { .. }
            | CellView::Crater { .. }
            | CellView::Given(_)
            | CellView::Hole => {}
        }
    }

    /// A digit key: place it under the cursor. `false` when the box shows
    /// no quilt to place it on, and the key is somebody else's.
    pub fn place_digit(&mut self, digit: Digit) -> bool {
        if self.screen().game() != Some(FieldGame::Quilt) {
            return false;
        }
        let Some(board) = self.playing() else {
            return true;
        };
        match board.cell(self.cursor) {
            CellView::Hidden => {
                self.svc
                    .open_task(self.user_id, board.id, self.cursor, Play::Place(digit));
            }
            CellView::Open { .. }
            | CellView::Crater { .. }
            | CellView::Given(_)
            | CellView::Hole => {}
        }
        true
    }

    /// Step the mark on the cell under the cursor: none, a flag, a
    /// question, none. A quilt has no bad cell to flag, only the question.
    /// The step is taken from the mark this session sees.
    pub fn cycle_mark(&mut self) {
        self.armed = None;
        let Some(board) = self.playing() else {
            return;
        };
        let intent = match board.cell(self.cursor) {
            CellView::Open { .. }
            | CellView::Crater { .. }
            | CellView::Given(_)
            | CellView::Hole => return,
            CellView::Hidden if board.shows_blank(self.cursor) => return,
            CellView::Hidden => {
                let mark = board.mark(self.cursor).map(|mark| mark.kind);
                match (mark, board.kind()) {
                    (None, FieldGame::Minefield | FieldGame::Mural) => {
                        MarkIntent::Set(FieldMarkKind::Flag)
                    }
                    (None, FieldGame::Quilt) | (Some(FieldMarkKind::Flag), _) => {
                        MarkIntent::Set(FieldMarkKind::Question)
                    }
                    (Some(FieldMarkKind::Question), _) => MarkIntent::Clear,
                }
            }
        };
        self.svc
            .mark_task(self.user_id, board.id, self.cursor, intent);
    }

    /// A left click on the board: the first moves the cursor there, a
    /// second on the same cell opens it, so one slip never spends an open.
    /// On the ballot one click votes: a vote can be changed.
    pub fn click(&mut self, x: u16, y: u16) -> bool {
        match self.drawn.get().and_then(|drawn| drawn.hit(x, y)) {
            None => return false,
            Some(Hit::Map(cell)) => {
                self.cursor = cell;
                self.armed = None;
            }
            Some(Hit::Option(option)) => {
                self.option = option;
                self.open_cursor();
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
            Some(Hit::Option(option)) => self.option = option,
        }
        true
    }

    /// Page through the boards: `-1` to the one before the shown board,
    /// `1` to the one after. Past the last cleared board is what the house
    /// is on again, a board or the vote on one.
    pub fn page(&mut self, step: i64) {
        let standing = match &self.snapshot.stage {
            Stage::Board(board) => board.number,
            Stage::Vote(vote) => vote.next_number,
            Stage::Unread => return,
        };
        let shown = self.past.as_ref().map_or(standing, |past| past.number);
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
