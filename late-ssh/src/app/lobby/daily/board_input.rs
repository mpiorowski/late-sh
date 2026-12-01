//! Input for the full-screen daily board. Keyboard mirrors table chess
//! (arrows/wasd + Space/Enter, `r` resign, `p` piece graphics); clicks map
//! through the geometry the last render recorded. The embedded match chat
//! owns its keys first, exactly like the active-room split: `i`/`j`/`k`
//! route to chat (except on a pool board while its resign prompt is open, or
//! `j`/`k` while a stroke is armed or the foul dialog is up), and the
//! message-action keys route to chat while a match-chat message is selected.

use crate::app::games::chess_core::{board_ui, types::ChessPieceRenderMode};
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput};
use crate::app::lobby::daily::games::DailyGame;
use crate::app::lobby::daily::state::BoardEntry;
use crate::app::state::App;

/// Route one event to the board. Returns true when consumed.
pub(crate) fn handle_event(app: &mut App, event: &ParsedInput) -> bool {
    let consumed = match event {
        ParsedInput::Byte(byte) => handle_key(app, *byte),
        ParsedInput::Char(ch) if ch.is_ascii() => handle_key(app, *ch as u8),
        ParsedInput::Arrow(key) => {
            handle_arrow(app, *key);
            true
        }
        ParsedInput::Mouse(mouse) => handle_mouse(app, mouse),
        _ => false,
    };
    // One funnel for the aim broadcast: anything that could have moved the
    // shot came through here, and the publish is a no-op when nothing did.
    // Hanging it off each individual handler instead would mean every new
    // control is one forgotten line away from being invisible to the opponent.
    app.daily.pool_publish_aim();
    consumed
}

pub(crate) fn handle_key(app: &mut App, byte: u8) -> bool {
    if byte == b'`' {
        return crate::app::workspace::cycle::cycle_game_workspace(app);
    }
    // Pool's resign prompt, stroke speed and foul dialog borrow keys from
    // the chat, but only while one of them is up.
    if super::pool_input::pool_priority_key(app, byte) {
        return true;
    }
    if let Some(chat_room_id) = app.daily.board_chat_room_id() {
        if byte == 0x1B
            && app
                .chat
                .selected_message_body_in_room(chat_room_id)
                .is_some()
        {
            app.chat.clear_message_selection();
            return true;
        }
        if crate::app::chat::input::chat_priority_key(app, byte)
            && crate::app::chat::input::handle_message_action_in_room(app, chat_room_id, byte)
        {
            return true;
        }
        if crate::app::chat::input::selected_chat_key(app, chat_room_id, byte)
            && crate::app::chat::input::handle_message_action_in_room(app, chat_room_id, byte)
        {
            return true;
        }
    }
    // Esc peels a half-built checkers or backgammon move before it closes
    // the board. A real bare Esc arrives via input.rs::dispatch_escape
    // (which mirrors this ordering); this byte path covers synthesized
    // 0x1B events, same as the chat-selection clear above.
    if byte == 0x1B && app.daily.cancel_pending_move() {
        return true;
    }
    // Pool owns a whole key map of its own, and it overlaps wasd, so it goes
    // first and falls through untouched on every other board.
    if super::pool_input::pool_key(app, byte) {
        return true;
    }
    match byte {
        // `j`/`k` belong to chat message selection (routed above); the board
        // cursor keeps wasd + arrows, same as table chess.
        b'w' | b'W' => app.daily.board_move_cursor(0, 1),
        b's' | b'S' => app.daily.board_move_cursor(0, -1),
        b'a' | b'A' => app.daily.board_move_cursor(-1, 0),
        b'd' | b'D' => app.daily.board_move_cursor(1, 0),
        b' ' | b'\r' | b'\n' => app.daily.board_select_or_move(),
        b'r' | b'R' => app.daily.board_resign(),
        // Gin rummy's knock; free on every other board.
        b'g' | b'G' => return app.daily.board_knock(),
        b'p' | b'P' => {
            if let Some(board) = &mut app.daily.board {
                board.piece_render_mode = match board.piece_render_mode {
                    ChessPieceRenderMode::Graphics => ChessPieceRenderMode::Ascii,
                    ChessPieceRenderMode::Ascii => ChessPieceRenderMode::Graphics,
                };
            }
        }
        b'q' | b'Q' | 0x1B => close_board(app),
        _ => return false,
    }
    true
}

pub(crate) fn handle_arrow(app: &mut App, key: u8) {
    // The board renders a cursor only while it's your move; every other
    // moment (waiting, finished, spectating) arrows are chat selection.
    if board_wants_arrows(app) {
        match key {
            b'A' => app.daily.board_move_cursor(0, 1),
            b'B' => app.daily.board_move_cursor(0, -1),
            b'C' => app.daily.board_move_cursor(1, 0),
            b'D' => app.daily.board_move_cursor(-1, 0),
            _ => {}
        }
        return;
    }
    if let Some(chat_room_id) = app.daily.board_chat_room_id() {
        let _ = crate::app::chat::input::handle_message_arrow_in_room(app, chat_room_id, key);
    }
}

pub(crate) fn within(area: ratatui::layout::Rect, x: u16, y: u16) -> bool {
    x >= area.x && y >= area.y && x < area.x + area.width && y < area.y + area.height
}

fn board_wants_arrows(app: &App) -> bool {
    let Some(board) = &app.daily.board else {
        return false;
    };
    if board.spectating {
        return false;
    }
    board.detail.as_ref().is_some_and(|detail| {
        detail.is_active() && detail.row.turn_user_id == Some(app.daily.user_id())
    })
}

fn handle_mouse(app: &mut App, mouse: &MouseEvent) -> bool {
    // Pool is the one board that reads more than a click: the power stroke is
    // a drag down and a release, so it sees Drag and Up as well.
    if super::pool_input::is_pool_board(app) && super::pool_input::handle_pool_mouse(app, mouse) {
        return true;
    }
    if mouse.kind != MouseEventKind::Down || mouse.button != Some(MouseButton::Left) {
        return false;
    }
    let Some(board) = &app.daily.board else {
        return false;
    };
    // Mouse coordinates are 1-based; the frame buffer is 0-based.
    let x = mouse.x.saturating_sub(1);
    let y = mouse.y.saturating_sub(1);

    // Cribbage / gin: the card row the renderer recorded, a fanned hand or
    // gin's two piles.
    if let Some(slots) = board.card_slots.get() {
        let Some(index) = slots.at(x, y) else {
            return false;
        };
        app.daily.board_click_card(index);
        return true;
    }

    // Battleship / connect4 / reversi / checkers: hit-test the render-recorded
    // target grid. The rect is always an exact multiple of the grid, so the
    // cell size falls out of it — whatever cell tier the renderer picked.
    // Battleship and the 8x8 games resolve to a cell, connect4 to a column.
    if let Some(grid) = board.target_geometry.get() {
        if x < grid.x || y < grid.y || x >= grid.x + grid.width || y >= grid.y + grid.height {
            return false;
        }
        let target = match board.detail.as_ref().map(|detail| detail.game.kind()) {
            Some(DailyGame::Battleship) => {
                let side = crate::app::lobby::daily::battleship::GRID as u16;
                let col = ((x - grid.x) / (grid.width / side).max(1)) as usize;
                let row = ((y - grid.y) / (grid.height / side).max(1)) as usize;
                row * crate::app::lobby::daily::battleship::GRID + col
            }
            Some(DailyGame::ConnectFour) => {
                let cols = crate::app::lobby::daily::connect4::COLS as u16;
                ((x - grid.x) / (grid.width / cols).max(1)) as usize
            }
            // Reversi / checkers: an 8x8 cell grid, row 0 drawn at the top.
            Some(DailyGame::Reversi) | Some(DailyGame::Checkers) => {
                let side = crate::app::lobby::daily::reversi::SIZE as u16;
                let col = ((x - grid.x) / (grid.width / side).max(1)) as usize;
                let row = ((y - grid.y) / (grid.height / side).max(1)) as usize;
                row * crate::app::lobby::daily::reversi::SIZE + col
            }
            // Briscola: the three fixed slots of your own hand.
            Some(DailyGame::Briscola) => {
                let slots = crate::app::lobby::daily::briscola::HAND as u16;
                ((x - grid.x) / (grid.width / slots).max(1)) as usize
            }
            // Backgammon: the 2x14 visual slot grid (points, bar, off tray).
            Some(DailyGame::Backgammon) => {
                let cols = crate::app::lobby::daily::backgammon::SLOT_COLS as u16;
                let rows = crate::app::lobby::daily::backgammon::SLOT_ROWS as u16;
                let col = ((x - grid.x) / (grid.width / cols).max(1)) as usize;
                let row = ((y - grid.y) / (grid.height / rows).max(1)) as usize;
                row * crate::app::lobby::daily::backgammon::SLOT_COLS + col
            }
            // Chess hit-tests its own board below; pool took the mouse above;
            // the card-row games took it through `card_slots`.
            Some(DailyGame::Cribbage)
            | Some(DailyGame::GinRummy)
            | Some(DailyGame::Chess)
            | Some(DailyGame::Chess960)
            | Some(DailyGame::EightBall)
            | Some(DailyGame::NineBall)
            | Some(DailyGame::Snooker)
            | None => return false,
        };
        app.daily.board_click_target(target);
        return true;
    }

    let Some((board_area, tier)) = board.board_geometry.get() else {
        return false;
    };
    let orientation = app.daily.board_orientation();
    let Some(index) = board_ui::square_at(board_area, tier, orientation, x, y) else {
        return false;
    };
    app.daily.board_click_square(index);
    true
}

/// Leave the board for the screen it was opened from. A board opened from
/// the Lobby reopens the modal, so multi-match move-making stays one keypress
/// per hop; one opened from the live strip lands back where it was opened.
pub(crate) fn close_board(app: &mut App) {
    let board = app
        .daily
        .board
        .as_ref()
        .expect("closing a daily board with one open");
    let (return_screen, entry) = (board.return_screen, board.entry);
    leave_board(app, return_screen);
    match entry {
        BoardEntry::Lobby => {
            app.show_lobby_modal = true;
            app.lobby.mark_seen(&app.daily);
        }
        BoardEntry::LoungeStrip | BoardEntry::Practice => {}
    }
}

/// Shared board teardown: ack + drop the board, clear any lingering match
/// chat selection, land on `target`. The backtick cycle uses this directly
/// (back to Home chat, no modal); `close_board` layers the modal reopen on
/// top for a board opened from the Lobby.
pub(crate) fn leave_board(app: &mut App, target: crate::app::common::primitives::Screen) {
    // Don't let a selected match-chat message follow the user off-screen.
    if let Some(chat_room_id) = app.daily.board_chat_room_id()
        && app
            .chat
            .selected_message_body_in_room(chat_room_id)
            .is_some()
    {
        app.chat.clear_message_selection();
    }
    app.daily.close_board();
    app.set_screen(target);
}
