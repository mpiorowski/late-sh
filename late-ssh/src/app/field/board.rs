//! The field's rules and the board as a session reads it, whichever game
//! the board is. Pure: no database, no clock, no tokio. `Spec` is a board
//! with its answer and `resolve` what one open does to it, `BoardView` is a
//! board without the answer, `FieldSnapshot` is what every session draws
//! from, and `Ration` is what one person may still do today. What only the
//! Mural does is in `mural.rs`, only the Quilt in `quilt.rs`, and the vote
//! between two boards in `vote.rs`.

use std::collections::HashMap;

use anyhow::{Result, bail};
use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use late_core::models::field::{
    FieldBoard, FieldBoardParams, FieldCell, FieldDayUse, FieldGame, FieldGameParams, FieldHand,
    FieldLogRow, FieldMark, FieldMarkKind, FieldMiss, FieldOutcome, FieldUserDay,
};
use late_core::models::mural::MuralPicture;
use late_core::mural::{PANEL_SIDE, PanelClues};
use uuid::Uuid;

use super::mural::{DoneLines, Place};
use super::quilt::{self, Digit, Layout, Quilt, Stitch};
use super::vote::VoteView;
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
/// UTC day, on any game. A mural is as big as its picture. The service
/// is built with one (`FieldRules::HOUSE` in `main.rs`), so a test plays a
/// board it can reason about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldRules {
    pub rows: u16,
    pub cols: u16,
    pub mines: u32,
    /// The patches of the next quilt.
    pub quilt: Layout,
    /// Moves per person per UTC day: cells opened on a minefield (a flood
    /// is one), cells filled on a mural, digits placed on a quilt.
    pub daily_opens: u8,
    /// Marks one person may have set today on a standing minefield or
    /// quilt.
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
    /// The UTC time of day the vote after a clear closes and the board it
    /// picks opens, the day after the clear (`FieldRules::next_opening`).
    pub opens_time: NaiveTime,
}

impl FieldRules {
    /// The house's minefield: 96 by 26 with 520 mines, expert Minesweeper's
    /// density on five times its area, sized to take 20 people on ten
    /// opens a day about a week (`CONTEXT.md` section 3). A quilt of 23
    /// patches, some 1,200 digits, for about as long. Ten marks a day on
    /// either and sixty on a mural, three days away before it stops waiting,
    /// 1,000 chips to every hand with more than five opens on a board when
    /// it falls, and the next board opening at 20:00 UTC the day after,
    /// evening in Europe and the middle of the day in the Americas.
    pub const HOUSE: FieldRules = FieldRules {
        rows: 26,
        cols: 96,
        mines: 520,
        quilt: Layout { across: 5, down: 3 },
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
            FieldGame::Minefield | FieldGame::Quilt => self.daily_marks,
            FieldGame::Mural => self.mural_marks,
        }
    }

    /// When the vote after a clear at `cleared` closes and the board it
    /// picks opens: the house hour on the next UTC day, so #lounge can name
    /// the time a day ahead.
    pub fn next_opening(self, cleared: DateTime<Utc>) -> DateTime<Utc> {
        (cleared.date_naive() + Days::new(1))
            .and_time(self.opens_time)
            .and_utc()
    }
}

/// What a move is called on a board of `game`, one and many: an open on a
/// minefield, a fill on a mural, a digit on a quilt.
pub(super) fn move_words(game: FieldGame) -> (&'static str, &'static str) {
    match game {
        FieldGame::Minefield => ("open", "opens"),
        FieldGame::Mural => ("fill", "fills"),
        FieldGame::Quilt => ("digit", "digits"),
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

/// The board a quilt just sewn is.
pub fn quilt_params(quilt: &Quilt) -> FieldBoardParams {
    FieldBoardParams {
        rows: quilt.size().rows as i16,
        cols: quilt.size().cols as i16,
        game: FieldGameParams::Quilt {
            cells: quilt.encode(),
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
    Quilt(Quilt),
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

    /// A quilt from its board's row.
    pub fn quilt(board: &FieldBoard, cells: &str) -> Result<Self> {
        let size = Size {
            rows: u16::try_from(board.rows)?,
            cols: u16::try_from(board.cols)?,
        };
        Ok(Self {
            size,
            answer: Answer::Quilt(Quilt::parse(size, cells)?),
        })
    }

    /// Whether nobody ever opens `cell`: a digit a quilt gives, or a hole in
    /// it.
    pub fn is_fixed(&self, cell: u32) -> bool {
        match &self.answer {
            Answer::Minefield(_) | Answer::Mural(_) => false,
            Answer::Quilt(quilt) => match quilt.stitch(cell) {
                Stitch::Hole | Stitch::Given(_) => true,
                Stitch::Blank(_) => false,
            },
        }
    }

    /// How many cells there are to open: the board is cleared when all of
    /// them are.
    pub fn total(&self) -> u32 {
        match &self.answer {
            Answer::Minefield(spec) => self.size.area() - spec.mines,
            Answer::Mural(picture) => picture.picture.fills(),
            Answer::Quilt(quilt) => quilt.blanks(),
        }
    }

    /// The cells around `cell` the board already shows as settled: on a
    /// mural, those of its panel on a line whose clue is filled, so one of
    /// them still hidden is blank. Every player can see that, so nothing is
    /// given away by acting on it. None on the other games.
    pub fn settled(&self, filled: impl Fn(u32) -> bool, cell: u32) -> Vec<u32> {
        match &self.answer {
            Answer::Minefield(_) | Answer::Quilt(_) => Vec::new(),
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

/// A move on a cell: a minefield's and a mural's is the cell itself, a
/// quilt's says what goes in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Play {
    Open,
    Place(Digit),
}

/// What one open did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// The cells it uncovered, each with the number it shows, the opened
    /// cell first. A mural's cell shows no number: it is 0.
    Opened(Vec<(u32, u8)>),
    /// It was a mine, or a blank of the picture.
    Crater,
    /// The wrong digit: the cell is still to be filled.
    Miss,
}

/// Play on `cell` of the board `spec` describes, with `uncovered[cell]` true
/// for every cell already open (craters included). The caller has checked
/// that `cell` is on the board and still hidden.
///
/// On a minefield nobody has opened, `cell` is the first open and the mines
/// move off it, so the first open of one is never a mine.
///
/// A play that is another game's is an error: a session plays by the board
/// it names.
pub fn resolve(spec: &Spec, uncovered: &[bool], cell: u32, play: Play) -> Result<Resolved> {
    let size = spec.size;
    match (&spec.answer, play) {
        (Answer::Minefield(spec), Play::Open) => Ok(open_mines(size, spec, uncovered, cell)),
        (Answer::Mural(picture), Play::Open) => {
            let (row, col) = size.row_col(cell);
            Ok(match picture.picture.filled(row, col) {
                true => Resolved::Opened(vec![(cell, 0)]),
                false => Resolved::Crater,
            })
        }
        (Answer::Quilt(quilt), Play::Place(digit)) => match quilt.stitch(cell) {
            Stitch::Blank(answer) if answer == digit => {
                Ok(Resolved::Opened(vec![(cell, digit.get())]))
            }
            Stitch::Blank(_) => Ok(Resolved::Miss),
            Stitch::Given(_) | Stitch::Hole => bail!("cell {cell} of the quilt takes no digit"),
        },
        (Answer::Minefield(_) | Answer::Mural(_), Play::Place(_))
        | (Answer::Quilt(_), Play::Open) => bail!("that play is another game's"),
    }
}

fn open_mines(size: Size, spec: &MineSpec, uncovered: &[bool], cell: u32) -> Resolved {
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
    /// Open, showing `adjacent` on a minefield and its digit on a quilt,
    /// opened by `hands[hand]`.
    Open {
        adjacent: u8,
        hand: usize,
    },
    /// The mine `hands[hand]` hit, or the blank they filled.
    Crater {
        hand: usize,
    },
    /// A digit a quilt shows from the start.
    Given(Digit),
    /// No cell at all: a gap between a quilt's patches.
    Hole,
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
    /// Opens that were not a crater, a flood counting as one.
    pub good: u32,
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
    Quilt {
        /// The wrong digits tried on each cell, oldest first.
        misses: HashMap<u32, Vec<Miss>>,
    },
}

/// A wrong digit on a quilt, tried by `hands[hand]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miss {
    pub digit: Digit,
    pub hand: usize,
}

/// A board as every session draws it: what is open and who opened it, the
/// marks, the hands in joining order and the last opens. Built from the
/// rows and a mural's clues, never holding the mine map, the picture or a
/// digit nobody has placed.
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
        misses: &[FieldMiss],
    ) -> Result<Self> {
        let hand_of: HashMap<Option<Uuid>, usize> = hands
            .iter()
            .enumerate()
            .map(|(index, hand)| (hand.user_id, index))
            .collect();
        let hand_at = |user_id: Option<Uuid>| match hand_of.get(&user_id) {
            Some(hand) => Ok(*hand),
            None => bail!("field board {} holds a cell with no hand", board.number),
        };
        let mut view_cells: Vec<CellView> = match &spec.answer {
            Answer::Minefield(_) | Answer::Mural(_) => {
                vec![CellView::Hidden; spec.size.area() as usize]
            }
            Answer::Quilt(quilt) => (0..spec.size.area())
                .map(|cell| match quilt.stitch(cell) {
                    Stitch::Hole => CellView::Hole,
                    Stitch::Given(digit) => CellView::Given(digit),
                    Stitch::Blank(_) => CellView::Hidden,
                })
                .collect(),
        };
        for cell in cells {
            let index = usize::try_from(cell.cell)?;
            let Some(slot) = view_cells.get_mut(index) else {
                bail!(
                    "field board {} holds cell {index} off its edge",
                    board.number
                );
            };
            let hand = hand_at(cell.user_id)?;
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
                Answer::Quilt(_) => {
                    let mut by_cell: HashMap<u32, Vec<Miss>> = HashMap::new();
                    for miss in misses {
                        let digit = u8::try_from(miss.digit).ok().and_then(Digit::new);
                        let Some(digit) = digit else {
                            bail!("field board {} holds a digit that is none", board.number);
                        };
                        by_cell
                            .entry(u32::try_from(miss.cell)?)
                            .or_default()
                            .push(Miss {
                                digit,
                                hand: hand_at(miss.user_id)?,
                            });
                    }
                    GameView::Quilt { misses: by_cell }
                }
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
                        good: u32::try_from(hand.good)?,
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
            GameView::Quilt { .. } => FieldGame::Quilt,
        }
    }

    /// The cell as this board's lines and chat name it.
    pub fn cell_name(&self, cell: u32) -> String {
        match self.game {
            GameView::Minefield { .. } => self.size.name(cell),
            GameView::Mural { .. } => Place::of(self.size, cell).name(),
            GameView::Quilt { .. } => quilt::name(self.size, cell),
        }
    }

    /// A mural panel's finished lines. `None` on the other games.
    pub fn done_lines(&self, panel: usize) -> Option<DoneLines> {
        match &self.game {
            GameView::Minefield { .. } | GameView::Quilt { .. } => None,
            GameView::Mural { clues, .. } => Some(DoneLines::read(&clues[panel], |row, col| {
                let cell = Place { panel, row, col }.cell(self.size);
                matches!(self.cell(cell), CellView::Open { .. })
            })),
        }
    }

    /// Whether the board already shows that a hidden `cell` is blank:
    /// only ever a mural's finished lines.
    pub fn shows_blank(&self, cell: u32) -> bool {
        let place = Place::of(self.size, cell);
        self.done_lines(place.panel)
            .is_some_and(|done| done.cross(place.row, place.col))
    }

    /// The digit a quilt's `cell` shows, given or placed.
    pub fn digit(&self, cell: u32) -> Option<Digit> {
        match self.cell(cell) {
            CellView::Given(digit) => Some(digit),
            CellView::Open { adjacent, .. } => Digit::new(adjacent),
            CellView::Hidden | CellView::Crater { .. } | CellView::Hole => None,
        }
    }

    /// The wrong digits tried on a quilt's `cell`.
    pub fn misses(&self, cell: u32) -> &[Miss] {
        match &self.game {
            GameView::Minefield { .. } | GameView::Mural { .. } => &[],
            GameView::Quilt { misses } => misses.get(&cell).map_or(&[], Vec::as_slice),
        }
    }

    /// The first cell from `from` on, stepping by (`rows`, `cols`), that is
    /// on the board and not a hole; `from` when there is none.
    pub fn step(&self, from: u32, rows: i32, cols: i32) -> u32 {
        let (row, col) = self.size.row_col(from);
        let within = |at: i32, len: u16| at.clamp(0, i32::from(len) - 1);
        let mut row = within(i32::from(row) + rows, self.size.rows);
        let mut col = within(i32::from(col) + cols, self.size.cols);
        loop {
            let cell = self.size.cell(row as u16, col as u16);
            if self.cell(cell) != CellView::Hole {
                return cell;
            }
            row += rows.signum();
            col += cols.signum();
            let on_board = (0..i32::from(self.size.rows)).contains(&row)
                && (0..i32::from(self.size.cols)).contains(&col);
            if !on_board || (rows, cols) == (0, 0) {
                return from;
            }
        }
    }

    /// How many cells a capital movement key steps: a panel's side on a
    /// mural, half the way to the next patch on a quilt, one on a minefield.
    pub fn stride(&self) -> i32 {
        match self.game {
            GameView::Minefield { .. } => 1,
            GameView::Mural { .. } => i32::from(PANEL_SIDE),
            GameView::Quilt { .. } => i32::from(quilt::PATCH_INSET),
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

/// What the house is on: a board, or the vote on the next one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Until the first read lands.
    #[default]
    Unread,
    Board(Box<BoardView>),
    Vote(VoteView),
}

/// The field as every session reads it: its stage, and what each account
/// did on its latest day, which a session holds against its own clock, so
/// a snapshot read before midnight is still right after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldSnapshot {
    pub stage: Stage,
    days: HashMap<Uuid, (NaiveDate, FieldDayUse)>,
}

impl FieldSnapshot {
    /// `days` in day order per account, as `FieldMove::days_since` reads
    /// them: the last row of each account is its latest day.
    pub fn new(stage: Stage, days: Vec<FieldUserDay>) -> Self {
        Self {
            stage,
            days: days
                .into_iter()
                .map(|day| (day.user_id, (day.day, day.used)))
                .collect(),
        }
    }

    /// The standing board, if one stands.
    pub fn board(&self) -> Option<&BoardView> {
        match &self.stage {
            Stage::Board(board) => Some(board),
            Stage::Unread | Stage::Vote(_) => None,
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
