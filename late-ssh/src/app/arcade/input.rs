use late_core::models::leaderboard::{ArcadeGame, DailyPuzzle, ScoreGame};
use ratatui::layout::Rect;

use crate::app::arcade::share::{self, ShareCard, ShareCardKind, ShareFormat};
use crate::app::arcade::state::LobbyCard;
use crate::app::common::primitives::{Banner, Screen};
use crate::app::state::App;

/// Where `selection` sits in `order`, the lobby order. Every card is in it:
/// `LobbyCard::all()` is the shared board and the rosters.
fn lobby_position(order: &[LobbyCard], selection: LobbyCard) -> usize {
    order
        .iter()
        .position(|card| *card == selection)
        .expect("every card is in the lobby")
}

fn next_lobby_selection(selection: LobbyCard) -> LobbyCard {
    let order: Vec<LobbyCard> = LobbyCard::all().collect();
    let position = lobby_position(&order, selection);
    order[(position + 1) % order.len()]
}

fn prev_lobby_selection(selection: LobbyCard) -> LobbyCard {
    let order: Vec<LobbyCard> = LobbyCard::all().collect();
    let position = lobby_position(&order, selection);
    order[(position + order.len() - 1) % order.len()]
}

/// Esc, `q` and `Q` close a board, except where the game types letters.
fn closes_board(byte: u8) -> bool {
    matches!(byte, 0x1B | b'q' | b'Q')
}

pub fn handle_key(app: &mut App, byte: u8) -> bool {
    // The rules card owns the Arcade while it is up, lobby or board alike:
    // `!`, `q` and Esc put it away, `?` trades it for the global guide, and
    // nothing else gets through to the game behind it.
    if app.arcade.rules_open {
        if byte == b'?' {
            app.arcade.rules_open = false;
            crate::app::input::open_guide_globally(app);
            return true;
        }
        if byte == b'!' || closes_board(byte) {
            app.arcade.rules_open = false;
        }
        return true;
    }
    if byte == b'!' {
        app.arcade.rules_open = true;
        return true;
    }

    if app.arcade.is_playing_game {
        // Backtick hops the workspace cycle out of daily puzzles. Real-time
        // games (Lateris, Snake, Traffic) and personal (non-daily) boards
        // are not stops and keep the byte for themselves.
        if byte == b'`' && crate::app::workspace::arcade::active_daily_stop(app).is_some() {
            return crate::app::workspace::cycle::cycle_game_workspace(app);
        }
        // A finished daily offers its share card on `s`. Only then: while a
        // board is open the byte is the game's (a Le Word letter).
        if byte == b's'
            && let Some((kind, card)) = active_daily_card(app)
        {
            share_card(app, kind, &card);
            return true;
        }
        return match app.arcade.game_selection {
            LobbyCard::Field => handle_field_key(app, byte),
            LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => handle_puzzle_key(app, puzzle, byte),
            LobbyCard::Game(ArcadeGame::Score(game)) => handle_score_key(app, game, byte),
        };
    }

    // Lobby mode. The solvers roster owns the lobby while it is open: Esc
    // or `o` closes it, j/k move it to the next card, nothing else gets
    // through (Enter must not launch the game behind it).
    if app.arcade.solvers_open {
        match byte {
            0x1B | b'o' | b'O' => app.arcade.solvers_open = false,
            b'j' | b'J' => {
                app.arcade.game_selection = next_lobby_selection(app.arcade.game_selection)
            }
            b'k' | b'K' => {
                app.arcade.game_selection = prev_lobby_selection(app.arcade.game_selection)
            }
            _ => {}
        }
        return true;
    }
    if byte == b's' {
        let card = day_card(app);
        share_card(app, ShareCardKind::Day, &card);
        return true;
    }
    match byte {
        b'j' | b'J' => {
            app.arcade.game_selection = next_lobby_selection(app.arcade.game_selection);
            true
        }
        b'k' | b'K' => {
            app.arcade.game_selection = prev_lobby_selection(app.arcade.game_selection);
            true
        }
        b'o' | b'O' if selected_daily_is_available(app) => {
            app.arcade.solvers_open = true;
            true
        }
        b'\r' | b'\n' => {
            launch_selected(app);
            true
        }
        _ => false,
    }
}

/// Keys on the shared board. Backtick always hops: the board is a stop while
/// it waits on the player, and from it the key walks on like from any
/// other.
fn handle_field_key(app: &mut App, byte: u8) -> bool {
    if closes_board(byte) {
        app.arcade.is_playing_game = false;
        return true;
    }
    if byte == b'`' {
        return crate::app::workspace::cycle::cycle_game_workspace(app);
    }
    crate::app::field::input::handle_key(&mut app.field, byte)
}

/// Keys on an open daily board.
fn handle_puzzle_key(app: &mut App, puzzle: DailyPuzzle, byte: u8) -> bool {
    match puzzle {
        DailyPuzzle::LeWord => {
            if byte == b'?' {
                crate::app::input::open_guide_globally(app);
                return true;
            }
            // Le Word is a text-entry game where `q`/`Q` are valid letters,
            // so only `Esc` exits to the lobby; `q`/`Q` fall through to the
            // letter handler below.
            if byte == 0x1B {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::le_word::input::handle_key(&mut app.le_word_state, byte)
        }
        DailyPuzzle::RubiksCube => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            app.rubiks_cube_state.ensure_current_daily();
            super::rubiks_cube::input::handle_key(&mut app.rubiks_cube_state, byte)
        }
        DailyPuzzle::SlidingPuzzle => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::sliding_puzzle::input::handle_key(&mut app.sliding_puzzle_state, byte)
        }
        DailyPuzzle::Sudoku => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::sudoku::input::handle_key(&mut app.sudoku_state, byte)
        }
        DailyPuzzle::Nonogram => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::nonogram::input::handle_key(&mut app.nonogram_state, byte)
        }
        DailyPuzzle::Minesweeper => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::minesweeper::input::handle_key(&mut app.minesweeper_state, byte)
        }
        DailyPuzzle::Solitaire => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::solitaire::input::handle_key(&mut app.solitaire_state, byte)
        }
        DailyPuzzle::Spider => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::spider::input::handle_key(&mut app.spider_state, byte)
        }
        DailyPuzzle::Netwalk => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::netwalk::input::handle_key(&mut app.netwalk_state, byte)
        }
        DailyPuzzle::ChessPuzzle => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::chess_puzzle::input::handle_key(&mut app.chess_puzzle_state, byte)
        }
        DailyPuzzle::WordWheel => {
            if byte == b'?' {
                crate::app::input::open_guide_globally(app);
                return true;
            }
            // Word Wheel types letters, `q` among them, so only `Esc`
            // leaves, as in Le Word.
            if byte == 0x1B {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::word_wheel::input::handle_key(&mut app.word_wheel_state, byte)
        }
        DailyPuzzle::Quartets => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::quartets::input::handle_key(&mut app.quartets_state, byte)
        }
    }
}

/// Keys on an open score-game run.
fn handle_score_key(app: &mut App, game: ScoreGame, byte: u8) -> bool {
    match game {
        ScoreGame::TwentyFortyEight => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            if byte == b'`' {
                // Personal board: backtick jumps to the dashboard (the
                // bottom-bar "dashboard" hint) rather than cycling stops.
                app.arcade.is_playing_game = false;
                app.set_screen(Screen::Dashboard);
                return true;
            }
            super::twenty_forty_eight::input::handle_key(&mut app.twenty_forty_eight_state, byte)
        }
        ScoreGame::Lateris => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::tetris::input::handle_key(&mut app.tetris_state, byte)
        }
        ScoreGame::Snake => {
            if closes_board(byte) {
                app.snake_state.persist_progress();
                app.arcade.is_playing_game = false;
                return true;
            }
            super::snake::input::handle_key(&mut app.snake_state, byte)
        }
        ScoreGame::Traffic => {
            if closes_board(byte) {
                app.arcade.is_playing_game = false;
                return true;
            }
            super::traffic::input::handle_key(&mut app.traffic_state, byte)
        }
    }
}

/// Enter on a lobby card opens its board, unless it is a daily that cannot
/// be played today.
fn launch_selected(app: &mut App) {
    match app.arcade.game_selection {
        LobbyCard::Field => open_field(app),
        LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => {
            if !super::ui::daily_available(puzzle, &app.nonogram_state) {
                return;
            }
            match puzzle {
                // Sudoku generates its boards off-thread on first open.
                DailyPuzzle::Sudoku => app.sudoku_state.ensure_loaded(),
                DailyPuzzle::LeWord
                | DailyPuzzle::RubiksCube
                | DailyPuzzle::SlidingPuzzle
                | DailyPuzzle::Nonogram
                | DailyPuzzle::Minesweeper
                | DailyPuzzle::Solitaire
                | DailyPuzzle::Spider
                | DailyPuzzle::Netwalk
                | DailyPuzzle::ChessPuzzle
                | DailyPuzzle::WordWheel
                | DailyPuzzle::Quartets => {}
            }
            app.arcade.is_playing_game = true;
        }
        LobbyCard::Game(ArcadeGame::Score(_)) => app.arcade.is_playing_game = true,
    }
}

/// The shared board as the open Arcade board, the way Enter on its card opens
/// it. The backtick cycle's stop opens it through here too; the caller
/// switches the screen.
pub(crate) fn open_field(app: &mut App) {
    app.field.enter();
    app.arcade.game_selection = LobbyCard::Field;
    app.arcade.solvers_open = false;
    app.arcade.is_playing_game = true;
}

/// Today's Minesweeper at one difficulty as the open Arcade board: the
/// puzzle the box after the tour offers. The caller switches the screen.
pub(crate) fn open_daily_minesweeper(app: &mut App, difficulty: usize) {
    app.minesweeper_state.ensure_current_daily();
    app.minesweeper_state.open_daily(difficulty);
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Minesweeper));
    app.arcade.solvers_open = false;
    app.arcade.is_playing_game = true;
}

/// The board the first-visit tour borrows: today's Netwalk daily at its
/// easiest difficulty, opened as the active Arcade game the way Enter on
/// its lobby card opens it, so the win it produces is a real one (the win
/// task runs, the chips land, the quest ticks when Netwalk is drawn, the
/// solvers roster gains the name). The tour's gate feeds it through
/// `lent_board_key` and `lent_board_arrow`, and reads
/// `netwalk_state.is_solved()` to let the newcomer go.
pub(crate) fn open_lent_board(app: &mut App) {
    app.netwalk_state.ensure_current_daily();
    app.netwalk_state.open_lent_daily();
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Netwalk));
    app.arcade.solvers_open = false;
    app.arcade.is_playing_game = true;
}

/// Put the lent board away: back to the Arcade lobby, the board kept as it
/// stands.
pub(crate) fn close_lent_board(app: &mut App) {
    app.arcade.is_playing_game = false;
}

/// A key on the lent board, the board's own moves only.
pub(crate) fn lent_board_key(app: &mut App, byte: u8) -> bool {
    super::netwalk::input::handle_lent_key(&mut app.netwalk_state, byte)
}

/// An arrow on the lent board.
pub(crate) fn lent_board_arrow(app: &mut App, key: u8) -> bool {
    super::netwalk::input::handle_arrow(&mut app.netwalk_state, key)
}

/// The selected card is a daily that can be played today, so it has a
/// roster to show.
fn selected_daily_is_available(app: &App) -> bool {
    match app.arcade.game_selection {
        LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => {
            super::ui::daily_available(puzzle, &app.nonogram_state)
        }
        LobbyCard::Field | LobbyCard::Game(ArcadeGame::Score(_)) => false,
    }
}

/// Whether the Arcade page owns every key, arrow and click, the global keys
/// included: an open board, or a rules card over the lobby. `app/input.rs`
/// asks before it routes anything of its own on this page.
pub(crate) fn owns_input(app: &App) -> bool {
    app.arcade.is_playing_game || app.arcade.rules_open
}

/// Whether Esc on the Arcade page belongs to this domain: an open board,
/// the lobby's solvers roster, or a rules card over either. `app/input.rs`
/// asks before treating Esc as the page's.
pub(crate) fn claims_escape(app: &App) -> bool {
    app.arcade.is_playing_game || app.arcade.solvers_open || app.arcade.rules_open
}

/// The share card of the daily on screen, once it is finished.
fn active_daily_card(app: &App) -> Option<(ShareCardKind, ShareCard)> {
    match app.arcade.game_selection {
        LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => {
            daily_share(app, puzzle).map(|card| (ShareCardKind::Daily(puzzle), card))
        }
        LobbyCard::Field | LobbyCard::Game(ArcadeGame::Score(_)) => None,
    }
}

/// A daily's share card from its game's pure `share.rs`: `None` until the
/// board is finished, and always on a personal board.
fn daily_share(app: &App, puzzle: DailyPuzzle) -> Option<ShareCard> {
    match puzzle {
        DailyPuzzle::LeWord => super::le_word::share::from_state(&app.le_word_state),
        DailyPuzzle::RubiksCube => super::rubiks_cube::share::from_state(&app.rubiks_cube_state),
        DailyPuzzle::SlidingPuzzle => {
            super::sliding_puzzle::share::from_state(&app.sliding_puzzle_state)
        }
        DailyPuzzle::Sudoku => super::sudoku::share::from_state(&app.sudoku_state),
        DailyPuzzle::Nonogram => super::nonogram::share::from_state(&app.nonogram_state),
        DailyPuzzle::Minesweeper => super::minesweeper::share::from_state(&app.minesweeper_state),
        DailyPuzzle::Solitaire => super::solitaire::share::from_state(&app.solitaire_state),
        DailyPuzzle::Spider => super::spider::share::from_state(&app.spider_state),
        DailyPuzzle::Netwalk => super::netwalk::share::from_state(&app.netwalk_state),
        DailyPuzzle::ChessPuzzle => super::chess_puzzle::share::from_state(&app.chess_puzzle_state),
        DailyPuzzle::WordWheel => super::word_wheel::share::from_state(&app.word_wheel_state),
        DailyPuzzle::Quartets => super::quartets::share::from_state(&app.quartets_state),
    }
}

/// Today's day card: the leaderboard snapshot's completion marks OR'd
/// with this session's own wins, so a puzzle solved a moment ago counts.
pub(crate) fn day_card(app: &App) -> ShareCard {
    let today = chrono::Utc::now().date_naive();
    let snapshot = app
        .leaderboard
        .user_daily_statuses
        .on(today)
        .get(&app.user_id);
    let session = app.session_daily_wins.today();
    let quests = app.quest_state.snapshot();
    share::day_card(
        today,
        |puzzle| {
            snapshot.is_some_and(|s| s.completed(puzzle))
                || session.is_some_and(|s| s.completed(puzzle))
        },
        quests.daily_streak.consecutive_days,
        quests.rung_stars,
    )
}

/// Copy a rendered card to the clipboard, then count it. The one place a
/// card leaves the session, so the banner and the metric live here.
fn share_card(app: &mut App, kind: ShareCardKind, card: &ShareCard) {
    app.pending_clipboard = Some(share::render(card, ShareFormat::Emoji));
    app.banner = Some(Banner::success("Card copied. Paste it anywhere."));
    crate::metrics::record_share_card(kind);
}

pub fn handle_arrow(app: &mut App, key: u8) -> bool {
    if app.arcade.rules_open {
        return true;
    }
    if app.arcade.is_playing_game {
        return match app.arcade.game_selection {
            LobbyCard::Field => crate::app::field::input::handle_arrow(&mut app.field, key),
            LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => handle_puzzle_arrow(app, puzzle, key),
            LobbyCard::Game(ArcadeGame::Score(game)) => handle_score_arrow(app, game, key),
        };
    }

    // Lobby mode
    match key {
        b'A' => {
            // Up
            app.arcade.game_selection = prev_lobby_selection(app.arcade.game_selection);
            true
        }
        b'B' => {
            // Down
            app.arcade.game_selection = next_lobby_selection(app.arcade.game_selection);
            true
        }
        _ => false,
    }
}

fn handle_puzzle_arrow(app: &mut App, puzzle: DailyPuzzle, key: u8) -> bool {
    match puzzle {
        DailyPuzzle::LeWord => super::le_word::input::handle_arrow(&mut app.le_word_state, key),
        DailyPuzzle::RubiksCube => {
            app.rubiks_cube_state.ensure_current_daily();
            super::rubiks_cube::input::handle_arrow(&mut app.rubiks_cube_state, key)
        }
        DailyPuzzle::SlidingPuzzle => {
            super::sliding_puzzle::input::handle_arrow(&mut app.sliding_puzzle_state, key)
        }
        DailyPuzzle::Sudoku => super::sudoku::input::handle_arrow(&mut app.sudoku_state, key),
        DailyPuzzle::Nonogram => super::nonogram::input::handle_arrow(&mut app.nonogram_state, key),
        DailyPuzzle::Minesweeper => {
            super::minesweeper::input::handle_arrow(&mut app.minesweeper_state, key)
        }
        DailyPuzzle::Solitaire => {
            super::solitaire::input::handle_arrow(&mut app.solitaire_state, key)
        }
        DailyPuzzle::Spider => super::spider::input::handle_arrow(&mut app.spider_state, key),
        DailyPuzzle::Netwalk => super::netwalk::input::handle_arrow(&mut app.netwalk_state, key),
        DailyPuzzle::ChessPuzzle => {
            super::chess_puzzle::input::handle_arrow(&mut app.chess_puzzle_state, key)
        }
        DailyPuzzle::WordWheel => {
            super::word_wheel::input::handle_arrow(&mut app.word_wheel_state, key)
        }
        DailyPuzzle::Quartets => super::quartets::input::handle_arrow(&mut app.quartets_state, key),
    }
}

fn handle_score_arrow(app: &mut App, game: ScoreGame, key: u8) -> bool {
    match game {
        ScoreGame::TwentyFortyEight => {
            super::twenty_forty_eight::input::handle_arrow(&mut app.twenty_forty_eight_state, key)
        }
        ScoreGame::Lateris => super::tetris::input::handle_arrow(&mut app.tetris_state, key),
        ScoreGame::Snake => super::snake::input::handle_arrow(&mut app.snake_state, key),
        ScoreGame::Traffic => super::traffic::input::handle_arrow(&mut app.traffic_state, key),
    }
}

pub(crate) fn handle_event(app: &mut App, event: &crate::app::input::ParsedInput) -> bool {
    let crate::app::input::ParsedInput::Mouse(mouse) = event else {
        return false;
    };
    if app.arcade.rules_open {
        return true;
    }

    let area = arcade_content_area(app);
    let game = match app.arcade.game_selection {
        // The shared board finds a click by where it last drew the board.
        LobbyCard::Field => return crate::app::field::input::handle_mouse(&mut app.field, *mouse),
        LobbyCard::Game(game) => game,
    };
    match game {
        ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle) => {
            super::sliding_puzzle::input::handle_mouse(&mut app.sliding_puzzle_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::LeWord) => {
            super::le_word::input::handle_mouse(&mut app.le_word_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::Solitaire) => {
            super::solitaire::input::handle_mouse(&mut app.solitaire_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::Spider) => {
            super::spider::input::handle_mouse(&mut app.spider_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::Minesweeper) => {
            super::minesweeper::input::handle_mouse(&mut app.minesweeper_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::Netwalk) => {
            super::netwalk::input::handle_mouse(&mut app.netwalk_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::ChessPuzzle) => {
            super::chess_puzzle::input::handle_mouse(&mut app.chess_puzzle_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::WordWheel) => {
            super::word_wheel::input::handle_mouse(&mut app.word_wheel_state, area, *mouse)
        }
        ArcadeGame::Puzzle(DailyPuzzle::Quartets) => {
            super::quartets::input::handle_mouse(&mut app.quartets_state, area, *mouse)
        }
        ArcadeGame::Puzzle(
            DailyPuzzle::RubiksCube | DailyPuzzle::Sudoku | DailyPuzzle::Nonogram,
        ) => false,
        // The score games are keyboard-only.
        ArcadeGame::Score(
            ScoreGame::TwentyFortyEight
            | ScoreGame::Lateris
            | ScoreGame::Snake
            | ScoreGame::Traffic,
        ) => false,
    }
}

fn arcade_content_area(app: &App) -> Rect {
    // Mouse coordinates must land on the same cells the draw path used, so
    // this reads the shared definition rather than re-deriving the layout.
    app.content_area()
}

#[cfg(test)]
#[path = "input_test.rs"]
mod input_test;
