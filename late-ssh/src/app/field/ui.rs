//! The shared board on screen: its card in the Arcade lobby, its board on
//! the Arcade page, its rules, and the card Home's `now` tile draws while
//! the board waits on the viewer. The minefield is the Arcade's Minesweeper
//! to look at, drawn through the same grid (`games/mines_grid.rs`) inside
//! the same game frame; the mural is `mural_ui.rs`'s, the quilt
//! `quilt_ui.rs`'s and the vote between two boards `vote_ui.rs`'s. What
//! every board has beside it is here: whose hands are on the board, what
//! just happened, and who opened the cell under the cursor.

use chrono::{DateTime, NaiveDate, Utc};
use late_core::models::field::{FieldGame, FieldMarkKind};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use super::board::{
    BoardView, CellView, FieldRules, GameView, LogLine, LogWhat, Ration, Stage, move_words, took,
};
use super::state::{Drawn, FieldState, Grid, Screen};
use super::vote::VoteView;
use super::{mural_ui, quilt_ui, vote_ui};
use crate::app::arcade::ui::{
    GameBottomBar, OverlayAnchor, centered_rect, draw_game_frame, draw_game_overlay_anchored,
    keys_line, status_line, tip_line,
};
use crate::app::common::{text_layout, theme};
use crate::app::games::mines_grid::{self, CellLook, FlagLook};

/// The card's and the page's name: the game the board is, which changes
/// from one board to the next, so it is read and never a constant.
pub(crate) fn title(screen: Screen<'_>) -> &'static str {
    match screen {
        Screen::Unread => "Shared Board",
        Screen::Board(board) => board.kind().title(),
        Screen::Vote(vote) => match vote.decided() {
            Some(_) => "Next Board",
            None => "Vote",
        },
    }
}

pub(super) const CRATER: Color = Color::Rgb(180, 56, 48);

/// The hands and the log, beside the board when the page has the room.
pub(super) const SIDE_COLS: u16 = 32;
pub(super) const SIDE_GAP: u16 = 3;
/// The fewest rows worth giving the hands under a mural's or a quilt's
/// small board.
pub(super) const HANDS_MIN_ROWS: u16 = 6;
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
    let board = match &view.state.snapshot().stage {
        Stage::Board(board) => board,
        Stage::Vote(vote) => return vote_status(view, vote),
        Stage::Unread => return vec![Span::styled("Setting up the board", dim)],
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
                FieldGame::Minefield => "you blew up, back tomorrow",
                FieldGame::Mural => "wrong cell, back tomorrow",
                FieldGame::Quilt => "wrong digit, back tomorrow",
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

/// The card while the house votes: how many have, what the viewer picked
/// and when it closes.
fn vote_status(view: &FieldView<'_>, vote: &VoteView) -> Vec<Span<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    if let Some(game) = vote.decided() {
        return vec![
            Span::styled(format!("the {} is next", game.title()), dim),
            Span::styled(
                format!(" \u{b7} opens in {}", took(view.now, vote.closes_at)),
                Style::default().fg(theme::AMBER()),
            ),
        ];
    }
    vec![
        Span::styled(
            format!("{} in \u{b7} ", plural(vote.votes(), "vote", "votes")),
            dim,
        ),
        match vote.pick_of(view.state.user_id()) {
            Some(game) => Span::styled(format!("you picked the {}", game.title()), dim),
            None => Span::styled("pick the next board", Style::default().fg(theme::SUCCESS())),
        },
        Span::styled(
            format!(" \u{b7} closes in {}", took(view.now, vote.closes_at)),
            Style::default().fg(theme::AMBER()),
        ),
    ]
}

/// What the lobby says over the card: how the shared board works, and that
/// the next one is everybody's to pick.
pub(crate) fn card_heading(rules: FieldRules) -> String {
    format!(
        "Same board for all of us, {} moves each a day. You vote on the next one.",
        rules.daily_opens
    )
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
    let board = match state.screen() {
        Screen::Board(board) => board,
        Screen::Vote(vote) => {
            let mut keys = match vote.decided() {
                Some(_) => vec![],
                None => vec![("j/k", "move"), ("Space", "vote")],
            };
            keys.extend([
                ("[ ]", "past boards"),
                ("!", "rules"),
                ("`", "hop"),
                ("Esc", "exit"),
            ]);
            let bottom = GameBottomBar {
                status: Line::default(),
                keys: keys_line(keys),
                tip: None,
            };
            let name = title(state.screen());
            let vote_area = draw_game_frame(frame, area, name, bottom, show_bottom_bar);
            state.set_drawn(Some(Drawn::Vote(vote_ui::draw(
                frame, vote_area, view, vote,
            ))));
            return;
        }
        Screen::Unread => {
            state.set_drawn(None);
            let bottom = GameBottomBar {
                status: Line::default(),
                keys: keys_line(vec![("!", "rules"), ("Esc", "exit")]),
                tip: None,
            };
            let name = title(state.screen());
            let board_area = draw_game_frame(frame, area, name, bottom, show_bottom_bar);
            frame.render_widget(
                Paragraph::new("Setting up the board.")
                    .alignment(Alignment::Center)
                    .style(Style::default().fg(theme::TEXT_DIM())),
                centered_rect(board_area, board_area.width, 1),
            );
            return;
        }
    };

    // `[` and `]` page through the cleared boards, once there is one.
    let any_cleared = match &state.snapshot().stage {
        Stage::Board(standing) => standing.number > 1,
        Stage::Vote(_) => true,
        Stage::Unread => false,
    };
    let mut keys = match board.kind() {
        FieldGame::Minefield => vec![("h/j/k/l", "move"), ("Space", "open"), ("f", "flag")],
        FieldGame::Mural => vec![
            ("hjkl", "move"),
            ("HJKL", "panel"),
            ("Space", "fill"),
            ("x", "cross"),
        ],
        FieldGame::Quilt => vec![
            ("hjkl", "move"),
            ("HJKL", "jump"),
            ("1-9", "place"),
            ("x", "stuck?"),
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
        GameView::Quilt { .. } => Drawn::Quilt(quilt_ui::draw(frame, board_area, view, board)),
    }));

    match board.cleared_at {
        Some(cleared_at) => draw_game_overlay_anchored(
            frame,
            board_area,
            &match &board.game {
                GameView::Mural {
                    title: Some(title), ..
                } => title.to_uppercase(),
                GameView::Mural { title: None, .. }
                | GameView::Minefield { .. }
                | GameView::Quilt { .. } => {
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
        // A board that opens later is drawn whole, every cell hidden, under
        // the time it does.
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
                ("wrong", board.craters().to_string(), CRATER),
            ]);
        }
        GameView::Quilt { .. } => {
            segments.extend([
                ("placed", progress, theme::TEXT_BRIGHT()),
                hands,
                ("wrong", board.craters().to_string(), CRATER),
            ]);
        }
    }
    let (_, opens) = move_words(board.kind());
    // A cleared board is only looked at: nobody has opens on it.
    if board.cleared_at.is_none() {
        segments.push(match ration.crater {
            true => (opens, "back tomorrow".to_string(), CRATER),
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
        // Only a quilt has these.
        CellView::Given(_) | CellView::Hole => CellLook::Hidden { dots: false },
    }
}

/// What the cursor is on and whose it is: `C7: opened by kira`.
pub(super) fn cell_story(board: &BoardView, cursor: u32) -> String {
    let game = board.kind();
    let name = |hand: usize| &board.hands[hand].name;
    let said = match board.cell(cursor) {
        CellView::Open { hand, .. } => match game {
            FieldGame::Minefield => format!("opened by {}", name(hand)),
            FieldGame::Mural => format!("filled by {}", name(hand)),
            FieldGame::Quilt => format!("placed by {}", name(hand)),
        },
        CellView::Crater { hand } => match game {
            FieldGame::Minefield => format!("{} blew up here", name(hand)),
            FieldGame::Mural | FieldGame::Quilt => {
                format!("{} filled it, but it's blank", name(hand))
            }
        },
        CellView::Given(_) => "it was here from the start".to_string(),
        CellView::Hole => "nothing goes here".to_string(),
        CellView::Hidden if board.shows_blank(cursor) => "blank, its line is done".to_string(),
        CellView::Hidden => match (board.mark(cursor), board.cleared_at, game) {
            (Some(mark), _, _) => match (mark.kind, game) {
                (FieldMarkKind::Flag, FieldGame::Minefield | FieldGame::Quilt) => {
                    format!("{} says it's a mine", mark.name)
                }
                (FieldMarkKind::Flag, FieldGame::Mural) => {
                    format!("{} says it's blank", mark.name)
                }
                (FieldMarkKind::Question, _) => format!("{} is stuck here", mark.name),
            },
            (None, _, FieldGame::Quilt) => misses_story(board, cursor),
            (None, Some(_), FieldGame::Minefield | FieldGame::Mural) => {
                "a mine nobody hit".to_string()
            }
            (None, None, FieldGame::Minefield | FieldGame::Mural) => "still hidden".to_string(),
        },
    };
    format!("{}: {said}", board.cell_name(cursor))
}

/// What has been tried on a quilt's empty cell: `not 7 (kira), not 3 (mo)`.
fn misses_story(board: &BoardView, cell: u32) -> String {
    let misses = board.misses(cell);
    if misses.is_empty() {
        return "still empty".to_string();
    }
    misses
        .iter()
        .map(|miss| format!("not {} ({})", miss.digit.get(), board.hands[miss.hand].name))
        .collect::<Vec<_>>()
        .join(", ")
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

/// What a hand's slip wears beside its name: the mine it hit, or a cross.
fn slip_mark(game: FieldGame) -> &'static str {
    match game {
        FieldGame::Minefield => "*",
        FieldGame::Mural | FieldGame::Quilt => "\u{2715}",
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
        lines.push(Line::from(Span::styled("nobody yet, go first", dim)));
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

/// A mural's or a quilt's small board in its border at `outer`, and under
/// it the hands while a block `block_h` tall leaves them more than
/// `HANDS_MIN_ROWS`. Where the small board's own characters landed.
pub(super) fn draw_map(
    frame: &mut Frame,
    view: &FieldView<'_>,
    board: &BoardView,
    outer: Rect,
    block_h: u16,
    lines: Vec<Line<'static>>,
) -> Rect {
    let border = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_DIM()));
    let inner = border.inner(outer);
    frame.render_widget(border, outer);
    frame.render_widget(Paragraph::new(lines), inner);
    if block_h > outer.height + HANDS_MIN_ROWS {
        let under = Rect {
            x: outer.x,
            y: outer.y + outer.height + 1,
            width: SIDE_COLS,
            height: block_h - outer.height - 1,
        };
        let me = board.hand_of(view.state.user_id());
        frame.render_widget(
            Paragraph::new(side_lines(board, me, under.height, view.now)),
            under,
        );
    }
    inner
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
    let board = view.state.snapshot().board()?;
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
/// hit a mine. A mural and a quilt are the other way round: what is filled
/// is drawn, so it comes up out of nothing.
pub(super) fn picture_lines(board: &BoardView) -> Vec<Line<'static>> {
    match board.kind() {
        FieldGame::Minefield => {}
        FieldGame::Mural | FieldGame::Quilt => {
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
                                CellView::Open { .. } | CellView::Given(_) | CellView::Hole => {}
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
/// the rules the service plays by. With no board on show there is only what
/// they all share.
pub(crate) fn rules_lines(rules: FieldRules, game: Option<FieldGame>) -> Vec<Line<'static>> {
    let opens_at = rules.opens_time.format("%H:%M");
    let chips = crate::app::common::primitives::thousands(rules.reward_chips);
    let moves = rules.daily_opens;
    let own = match game {
        None => vec![],
        Some(FieldGame::Minefield) => vec![
            format!(
                "Minesweeper, {} by {} with {} mines, and we all play on the same board.",
                rules.cols, rules.rows, rules.mines,
            ),
            format!(
                "You get {moves} opens a day. Opening a whole empty patch counts as one. Hit a mine and you're out until 00:00 UTC. The very first open is always safe."
            ),
            format!(
                "f puts a flag for everyone to see, and nobody can open a flagged cell until the flag is gone. Press it again for a question mark. Free, {} a day.",
                rules.daily_marks
            ),
        ],
        Some(FieldGame::Mural) => vec![
            "One big hidden picture, cut into panels. Each panel is a nonogram: the numbers are the runs of filled cells in that row or column, in order, with a gap between them. You never have to guess.".to_string(),
            format!(
                "You get {moves} fills a day. Fill a cell that should be blank and you're out until 00:00 UTC. Once a line has all its cells you can't go wrong on it."
            ),
            format!(
                "x crosses out a cell you know is blank, and everyone sees it. Press it again for a question mark. Free, {} a day.",
                rules.mural_marks
            ),
        ],
        Some(FieldGame::Quilt) => vec![
            format!(
                "{} sudokus sewn together at the corners. Each one is a normal sudoku: 1 to 9 once in every row, column and box. A box two of them share has to work in both.",
                rules.quilt.patches()
            ),
            format!(
                "You get {moves} digits a day. Place a wrong one and you're out until 00:00 UTC. You never have to guess, and a digit that's already in the row, column or box won't go in, so that slip is free."
            ),
            format!(
                "A red cross means somebody tried a wrong digit there, and the line under the board says which. x leaves a question mark if you're stuck. Free, {} a day.",
                rules.daily_marks
            ),
        ],
    };
    let shared = [
        format!(
            "When a board is done, everyone who made {} or more moves on it gets {chips} chips, wrong ones count too.",
            rules.reward_opens,
        ),
        format!(
            "Then we vote on the next one. It can't be the game we just played. Voting closes the next day at {opens_at} UTC and the winner opens right then. A tie goes to the game we haven't seen the longest."
        ),
        format!(
            "Once you've played, Home shows your moves each day and ` takes you there. Stay away {} days and it stops.",
            rules.lapse_days
        ),
    ];
    let mut lines = Vec::new();
    for text in own.into_iter().chain(shared) {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.push(Line::from(text));
    }
    lines
}
