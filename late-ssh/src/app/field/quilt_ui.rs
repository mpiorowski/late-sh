//! The Quilt on the Arcade page: as much of the joined sudokus as the page
//! has room for, scrolled to keep the cursor in the middle, and beside it
//! the whole quilt in small with the hands under it. `ui.rs` draws the
//! frame around it, the status row and the banners, shared with the other
//! games.

use late_core::models::field::FieldMarkKind;
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use super::board::{BoardView, CellView, Size};
use super::quilt::{self, BOX_SIDE, PATCH_SIDE, patch_letter};
use super::state::Hit;
use super::ui::{CRATER, FieldView, SIDE_COLS, SIDE_GAP, scroll, side_lines};
use crate::app::arcade::ui::centered_rect;
use crate::app::common::theme;

/// A box with the guide on its left and on its top: three digits with a
/// blank around each, three rows.
const BOX_COLS: u16 = 8;
const BOX_ROWS: u16 = 4;
/// Columns a box takes on the small quilt.
const MAP_BOX_COLS: u16 = 2;
/// Two patches across: the least the board keeps beside the small quilt.
const BOARD_MIN_COLS: u16 = 6 * BOX_COLS + 1;
/// The fewest rows worth giving the hands under the small quilt.
const HANDS_MIN_ROWS: u16 = 6;

/// Where the quilt was last drawn, so a click finds its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuiltGrid {
    pub size: Size,
    pub board: Rect,
    /// The first column and line of the whole drawing on screen.
    pub from: (u16, u16),
    pub map: Option<Rect>,
}

/// How many columns and lines the whole board is drawn in.
pub(super) fn extent(size: Size) -> (u16, u16) {
    (
        size.cols / BOX_SIDE * BOX_COLS + 1,
        size.rows / BOX_SIDE * BOX_ROWS + 1,
    )
}

/// Where a cell's digit is on the whole drawing.
fn digit_at(size: Size, cell: u32) -> (u16, u16) {
    let (row, col) = size.row_col(cell);
    (
        col / BOX_SIDE * BOX_COLS + 2 * (col % BOX_SIDE) + 2,
        row / BOX_SIDE * BOX_ROWS + row % BOX_SIDE + 1,
    )
}

impl QuiltGrid {
    pub(super) fn hit(self, x: u16, y: u16) -> Option<Hit> {
        let at = Position { x, y };
        let (size, row, col) = (self.size, y, x);
        if self.board.contains(at) {
            let col = col - self.board.x + self.from.0;
            let row = row - self.board.y + self.from.1;
            // The guides are not cells.
            let in_col = (col % BOX_COLS).checked_sub(1)?;
            let in_row = (row % BOX_ROWS).checked_sub(1)?;
            return Some(Hit::Cell(size.cell(
                row / BOX_ROWS * BOX_SIDE + in_row,
                col / BOX_COLS * BOX_SIDE + (in_col / 2).min(BOX_SIDE - 1),
            )));
        }
        let map = self.map.filter(|map| map.contains(at))?;
        Some(Hit::Map(size.cell(
            (y - map.y) * BOX_SIDE + 1,
            (x - map.x) / MAP_BOX_COLS * BOX_SIDE + 1,
        )))
    }
}

/// Draw the quilt in `area` and say where it landed.
pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    view: &FieldView<'_>,
    board: &BoardView,
) -> QuiltGrid {
    let size = board.size;
    let cursor = view.state.cursor();
    let (whole_w, whole_h) = extent(size);
    let (map_w, map_h) = (
        size.cols / BOX_SIDE * MAP_BOX_COLS + 2,
        size.rows / BOX_SIDE + 2,
    );
    let side_w = map_w.max(SIDE_COLS);
    let with_side =
        area.height >= map_h && area.width >= BOARD_MIN_COLS.min(whole_w) + SIDE_GAP + side_w;
    let beside = match with_side {
        true => SIDE_GAP + side_w,
        false => 0,
    };
    let board_w = whole_w.min(area.width - beside);
    let block = centered_rect(
        area,
        board_w + beside,
        match with_side {
            true => whole_h.max(map_h + HANDS_MIN_ROWS).min(area.height),
            false => whole_h.min(area.height),
        },
    );
    let board_rect = Rect {
        width: board_w,
        height: block.height.min(whole_h),
        ..block
    };
    let (cursor_x, cursor_y) = digit_at(size, cursor);
    let from = (
        scroll(cursor_x, whole_w, board_rect.width),
        scroll(cursor_y, whole_h, board_rect.height),
    );
    let window = Rect {
        x: from.0,
        y: from.1,
        width: board_rect.width,
        height: board_rect.height,
    };
    frame.render_widget(
        Paragraph::new(board_lines(board, cursor, window)),
        board_rect,
    );

    let map = with_side.then(|| {
        let outer = Rect {
            x: block.x + board_w + SIDE_GAP,
            y: block.y,
            width: map_w,
            height: map_h,
        };
        let border = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::BORDER_DIM()));
        let inner = border.inner(outer);
        frame.render_widget(border, outer);
        frame.render_widget(Paragraph::new(map_lines(board, cursor)), inner);
        if block.height > map_h + HANDS_MIN_ROWS {
            let under = Rect {
                x: outer.x,
                y: outer.y + map_h + 1,
                width: SIDE_COLS,
                height: block.height - map_h - 1,
            };
            let me = board.hand_of(view.state.user_id());
            frame.render_widget(
                Paragraph::new(side_lines(board, me, under.height, view.now)),
                under,
            );
        }
        inner
    });

    QuiltGrid {
        size,
        board: board_rect,
        from,
        map,
    }
}

/// What the board looks like with the cursor where it is.
struct Look<'a> {
    board: &'a BoardView,
    cursor: u32,
    /// Every patch, in boxes, and whether the cursor is in it.
    patches: Vec<((u16, u16), bool)>,
    /// The cells the cursor's digit has to differ from.
    peers: Vec<u32>,
}

/// The `window` of the whole drawing, a line a row.
pub(super) fn board_lines(board: &BoardView, cursor: u32, window: Rect) -> Vec<Line<'static>> {
    let here: Vec<usize> = quilt::patches_of(board.size, cursor)
        .map(|(patch, _)| patch)
        .collect();
    let look = Look {
        board,
        cursor,
        patches: quilt::patches(board.size)
            .into_iter()
            .enumerate()
            .map(|(patch, (top, left))| ((top / BOX_SIDE, left / BOX_SIDE), here.contains(&patch)))
            .collect(),
        peers: quilt::peers(board.size, cursor),
    };
    (window.y..window.bottom())
        .map(|y| {
            let mut spans: Vec<Span<'static>> = Vec::new();
            for x in window.x..window.right() {
                let (glyph, style) = look.at(x, y);
                match spans.last_mut() {
                    Some(last) if last.style == style => last.content.to_mut().push(glyph),
                    Some(_) | None => spans.push(Span::styled(glyph.to_string(), style)),
                }
            }
            Line::from(spans)
        })
        .collect()
}

/// How strongly a stretch of guide is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Guide {
    /// Between two boxes of a patch.
    Inner,
    /// The edge of a patch.
    Edge,
    /// The edge of the patch the cursor is in.
    Here,
}

impl Look<'_> {
    /// The character at (`x`, `y`) of the whole drawing.
    fn at(&self, x: u16, y: u16) -> (char, Style) {
        let (box_col, in_col) = (x / BOX_COLS, x % BOX_COLS);
        let (box_row, in_row) = (y / BOX_ROWS, y % BOX_ROWS);
        match (in_col, in_row) {
            (0, 0) => {
                let up = box_row
                    .checked_sub(1)
                    .and_then(|row| self.upright(box_col, row));
                let left = box_col
                    .checked_sub(1)
                    .and_then(|col| self.level(col, box_row));
                let arms = [
                    up,
                    self.level(box_col, box_row),
                    self.upright(box_col, box_row),
                    left,
                ];
                match arms.iter().flatten().max() {
                    None => (' ', Style::default()),
                    Some(guide) => (corner(arms.map(|arm| arm.is_some())), guide_style(*guide)),
                }
            }
            (0, _) => match self.upright(box_col, box_row) {
                None => (' ', Style::default()),
                Some(guide) => ('\u{2502}', guide_style(guide)),
            },
            (_, 0) => match self.level(box_col, box_row) {
                None => (' ', Style::default()),
                Some(guide) => ('\u{2500}', guide_style(guide)),
            },
            (_, _) => self.in_box(
                box_row * BOX_SIDE + in_row - 1,
                box_col * BOX_SIDE,
                in_col - 1,
            ),
        }
    }

    fn has_box(&self, col: Option<u16>, row: Option<u16>) -> bool {
        let (Some(col), Some(row)) = (col, row) else {
            return false;
        };
        let size = self.board.size;
        let (row, col) = (row * BOX_SIDE, col * BOX_SIDE);
        row < size.rows && col < size.cols && self.board.cell(size.cell(row, col)) != CellView::Hole
    }

    /// The guide on the left of the box at (`col`, `row`), in boxes.
    fn upright(&self, col: u16, row: u16) -> Option<Guide> {
        let any = self.has_box(Some(col), Some(row)) || self.has_box(col.checked_sub(1), Some(row));
        any.then(|| {
            self.strongest(|top, left| {
                (top..top + BOX_SIDE).contains(&row) && (col == left || col == left + BOX_SIDE)
            })
        })
    }

    /// The guide on top of the box at (`col`, `row`), in boxes.
    fn level(&self, col: u16, row: u16) -> Option<Guide> {
        let any = self.has_box(Some(col), Some(row)) || self.has_box(Some(col), row.checked_sub(1));
        any.then(|| {
            self.strongest(|top, left| {
                (left..left + BOX_SIDE).contains(&col) && (row == top || row == top + BOX_SIDE)
            })
        })
    }

    /// The strongest guide among the patches this stretch is an edge of. A
    /// patch is as many boxes a side as a box is cells.
    fn strongest(&self, is_edge: impl Fn(u16, u16) -> bool) -> Guide {
        const { assert!(PATCH_SIDE == BOX_SIDE * BOX_SIDE) };
        self.patches
            .iter()
            .filter(|((top, left), _)| is_edge(*top, *left))
            .map(|(_, here)| match here {
                true => Guide::Here,
                false => Guide::Edge,
            })
            .max()
            .unwrap_or(Guide::Inner)
    }

    /// Inside a box, `across` columns in on cell row `row`: the digits are
    /// on the odd ones and the blanks between belong to both neighbours.
    fn in_box(&self, row: u16, first_col: u16, across: u16) -> (char, Style) {
        let size = self.board.size;
        let cell = |nth: u16| size.cell(row, first_col + nth);
        if self.board.cell(cell(0)) == CellView::Hole {
            return (' ', Style::default());
        }
        if across % 2 == 1 {
            let cell = cell(across / 2);
            let (glyph, style) = self.digit(cell);
            return (glyph, self.ground(cell, style));
        }
        let beside = [
            (across / 2).checked_sub(1).map(cell),
            (across / 2 < BOX_SIDE).then(|| cell(across / 2)),
        ];
        let on_cursor = beside.contains(&Some(self.cursor));
        let all_peers = beside
            .iter()
            .flatten()
            .all(|cell| *cell == self.cursor || self.peers.contains(cell));
        let style = match (on_cursor, all_peers) {
            (true, _) => cursor_style(),
            (false, true) => Style::default().bg(theme::BG_HIGHLIGHT()),
            (false, false) => Style::default(),
        };
        (' ', style)
    }

    /// The cursor's cell stands out, and the cells that share a row, a
    /// column or a box with it are on a lighter ground.
    fn ground(&self, cell: u32, style: Style) -> Style {
        match (cell == self.cursor, self.peers.contains(&cell)) {
            (true, _) => cursor_style(),
            (false, true) => style.bg(theme::BG_HIGHLIGHT()),
            (false, false) => style,
        }
    }

    fn digit(&self, cell: u32) -> (char, Style) {
        let same = self.board.digit(self.cursor);
        let shown = |digit: quilt::Digit, style: Style| {
            let style = match same == Some(digit) {
                true => Style::default()
                    .fg(theme::SUCCESS())
                    .add_modifier(Modifier::BOLD),
                false => style,
            };
            ((b'0' + digit.get()) as char, style)
        };
        match (self.board.cell(cell), self.board.digit(cell)) {
            (CellView::Given(_), Some(digit)) => {
                shown(digit, Style::default().fg(theme::TEXT_MUTED()))
            }
            (CellView::Open { .. }, Some(digit)) => {
                shown(digit, Style::default().fg(theme::AMBER_GLOW()))
            }
            (CellView::Hidden, _) => match self.board.mark(cell).map(|mark| mark.kind) {
                Some(FieldMarkKind::Question | FieldMarkKind::Flag) => {
                    ('?', Style::default().fg(theme::AMBER()))
                }
                // Somebody was wrong here, and the line under the board says
                // with what.
                None if !self.board.misses(cell).is_empty() => {
                    ('\u{2715}', Style::default().fg(CRATER))
                }
                None => ('\u{b7}', Style::default().fg(theme::TEXT_FAINT())),
            },
            (CellView::Given(_) | CellView::Open { .. }, None)
            | (CellView::Crater { .. } | CellView::Hole, _) => (' ', Style::default()),
        }
    }
}

fn cursor_style() -> Style {
    theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD)
}

fn guide_style(guide: Guide) -> Style {
    match guide {
        Guide::Inner => Style::default().fg(theme::BORDER_DIM()),
        Guide::Edge => Style::default().fg(theme::TEXT_DIM()),
        Guide::Here => Style::default().fg(theme::AMBER()),
    }
}

/// The corner with these arms: up, right, down, left. Two boxes that meet
/// only at a corner, or any two sides of one, are the fewest there are.
fn corner(arms: [bool; 4]) -> char {
    match arms {
        [true, true, true, true] => '\u{253c}',
        [true, true, true, false] => '\u{251c}',
        [true, true, false, true] => '\u{2534}',
        [true, false, true, true] => '\u{2524}',
        [false, true, true, true] => '\u{252c}',
        [true, true, false, false] => '\u{2514}',
        [true, false, false, true] => '\u{2518}',
        [false, true, true, false] => '\u{250c}',
        [false, false, true, true] => '\u{2510}',
        [true, false, true, false] | [true, false, false, false] | [false, false, true, false] => {
            '\u{2502}'
        }
        [false, true, false, true] | [false, true, false, false] | [false, false, false, true] => {
            '\u{2500}'
        }
        [false, false, false, false] => ' ',
    }
}

/// The whole quilt in small: a box a patch of shade, brighter the more of
/// its digits are placed, each patch's letter in its middle box and the
/// cursor's patch on a lighter ground.
pub(super) fn map_lines(board: &BoardView, cursor: u32) -> Vec<Line<'static>> {
    let size = board.size;
    let here: Vec<usize> = quilt::patches_of(size, cursor)
        .map(|(patch, _)| patch)
        .collect();
    (0..size.rows / BOX_SIDE)
        .map(|box_row| {
            let spans: Vec<Span<'static>> = (0..size.cols / BOX_SIDE)
                .map(|box_col| {
                    let (top, left) = (box_row * BOX_SIDE, box_col * BOX_SIDE);
                    let patches: Vec<(usize, (u16, u16))> =
                        quilt::patches_of(size, size.cell(top, left)).collect();
                    if patches.is_empty() {
                        return Span::raw("  ");
                    }
                    let ground = match patches.iter().any(|(patch, _)| here.contains(patch)) {
                        true => Style::default().bg(theme::BG_SELECTION()),
                        false => Style::default(),
                    };
                    let letter = patches.iter().find(|(_, (patch_top, patch_left))| {
                        (top, left) == (patch_top + BOX_SIDE, patch_left + BOX_SIDE)
                    });
                    if let Some((patch, _)) = letter {
                        let ink = match here.contains(patch) {
                            true => theme::AMBER(),
                            false => theme::TEXT(),
                        };
                        return Span::styled(
                            format!(" {}", patch_letter(*patch)),
                            ground.fg(ink).add_modifier(Modifier::BOLD),
                        );
                    }
                    let (mut placed, mut blanks) = (0, 0);
                    for row in top..top + BOX_SIDE {
                        for col in left..left + BOX_SIDE {
                            match board.cell(size.cell(row, col)) {
                                CellView::Open { .. } => {
                                    placed += 1;
                                    blanks += 1;
                                }
                                CellView::Hidden => blanks += 1,
                                CellView::Given(_) | CellView::Crater { .. } | CellView::Hole => {}
                            }
                        }
                    }
                    let (shade, ink) = match (placed, blanks) {
                        (placed, blanks) if placed == blanks => ("\u{2588}", theme::AMBER_GLOW()),
                        (0, _) => ("\u{2591}", theme::TEXT_FAINT()),
                        (placed, blanks) if placed * 2 < blanks => ("\u{2592}", theme::AMBER_DIM()),
                        (_, _) => ("\u{2593}", theme::AMBER_DIM()),
                    };
                    Span::styled(shade.repeat(usize::from(MAP_BOX_COLS)), ground.fg(ink))
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}
