//! Keys for a pet spar's chat card.

use late_core::models::pet_spar::SparCorner;
use uuid::Uuid;

use crate::app::state::App;

/// A key on the message selected in `room_id`, when it is a pet spar card:
/// `1` and `2` back the pet on the left and on the right during the
/// weigh-in, Enter plays a settled bout again where it hangs. `false` for
/// any other key and any other message, which chat then handles.
pub(crate) fn handle_selected_card_key(app: &mut App, room_id: Uuid, byte: u8) -> bool {
    let Some(message_id) = app.chat.selected_message_id_in_room(room_id) else {
        return false;
    };
    let now = chrono::Utc::now();
    let answer = match byte {
        b'1' => app
            .spar_cards
            .pick_side(message_id, SparCorner::Challenger, now),
        b'2' => app
            .spar_cards
            .pick_side(message_id, SparCorner::Defender, now),
        b'\r' | b'\n' => app.spar_cards.replay(message_id, now),
        _ => return false,
    };
    if app.spar_cards.card(message_id).is_none() {
        return false;
    }
    if let Some(banner) = answer {
        app.banner = Some(banner);
    }
    app.chat.spar_cards_changed();
    true
}
