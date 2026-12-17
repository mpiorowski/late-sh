use crate::app::common::text_layout;

use std::collections::{HashMap, HashSet};

use late_core::models::leaderboard::{
    ArcadeGame, DailyCompletionStatus, DailyPuzzle, ScoreGame, Tiers,
};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use uuid::Uuid;

use late_core::models::daily_rung::{Rung, STAR_GLYPH};

use super::solvers::{Roster, TodaySolvers};
use super::state::LobbyCard;
use crate::{
    app::{
        activity::event::ActivityGame,
        common::theme,
        files::terminal_image::{TerminalImageFrame, TerminalImageProtocol},
        pet::ui::{Portrait, portrait_lines},
    },
    usernames::UsernameLookup,
};

/// Smallest area the Arcade lobby (quest strip + game grid) still fits in.
const LOBBY_MIN_WIDTH: u16 = 50;
const LOBBY_MIN_HEIGHT: u16 = 10;

/// Whether a daily can be opened today. Nonograms ship as an offline pack;
/// without one the card says "Coming Soon" and has no board and no roster.
pub(crate) fn daily_available(
    puzzle: DailyPuzzle,
    nonogram_state: &super::nonogram::state::State,
) -> bool {
    match puzzle {
        DailyPuzzle::Nonogram => nonogram_state.has_puzzles(),
        DailyPuzzle::LeWord
        | DailyPuzzle::RubiksCube
        | DailyPuzzle::SlidingPuzzle
        | DailyPuzzle::Sudoku
        | DailyPuzzle::Minesweeper
        | DailyPuzzle::Solitaire
        | DailyPuzzle::Netwalk
        | DailyPuzzle::ChessPuzzle
        | DailyPuzzle::WordWheel
        | DailyPuzzle::Quartets => true,
    }
}

/// The chips one daily win pays on a puzzle with one board a day (Le Word,
/// Rubik's Cube, Quartets), from its tier, for the game's own reward copy.
pub fn single_board_chips(puzzle: DailyPuzzle) -> i64 {
    match puzzle.tiers() {
        Tiers::Single(tier) => tier.chips(),
        Tiers::Keyed(_) => panic!("{puzzle:?} has a board per difficulty, not one"),
    }
}

/// Narrower lobbies drop the `[o who]` hint from the selected card; the
/// count stays, the key is still in the guide.
const SOLVERS_HINT_MIN_WIDTH: u16 = 62;

/// Columns the list keeps for itself before the week gets a panel beside
/// it: its longest intro line, unwrapped, plus its padding.
const LIST_WIDTH_BESIDE_WEEK: u16 = 112;
/// Columns the lobby's list and the week block above it sit in from the
/// page edge.
const LIST_INDENT: u16 = 4;
/// Rows the game list keeps under the inline week; a shorter lobby drops
/// the week, the way it drops the quest strip, at the strip's floor.
const WEEK_MIN_LIST_ROWS: u16 = 13;

// ── Arcade game frame ─────────────────────────────────────────

pub struct GameBottomBar {
    pub status: Line<'static>,
    pub keys: Line<'static>,
    pub tip: Option<Line<'static>>,
}

pub fn draw_game_frame(
    frame: &mut Frame,
    area: Rect,
    _title: &str,
    bottom: GameBottomBar,
    show_bottom_bar: bool,
) -> Rect {
    let bottom_has_tip = bottom.tip.is_some();
    let content_area = game_content_area(area, bottom_has_tip, show_bottom_bar);
    if content_area == area {
        return area;
    }

    let mut constraints = vec![
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ];
    if bottom_has_tip {
        constraints.push(Constraint::Length(1));
    }
    let rows = Layout::vertical(constraints).split(area);

    frame.render_widget(
        Paragraph::new(bottom.status).alignment(Alignment::Center),
        rows[1],
    );
    frame.render_widget(
        Paragraph::new(bottom.keys).alignment(Alignment::Center),
        rows[2],
    );
    if let Some(tip) = bottom.tip {
        frame.render_widget(Paragraph::new(tip).alignment(Alignment::Center), rows[3]);
    }

    rows[0]
}

pub fn game_content_area(area: Rect, bottom_has_tip: bool, show_bottom_bar: bool) -> Rect {
    let bottom_rows: u16 = if bottom_has_tip { 3 } else { 2 };
    if !show_bottom_bar || area.height < bottom_rows + 3 {
        return area;
    }

    let mut constraints = vec![
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ];
    if bottom_has_tip {
        constraints.push(Constraint::Length(1));
    }

    Layout::vertical(constraints).split(area)[0]
}

pub fn tip_line(text: impl Into<String>) -> Line<'static> {
    Line::from(Span::styled(
        text.into(),
        Style::default()
            .fg(theme::TEXT_MUTED())
            .add_modifier(Modifier::ITALIC),
    ))
}

/// Where a game-over/solved overlay sits within the board area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayAnchor {
    /// Dead center of the board (default for most games).
    Center,
    /// Pinned near the top, so the finished board below stays visible (used by
    /// puzzles where seeing the solved grid is the payoff).
    Top,
}

pub fn draw_game_overlay(
    frame: &mut Frame,
    area: Rect,
    heading: &str,
    subtitle: &str,
    color: Color,
) {
    draw_game_overlay_anchored(frame, area, heading, subtitle, color, OverlayAnchor::Center);
}

fn overlay_size(heading: &str, subtitle: &str, area: Rect) -> (u16, u16) {
    const BORDER_LINES: u16 = 2;
    const MIN_WIDTH: u16 = 28;
    const MAX_WIDTH: u16 = 44;

    let heading_cols = (text_layout::width(heading) as u16).saturating_add(2);
    let subtitle_cols = text_layout::width(subtitle) as u16;
    let overlay_w = heading_cols
        .max(subtitle_cols)
        .saturating_add(BORDER_LINES)
        .clamp(MIN_WIDTH, MAX_WIDTH)
        .min(area.width);

    let text_cols = overlay_w.saturating_sub(BORDER_LINES).max(1);
    let rows = Paragraph::new(vec![Line::raw(heading), Line::raw(subtitle)])
        .wrap(Wrap { trim: false })
        .line_count(text_cols)
        .min(u16::MAX as usize) as u16;
    let overlay_h = BORDER_LINES.saturating_add(rows).min(area.height);

    (overlay_w, overlay_h)
}

pub fn draw_game_overlay_anchored(
    frame: &mut Frame,
    area: Rect,
    heading: &str,
    subtitle: &str,
    color: Color,
    anchor: OverlayAnchor,
) {
    let (overlay_w, overlay_h) = overlay_size(heading, subtitle, area);
    let overlay_area = match anchor {
        OverlayAnchor::Center => centered_rect(area, overlay_w, overlay_h),
        OverlayAnchor::Top => {
            let x = area.x + area.width.saturating_sub(overlay_w) / 2;
            let y = area.y + 1.min(area.height.saturating_sub(overlay_h));
            Rect::new(x, y, overlay_w, overlay_h)
        }
    };
    let overlay = Paragraph::new(vec![
        Line::from(Span::styled(
            format!(" {heading} "),
            Style::default()
                .bg(color)
                .fg(ratatui::style::Color::Reset)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            subtitle.to_string(),
            Style::default().fg(theme::TEXT_DIM()),
        )),
    ])
    .alignment(Alignment::Center)
    .wrap(Wrap { trim: false })
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(color)),
    );
    frame.render_widget(Clear, overlay_area);
    frame.render_widget(overlay, overlay_area);
}

pub fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

pub fn status_line(segments: Vec<(&'static str, String, Color)>) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (i, (label, value, color)) in segments.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", Style::default().fg(theme::AMBER_DIM())));
        }
        spans.push(Span::styled(
            format!("{label} "),
            Style::default().fg(theme::TEXT_DIM()),
        ));
        spans.push(Span::styled(
            value,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
    }
    Line::from(spans)
}

/// The share hint a finished daily adds to its key line: `s` copies the
/// card. Empty while the board is still open.
pub fn share_hints(card_ready: bool) -> Vec<(&'static str, &'static str)> {
    if card_ready {
        vec![("s", "share")]
    } else {
        Vec::new()
    }
}

pub fn keys_line(hints: Vec<(&'static str, &'static str)>) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (i, (key, desc)) in hints.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", Style::default().fg(theme::AMBER_DIM())));
        }
        spans.push(Span::styled(key, Style::default().fg(theme::AMBER())));
        if !desc.is_empty() {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(desc, Style::default().fg(theme::TEXT_DIM())));
        }
    }
    Line::from(spans)
}

/// The game behind a lobby selection, for the attention metric.
pub fn game_for_selection(selection: ArcadeGame) -> ActivityGame {
    match selection {
        ArcadeGame::Puzzle(puzzle) => super::daily::activity_game(puzzle),
        ArcadeGame::Score(ScoreGame::TwentyFortyEight) => ActivityGame::TwentyFortyEight,
        ArcadeGame::Score(ScoreGame::Lateris) => ActivityGame::Lateris,
        ArcadeGame::Score(ScoreGame::Snake) => ActivityGame::Snake,
        ArcadeGame::Score(ScoreGame::Traffic) => ActivityGame::Traffic,
    }
}

pub struct ArcadeHubView<'a> {
    /// The page's own state: the selection, the open board, the two cards.
    pub arcade: super::state::ArcadeState,
    /// The shared board, for its lobby card, its board and its rules card.
    pub field: crate::app::field::ui::FieldView<'a>,
    pub twenty_forty_eight_state: &'a super::twenty_forty_eight::state::State,
    pub tetris_state: &'a super::tetris::state::State,
    pub snake_state: &'a super::snake::state::State,
    pub rubiks_cube_state: &'a super::rubiks_cube::state::State,
    pub sliding_puzzle_state: &'a super::sliding_puzzle::state::State,
    pub le_word_state: &'a super::le_word::state::State,
    pub traffic_state: &'a super::traffic::state::State,
    pub sudoku_state: &'a super::sudoku::state::State,
    pub nonogram_state: &'a super::nonogram::state::State,
    pub solitaire_state: &'a super::solitaire::state::State,
    pub minesweeper_state: &'a super::minesweeper::state::State,
    pub netwalk_state: &'a super::netwalk::state::State,
    pub chess_puzzle_state: &'a super::chess_puzzle::state::State,
    pub word_wheel_state: &'a super::word_wheel::state::State,
    pub quartets_state: &'a super::quartets::state::State,
    pub daily_completion: Option<&'a DailyCompletionStatus>,
    /// Dailies this session banked today, ahead of the snapshot above.
    pub session_daily_completion: Option<&'a DailyCompletionStatus>,
    pub quest_state: &'a crate::app::hub::dailies::state::QuestState,
    /// Every user's marks today, for the `N solved` count and the `o`
    /// roster, named through the app's username directory.
    /// `session_daily_completion` is OR'd in for the viewer, as it is for
    /// the ✓ marks.
    pub today_statuses: &'a HashMap<Uuid, DailyCompletionStatus>,
    /// Everyone with today's star, for the week's count; the viewer's own
    /// comes off `quest_state` ahead of it.
    pub starred_today: &'a HashSet<Uuid>,
    pub usernames: &'a UsernameLookup<'a>,
    pub user_id: Uuid,
    pub username: &'a str,
    /// The terminal's image protocol, for Chess Puzzle's PNG pieces.
    pub image_protocol: Option<TerminalImageProtocol>,
    /// This session's pet while it is out, drawn beside an open game
    /// (`draw_beside_pet`); `None` while it is not.
    pub pet: Option<Portrait>,
    /// The app's wall tick: the pet blinks on it.
    pub wall_tick: usize,
}

impl ArcadeHubView<'_> {
    fn today_solvers(&self) -> TodaySolvers<'_> {
        TodaySolvers {
            statuses: self.today_statuses,
            usernames: self.usernames,
            own_user_id: self.user_id,
            own_username: self.username,
            own_session: self.session_daily_completion,
        }
    }
}

/// Arcade games always draw their status/keys/tip footer. Mouse hit-testing
/// and the pre-frame raster wipe both run outside the draw path and have to
/// reach the same answer, so it is stated once here instead of being
/// re-decided as a literal at each call site.
pub const SHOW_GAME_BOTTOM_BAR: bool = true;

/// A pet's portrait (`portrait_lines`): three rows, at most eight columns.
const PET_ROWS: u16 = 3;
const PET_COLUMNS: u16 = 8;
/// The corner an open game may share with the pet: its top right, the
/// portrait plus a blank column either side and a blank row under it.
/// Status and key bars sit at the bottom, so this corner never holds them.
const PET_CORNER_WIDTH: u16 = PET_COLUMNS + 2;
const PET_CORNER_HEIGHT: u16 = PET_ROWS + 1;

/// Draw an open game with `draw`, then this session's pet in the top right
/// corner of `area` when the game left that corner alone: every cell of it
/// the same after the game drew as before. Every game centers its board (or
/// fills the page), so the corner is spare margin exactly when the
/// terminal has room for it; a small terminal or a wide board keeps the
/// corner and the pet is not drawn. An egg is not drawn either. Decoration
/// only: no keys, no clicks, no state.
pub(super) fn draw_beside_pet(
    frame: &mut Frame,
    area: Rect,
    pet: Option<Portrait>,
    wall_tick: usize,
    draw: impl FnOnce(&mut Frame),
) {
    let corner = Rect {
        x: area.right().saturating_sub(PET_CORNER_WIDTH),
        y: area.y,
        width: PET_CORNER_WIDTH,
        height: PET_CORNER_HEIGHT,
    };
    let fits = area.width >= PET_CORNER_WIDTH && area.height >= PET_CORNER_HEIGHT;
    let hatched = pet.filter(|pet| pet.animal().is_some());
    let (Some(pet), true) = (hatched, fits) else {
        draw(frame);
        return;
    };
    let cells = |frame: &mut Frame| {
        let buffer = frame.buffer_mut();
        corner
            .positions()
            .map(|position| buffer[position].clone())
            .collect::<Vec<_>>()
    };
    let before = cells(frame);
    draw(frame);
    if cells(frame) != before {
        return;
    }
    let seat = Rect {
        x: corner.x + 1,
        width: PET_COLUMNS,
        height: PET_ROWS,
        ..corner
    };
    frame.render_widget(Paragraph::new(portrait_lines(pet, wall_tick)), seat);
}

pub fn draw_arcade_hub(
    frame: &mut Frame,
    area: Rect,
    view: &ArcadeHubView<'_>,
    terminal_images: &mut TerminalImageFrame,
) {
    let show_bottom_bar = SHOW_GAME_BOTTOM_BAR;
    if view.arcade.is_playing_game {
        draw_beside_pet(frame, area, view.pet, view.wall_tick, |frame| {
            match view.arcade.game_selection {
                LobbyCard::Field => {
                    crate::app::field::ui::draw_board(frame, area, &view.field, show_bottom_bar)
                }
                LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => {
                    draw_puzzle(frame, area, view, puzzle, show_bottom_bar, terminal_images)
                }
                LobbyCard::Game(ArcadeGame::Score(game)) => {
                    draw_score_game(frame, area, view, game, show_bottom_bar)
                }
            }
        });
        draw_rules_card(frame, area, view);
        return;
    }

    if area.height < LOBBY_MIN_HEIGHT || area.width < LOBBY_MIN_WIDTH {
        crate::app::common::primitives::draw_too_small(
            frame,
            area,
            "The Arcade",
            LOBBY_MIN_WIDTH,
            LOBBY_MIN_HEIGHT,
        );
        return;
    }

    // The week: today's rung and the six after it. A terminal with the
    // room gets it as a panel down the right, beside the quests and the
    // list; the rest get it in the list above the daily cards.
    let today = chrono::Utc::now().date_naive();
    let week = super::week::Week::today(
        today,
        view.starred_today,
        view.quest_state.rung_standing(today),
        view.user_id,
    );
    let (area, week_inline) = if area.width >= LIST_WIDTH_BESIDE_WEEK + super::week::PANEL_WIDTH
        && area.height >= super::week::PANEL_HEIGHT
    {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(LIST_WIDTH_BESIDE_WEEK),
                Constraint::Length(super::week::PANEL_WIDTH),
            ])
            .split(area);
        frame.render_widget(Paragraph::new(week.panel_lines()), columns[1]);
        (columns[0], None)
    } else {
        (area, Some(&week))
    };

    // Quests live at the top of the lobby, not in a modal: they are all
    // arcade quests, so they belong where the games are launched. Short
    // terminals drop the strip before the game list loses room.
    let strip_height = crate::app::hub::dailies::ui::arcade_strip_height(view.quest_state);
    let content_area = if area.height >= strip_height + 13 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(strip_height), Constraint::Min(0)])
            .split(area);
        crate::app::hub::dailies::ui::draw_arcade_strip(frame, rows[0], view.quest_state);
        rows[1]
    } else {
        area
    };

    // The week the lobby has no panel for: a block above the daily cards,
    // fixed like the strip so the list's scroll never carries it off, and
    // dropped the same way when it would leave the list short.
    let content_area = match week_inline {
        Some(inline) => {
            let lines = inline.lobby_lines(content_area.width.saturating_sub(LIST_INDENT));
            let height = lines.len() as u16 + 1;
            if content_area.height >= height + WEEK_MIN_LIST_ROWS {
                let rows = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Length(height), Constraint::Min(0)])
                    .split(content_area);
                let block = Rect {
                    x: rows[0].x + LIST_INDENT,
                    width: rows[0].width.saturating_sub(LIST_INDENT),
                    ..rows[0]
                };
                frame.render_widget(Paragraph::new(lines), block);
                rows[1]
            } else {
                content_area
            }
        }
        None => content_area,
    };

    // No banner art above the list: with the quest strip on top, every row
    // belongs to the games, and small terminals never had the headroom.
    draw_game_list(frame, content_area, view, week.days[0].rung);

    if view.arcade.solvers_open
        && let LobbyCard::Game(ArcadeGame::Puzzle(game)) = view.arcade.game_selection
    {
        let roster = view
            .today_solvers()
            .roster(chrono::Utc::now().date_naive(), game);
        draw_solvers_modal(frame, content_area, game, view.username, &roster);
    }

    draw_rules_card(frame, content_area, view);
}

/// Columns the rules card is drawn at, borders included.
const RULES_CARD_WIDTH: u16 = 62;

/// The card's last line. The same on every game: the card is the only thing
/// listening while it is up (`input.rs::owns_input`).
const RULES_CARD_CLOSE: &str = "! / q / Esc closes";

/// The `!` rules card of the selected game, over the lobby or over the
/// board: the bold title, the game's page from `super::rules`, then the dim
/// close line, in an amber frame. One card for the whole roster, since a
/// lobby row carries no description and this is where the rules are read.
/// The frame is as tall as its wrapped text, clipped to `area`.
fn draw_rules_card(frame: &mut Frame, area: Rect, view: &ArcadeHubView<'_>) {
    if !view.arcade.rules_open {
        return;
    }
    let field = view.field.state;
    // Over the board, the rules of the board on show, which may be one
    // paged back to; over the lobby, of the one that stands.
    let game = match view.arcade.is_playing_game {
        true => field.game(),
        false => field.standing_game(),
    };
    let rules = super::rules::rules_for(view.arcade.game_selection, field.rules(), game);
    let mut lines = vec![
        Line::from(Span::styled(
            rules.title,
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    lines.extend(rules.body);
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        RULES_CARD_CLOSE,
        Style::default().fg(theme::TEXT_DIM()),
    )));
    let card = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .style(Style::default().fg(theme::TEXT_DIM()).bg(Color::Reset))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::AMBER_GLOW())),
        );
    let width = RULES_CARD_WIDTH.min(area.width);
    let height = card.line_count(width.saturating_sub(2)) as u16;
    let modal = centered_rect(area, width, height);
    frame.render_widget(Clear, modal);
    frame.render_widget(card, modal);
}

fn draw_puzzle(
    frame: &mut Frame,
    area: Rect,
    view: &ArcadeHubView<'_>,
    puzzle: DailyPuzzle,
    show_bottom_bar: bool,
    terminal_images: &mut TerminalImageFrame,
) {
    match puzzle {
        DailyPuzzle::LeWord => {
            super::le_word::ui::draw_game(frame, area, view.le_word_state, show_bottom_bar)
        }
        DailyPuzzle::RubiksCube => {
            super::rubiks_cube::ui::draw_game(frame, area, view.rubiks_cube_state, show_bottom_bar)
        }
        DailyPuzzle::SlidingPuzzle => super::sliding_puzzle::ui::draw_game(
            frame,
            area,
            view.sliding_puzzle_state,
            show_bottom_bar,
        ),
        DailyPuzzle::Sudoku => {
            super::sudoku::ui::draw_game(frame, area, view.sudoku_state, show_bottom_bar)
        }
        DailyPuzzle::Nonogram => {
            super::nonogram::ui::draw_game(frame, area, view.nonogram_state, show_bottom_bar)
        }
        DailyPuzzle::Minesweeper => {
            super::minesweeper::ui::draw_game(frame, area, view.minesweeper_state, show_bottom_bar)
        }
        DailyPuzzle::Solitaire => {
            super::solitaire::ui::draw_game(frame, area, view.solitaire_state, show_bottom_bar)
        }
        DailyPuzzle::Netwalk => {
            super::netwalk::ui::draw_game(frame, area, view.netwalk_state, show_bottom_bar)
        }
        DailyPuzzle::ChessPuzzle => super::chess_puzzle::ui::draw_game(
            frame,
            area,
            view.chess_puzzle_state,
            show_bottom_bar,
            view.image_protocol,
            terminal_images,
        ),
        DailyPuzzle::WordWheel => {
            super::word_wheel::ui::draw_game(frame, area, view.word_wheel_state, show_bottom_bar)
        }
        DailyPuzzle::Quartets => {
            super::quartets::ui::draw_game(frame, area, view.quartets_state, show_bottom_bar)
        }
    }
}

fn draw_score_game(
    frame: &mut Frame,
    area: Rect,
    view: &ArcadeHubView<'_>,
    game: ScoreGame,
    show_bottom_bar: bool,
) {
    match game {
        ScoreGame::TwentyFortyEight => super::twenty_forty_eight::ui::draw_game(
            frame,
            area,
            view.twenty_forty_eight_state,
            show_bottom_bar,
        ),
        ScoreGame::Lateris => {
            super::tetris::ui::draw_game(frame, area, view.tetris_state, show_bottom_bar)
        }
        ScoreGame::Snake => {
            super::snake::ui::draw_game(frame, area, view.snake_state, show_bottom_bar)
        }
        ScoreGame::Traffic => {
            super::traffic::ui::draw_game(frame, area, view.traffic_state, show_bottom_bar)
        }
    }
}

/// Everyone who solved `game` today, one block per tier, hardest first.
/// Names flow as a wrapped list in the day's shuffled order; the viewer's
/// own name is lit. Sized to its text, clipped to the area.
fn draw_solvers_modal(
    frame: &mut Frame,
    area: Rect,
    game: DailyPuzzle,
    own_username: &str,
    roster: &Roster,
) {
    const MAX_WIDTH: u16 = 64;
    const MIN_WIDTH: u16 = 36;
    let popup_w = MAX_WIDTH
        .min(area.width.saturating_sub(2))
        .max(MIN_WIDTH.min(area.width));
    let text_w = popup_w.saturating_sub(4) as usize;

    let mut lines: Vec<Line<'static>> = Vec::new();
    for (i, tier) in roster.tiers.iter().enumerate() {
        if i > 0 {
            lines.push(Line::from(""));
        }
        let solved = match tier.names.len() {
            0 => "nobody yet".to_string(),
            1 => "1 solved".to_string(),
            n => format!("{n} solved"),
        };
        lines.push(Line::from(vec![
            Span::styled(
                tier.difficulty_key.to_string(),
                Style::default()
                    .fg(theme::AMBER())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" · {} chips · ", tier.chips),
                Style::default().fg(theme::TEXT_DIM()),
            ),
            Span::styled(solved, Style::default().fg(theme::TEXT())),
        ]));
        for row in wrap_names(&tier.names, text_w) {
            let mut spans: Vec<Span<'static>> = vec![Span::raw("  ")];
            for (j, name) in row.into_iter().enumerate() {
                if j > 0 {
                    spans.push(Span::styled(", ", Style::default().fg(theme::TEXT_DIM())));
                }
                let style = if name == own_username {
                    Style::default()
                        .fg(theme::SUCCESS())
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme::TEXT())
                };
                spans.push(Span::styled(name, style));
            }
            lines.push(Line::from(spans));
        }
    }
    lines.push(Line::from(""));
    lines.push(crate::app::common::primitives::hint_line(&[
        ("Esc", "close"),
        ("", "order shuffled daily, nobody is first"),
    ]));

    let popup_h = (lines.len() as u16 + 2).min(area.height);
    let popup = centered_rect(area, popup_w, popup_h);
    let title = format!(" {} · {} solved today ", game.title(), roster.total);
    let block = Block::default()
        .title(title)
        .title_style(
            Style::default()
                .fg(theme::TEXT())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(Style::default().bg(theme::BG_CANVAS()));
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        Rect {
            x: inner.x + 1,
            y: inner.y,
            width: inner.width.saturating_sub(1),
            height: inner.height,
        },
    );
}

/// Greedy rows of names that fit `width` cells joined by `, `, two cells of
/// indent already taken off. A name longer than the row gets a row alone.
fn wrap_names(names: &[String], width: usize) -> Vec<Vec<String>> {
    let width = width.saturating_sub(2).max(1);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut used = 0usize;
    for name in names {
        let cells = text_layout::width(name);
        if !row.is_empty() && used + 2 + cells > width {
            rows.push(std::mem::take(&mut row));
        }
        used = if row.is_empty() {
            cells
        } else {
            used + 2 + cells
        };
        row.push(name.clone());
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// Whether the board the first-visit tour lends draws at all in the Arcade
/// page `area`, for the tour's gate and its header.
pub(crate) fn lent_board_fits(area: Rect) -> bool {
    super::netwalk::ui::lent_board_fits(area)
}

/// The lobby's list, today's `rung` starred on its card.
fn draw_game_list(frame: &mut Frame, area: Rect, view: &ArcadeHubView<'_>, rung: Rung) {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let selection = view.arcade.game_selection;
    let mut selected_line: usize = 0;

    // The one board everybody is on comes first: it is the only card whose
    // state somebody else may have changed since the last visit.
    push_game_section(&mut lines, "─── Shared Games ───");
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            format!(
                "One board for everyone. {} moves a day.",
                crate::app::field::board::FieldRules::HOUSE.daily_opens
            ),
            Style::default().fg(theme::TEXT_DIM()),
        ),
    ]));
    lines.push(Line::from(""));
    draw_game_entry(
        &mut lines,
        &mut selected_line,
        selection,
        GameEntry {
            card: LobbyCard::Field,
            name: crate::app::field::ui::title(view.field.state.standing_game()),
            selected_style: Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
            normal_style: Style::default().fg(theme::TEXT()),
            status: crate::app::field::ui::card_status(&view.field),
            label_width: 16,
        },
    );

    push_game_section(&mut lines, "─── Daily Games ───");
    lines.push(Line::from(""));

    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            "Win each daily once per UTC day for chips.",
            Style::default().fg(theme::TEXT_DIM()),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            " s ",
            Style::default()
                .fg(theme::BG_SELECTION())
                .bg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            "Share your day card",
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("   "),
        Span::styled(
            " ! ",
            Style::default()
                .fg(theme::BG_SELECTION())
                .bg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            "Rules",
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(""));

    let today = view.today_solvers();
    let show_hint = area.width >= SOLVERS_HINT_MIN_WIDTH;
    for puzzle in DailyPuzzle::ALL.iter().copied() {
        let available = daily_available(puzzle, view.nonogram_state);
        let game = LobbyCard::Game(ArcadeGame::Puzzle(puzzle));
        let title_style = Style::default()
            .fg(theme::TEXT_BRIGHT())
            .add_modifier(Modifier::BOLD);
        let normal_style = if available {
            Style::default().fg(theme::TEXT())
        } else {
            Style::default().fg(theme::TEXT_MUTED())
        };
        let status = if available {
            let mut status = Vec::new();
            if puzzle == rung.puzzle {
                status.push(Span::styled(
                    format!("{STAR_GLYPH} "),
                    Style::default().fg(theme::AMBER()),
                ));
            }
            status.extend(card_status_spans(
                view,
                &today,
                puzzle,
                show_hint && game == selection,
            ));
            status
        } else {
            vec![Span::styled(
                "Coming Soon",
                Style::default().fg(theme::TEXT_DIM()),
            )]
        };

        draw_game_entry(
            &mut lines,
            &mut selected_line,
            selection,
            GameEntry {
                card: game,
                name: puzzle.title(),
                selected_style: title_style,
                normal_style,
                status,
                label_width: 16,
            },
        );
    }

    push_game_section(&mut lines, "─── Score Games ───");
    lines.push(Line::from(""));

    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            "Grab a spot on the leaderboard page.",
            Style::default().fg(theme::TEXT_DIM()),
        ),
    ]));
    lines.push(Line::from(""));

    for game in ScoreGame::ALL.iter().copied() {
        draw_game_entry(
            &mut lines,
            &mut selected_line,
            selection,
            GameEntry {
                card: LobbyCard::Game(ArcadeGame::Score(game)),
                name: game.title(),
                selected_style: Style::default()
                    .fg(theme::TEXT_BRIGHT())
                    .add_modifier(Modifier::BOLD),
                normal_style: Style::default().fg(theme::TEXT()),
                status: vec![Span::styled(
                    score_best(view, game),
                    Style::default().fg(theme::SUCCESS()),
                )],
                label_width: 16,
            },
        );
    }

    // Scroll so the selected game stays at the vertical center of the
    // viewport: nothing moves until the selection passes the midpoint, so
    // the list's head is in view while the first card is selected.
    let visible = area.height as usize;
    let midpoint = visible / 2;
    let scroll_y = if visible >= lines.len() {
        0
    } else {
        selected_line
            .saturating_sub(midpoint)
            .min(lines.len().saturating_sub(visible))
    };

    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((scroll_y as u16, 0));

    let layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(LIST_INDENT), Constraint::Min(0)])
        .split(area);

    frame.render_widget(paragraph, layout[1]);
}

/// A score game's lobby card carries only what changes: the player's best.
/// How a game is played lives on its own `!` rules page (`DESIGN_GUIDE.md`
/// §4.5), never on the row.
fn score_best(view: &ArcadeHubView<'_>, game: ScoreGame) -> String {
    match game {
        ScoreGame::TwentyFortyEight => format!(
            "Best {}",
            view.twenty_forty_eight_state
                .best_score
                .max(view.twenty_forty_eight_state.score)
        ),
        ScoreGame::Lateris => format!("Best {}", view.tetris_state.best_score),
        ScoreGame::Snake => format!("Best {}", view.snake_state.best_score),
        ScoreGame::Traffic => {
            if view.traffic_state.best_score > 0 {
                format!("Best {:>11}", view.traffic_state.best_score)
            } else {
                "No runs yet".to_string()
            }
        }
    }
}

fn push_game_section(lines: &mut Vec<Line<'static>>, title: &str) {
    lines.push(Line::from(Span::styled(
        title.to_string(),
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD),
    )));
}

/// A daily card's status: the tier marks, then today's solver count and,
/// on the selected card, the key that opens the roster.
fn card_status_spans(
    view: &ArcadeHubView<'_>,
    today: &TodaySolvers<'_>,
    game: DailyPuzzle,
    with_hint: bool,
) -> Vec<Span<'static>> {
    let mut status =
        daily_reward_status_spans(view.daily_completion, view.session_daily_completion, game);
    status.extend(solved_count_spans(today.solved_count(game), with_hint));
    status
}

/// ` · 14 solved`, dim, plus ` [o who]` when this is the selected card.
fn solved_count_spans(solved: usize, with_hint: bool) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(
        format!(" · {solved} solved"),
        Style::default().fg(theme::TEXT_DIM()),
    )];
    if with_hint {
        spans.push(Span::styled(" [", Style::default().fg(theme::TEXT_DIM())));
        spans.push(Span::styled("o", Style::default().fg(theme::AMBER())));
        spans.push(Span::styled(
            " who]",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }
    spans
}

/// One `✓chips`/`✗chips` span per tier of `game.tiers()`, easiest first. A
/// tier is done when either the leaderboard snapshot or this session's own
/// wins (`SessionDailyWins`) say so; the snapshot catches up within a
/// refresh, the session mark is instant.
fn daily_reward_status_spans(
    status: Option<&DailyCompletionStatus>,
    session_status: Option<&DailyCompletionStatus>,
    game: DailyPuzzle,
) -> Vec<Span<'static>> {
    let tiers = game.tiers().list();
    let mut spans: Vec<Span<'static>> = Vec::with_capacity(tiers.len() * 2);
    for (i, (difficulty_key, tier)) in tiers.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" "));
        }
        let done = [status, session_status]
            .into_iter()
            .flatten()
            .any(|s| s.completed_difficulty(game, difficulty_key));
        let (glyph, style) = if done {
            ("✓", Style::default().fg(theme::SUCCESS()))
        } else {
            ("✗", Style::default().fg(theme::TEXT_DIM()))
        };
        spans.push(Span::styled(format!("{glyph}{}", tier.chips()), style));
    }
    spans
}

struct GameEntry<'a> {
    card: LobbyCard,
    name: &'a str,
    selected_style: Style,
    normal_style: Style,
    status: Vec<Span<'static>>,
    label_width: usize,
}

fn draw_game_entry(
    lines: &mut Vec<Line<'static>>,
    selected_line: &mut usize,
    selection: LobbyCard,
    entry: GameEntry<'_>,
) {
    let is_selected = entry.card == selection;
    if is_selected {
        *selected_line = lines.len();
    }

    let title_style = if is_selected {
        entry.selected_style
    } else {
        entry.normal_style
    };
    let mut title_line = vec![
        Span::styled(if is_selected { "> " } else { "  " }, title_style),
        Span::styled(format!("[ {} ]", entry.name), title_style),
    ];
    let padding_len = entry
        .label_width
        .saturating_sub(text_layout::width(entry.name) + 4);
    title_line.push(Span::raw(" ".repeat(padding_len.max(1))));
    title_line.extend(entry.status);
    lines.push(Line::from(title_line));
    lines.push(Line::from(""));
}
