//! The field's rules and the board as a session reads it, whichever game
//! the board is. Pure: no database, no clock, no tokio. `Spec` is a board
//! with its answer and `resolve` what one open does to it, `BoardView` is a
//! board without the answer, `FieldSnapshot` is what every session draws
//! from, and `Ration` is what one person may still do today. What only the
//! Mural does is in `mural.rs`.

use std::collections::HashMap;

use anyhow::{Result, bail};
use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use late_core::models::field::{
    FieldBoard, FieldBoardParams, FieldCell, FieldDayUse, FieldGame, FieldGameParams, FieldHand,
    FieldLogRow, FieldMark, FieldMarkKind, FieldOutcome, FieldUserDay,
};
use late_core::models::mural::MuralPicture;
use late_core::mural::{PANEL_SIDE, PanelClues};
use uuid::Uuid;

use super::mural::{DoneLines, Place};
use crate::app::games::{mines, mines_grid};

/// The most rows a minefield may have: each wears one letter, `A` to `Z`.
pub const MAX_ROWS: u16 = 26;

/// The most columns a minefield may have: the grid's column numbers are two
/// digits wide (`mines_grid`).
const MAX_COLS: u16 = 99;

const _: () = assert!(
    FieldRules::HOUSE.rows <= MAX_ROWS && FieldRules::HOUSE.cols <= MAX_COLS,
    "the house's minefield is bigger than its labels"
);

/// The dials: how big the next minefield is and what one person may do in a
/// UTC day, on either game. A mural is as big as its picture. The service
/// is built with one (`FieldRules::HOUSE` in `main.rs`), so a test plays a
/// board it can reason about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldRules {
    pub rows: u16,
    pub cols: u16,
    pub mines: u32,
    /// Opens per person per UTC day: cells opened on a minefield (a flood
    /// is one), cells filled on a mural.
    pub daily_opens: u8,
    /// Marks one person may have set today on a standing minefield.
    pub daily_marks: u8,
    /// The same on a standing mural, where crossing out the blanks is how
    /// it is worked out.
    pub mural_marks: u8,
    /// Days without an open after which the board stops waiting on a
    /// person (`FieldSnapshot::plays`).
    pub lapse_days: u8,
    /// Chips every hand with `reward_opens` opens on a board is paid when
    /// it is cleared.
    pub reward_chips: i64,
    /// Opens on a board, mines hit among them, that earn a share in it.
    pub reward_opens: u32,
    /// The UTC time of day a board raised by a clear opens, the day after
    /// the clear (`FieldRules::next_opening`).
    pub opens_time: NaiveTime,
}

impl FieldRules {
    /// The house's minefield: 96 by 26 with 520 mines, expert Minesweeper's
    /// density on five times its area, sized to take 20 people on ten
    /// opens a day about a week (`CONTEXT.md` section 3). Ten marks a day
    /// on it and sixty on a mural, three days away before it stops waiting,
    /// 1,000 chips to every hand with more than five opens on a board when
    /// it falls, and the next board opening at 20:00 UTC the day after,
    /// evening in Europe and the middle of the day in the Americas.
    pub const HOUSE: FieldRules = FieldRules {
        rows: 26,
        cols: 96,
        mines: 520,
        daily_opens: 10,
        daily_marks: 10,
        mural_marks: 60,
        lapse_days: 3,
        reward_chips: 1_000,
        reward_opens: 6,
        opens_time: match NaiveTime::from_hms_opt(20, 0, 0) {
            Some(time) => time,
            None => unreachable!(),
        },
    };

    /// The next minefield to raise, under `seed`.
    pub fn minefield_params(self, seed: u64) -> FieldBoardParams {
        FieldBoardParams {
            rows: self.rows as i16,
            cols: self.cols as i16,
            game: FieldGameParams::Minefield {
                mines: self.mines as i32,
                seed: seed as i64,
            },
        }
    }

    /// Marks one person may have set today on a standing board of `game`.
    pub fn marks_a_day(self, game: FieldGame) -> u8 {
        match game {
            FieldGame::Minefield => self.daily_marks,
            FieldGame::Mural => self.mural_marks,
        }
    }

    /// When the board raised by a clear at `cleared` opens: the house hour
    /// on the next UTC day, so a board falling any time today opens at the
    /// same hour tomorrow, and #lounge can name the time a day ahead.
    pub fn next_opening(self, cleared: DateTime<Utc>) -> DateTime<Utc> {
        (cleared.date_naive() + Days::new(1))
            .and_time(self.opens_time)
            .and_utc()
    }
}

/// What a move is called on a board of `game`, one and many: an open on a
/// minefield, a fill on a mural.
pub(super) fn move_words(game: FieldGame) -> (&'static str, &'static str) {
    match game {
        FieldGame::Minefield => ("open", "opens"),
        FieldGame::Mural => ("fill", "fills"),
    }
}

/// The board a mural on `picture` is.
pub fn mural_params(picture: &MuralPicture) -> FieldBoardParams {
    FieldBoardParams {
        rows: picture.picture.rows() as i16,
        cols: picture.picture.cols() as i16,
        game: FieldGameParams::Mural {
            picture_id: picture.id,
        },
    }
}

/// `3d 4h`, `5h`, `12m`: how long a board took.
pub fn took(from: DateTime<Utc>, to: DateTime<Utc>) -> String {
    let minutes = (to - from).num_minutes().max(0);
    match (minutes / 1_440, (minutes % 1_440) / 60) {
        (0, 0) => format!("{minutes}m"),
        (0, hours) => format!("{hours}h"),
        (days, 0) => format!("{days}d"),
        (days, hours) => format!("{days}d {hours}h"),
    }
}

/// A board's shape. A cell is its index, row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Size {
    pub fn area(self) -> u32 {
        u32::from(self.rows) * u32::from(self.cols)
    }

    pub fn cell(self, row: u16, col: u16) -> u32 {
        u32::from(row) * u32::from(self.cols) + u32::from(col)
    }

    pub fn row_col(self, cell: u32) -> (u16, u16) {
        let cols = u32::from(self.cols);
        ((cell / cols) as u16, (cell % cols) as u16)
    }

    /// The cell as a minefield's grid labels it and chat names it: its
    /// row's letter and its column from one, `C7`.
    pub fn name(self, cell: u32) -> String {
        let (row, col) = self.row_col(cell);
        format!("{}{}", mines_grid::row_label(usize::from(row)), col + 1)
    }
}

/// A board with its answer: what the service plays an open against. It
/// never leaves the service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub size: Size,
    pub answer: Answer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Minefield(MineSpec),
    Mural(MuralPicture),
}

/// What the mine map is a function of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineSpec {
    pub mines: u32,
    pub seed: u64,
    /// The first cell opened: the mines are moved off it and its
    /// neighbours. `None` on a board nobody has opened.
    pub safe_cell: Option<u32>,
}

impl Spec {
    /// A minefield from its board's row and the mines in it. Built at the
    /// boundary, so the rules never see a number the database could not
    /// hold.
    pub fn minefield(
        board: &FieldBoard,
        mines: i32,
        seed: i64,
        safe_cell: Option<i32>,
    ) -> Result<Self> {
        let size = Size {
            rows: u16::try_from(board.rows)?,
            cols: u16::try_from(board.cols)?,
        };
        let mines = u32::try_from(mines)?;
        if size.rows > MAX_ROWS {
            bail!("field board {} is taller than its letters", board.number);
        }
        // The first open and its neighbours are kept clear, so the mines
        // need somewhere else to go.
        if mines + 9 > size.area() {
            bail!(
                "field board {} has no room to keep a first open safe",
                board.number
            );
        }
        Ok(Self {
            size,
            answer: Answer::Minefield(MineSpec {
                mines,
                seed: seed as u64,
                safe_cell: safe_cell.map(u32::try_from).transpose()?,
            }),
        })
    }

    /// A mural on its picture, whose size is the board's.
    pub fn mural(picture: MuralPicture) -> Self {
        Self {
            size: Size {
                rows: picture.picture.rows(),
                cols: picture.picture.cols(),
            },
            answer: Answer::Mural(picture),
        }
    }

    /// How many cells there are to open: the board is cleared when all of
    /// them are.
    pub fn total(&self) -> u32 {
        match &self.answer {
            Answer::Minefield(spec) => self.size.area() - spec.mines,
            Answer::Mural(picture) => picture.picture.fills(),
        }
    }

    /// The cells around `cell` the board already shows as settled: on a
    /// mural, those of its panel on a line whose clue is filled, so one of
    /// them still hidden is blank. Every player can see that, so nothing is
    /// given away by acting on it. None on a minefield.
    pub fn settled(&self, filled: impl Fn(u32) -> bool, cell: u32) -> Vec<u32> {
        match &self.answer {
            Answer::Minefield(_) => Vec::new(),
            Answer::Mural(picture) => {
                let panel = Place::of(self.size, cell).panel;
                let at = |row, col| Place { panel, row, col }.cell(self.size);
                let done = DoneLines::read(&picture.picture.panel_clues(panel), |row, col| {
                    filled(at(row, col))
                });
                (0..PANEL_SIDE)
                    .flat_map(|row| (0..PANEL_SIDE).map(move |col| (row, col)))
                    .filter(|&(row, col)| done.cross(row, col))
                    .map(|(row, col)| at(row, col))
                    .collect()
            }
        }
    }
}

/// What one open did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// The cells it uncovered, each with the number it shows, the opened
    /// cell first. A mural's cell shows no number: it is 0.
    Opened(Vec<(u32, u8)>),
    /// It was a mine, or a blank of the picture.
    Crater,
}

/// Open `cell` on the board `spec` describes, with `uncovered[cell]` true
/// for every cell already open (craters included). The caller has checked
/// that `cell` is on the board and still hidden.
///
/// On a minefield nobody has opened, `cell` is the first open and the mines
/// move off it, so the first open of one is never a mine.
pub fn resolve(spec: &Spec, uncovered: &[bool], cell: u32) -> Resolved {
    let size = spec.size;
    let spec = match &spec.answer {
        Answer::Minefield(spec) => spec,
        Answer::Mural(picture) => {
            let (row, col) = size.row_col(cell);
            return match picture.picture.filled(row, col) {
                true => Resolved::Opened(vec![(cell, 0)]),
                false => Resolved::Crater,
            };
        }
    };
    let mut map = mines::generate(
        spec.seed,
        usize::from(size.rows),
        usize::from(size.cols),
        spec.mines as usize,
    );
    let (safe_row, safe_col) = size.row_col(spec.safe_cell.unwrap_or(cell));
    mines::clear_first_click(
        &mut map,
        usize::from(safe_row),
        usize::from(safe_col),
        spec.seed,
    );
    let (row, col) = size.row_col(cell);
    if map[usize::from(row)][usize::from(col)] {
        return Resolved::Crater;
    }
    let opened = mines::flood(&map, usize::from(row), usize::from(col), |r, c| {
        !uncovered[size.cell(r as u16, c as u16) as usize]
    });
    Resolved::Opened(
        opened
            .into_iter()
            .map(|(r, c)| (size.cell(r as u16, c as u16), mines::adjacent(&map, r, c)))
            .collect(),
    )
}

/// One cell as a session sees it. There is no answer in this type: a mine
/// or a blank is only ever the bad cell somebody already opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellView {
    Hidden,
    /// Open, showing `adjacent` on a minefield, opened by `hands[hand]`.
    Open {
        adjacent: u8,
        hand: usize,
    },
    /// The mine `hands[hand]` hit, or the blank they filled.
    Crater {
        hand: usize,
    },
}

/// One person's part in a board. Its place in `BoardView::hands` is the
/// order it joined in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hand {
    /// `None` for the one nameless hand that holds the opens of deleted
    /// accounts.
    pub user_id: Option<Uuid>,
    pub name: String,
    pub opens: u32,
    pub cells: u32,
    pub craters: u32,
}

/// What a deleted account's opens are credited to.
pub const GONE_NAME: &str = "someone gone";

/// A mark on a hidden cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub kind: FieldMarkKind,
    pub name: String,
}

/// What one open did, for the log and the live line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogWhat {
    Opened { cells: u32 },
    Crater,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub name: String,
    pub cell: u32,
    pub what: LogWhat,
    pub at: DateTime<Utc>,
}

/// What a session knows of a board's game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameView {
    Minefield {
        mines: u32,
    },
    Mural {
        /// Every panel's, in panel order.
        clues: Vec<PanelClues>,
        /// What the picture is: `Some` once it is whole.
        title: Option<String>,
    },
}

/// A board as every session draws it: what is open and who opened it, the
/// marks, the hands in joining order and the last opens. Built from the
/// rows and a mural's clues, never holding the mine map or the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardView {
    pub id: Uuid,
    pub number: i64,
    pub size: Size,
    pub game: GameView,
    /// Cells there are to open in all.
    pub total: u32,
    /// When it opens: nothing opens or marks on it before then.
    pub opens_at: DateTime<Utc>,
    /// `Some` on a cleared board.
    pub cleared_at: Option<DateTime<Utc>>,
    cells: Vec<CellView>,
    marks: HashMap<u32, Mark>,
    pub hands: Vec<Hand>,
    /// Newest first.
    pub log: Vec<LogLine>,
}

impl BoardView {
    /// A board from its rows, read in one transaction so every cell's
    /// opener is among the hands.
    pub fn build(
        board: &FieldBoard,
        spec: &Spec,
        cells: &[FieldCell],
        hands: Vec<FieldHand>,
        log: Vec<FieldLogRow>,
        marks: Vec<FieldMark>,
    ) -> Result<Self> {
        let hand_of: HashMap<Option<Uuid>, usize> = hands
            .iter()
            .enumerate()
            .map(|(index, hand)| (hand.user_id, index))
            .collect();
        let mut view_cells = vec![CellView::Hidden; spec.size.area() as usize];
        for cell in cells {
            let index = usize::try_from(cell.cell)?;
            let Some(slot) = view_cells.get_mut(index) else {
                bail!(
                    "field board {} holds cell {index} off its edge",
                    board.number
                );
            };
            let Some(&hand) = hand_of.get(&cell.user_id) else {
                bail!("field board {} holds a cell with no hand", board.number);
            };
            *slot = match cell.crater {
                true => CellView::Crater { hand },
                false => CellView::Open {
                    adjacent: u8::try_from(cell.adjacent)?,
                    hand,
                },
            };
        }
        Ok(Self {
            id: board.id,
            number: board.number,
            size: spec.size,
            game: match &spec.answer {
                Answer::Minefield(spec) => GameView::Minefield { mines: spec.mines },
                Answer::Mural(picture) => GameView::Mural {
                    clues: (0..picture.picture.panels())
                        .map(|panel| picture.picture.panel_clues(panel))
                        .collect(),
                    title: board.cleared_at.map(|_| picture.title.clone()),
                },
            },
            total: spec.total(),
            opens_at: board.opens_at,
            cleared_at: board.cleared_at,
            cells: view_cells,
            marks: marks
                .into_iter()
                .map(|mark| {
                    Ok((
                        u32::try_from(mark.cell)?,
                        Mark {
                            kind: mark.kind,
                            name: mark.username,
                        },
                    ))
                })
                .collect::<Result<_>>()?,
            hands: hands
                .into_iter()
                .map(|hand| {
                    Ok(Hand {
                        user_id: hand.user_id,
                        name: hand.username.unwrap_or_else(|| GONE_NAME.to_string()),
                        opens: u32::try_from(hand.opens)?,
                        cells: u32::try_from(hand.cells)?,
                        craters: u32::try_from(hand.craters)?,
                    })
                })
                .collect::<Result<_>>()?,
            log: log
                .into_iter()
                .map(|row| {
                    Ok(LogLine {
                        name: row.username.unwrap_or_else(|| GONE_NAME.to_string()),
                        cell: u32::try_from(row.cell)?,
                        what: match row.outcome {
                            FieldOutcome::Opened => LogWhat::Opened {
                                cells: u32::try_from(row.cells)?,
                            },
                            FieldOutcome::Crater => LogWhat::Crater,
                        },
                        at: row.created,
                    })
                })
                .collect::<Result<_>>()?,
        })
    }

    /// Whether the board takes opens and marks at `now`. A board raised
    /// by a clear stands locked until its `opens_at`.
    pub fn is_open(&self, now: DateTime<Utc>) -> bool {
        now >= self.opens_at
    }

    pub fn cell(&self, cell: u32) -> CellView {
        self.cells[cell as usize]
    }

    pub fn cells(&self) -> &[CellView] {
        &self.cells
    }

    pub fn mark(&self, cell: u32) -> Option<&Mark> {
        self.marks.get(&cell)
    }

    pub fn kind(&self) -> FieldGame {
        match self.game {
            GameView::Minefield { .. } => FieldGame::Minefield,
            GameView::Mural { .. } => FieldGame::Mural,
        }
    }

    /// The cell as this board's lines and chat name it.
    pub fn cell_name(&self, cell: u32) -> String {
        match self.game {
            GameView::Minefield { .. } => self.size.name(cell),
            GameView::Mural { .. } => Place::of(self.size, cell).name(),
        }
    }

    /// A mural panel's finished lines. `None` on a minefield.
    pub fn done_lines(&self, panel: usize) -> Option<DoneLines> {
        match &self.game {
            GameView::Minefield { .. } => None,
            GameView::Mural { clues, .. } => Some(DoneLines::read(&clues[panel], |row, col| {
                let cell = Place { panel, row, col }.cell(self.size);
                matches!(self.cell(cell), CellView::Open { .. })
            })),
        }
    }

    /// Whether the board already shows that a hidden `cell` is blank:
    /// never on a minefield, which has no finished lines.
    pub fn shows_blank(&self, cell: u32) -> bool {
        let place = Place::of(self.size, cell);
        self.done_lines(place.panel)
            .is_some_and(|done| done.cross(place.row, place.col))
    }

    /// How many cells a capital movement key steps: a panel's side on a
    /// mural, one on a minefield.
    pub fn stride(&self) -> i32 {
        match self.game {
            GameView::Minefield { .. } => 1,
            GameView::Mural { .. } => i32::from(PANEL_SIDE),
        }
    }

    /// Good cells already open.
    pub fn opened(&self) -> u32 {
        self.cells
            .iter()
            .filter(|cell| matches!(cell, CellView::Open { .. }))
            .count() as u32
    }

    /// Good cells still to open.
    pub fn left(&self) -> u32 {
        self.total - self.opened()
    }

    pub fn craters(&self) -> u32 {
        self.hands.iter().map(|hand| hand.craters).sum()
    }

    /// Cells marked as not to be opened.
    pub fn flags(&self) -> u32 {
        self.marks
            .values()
            .filter(|mark| mark.kind == FieldMarkKind::Flag)
            .count() as u32
    }

    /// Where `user_id` stands among the hands, if they have opened a cell
    /// here.
    pub fn hand_of(&self, user_id: Uuid) -> Option<usize> {
        self.hands
            .iter()
            .position(|hand| hand.user_id == Some(user_id))
    }
}

/// What one person may still do today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ration {
    pub opens_left: u8,
    /// They opened a bad cell today: no opens until the day turns, whatever
    /// was left.
    pub crater: bool,
}

impl Ration {
    /// From what the account did on `today`.
    pub fn after(used: FieldDayUse, daily_opens: u8) -> Self {
        let spent = u8::try_from(used.opens).unwrap_or(u8::MAX);
        Self {
            opens_left: match used.crater {
                true => 0,
                false => daily_opens.saturating_sub(spent),
            },
            crater: used.crater,
        }
    }
}

/// The field as every session reads it: the standing board, and what each
/// account did on its latest day, which a session holds against its own
/// clock, so a snapshot read before midnight is still right after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldSnapshot {
    /// `None` until the first read lands.
    pub board: Option<BoardView>,
    days: HashMap<Uuid, (NaiveDate, FieldDayUse)>,
}

impl FieldSnapshot {
    /// `days` in day order per account, as `FieldMove::days_since` reads
    /// them: the last row of each account is its latest day.
    pub fn new(board: Option<BoardView>, days: Vec<FieldUserDay>) -> Self {
        Self {
            board,
            days: days
                .into_iter()
                .map(|day| (day.user_id, (day.day, day.used)))
                .collect(),
        }
    }

    /// What `user_id` may still open on `today`.
    pub fn ration(&self, user_id: Uuid, today: NaiveDate, daily_opens: u8) -> Ration {
        let used = match self.days.get(&user_id) {
            Some((day, used)) if *day == today => *used,
            Some(_) | None => FieldDayUse::default(),
        };
        Ration::after(used, daily_opens)
    }

    /// Whether the board waits on `user_id`: they opened a cell, on this
    /// board or one before it, within `lapse_days` of `today`. Somebody
    /// who never opened one, or who stopped, is not reminded of it.
    pub fn plays(&self, user_id: Uuid, today: NaiveDate, lapse_days: u8) -> bool {
        match self.days.get(&user_id) {
            Some((day, _)) => (today - *day).num_days() <= i64::from(lapse_days),
            None => false,
        }
    }
}
