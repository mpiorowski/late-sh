//! The Mural on the Arcade page: the panel under the cursor as a nonogram
//! with its clues, and beside it the whole picture in small with the hands
//! under it, as far as the page has the room. `ui.rs` draws the frame
//! around it, the status row and the banners, shared with the other games.

use late_core::models::field::FieldMarkKind;
use late_core::mural::{PANEL_SIDE, PanelClues};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use super::board::{BoardView, CellView, Size};
use super::mural::{DoneLines, Place, panel_letter};
use super::state::Hit;
use super::ui::{CRATER, FieldView, SIDE_COLS, SIDE_GAP, scroll, side_lines};
use crate::app::arcade::ui::centered_rect;
use crate::app::common::theme;

/// Columns a cell of the panel takes, and how many of them lie between two
/// of the guides a nonogram is counted by.
const CELL_COLS: u16 = 3;
const GUIDE_EVERY: u16 = 5;
/// The panel's cells and the guides between them.
const CELLS_WIDE: u16 = PANEL_SIDE * CELL_COLS + (PANEL_SIDE - 1) / GUIDE_EVERY;
/// Columns a row's clue takes a run.
const CLUE_COLS: usize = 3;
/// The fewest rows worth giving the hands under the picture.
const HANDS_MIN_ROWS: u16 = 6;

/// Where the mural was last drawn, so a click finds its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MuralGrid {
    pub size: Size,
    pub panel: usize,
    /// The panel's cells on screen, and the first of its rows there.
    pub cells: Rect,
    pub first_row: u16,
    pub map: Option<Map>,
}

/// The whole picture in small: the rect its characters fill and how many
/// cells each one holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Map {
    pub area: Rect,
    pub zoom: Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    /// Half blocks: a cell a column, two rows to a line.
    Half,
    /// Braille: two columns and four rows a character.
    Braille,
}

impl Zoom {
    /// Cells a character holds, across and down.
    const fn cells(self) -> (u16, u16) {
        match self {
            Self::Half => (1, 2),
            Self::Braille => (2, 4),
        }
    }

    /// Characters a picture takes, across and down.
    fn extent(self, size: Size) -> (u16, u16) {
        let (across, down) = self.cells();
        (size.cols.div_ceil(across), size.rows.div_ceil(down))
    }
}

impl MuralGrid {
    pub(super) fn hit(self, x: u16, y: u16) -> Option<Hit> {
        let at = ratatui::layout::Position { x, y };
        if self.cells.contains(at) {
            let col = (0..PANEL_SIDE).find(|col| {
                let from = self.cells.x + cell_offset(*col);
                (from..from + CELL_COLS).contains(&x)
            })?;
            let row = self.first_row + (y - self.cells.y);
            let place = Place {
                panel: self.panel,
                row,
                col,
            };
            return Some(Hit::Cell(place.cell(self.size)));
        }
        let map = self.map.filter(|map| map.area.contains(at))?;
        let (across, down) = map.zoom.cells();
        let row = ((y - map.area.y) * down).min(self.size.rows - 1);
        let col = ((x - map.area.x) * across).min(self.size.cols - 1);
        Some(Hit::Map(self.size.cell(row, col)))
    }
}

/// Columns from the panel's first cell to cell `col`, guides included.
const fn cell_offset(col: u16) -> u16 {
    col * CELL_COLS + col / GUIDE_EVERY
}

/// Whether a guide runs after line `index` of a panel.
fn is_guide(index: u16) -> bool {
    (index + 1).is_multiple_of(GUIDE_EVERY) && index + 1 < PANEL_SIDE
}

/// Draw the mural in `area` and say where it landed.
pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    view: &FieldView<'_>,
    board: &BoardView,
    clues: &[PanelClues],
) -> MuralGrid {
    let cursor = view.state.cursor();
    let place = Place::of(board.size, cursor);
    // The widest clues of any panel, so the cells stay where they are as
    // the cursor walks from panel to panel.
    let longest = |lines: fn(&PanelClues) -> &Vec<Vec<u8>>| {
        clues
            .iter()
            .flat_map(lines)
            .map(Vec::len)
            .max()
            .unwrap_or(0)
    };
    let gutter = longest(|panel| &panel.rows) * CLUE_COLS;
    let header = longest(|panel| &panel.cols);
    let panel_w = gutter as u16 + CELLS_WIDE + 2;
    // The panel's name, its column clues, and the two rules.
    let around = header as u16 + 3;
    let panel_h = around + PANEL_SIDE;

    let map = [Zoom::Half, Zoom::Braille].into_iter().find_map(|zoom| {
        let (across, down) = zoom.extent(board.size);
        let (w, h) = (across + 2, down + 2);
        (area.width >= panel_w + SIDE_GAP + w && area.height >= h).then_some((zoom, w, h))
    });
    let (block_w, block_h) = match map {
        None => (panel_w, panel_h),
        Some((_, w, h)) => {
            let hands = match area.height - h > HANDS_MIN_ROWS {
                true => area.height - h,
                false => 0,
            };
            (
                panel_w + SIDE_GAP + w.max(SIDE_COLS),
                panel_h.max(h + hands),
            )
        }
    };
    let block = centered_rect(area, block_w.min(area.width), block_h.min(area.height));

    let shown_rows = block.height.saturating_sub(around).clamp(1, PANEL_SIDE);
    let first_row = scroll(place.row, PANEL_SIDE, shown_rows);
    let lines = panel_lines(
        board,
        &clues[place.panel],
        place,
        (gutter, header),
        first_row..first_row + shown_rows,
    );
    frame.render_widget(
        Paragraph::new(lines),
        Rect {
            width: panel_w.min(block.width),
            ..block
        },
    );

    let map = map.map(|(zoom, w, h)| {
        let outer = Rect {
            x: block.x + panel_w + SIDE_GAP,
            y: block.y,
            width: w,
            height: h,
        };
        let border = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme::BORDER_DIM()));
        let inner = border.inner(outer);
        frame.render_widget(border, outer);
        frame.render_widget(Paragraph::new(map_lines(board, zoom, place.panel)), inner);
        if block.height > h + HANDS_MIN_ROWS {
            let under = Rect {
                x: outer.x,
                y: outer.y + h + 1,
                width: SIDE_COLS,
                height: block.height - h - 1,
            };
            let me = board.hand_of(view.state.user_id());
            frame.render_widget(
                Paragraph::new(side_lines(board, me, under.height, view.now)),
                under,
            );
        }
        Map { area: inner, zoom }
    });

    MuralGrid {
        size: board.size,
        panel: place.panel,
        cells: Rect {
            x: block.x + gutter as u16 + 1,
            y: block.y + around - 1,
            width: CELLS_WIDE,
            height: shown_rows,
        }
        .intersection(area),
        first_row,
        map,
    }
}

/// The panel the cursor is in: its letter and how far along it is, the
/// column clues, then `rows` of its cells between two rules, each with its
/// clue. `(gutter, header)` is the room the clues get, across and down.
pub(super) fn panel_lines(
    board: &BoardView,
    clues: &PanelClues,
    cursor: Place,
    (gutter, header): (usize, usize),
    rows: std::ops::Range<u16>,
) -> Vec<Line<'static>> {
    let dim = Style::default().fg(theme::BORDER_DIM());
    let place = |row, col| Place {
        panel: cursor.panel,
        row,
        col,
    };
    let filled = |row, col| {
        matches!(
            board.cell(place(row, col).cell(board.size)),
            CellView::Open { .. }
        )
    };
    let done = DoneLines::read(clues, filled);
    let total: u32 = clues.rows.iter().flatten().map(|run| u32::from(*run)).sum();
    let open = (0..PANEL_SIDE)
        .flat_map(|row| (0..PANEL_SIDE).map(move |col| (row, col)))
        .filter(|(row, col)| filled(*row, *col))
        .count();

    let mut lines = vec![Line::from(vec![
        Span::raw(" ".repeat(gutter + 1)),
        Span::styled(
            format!("panel {}", panel_letter(cursor.panel)),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            match open as u32 == total {
                true => " done".to_string(),
                false => format!(" {open} of {total}"),
            },
            Style::default().fg(theme::TEXT_DIM()),
        ),
    ])];

    for line in 0..header {
        let mut spans = vec![Span::raw(" ".repeat(gutter + 1))];
        for (col, clue) in (0..PANEL_SIDE).zip(&clues.cols) {
            let text = match (line + clue.len()).checked_sub(header) {
                Some(run) => clue[run].to_string(),
                None => String::new(),
            };
            spans.push(Span::styled(
                format!("{text:>2} "),
                clue_style(col == cursor.col, done.cols[usize::from(col)]),
            ));
            if is_guide(col) {
                spans.push(Span::raw(" "));
            }
        }
        lines.push(Line::from(spans));
    }

    let rule = |left: char, tee: char, right: char| {
        let mut text = " ".repeat(gutter);
        text.push(left);
        for col in 0..PANEL_SIDE {
            text.push_str("\u{2500}\u{2500}\u{2500}");
            if is_guide(col) {
                text.push(tee);
            }
        }
        text.push(right);
        Line::from(Span::styled(text, dim))
    };
    lines.push(rule('\u{250c}', '\u{252c}', '\u{2510}'));
    for row in rows {
        let clue = &clues.rows[usize::from(row)];
        let runs: String = clue.iter().map(|run| format!("{run:>2} ")).collect();
        let mut spans = vec![
            Span::styled(
                format!("{runs:>gutter$}"),
                clue_style(row == cursor.row, done.rows[usize::from(row)]),
            ),
            Span::styled("\u{2502}", dim),
        ];
        // Every fifth row is underlined, as a paper nonogram is ruled. Not
        // a filled cell or the cursor: a line across a solid fill reads as
        // a darker tile.
        let ruled = |style: Style| match is_guide(row) {
            true => style
                .add_modifier(Modifier::UNDERLINED)
                .underline_color(theme::BORDER()),
            false => style,
        };
        for col in 0..PANEL_SIDE {
            let at = place(row, col);
            let (text, style) = cell_look(board, at, done.cross(row, col));
            spans.push(match (at == cursor, filled(row, col)) {
                (true, true) => Span::styled(" \u{2588} ", cursor_style()),
                (true, false) => Span::styled(text, cursor_style()),
                (false, true) => Span::styled(text, style),
                (false, false) => Span::styled(text, ruled(style)),
            });
            if is_guide(col) {
                // A run reads as one bar across the guide.
                spans.push(match filled(row, col) && filled(row, col + 1) {
                    true => Span::styled("\u{2588}", filled_style()),
                    false => Span::styled("\u{2502}", ruled(dim)),
                });
            }
        }
        spans.push(Span::styled("\u{2502}", dim));
        lines.push(Line::from(spans));
    }
    lines.push(rule('\u{2514}', '\u{2534}', '\u{2518}'));
    lines
}

fn cursor_style() -> Style {
    theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD)
}

fn filled_style() -> Style {
    Style::default().fg(theme::AMBER_GLOW())
}

/// A clue is dim green once its line is finished, bright on the cursor's
/// lines, amber otherwise.
fn clue_style(under_cursor: bool, done: bool) -> Style {
    let style = match (done, under_cursor) {
        (true, _) => Style::default()
            .fg(theme::SUCCESS())
            .add_modifier(Modifier::DIM),
        (false, true) => Style::default().fg(theme::TEXT_BRIGHT()),
        (false, false) => Style::default().fg(theme::AMBER_DIM()),
    };
    match under_cursor {
        true => style.add_modifier(Modifier::BOLD),
        false => style,
    }
}

/// How a cell of the panel is drawn. A dot is a cell nobody has settled:
/// one on a finished line (`blank`) has nothing to ask and shows nothing.
fn cell_look(board: &BoardView, at: Place, blank: bool) -> (&'static str, Style) {
    let cell = at.cell(board.size);
    match board.cell(cell) {
        CellView::Open { .. } => ("\u{2588}\u{2588}\u{2588}", filled_style()),
        CellView::Crater { .. } => (
            " \u{2715} ",
            Style::default().fg(CRATER).add_modifier(Modifier::BOLD),
        ),
        CellView::Hidden if blank => ("   ", Style::default()),
        CellView::Hidden => match board.mark(cell).map(|mark| mark.kind) {
            Some(FieldMarkKind::Flag) => (" x ", Style::default().fg(theme::TEXT_MUTED())),
            Some(FieldMarkKind::Question) => (" ? ", Style::default().fg(theme::AMBER())),
            None => (" \u{b7} ", Style::default().fg(theme::TEXT_FAINT())),
        },
        // Only a quilt has these.
        CellView::Given(_) | CellView::Hole => ("   ", Style::default()),
    }
}

/// The whole picture in small, as far as it is filled, the cursor's panel
/// on a lighter ground.
pub(super) fn map_lines(board: &BoardView, zoom: Zoom, panel: usize) -> Vec<Line<'static>> {
    let size = board.size;
    let (across, down) = zoom.extent(size);
    let (cell_cols, cell_rows) = zoom.cells();
    (0..down)
        .map(|line| {
            let spans: Vec<Span<'static>> = (0..across)
                .map(|column| {
                    let (top, left) = (line * cell_rows, column * cell_cols);
                    let ground = match Place::of(size, size.cell(top, left)).panel == panel {
                        true => Style::default().bg(theme::BG_SELECTION()),
                        false => Style::default(),
                    };
                    let at = |row: u16, col: u16| {
                        let (row, col) = (top + row, left + col);
                        match row < size.rows && col < size.cols {
                            true => board.cell(size.cell(row, col)),
                            false => CellView::Hidden,
                        }
                    };
                    match zoom {
                        Zoom::Half => half_block(ink(at(0, 0)), ink(at(1, 0)), ground),
                        Zoom::Braille => {
                            let smudged = (0..4)
                                .flat_map(|row| (0..2).map(move |col| (row, col)))
                                .any(|(row, col)| matches!(at(row, col), CellView::Crater { .. }));
                            let ink = match smudged {
                                true => CRATER,
                                false => theme::AMBER_GLOW(),
                            };
                            Span::styled(
                                braille(|row, col| !matches!(at(row, col), CellView::Hidden))
                                    .to_string(),
                                ground.fg(ink),
                            )
                        }
                    }
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

/// The colour a cell leaves on the small picture, if any.
fn ink(cell: CellView) -> Option<Color> {
    match cell {
        CellView::Open { .. } => Some(theme::AMBER_GLOW()),
        CellView::Crater { .. } => Some(CRATER),
        CellView::Hidden | CellView::Given(_) | CellView::Hole => None,
    }
}

fn half_block(top: Option<Color>, bottom: Option<Color>, ground: Style) -> Span<'static> {
    match (top, bottom) {
        (None, None) => Span::styled(" ", ground),
        (Some(ink), None) => Span::styled("\u{2580}", ground.fg(ink)),
        (None, Some(ink)) => Span::styled("\u{2584}", ground.fg(ink)),
        (Some(top), Some(bottom)) if top == bottom => {
            Span::styled("\u{2588}", Style::default().fg(top))
        }
        (Some(top), Some(bottom)) => Span::styled("\u{2580}", Style::default().fg(top).bg(bottom)),
    }
}

/// The braille character with the dots `lit` says, four rows by two
/// columns; a blank one is a space.
fn braille(lit: impl Fn(u16, u16) -> bool) -> char {
    const DOTS: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    let mut bits = 0;
    for (row, dots) in (0..).zip(DOTS) {
        for (col, dot) in (0..).zip(dots) {
            if lit(row, col) {
                bits |= dot;
            }
        }
    }
    match bits {
        0 => ' ',
        bits => char::from_u32(0x2800 + bits).expect("every braille pattern is a character"),
    }
}

/// The picture for Home's `now` card, `cols` by `rows` characters of
/// braille: a dot is lit once a third of the cells under it are filled, so
/// the picture comes through there as it does on the page. A quilt's is the
/// same, every digit on show counting as filled.
pub(super) fn card_lines(board: &BoardView, cols: u16, rows: u16) -> Vec<Line<'static>> {
    let size = board.size;
    let (dots_across, dots_down) = (cols * 2, rows * 4);
    let mut cells = vec![(0u32, 0u32); usize::from(dots_across) * usize::from(dots_down)];
    for cell in 0..size.area() {
        let (row, col) = size.row_col(cell);
        let dot = usize::from(row * dots_down / size.rows) * usize::from(dots_across)
            + usize::from(col * dots_across / size.cols);
        match board.cell(cell) {
            CellView::Hole => {}
            CellView::Hidden | CellView::Crater { .. } => cells[dot].1 += 1,
            CellView::Open { .. } | CellView::Given(_) => {
                cells[dot].0 += 1;
                cells[dot].1 += 1;
            }
        }
    }
    let lit = |row: u16, col: u16| {
        let (filled, total) = cells[usize::from(row) * usize::from(dots_across) + usize::from(col)];
        filled > 0 && filled * 3 >= total
    };
    (0..rows)
        .map(|line| {
            let text: String = (0..cols)
                .map(|column| braille(|row, col| lit(line * 4 + row, column * 2 + col)))
                .collect();
            Line::from(Span::styled(text, filled_style()))
        })
        .collect()
}
