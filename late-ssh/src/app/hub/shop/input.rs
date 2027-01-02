use late_core::models::chat_room::RoomKind;

use crate::app::{
    common::primitives::Banner,
    hub::aquarium::state::CutOutcome,
    hub::shop::state::RoomEffectTarget,
    input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput},
    state::App,
};

/// Pasted bytes into the gradient fields. The paste markers go first: split
/// reads can leave `[200~`/`[201~` behind, and their digits would otherwise
/// pass the hex filter.
fn custom_gradient_paste_text(pasted: &[u8]) -> String {
    crate::app::input::sanitize_paste_markers(&String::from_utf8_lossy(pasted))
}

/// Peel one shop layer off a bare Esc: an open style picker or room-effect
/// confirm cancels and the hub stays up. Returns false when there is nothing
/// to peel, letting the caller close the hub.
pub(crate) fn handle_escape(app: &mut App) -> bool {
    if app.shop_state.pending_custom_title().is_some() {
        if let Some(banner) = app.shop_state.cancel_pending_custom_title() {
            app.banner = Some(banner);
        }
        return true;
    }
    if app.shop_state.pending_username_effect().is_some() {
        if let Some(banner) = app.shop_state.cancel_pending_username_effect() {
            app.banner = Some(banner);
        }
        return true;
    }
    if app.shop_state.pending_room_effect().is_some() {
        if let Some(banner) = app.shop_state.cancel_pending_room_effect() {
            app.banner = Some(banner);
        }
        return true;
    }
    false
}

pub(crate) fn handle_input(app: &mut App, event: &ParsedInput) -> bool {
    // The title prompt is a text field: every printable key is content, so it
    // takes the whole event stream and the usual shop bindings do not apply
    // while it is open.
    if app.shop_state.pending_custom_title().is_some() {
        match event {
            ParsedInput::Byte(b'\r' | b'\n') => {
                if let Some(banner) = app.shop_state.confirm_pending_custom_title() {
                    app.banner = Some(banner);
                }
            }
            ParsedInput::Byte(0x1B) => {
                if let Some(banner) = app.shop_state.cancel_pending_custom_title() {
                    app.banner = Some(banner);
                }
            }
            ParsedInput::Byte(0x7F | 0x08) => app.shop_state.backspace_custom_title(),
            ParsedInput::Char(ch) => app.shop_state.push_custom_title_char(*ch),
            ParsedInput::Byte(byte) if byte.is_ascii_graphic() || *byte == b' ' => {
                app.shop_state.push_custom_title_char(*byte as char);
            }
            _ => {}
        }
        return true;
    }
    if app.shop_state.pending_username_effect().is_some() {
        let custom_selected = app
            .shop_state
            .pending_username_effect()
            .is_some_and(|pending| pending.custom_selected());
        if custom_selected {
            match event {
                ParsedInput::Byte(b'\t') => {
                    app.shop_state.switch_custom_gradient_field();
                    return true;
                }
                ParsedInput::Byte(0x7F | 0x08) => {
                    app.shop_state.backspace_custom_gradient();
                    return true;
                }
                ParsedInput::Paste(pasted) => {
                    for ch in custom_gradient_paste_text(pasted).chars() {
                        app.shop_state.push_custom_gradient_char(ch);
                    }
                    return true;
                }
                ParsedInput::Char(ch) if *ch == '#' || ch.is_ascii_hexdigit() => {
                    app.shop_state.push_custom_gradient_char(*ch);
                    return true;
                }
                ParsedInput::Byte(byte) if *byte == b'#' || byte.is_ascii_hexdigit() => {
                    app.shop_state.push_custom_gradient_char(*byte as char);
                    return true;
                }
                _ => {}
            }
        }
        match event {
            ParsedInput::Arrow(b'D')
            | ParsedInput::Byte(b'h' | b'H' | b'k' | b'K')
            | ParsedInput::Char('h' | 'H' | 'k' | 'K') => {
                app.shop_state.cycle_pending_username_effect(-1);
                return true;
            }
            ParsedInput::Arrow(b'C')
            | ParsedInput::Byte(b'l' | b'L' | b'j' | b'J')
            | ParsedInput::Char('l' | 'L' | 'j' | 'J') => {
                app.shop_state.cycle_pending_username_effect(1);
                return true;
            }
            ParsedInput::Byte(b'\r' | b'\n' | b'y' | b'Y') | ParsedInput::Char('y' | 'Y') => {
                if let Some(banner) = app.shop_state.confirm_pending_username_effect() {
                    app.banner = Some(banner);
                }
                return true;
            }
            ParsedInput::Byte(0x1B | b'n' | b'N' | b'q' | b'Q')
            | ParsedInput::Char('n' | 'N' | 'q' | 'Q') => {
                if let Some(banner) = app.shop_state.cancel_pending_username_effect() {
                    app.banner = Some(banner);
                }
                return true;
            }
            _ => return true,
        }
    }
    if app.shop_state.pending_room_effect().is_some() {
        match event {
            ParsedInput::Byte(b'\r' | b'\n' | b'y' | b'Y') | ParsedInput::Char('y' | 'Y') => {
                if let Some(banner) = app.shop_state.confirm_pending_room_effect() {
                    app.banner = Some(banner);
                }
                return true;
            }
            ParsedInput::Byte(0x1B | b'n' | b'N' | b'q' | b'Q')
            | ParsedInput::Char('n' | 'N' | 'q' | 'Q') => {
                if let Some(banner) = app.shop_state.cancel_pending_room_effect() {
                    app.banner = Some(banner);
                }
                return true;
            }
            _ => return true,
        }
    }

    match event {
        ParsedInput::Mouse(mouse) => handle_shop_mouse(app, mouse),
        ParsedInput::Arrow(b'A')
        | ParsedInput::Byte(b'k' | b'K')
        | ParsedInput::Char('k' | 'K') => {
            app.shop_state.move_selection(-1);
            true
        }
        ParsedInput::Arrow(b'B')
        | ParsedInput::Byte(b'j' | b'J')
        | ParsedInput::Char('j' | 'J') => {
            app.shop_state.move_selection(1);
            true
        }
        ParsedInput::PageUp => {
            let index = app.shop_state.selected_index().saturating_sub(8);
            app.shop_state.select_item(index);
            true
        }
        ParsedInput::PageDown => {
            let index = app.shop_state.selected_index().saturating_add(8);
            app.shop_state.select_item(index);
            true
        }
        ParsedInput::Byte(b'[' | b'h' | b'H') | ParsedInput::Char('[' | 'h' | 'H') => {
            app.shop_state.select_previous_category();
            true
        }
        ParsedInput::Byte(b']' | b'l' | b'L') | ParsedInput::Char(']' | 'l' | 'L') => {
            app.shop_state.select_next_category();
            true
        }
        ParsedInput::Byte(b'\r' | b'\n') => {
            let current_room = current_room_effect_target(app);
            if let Some(banner) = app.shop_state.activate_selected(current_room) {
                app.banner = Some(banner);
            }
            true
        }
        ParsedInput::Byte(b'+' | b'=') | ParsedInput::Char('+' | '=') => {
            if app
                .shop_state
                .selected_item()
                .is_some_and(|item| item.is_sprout())
            {
                app.banner = Some(Banner::error(
                    "Sprouts come up on their own, every 14 days; - cuts the one on the floor",
                ));
                return true;
            }
            if let Some(banner) = app.shop_state.adjust_selected_tank_stock(1) {
                app.banner = Some(banner);
                return true;
            }
            false
        }
        ParsedInput::Byte(b'-' | b'_') | ParsedInput::Char('-' | '_') => {
            if app
                .shop_state
                .selected_item()
                .is_some_and(|item| item.is_sprout())
            {
                cut_sprout(app);
                return true;
            }
            if let Some(banner) = app.shop_state.adjust_selected_tank_stock(-1) {
                app.banner = Some(banner);
                return true;
            }
            false
        }
        _ => false,
    }
}

fn current_room_effect_target(app: &App) -> Option<RoomEffectTarget> {
    let room_id = app.chat.selected_room_id?;
    let (room, _) = app.chat.rooms.iter().find(|(room, _)| room.id == room_id)?;
    let label = match room.kind {
        RoomKind::Dm => "current DM".to_string(),
        RoomKind::Lounge
        | RoomKind::Language
        | RoomKind::Topic(_)
        | RoomKind::Game(_)
        | RoomKind::Deadchannel
        | RoomKind::Nightcap => room
            .slug
            .as_deref()
            .map(|slug| format!("#{slug}"))
            .unwrap_or_else(|| "current room".to_string()),
    };
    Some(RoomEffectTarget {
        room_id,
        label,
        kind: room.kind,
        permanent: room.permanent,
        slug: room.slug.clone(),
    })
}

fn handle_shop_mouse(app: &mut App, mouse: &MouseEvent) -> bool {
    let (Some(x), Some(y)) = (mouse.x.checked_sub(1), mouse.y.checked_sub(1)) else {
        return false;
    };
    match mouse.kind {
        MouseEventKind::Down if mouse.button == Some(MouseButton::Left) => {
            if let Some(cat_idx) = app.shop_state.category_at_point(x, y) {
                app.shop_state.select_category_by_index(cat_idx);
                return true;
            }
            if let Some(item_idx) = app.shop_state.item_at_point(x, y) {
                app.shop_state.select_item(item_idx);
                return true;
            }
            false
        }
        MouseEventKind::ScrollUp => {
            app.shop_state.move_selection(-1);
            true
        }
        MouseEventKind::ScrollDown => {
            app.shop_state.move_selection(1);
            true
        }
        _ => false,
    }
}

/// `-` on the Sprout row: cut the sprout on the tank floor. The floor
/// clears at once; the service writes it behind the row's own gate (still
/// standing, still within its week).
fn cut_sprout(app: &mut App) {
    match app
        .aquarium_care
        .cut_sprout(chrono::Utc::now().date_naive())
    {
        CutOutcome::Cut => {
            app.refresh_aquarium_population();
            app.aquarium_service.cut_task(app.user_id);
            app.banner = Some(Banner::success("Cut the sprout"));
        }
        CutOutcome::NothingToCut => {
            app.banner = Some(Banner::error("Nothing to cut: the floor is bare"));
        }
        CutOutcome::Rooted => {
            app.banner = Some(Banner::error(
                "Too late to cut: the sprout has rooted, a plant is on its way",
            ));
        }
    }
}

#[cfg(test)]
#[path = "input_test.rs"]
mod input_test;
