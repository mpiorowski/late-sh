//! Keys for a pet spar `#lounge` card and its open replay modal.

use uuid::Uuid;

use crate::app::input::ParsedInput;
use crate::app::state::App;

/// Enter or click on the selected message in `room_id` when it is a pet spar
/// card: opens the animated replay modal over the chat.
pub(crate) fn open_selected_card(app: &mut App, room_id: Uuid) -> bool {
    let Some(message_id) = app.chat.selected_message_id_in_room(room_id) else {
        return false;
    };
    app.spar_cards.open(message_id)
}

/// Keys while the spar replay modal is open over the screen.
pub(crate) fn handle_input(app: &mut App, event: &ParsedInput) {
    match event {
        ParsedInput::Byte(0x1B | b'q' | b'Q') | ParsedInput::Char('q' | 'Q') => {
            app.spar_cards.close();
        }
        ParsedInput::Byte(b'c' | b'C') | ParsedInput::Char('c' | 'C') => {
            app.spar_cards.cheer();
        }
        ParsedInput::Byte(b'r' | b'R') | ParsedInput::Char('r' | 'R') => {
            app.spar_cards.replay();
        }
        ParsedInput::Byte(b's' | b'S') | ParsedInput::Char('s' | 'S') => {
            let winner = app
                .spar_cards
                .modal()
                .and_then(|m| m.card.replay.winning_fighter())
                .map(|f| (f.user_id, f.username.clone()));
            if let Some((winner_id, winner_username)) = winner {
                if winner_id == app.user_id {
                    if let Some(m) = app.spar_cards.modal_mut() {
                        m.notice = Some("That's your own pet on top!".to_string());
                    }
                } else {
                    app.spar_cards.close();
                    app.spar_cards.pending_challenge = Some(winner_username);
                }
            }
        }
        _ => {}
    }
}
