//! A mural's picture: the hidden drawing behind one of the house's shared
//! boards (`late-ssh/src/app/field`). It is cut into square panels, each a
//! nonogram of its own, and a picture is only fit to play when line logic
//! alone finishes every one of them. Pure: the tool that prepares pictures
//! (`bin/murals.rs`) and the board that plays them share it.

use anyhow::{Result, bail};

use crate::nonogram::{Cell, derive_clues, line_logic};

/// Cells along a panel's side. A picture is a whole number of panels both
/// ways (the `mural_pictures` table holds it to that).
pub const PANEL_SIDE: u16 = 15;

/// A picture, cell by cell from its top left corner, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    rows: u16,
    cols: u16,
    cells: Vec<bool>,
}

/// One panel's clues: a run list per row and per column of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelClues {
    pub rows: Vec<Vec<u8>>,
    pub cols: Vec<Vec<u8>>,
}

impl Picture {
    /// A picture from its cells written as `1` (filled) and `0`, the way
    /// `mural_pictures.cells` holds them.
    pub fn parse(rows: u16, cols: u16, cells: &str) -> Result<Self> {
        if rows == 0
            || cols == 0
            || !rows.is_multiple_of(PANEL_SIDE)
            || !cols.is_multiple_of(PANEL_SIDE)
        {
            bail!("a {cols} by {rows} picture is not a whole number of panels");
        }
        let cells = cells
            .chars()
            .map(|cell| match cell {
                '1' => Ok(true),
                '0' => Ok(false),
                other => bail!("a picture cell is 1 or 0, not {other:?}"),
            })
            .collect::<Result<Vec<bool>>>()?;
        if cells.len() != usize::from(rows) * usize::from(cols) {
            bail!(
                "a {cols} by {rows} picture does not have {} cells",
                cells.len()
            );
        }
        if !cells.contains(&true) {
            bail!("a picture with nothing filled has nothing to play");
        }
        Ok(Self { rows, cols, cells })
    }

    /// The cells as [`Self::parse`] reads them.
    pub fn to_cells(&self) -> String {
        self.cells
            .iter()
            .map(|filled| if *filled { '1' } else { '0' })
            .collect()
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn filled(&self, row: u16, col: u16) -> bool {
        self.cells[self.index(row, col)]
    }

    /// How many cells are filled: what it takes to finish the picture.
    pub fn fills(&self) -> u32 {
        self.cells.iter().filter(|filled| **filled).count() as u32
    }

    /// How many panels it is cut into, numbered from the top left, row by
    /// row.
    pub fn panels(&self) -> usize {
        usize::from(self.rows / PANEL_SIDE) * usize::from(self.cols / PANEL_SIDE)
    }

    pub fn panel_clues(&self, panel: usize) -> PanelClues {
        let (rows, cols) = derive_clues(&self.panel_cells(panel));
        PanelClues { rows, cols }
    }

    /// The panel's cells line logic cannot settle, as picture rows and
    /// columns. Empty on a panel that can be finished without a guess.
    pub fn stuck_cells(&self, panel: usize) -> Vec<(u16, u16)> {
        let clues = self.panel_clues(panel);
        let grid = line_logic(&clues.rows, &clues.cols)
            .expect("clues read off a picture have the picture as an answer");
        let (top, left) = self.panel_corner(panel);
        grid.iter()
            .enumerate()
            .flat_map(|(row, line)| {
                line.iter()
                    .enumerate()
                    .filter(|(_, cell)| **cell == Cell::Unknown)
                    .map(move |(col, _)| (top + row as u16, left + col as u16))
            })
            .collect()
    }

    /// Flip as few cells as it can so no panel takes a guess, and say how
    /// many that was. Each step flips the cell, among the stuck ones and
    /// their neighbours, that leaves the fewest stuck; only a cell on the
    /// drawing's edge is tried, so an outline shifts by a cell and no speck
    /// or hole appears. `None` when a panel will not come right that way:
    /// the drawing needs a simpler shape there.
    pub fn make_solvable(&mut self) -> Option<u32> {
        let mut flips = 0;
        for panel in 0..self.panels() {
            let mut stuck = self.stuck_cells(panel);
            while !stuck.is_empty() {
                let mut best: Option<((u16, u16), Vec<(u16, u16)>)> = None;
                for (row, col) in self.edge_cells_by(panel, &stuck) {
                    self.flip(row, col);
                    let left = self.stuck_cells(panel);
                    self.flip(row, col);
                    if best
                        .as_ref()
                        .is_none_or(|(_, best)| left.len() < best.len())
                    {
                        best = Some(((row, col), left));
                    }
                }
                let ((row, col), left) = best?;
                if left.len() >= stuck.len() {
                    return None;
                }
                self.flip(row, col);
                flips += 1;
                stuck = left;
            }
        }
        Some(flips)
    }

    /// The picture in half blocks, two rows to a line, for a terminal.
    pub fn preview(&self) -> String {
        let mut text = String::new();
        for row in (0..self.rows).step_by(2) {
            for col in 0..self.cols {
                let below = row + 1 < self.rows && self.filled(row + 1, col);
                text.push(match (self.filled(row, col), below) {
                    (true, true) => '\u{2588}',
                    (true, false) => '\u{2580}',
                    (false, true) => '\u{2584}',
                    (false, false) => ' ',
                });
            }
            text.push('\n');
        }
        text
    }

    fn index(&self, row: u16, col: u16) -> usize {
        usize::from(row) * usize::from(self.cols) + usize::from(col)
    }

    fn flip(&mut self, row: u16, col: u16) {
        let index = self.index(row, col);
        self.cells[index] = !self.cells[index];
    }

    /// The picture row and column of a panel's top left cell.
    fn panel_corner(&self, panel: usize) -> (u16, u16) {
        let across = usize::from(self.cols / PANEL_SIDE);
        (
            (panel / across) as u16 * PANEL_SIDE,
            (panel % across) as u16 * PANEL_SIDE,
        )
    }

    fn panel_cells(&self, panel: usize) -> Vec<Vec<u8>> {
        let (top, left) = self.panel_corner(panel);
        (top..top + PANEL_SIDE)
            .map(|row| {
                (left..left + PANEL_SIDE)
                    .map(|col| u8::from(self.filled(row, col)))
                    .collect()
            })
            .collect()
    }

    /// The stuck cells of a panel and the cells beside them, those on the
    /// drawing's edge: at least one neighbour in the panel is the other
    /// colour.
    fn edge_cells_by(&self, panel: usize, stuck: &[(u16, u16)]) -> Vec<(u16, u16)> {
        let (top, left) = self.panel_corner(panel);
        let around = |row: u16, col: u16| {
            [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().filter_map(
                move |(down, right): (i16, i16)| {
                    let row = row.checked_add_signed(down)?;
                    let col = col.checked_add_signed(right)?;
                    let inside = (top..top + PANEL_SIDE).contains(&row)
                        && (left..left + PANEL_SIDE).contains(&col);
                    inside.then_some((row, col))
                },
            )
        };
        let mut cells: Vec<(u16, u16)> = stuck
            .iter()
            .flat_map(|&(row, col)| std::iter::once((row, col)).chain(around(row, col)))
            .filter(|&(row, col)| {
                around(row, col).any(|(r, c)| self.filled(r, c) != self.filled(row, col))
            })
            .collect();
        cells.sort_unstable();
        cells.dedup();
        cells
    }
}

#[cfg(test)]
#[path = "mural_test.rs"]
mod mural_test;
