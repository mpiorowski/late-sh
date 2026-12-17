//! The Mural's rules: a picture cut into panels, each a nonogram of its
//! own with its clues down its side and across its top. Pure. The picture
//! itself stays with the service; everything here works from the clues and
//! the cells already filled, which is all a player has.

use late_core::mural::{PANEL_SIDE, PanelClues};

use super::board::Size;

/// Where a cell is on a mural: its panel, counted from the top left row by
/// row, and its row and column inside the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub panel: usize,
    pub row: u16,
    pub col: u16,
}

impl Place {
    pub fn of(size: Size, cell: u32) -> Self {
        let (row, col) = size.row_col(cell);
        let across = usize::from(size.cols / PANEL_SIDE);
        Self {
            panel: usize::from(row / PANEL_SIDE) * across + usize::from(col / PANEL_SIDE),
            row: row % PANEL_SIDE,
            col: col % PANEL_SIDE,
        }
    }

    pub fn cell(self, size: Size) -> u32 {
        let across = usize::from(size.cols / PANEL_SIDE);
        size.cell(
            (self.panel / across) as u16 * PANEL_SIDE + self.row,
            (self.panel % across) as u16 * PANEL_SIDE + self.col,
        )
    }

    /// The cell as the board's lines and chat name it: its panel's letter,
    /// then its row and column inside it from one, `F 3,12`.
    pub fn name(self) -> String {
        format!(
            "{} {},{}",
            panel_letter(self.panel),
            self.row + 1,
            self.col + 1
        )
    }
}

/// A panel's letter, `A` for the top left one. The pool holds no picture
/// with more panels than letters (migration 309).
pub fn panel_letter(panel: usize) -> char {
    (b'A' + panel as u8) as char
}

/// How many cells a clue fills.
fn fills(clue: &[u8]) -> u32 {
    clue.iter().map(|run| u32::from(*run)).sum()
}

/// Which lines of a panel have every cell their clue fills. A fill only
/// ever lands where the picture has one, so a line with enough of them is
/// finished and the rest of it is blank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoneLines {
    pub rows: Vec<bool>,
    pub cols: Vec<bool>,
}

impl DoneLines {
    /// `filled` says whether the panel's cell at (row, column) is filled.
    pub fn read(clues: &PanelClues, filled: impl Fn(u16, u16) -> bool) -> Self {
        let side = 0..PANEL_SIDE;
        let count = |cells: &mut dyn Iterator<Item = bool>| cells.filter(|fill| *fill).count();
        Self {
            rows: side
                .clone()
                .zip(&clues.rows)
                .map(|(row, clue)| {
                    count(&mut side.clone().map(|col| filled(row, col))) as u32 == fills(clue)
                })
                .collect(),
            cols: side
                .clone()
                .zip(&clues.cols)
                .map(|(col, clue)| {
                    count(&mut side.clone().map(|row| filled(row, col))) as u32 == fills(clue)
                })
                .collect(),
        }
    }

    /// Whether the cell at (`row`, `col`) lies on a finished line: if it is
    /// not filled already, nothing goes there.
    pub fn cross(&self, row: u16, col: u16) -> bool {
        self.rows[usize::from(row)] || self.cols[usize::from(col)]
    }
}
