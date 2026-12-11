//! Keys for a pet spar's chat card, and the banners a `/spar` answers with.

use late_core::models::pet::SparStyle;
use late_core::models::pet_spar::SparCorner;
use uuid::Uuid;

use crate::app::common::primitives::Banner;
use crate::app::pet::spar::state::{WEIGH_IN_SECS, counter_of, favored, read_by};
use crate::app::pet::spar::svc::SparStartOutcome;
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

/// The banner for a `/spar` that settled.
pub(crate) fn start_banner(outcome: &SparStartOutcome) -> Banner {
    match outcome {
        SparStartOutcome::Started {
            card,
            settled_restless,
        } => {
            let replay = &card.replay;
            let mut note = format!(
                "⚔ {} vs {} in #lounge: first beat in {WEIGH_IN_SECS}s",
                replay.challenger.name, replay.defender.name
            );
            if *settled_restless {
                note.push_str(" · settled restlessness");
            }
            Banner::success(&note)
        }
        SparStartOutcome::Refused(refusal) => Banner::error(&refusal.message()),
        SparStartOutcome::Failed => Banner::error("Could not start pet spar right now."),
    }
}

/// The banner for a stored `/spar style`: what the pet favors now, and the
/// style that reads it.
pub(crate) fn style_banner(style: SparStyle) -> Banner {
    Banner::success(&format!(
        "Your pet fights {} now: it favors the {}. Strong against {} pets, weak against {} ones.",
        style.as_str(),
        favored(style).label(),
        read_by(style).as_str(),
        counter_of(style).as_str()
    ))
}
