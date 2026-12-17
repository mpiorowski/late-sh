//! The shared board on screen: its card in the Arcade lobby, its board on
//! the Arcade page, its rules, and the card Home's `now` tile draws while
//! the board waits on the viewer. The minefield is the Arcade's Minesweeper
//! to look at, drawn through the same grid (`games/mines_grid.rs`) inside
//! the same game frame; the mural's panel and picture are `mural_ui.rs`'s.
//! What both have beside them is here: whose hands are on the board, what
//! just happened, and who opened the cell under the cursor.

use chrono::{DateTime, NaiveDate, Utc};
use late_core::models::field::{FieldGame, FieldMarkKind};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::board::{
    BoardView, CellView, FieldRules, GameView, LogLine, LogWhat, Ration, move_words, took,
};
use super::mural_ui;
use super::state::{Drawn, FieldState, Grid};
use crate::app::arcade::ui::{
    GameBottomBar, OverlayAnchor, centered_rect, draw_game_frame, draw_game_overlay_anchored,
    keys_line, status_line, tip_line,
};
use crate::app::common::{text_layout, theme};
use crate::app::games::mines_grid::{self, CellLook, FlagLook};

/// The card's and the page's name: the game the board is, which changes
/// from one board to the next, so it is read and never a constant.
pub(crate) fn title(game: Option<FieldGame>) -> &'static str {
    match game {
        Some(game) => game.title(),
        None => "Shared Board",
    }
}

pub(super) const CRATER: Color = Color::Rgb(180, 56, 48);

/// The hands and the log, beside the board when the page has the room.
pub(super) const SIDE_COLS: u16 = 32;
pub(super) const SIDE_GAP: u16 = 3;
/// The fewest cells across a board wider than the page keeps beside them;
/// a page with less room than that gives the board all of it.
const SIDE_MIN_CELLS: u16 = 16;

/// What the frame reads of the field: the session's state and the clock
/// its ration and ages are told against.
pub struct FieldView<'a> {
    pub state: &'a FieldState,
    pub today: NaiveDate,
    pub now: DateTime<Utc>,
}

/// `2m`, `3h`, `4d`: how long ago, as short as the log's rows are.
fn ago(now: DateTime<Utc>, at: DateTime<Utc>) -> String {
    let seconds = (now - at).num_seconds().max(0);
    match seconds {
        0..=59 => "now".to_string(),
        60..=3_599 => format!("{}m", seconds / 60),
        3_600..=86_399 => format!("{}h", seconds / 3_600),
        _ => format!("{}d", seconds / 86_400),
    }
}

fn plural(count: u32, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

// ── The lobby card ──

/// What the lobby card says after the title: what changes about the board
/// and what the viewer may still do today. How it is played is on its `!`
/// card, like every Arcade game.
pub(crate) fn card_status(view: &FieldView<'_>) -> Vec<Span<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    let Some(board) = view.state.snapshot().board.as_ref() else {
        return vec![Span::styled("Setting up the board", dim)];
    };
    if !board.is_open(view.now) {
        return vec![
            Span::styled(format!("board {} · ", board.number), dim),
            Span::styled(
                format!("opens in {}", took(view.now, board.opens_at)),
                Style::default().fg(theme::AMBER()),
            ),
        ];
    }
    let ration = view.state.ration(view.today);
    let (one, many) = move_words(board.kind());
    let today = match (ration.crater, ration.opens_left) {
        (true, _) => Span::styled(
            match board.kind() {
                FieldGame::Minefield => "hit a mine, back tomorrow",
                FieldGame::Mural => "made a smudge, back tomorrow",
            },
            dim,
        ),
        (false, 0) => Span::styled(format!("no {many} left today"), dim),
        (false, left) => Span::styled(
            format!("{} left", plural(u32::from(left), one, many)),
            Style::default().fg(theme::SUCCESS()),
        ),
    };
    vec![
        Span::styled(
            format!(
                "board {} · {} cells left · {} · ",
                board.number,
                board.left(),
                plural(board.hands.len() as u32, "player", "players"),
            ),
            dim,
        ),
        today,
    ]
}

// ── The board ──

/// The first line to draw so the cursor's line is on screen, as near the
/// middle as the board's edges allow.
pub(super) fn scroll(cursor: u16, total: u16, visible: u16) -> u16 {
    cursor
        .saturating_sub(visible / 2)
        .min(total.saturating_sub(visible))
}

/// The columns the board is drawn in on a page `room` wide: all of its
/// own when the page has them, else the page less the side column cut to
/// whole cells, while that leaves `SIDE_MIN_CELLS` of them, else the page.
pub(super) fn board_cols(room: u16, cols: u16) -> u16 {
    let whole = mines_grid::width(usize::from(cols));
    if room >= whole {
        return whole;
    }
    let beside = room.saturating_sub(SIDE_GAP + SIDE_COLS);
    let cells = beside.saturating_sub(mines_grid::GUTTER_COLS) / mines_grid::CELL_COLS;
    match cells >= SIDE_MIN_CELLS {
        true => mines_grid::GUTTER_COLS + cells * mines_grid::CELL_COLS,
        false => room,
    }
}

/// How far in the cells start on a board wider than its `room`, so the
/// cursor's column is on screen as near the middle as the board's edges
/// allow: whole cells, in columns. `None` on a board that fits.
pub(super) fn pan(cursor_col: u16, cols: u16, room: u16) -> Option<u16> {
    if room >= mines_grid::width(usize::from(cols)) {
        return None;
    }
    let cells = room.saturating_sub(mines_grid::GUTTER_COLS) / mines_grid::CELL_COLS;
    Some(scroll(cursor_col, cols, cells) * mines_grid::CELL_COLS)
}

/// The board's lines in `area`: centred when they fit, else the row
/// letters at the left edge and the cells beside them from `pan` on.
pub(super) fn draw_grid(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<Line<'static>>,
    pan: Option<u16>,
) {
    match pan {
        None => frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area),
        Some(pan) => {
            let letters = Rect {
                width: mines_grid::GUTTER_COLS.min(area.width),
                ..area
            };
            let cells = Rect {
                x: area.x + letters.width,
                width: area.width - letters.width,
                ..area
            };
            frame.render_widget(Paragraph::new(lines.clone()), letters);
            frame.render_widget(
                Paragraph::new(lines).scroll((0, mines_grid::GUTTER_COLS + pan)),
                cells,
            );
        }
    }
}

/// The shared board as the Arcade's open board.
pub(crate) fn draw_board(
    frame: &mut Frame,
    area: Rect,
    view: &FieldView<'_>,
    show_bottom_bar: bool,
) {
    let state = view.state;
    let rules = state.rules();
    let Some(board) = state.shown() else {
        state.set_drawn(None);
        let bottom = GameBottomBar {
            status: Line::default(),
            keys: keys_line(vec![("!", "rules"), ("Esc", "exit")]),
            tip: None,
        };
        let board_area = draw_game_frame(frame, area, title(None), bottom, show_bottom_bar);
        frame.render_widget(
            Paragraph::new("Setting up the board.")
                .alignment(Alignment::Center)
                .style(Style::default().fg(theme::TEXT_DIM())),
            centered_rect(board_area, board_area.width, 1),
        );
        return;
    };

    // `[` and `]` page through the cleared boards, once there is one.
    let any_cleared = state
        .snapshot()
        .board
        .as_ref()
        .is_some_and(|standing| standing.number > 1);
    let mut keys = match board.kind() {
        FieldGame::Minefield => vec![("h/j/k/l", "move"), ("Space", "open"), ("f", "flag")],
        FieldGame::Mural => vec![
            ("hjkl", "move"),
            ("HJKL", "panel"),
            ("Space", "fill"),
            ("x", "cross"),
        ],
    };
    keys.push(("g", "latest"));
    if any_cleared {
        keys.push(("[ ]", "past boards"));
    }
    keys.extend([("!", "rules"), ("`", "hop"), ("Esc", "exit")]);
    let bottom = GameBottomBar {
        status: status_line(status_segments(board, state.ration(view.today), rules)),
        keys: keys_line(keys),
        tip: Some(tip_line(cell_story(board, state.cursor()))),
    };
    let board_area = draw_game_frame(frame, area, board.kind().title(), bottom, show_bottom_bar);
    state.set_drawn(Some(match &board.game {
        GameView::Minefield { .. } => {
            Drawn::Minefield(draw_minefield(frame, board_area, view, board))
        }
        GameView::Mural { clues, .. } => {
            Drawn::Mural(mural_ui::draw(frame, board_area, view, board, clues))
        }
    }));

    match board.cleared_at {
        Some(cleared_at) => draw_game_overlay_anchored(
            frame,
            board_area,
            &match &board.game {
                GameView::Mural {
                    title: Some(title), ..
                } => title.to_uppercase(),
                GameView::Mural { title: None, .. } | GameView::Minefield { .. } => {
                    format!("BOARD {} CLEARED", board.number)
                }
            },
            &format!(
                "in {} by {} · ] the next board",
                took(board.opens_at, cleared_at),
                plural(board.hands.len() as u32, "hand", "hands"),
            ),
            theme::SUCCESS(),
            OverlayAnchor::Top,
        ),
        // A board raised by a clear stands locked until the house hour:
        // drawn whole, every cell hidden, under the time it opens.
        None if !board.is_open(view.now) => draw_game_overlay_anchored(
            frame,
            board_area,
            &format!(
                "BOARD {} OPENS AT {}",
                board.number,
                board.opens_at.format("%H:%M UTC")
            ),
            &format!("in {} · [ the last board", took(view.now, board.opens_at)),
            theme::AMBER(),
            OverlayAnchor::Top,
        ),
        None => {}
    }
}

/// The minefield in `board_area`, with the hands beside it when there is
/// room, and where it landed.
fn draw_minefield(
    frame: &mut Frame,
    board_area: Rect,
    view: &FieldView<'_>,
    board: &BoardView,
) -> Grid {
    let size = board.size;
    let (rows, cols) = (usize::from(size.rows), usize::from(size.cols));
    let board_h = mines_grid::height(rows);
    let board_cols = board_cols(board_area.width, size.cols);
    let with_side = board_area.width >= board_cols + SIDE_GAP + SIDE_COLS;
    let block_w = match with_side {
        true => board_cols + SIDE_GAP + SIDE_COLS,
        false => board_cols,
    };
    let block = centered_rect(board_area, block_w, board_h);
    let board_rect = Rect {
        width: board_cols,
        ..block
    };

    let cursor = view.state.cursor();
    let (cursor_row, cursor_col) = size.row_col(cursor);
    let cursor_line = mines_grid::line_of_row(usize::from(cursor_row));
    let scroll = scroll(cursor_line, board_h, board_rect.height);
    let pan = pan(cursor_col, size.cols, board_rect.width);
    let lines = mines_grid::lines(rows, cols, |row, col| {
        let cell = size.cell(row as u16, col as u16);
        mines_grid::cell_span(cell_look(board, cell), cell == cursor)
    });
    draw_grid(
        frame,
        board_rect,
        lines.into_iter().skip(usize::from(scroll)).collect(),
        pan,
    );
    if with_side {
        let side = Rect {
            x: board_rect.x + board_cols + SIDE_GAP,
            width: SIDE_COLS,
            ..block
        };
        let me = board.hand_of(view.state.user_id());
        frame.render_widget(
            Paragraph::new(side_lines(board, me, side.height, view.now)),
            side,
        );
    }

    Grid {
        board: board_rect,
        scroll,
        pan,
        size,
    }
}

/// The status row: the board, how much of it is open, the mines nobody has
/// accounted for, who is on it, and the viewer's opens today.
fn status_segments(
    board: &BoardView,
    ration: Ration,
    rules: FieldRules,
) -> Vec<(&'static str, String, Color)> {
    let mut segments = vec![("board", board.number.to_string(), theme::AMBER_GLOW())];
    let progress = format!("{}/{}", board.opened(), board.total);
    let hands = ("hands", board.hands.len().to_string(), theme::TEXT_BRIGHT());
    match &board.game {
        GameView::Minefield { mines } => {
            segments.extend([
                ("revealed", progress, theme::TEXT_BRIGHT()),
                (
                    "mines",
                    mines
                        .saturating_sub(board.flags() + board.craters())
                        .to_string(),
                    theme::AMBER(),
                ),
                hands,
                ("craters", board.craters().to_string(), CRATER),
            ]);
        }
        GameView::Mural { .. } => {
            segments.extend([
                ("filled", progress, theme::TEXT_BRIGHT()),
                hands,
                ("smudges", board.craters().to_string(), CRATER),
            ]);
        }
    }
    let (_, opens) = move_words(board.kind());
    // A cleared board is only looked at: nobody has opens on it.
    if board.cleared_at.is_none() {
        segments.push(match ration.crater {
            true => (opens, "day over".to_string(), CRATER),
            false => (
                opens,
                format!("{}/{}", ration.opens_left, rules.daily_opens),
                match ration.opens_left {
                    0 => Color::DarkGray,
                    _ => theme::SUCCESS(),
                },
            ),
        });
    }
    segments
}

/// How the cell is drawn: the Arcade's Minesweeper's cells, with a guess
/// mark the shared board adds. On a cleared board every cell still hidden
/// is a mine, so a flag left on one was right.
pub(super) fn cell_look(board: &BoardView, cell: u32) -> CellLook {
    match board.cell(cell) {
        CellView::Open { adjacent, .. } => CellLook::Open(adjacent),
        CellView::Crater { .. } => CellLook::Mine,
        CellView::Hidden => match board.mark(cell).map(|mark| mark.kind) {
            Some(FieldMarkKind::Flag) => CellLook::Flag(match board.cleared_at {
                Some(_) => FlagLook::Right,
                None => FlagLook::Standing,
            }),
            Some(FieldMarkKind::Question) => CellLook::Question,
            None => CellLook::Hidden { dots: false },
        },
    }
}

/// What the cursor is on and whose it is: `C7: opened by kira`.
pub(super) fn cell_story(board: &BoardView, cursor: u32) -> String {
    let game = board.kind();
    let said = match (board.cell(cursor), game) {
        (CellView::Open { hand, .. }, FieldGame::Minefield) => {
            format!("opened by {}", board.hands[hand].name)
        }
        (CellView::Open { hand, .. }, FieldGame::Mural) => {
            format!("filled by {}", board.hands[hand].name)
        }
        (CellView::Crater { hand }, FieldGame::Minefield) => {
            format!("{} hit a mine here", board.hands[hand].name)
        }
        (CellView::Crater { hand }, FieldGame::Mural) => {
            format!("{} made a smudge here, it is blank", board.hands[hand].name)
        }
        (CellView::Hidden, FieldGame::Mural) if board.shows_blank(cursor) => {
            "blank, its line is finished".to_string()
        }
        (CellView::Hidden, FieldGame::Minefield | FieldGame::Mural) => {
            match (board.mark(cursor), board.cleared_at) {
                (Some(mark), _) => match (mark.kind, game) {
                    (FieldMarkKind::Flag, FieldGame::Minefield) => {
                        format!("{} says a mine is here", mark.name)
                    }
                    (FieldMarkKind::Flag, FieldGame::Mural) => {
                        format!("{} says this is blank", mark.name)
                    }
                    (FieldMarkKind::Question, FieldGame::Minefield | FieldGame::Mural) => {
                        format!("{} is not sure about this one", mark.name)
                    }
                },
                (None, Some(_)) => "a mine nobody hit".to_string(),
                (None, None) => match game {
                    FieldGame::Minefield => "nobody has opened it".to_string(),
                    FieldGame::Mural => "nobody has settled it".to_string(),
                },
            }
        }
    };
    format!("{}: {said}", board.cell_name(cursor))
}

/// What one line of the log says, without its age: who, the cell, and
/// how far the open flooded past it, or the mine it was. Short enough that
/// the longest username keeps its cell.
fn log_text(line: &LogLine, board: &BoardView) -> String {
    let cell = board.cell_name(line.cell);
    match line.what {
        LogWhat::Opened { cells: 1 } => format!("{} {cell}", line.name),
        LogWhat::Opened { cells } => format!("{} {cell} +{}", line.name, cells - 1),
        LogWhat::Crater => format!("{} {} {cell}", line.name, slip_mark(board.kind())),
    }
}

/// What a hand's slip wears beside its name: the mine it hit, or the
/// smudge it left.
fn slip_mark(game: FieldGame) -> &'static str {
    match game {
        FieldGame::Minefield => "*",
        FieldGame::Mural => "\u{2715}",
    }
}

/// The hands by cells opened, then the board's last opens, newest first.
pub(super) fn side_lines(
    board: &BoardView,
    me: Option<usize>,
    rows: u16,
    now: DateTime<Utc>,
) -> Vec<Line<'static>> {
    let columns = usize::from(SIDE_COLS);
    let heading = Style::default().fg(theme::AMBER_DIM());
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let dim = Style::default().fg(theme::TEXT_DIM());
    let rows = usize::from(rows);
    // Half the column each, less the two headings and the blank between.
    let hand_rows = (rows.saturating_sub(3) / 2).max(1);

    let mut by_cells: Vec<usize> = (0..board.hands.len()).collect();
    by_cells.sort_by_key(|&hand| std::cmp::Reverse(board.hands[hand].cells));

    let mut lines = vec![Line::from(Span::styled("hands", heading))];
    for &hand in by_cells.iter().take(hand_rows) {
        let entry = &board.hands[hand];
        let count = match entry.craters {
            0 => entry.cells.to_string(),
            craters => format!(
                "{} {}",
                slip_mark(board.kind()).repeat(craters as usize),
                entry.cells
            ),
        };
        let room = columns.saturating_sub(text_layout::width(&count) + 1);
        let name_style = match me == Some(hand) {
            true => Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
            false => Style::default().fg(theme::TEXT()),
        };
        lines.push(Line::from(vec![
            Span::styled(
                text_layout::pad_right(&text_layout::ellipsize(&entry.name, room), room),
                name_style,
            ),
            Span::styled(format!(" {count}"), dim),
        ]));
    }
    if board.hands.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("nobody yet, {} a cell", move_words(board.kind()).0),
            dim,
        )));
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled("latest", heading)));
    let log_rows = rows.saturating_sub(lines.len());
    for line in board.log.iter().take(log_rows) {
        let age = ago(now, line.at);
        let room = columns.saturating_sub(text_layout::width(&age) + 1);
        lines.push(Line::from(vec![
            Span::styled(
                text_layout::pad_right(&text_layout::ellipsize(&log_text(line, board), room), room),
                match line.what {
                    LogWhat::Opened { .. } => dim,
                    LogWhat::Crater => Style::default().fg(CRATER),
                },
            ),
            Span::styled(format!(" {age}"), faint),
        ]));
    }
    lines
}

// ── Home's now tile ──

/// The picture's size: the house's 96 by 26 board at twelve columns and
/// seven rows of cells a character.
const NOW_PICTURE_COLS: u16 = 8;
const NOW_PICTURE_ROWS: u16 = 4;
/// Blank columns between the picture and the words beside it: two, or
/// one in a tile a column short of that, which Home's stock column is.
const NOW_GAP: usize = 2;
const NOW_GAP_TIGHT: usize = 1;

/// What Home's `now` tile draws of the shared board while it holds moves for
/// the viewer: the board in small and the three numbers that matter from
/// Home. It stands in the place of the board's one-row backtick stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NowCard {
    pub game: FieldGame,
    /// The board in small (`picture_lines`).
    pub picture: Vec<Line<'static>>,
    pub board: i64,
    /// Cells still to open or fill.
    pub left: u32,
    /// The viewer's opens left today, never zero.
    pub moves: u8,
}

/// The card, while the board waits on the viewer (`opens_waiting`).
pub(crate) fn now_card(view: &FieldView<'_>) -> Option<NowCard> {
    let moves = view.state.opens_waiting(view.now)?;
    let board = view.state.snapshot().board.as_ref()?;
    Some(NowCard {
        game: board.kind(),
        picture: picture_lines(board),
        board: board.number,
        left: board.left(),
        moves,
    })
}

impl NowCard {
    /// The card's rows, each `columns` wide: the picture and beside it the
    /// board's name, its number, the cells left and the viewer's moves,
    /// the last on the last row where the tile puts the key. `None` in a
    /// tile too narrow for the words, which then keeps the one-row stop.
    pub(crate) fn lines(&self, columns: usize) -> Option<Vec<Line<'static>>> {
        let dim = Style::default().fg(theme::TEXT_DIM());
        let words = [
            Span::styled(
                self.game.as_str().to_string(),
                Style::default()
                    .fg(theme::TEXT_BRIGHT())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("board {}", self.board), dim),
            Span::styled(format!("{} left", self.left), dim),
            Span::styled(
                plural(u32::from(self.moves), "move", "moves"),
                Style::default()
                    .fg(theme::AMBER())
                    .add_modifier(Modifier::BOLD),
            ),
        ];
        let picture = usize::from(NOW_PICTURE_COLS);
        let widest = words.iter().map(Span::width).max().unwrap_or(0);
        let gap = match columns >= picture + NOW_GAP + widest {
            true => NOW_GAP,
            false => NOW_GAP_TIGHT,
        };
        let lead = picture + gap;
        if columns < lead + widest {
            return None;
        }
        Some(
            words
                .into_iter()
                .enumerate()
                .map(|(row, word)| {
                    let mut spans = match self.picture.get(row) {
                        Some(line) => line.spans.clone(),
                        None => Vec::new(),
                    };
                    let drawn: usize = spans.iter().map(Span::width).sum();
                    spans.push(Span::raw(" ".repeat(lead.saturating_sub(drawn))));
                    let tail = columns - lead - word.width();
                    spans.push(word);
                    spans.push(Span::raw(" ".repeat(tail)));
                    Line::from(spans)
                })
                .collect(),
        )
    }
}

/// The board in small, as it looks from across the room: what is still
/// hidden is solid, as it is on the board, thinning where a block of cells
/// is partly open and gone where it is all open, with a `*` where somebody
/// hit a mine. A mural is the other way round: what is filled is drawn, so
/// the picture comes up out of nothing.
pub(super) fn picture_lines(board: &BoardView) -> Vec<Line<'static>> {
    match board.kind() {
        FieldGame::Minefield => {}
        FieldGame::Mural => {
            return mural_ui::card_lines(board, NOW_PICTURE_COLS, NOW_PICTURE_ROWS);
        }
    }
    let size = board.size;
    let block_rows = size.rows.div_ceil(NOW_PICTURE_ROWS);
    let block_cols = size.cols.div_ceil(NOW_PICTURE_COLS);
    (0..size.rows.div_ceil(block_rows))
        .map(|picture_row| {
            let spans: Vec<Span<'static>> = (0..size.cols.div_ceil(block_cols))
                .map(|picture_col| {
                    let rows =
                        picture_row * block_rows..((picture_row + 1) * block_rows).min(size.rows);
                    let (mut hidden, mut total, mut crater) = (0u32, 0u32, false);
                    for row in rows {
                        let cols = picture_col * block_cols
                            ..((picture_col + 1) * block_cols).min(size.cols);
                        for col in cols {
                            total += 1;
                            match board.cell(size.cell(row, col)) {
                                CellView::Hidden => hidden += 1,
                                CellView::Open { .. } => {}
                                CellView::Crater { .. } => crater = true,
                            }
                        }
                    }
                    picture_span(hidden, total, crater)
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

/// One character of the picture: a block of `total` cells, `hidden` of
/// them not opened yet.
fn picture_span(hidden: u32, total: u32, crater: bool) -> Span<'static> {
    if crater {
        return Span::styled(
            "*",
            Style::default().fg(CRATER).add_modifier(Modifier::BOLD),
        );
    }
    let glyph = match (hidden, hidden * 3 / total) {
        (0, _) => " ",
        (hidden, _) if hidden == total => "\u{2588}",
        (_, 0) => "\u{2591}",
        (_, 1) => "\u{2592}",
        (_, _) => "\u{2593}",
    };
    Span::styled(glyph, Style::default().fg(theme::TEXT_DIM()))
}

// ── The rules card ──

/// The body of the `!` card for the board on show, every number read from
/// the rules the service plays by. Before the first read there is no game
/// to explain, only what both share.
pub(crate) fn rules_lines(rules: FieldRules, game: Option<FieldGame>) -> Vec<Line<'static>> {
    let opens_at = rules.opens_time.format("%H:%M");
    let chips = crate::app::common::primitives::thousands(rules.reward_chips);
    let turns = format!(
        "The minefield and the mural take turns, as long as there is a new picture for the mural. The next board opens the day after one falls, at {opens_at} UTC, and #lounge hears which it is."
    );
    let waits = format!(
        "Once you have played a board, Home's now tile holds your moves each day and the backtick goes there, until you have been away {} days.",
        rules.lapse_days
    );
    let game = match game {
        None => vec![],
        Some(FieldGame::Minefield) => vec![
            format!(
                "One Minesweeper board for the whole house, {} by {} with {} mines. Everyone opens cells on the same board until every safe one is open.",
                rules.cols, rules.rows, rules.mines,
            ),
            format!(
                "You have {} opens a UTC day. An open that floods a clear patch is still one. Open a mine and your day is over, and the crater keeps your name. The first open of a board is never a mine.",
                rules.daily_opens
            ),
            format!(
                "A flag tells everyone a mine is there and blocks an open until it is cleared; a second press turns it into a guess. Marks cost nothing, up to {} a day.",
                rules.daily_marks
            ),
            format!(
                "When the last safe cell is opened, everyone with {} or more opens on that board, mines hit included, gets {chips} chips, and #lounge hears who opened the most.",
                rules.reward_opens,
            ),
        ],
        Some(FieldGame::Mural) => vec![
            "One hidden picture for the whole house, and nobody knows what it is. It is cut into panels, each a nonogram of its own: a number is a run of filled cells in that row or column, the runs in order with at least one blank between them. Every panel can be worked out, none needs a guess.".to_string(),
            format!(
                "You have {} fills a UTC day. Fill a cell the picture leaves blank and your day is over, and the smudge keeps your name. Once a line has all its cells the rest of it is blank, and nothing there can cost you.",
                rules.daily_opens
            ),
            format!(
                "Cross out a cell to tell everyone it is blank, which blocks a fill until it is cleared; a second press turns it into a question. Marks cost nothing, up to {} a day.",
                rules.mural_marks
            ),
            format!(
                "When the last cell is filled, everyone with {} or more fills on it, smudges included, gets {chips} chips, and #lounge hears what it was.",
                rules.reward_opens,
            ),
        ],
    };
    let mut lines = Vec::new();
    for text in game.into_iter().chain([turns, waits]) {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.push(Line::from(text));
    }
    lines
}
