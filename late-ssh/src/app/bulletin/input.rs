//! Keys while the bulletin is up: scroll and close. Everything else is
//! swallowed, so it reads like a modal and not a transparency. Closing is
//! what tells the house the account has read it (`svc::close`).

use crate::app::common::scroll_view::ScrollMouse;
use crate::app::input::{MouseEvent, ParsedInput};
use crate::app::state::App;

use super::state::BulletinModal;
use super::svc::close;

pub(crate) fn handle_input(app: &mut App, event: &ParsedInput) {
    match event {
        ParsedInput::Mouse(mouse) => {
            if app.interaction_mode.mouse_enabled()
                && app
                    .bulletin
                    .modal
                    .as_ref()
                    .is_some_and(|modal| handle_mouse(modal, *mouse))
            {
                close(app);
            }
        }
        ParsedInput::FocusLost => {
            if let Some(modal) = &app.bulletin.modal {
                modal.view.cancel_drag();
            }
        }
        ParsedInput::Byte(0x1B | b'\r' | b'\n' | b'q' | b'Q') | ParsedInput::Char('q' | 'Q') => {
            close(app);
        }
        ParsedInput::Byte(b'j' | b'J')
        | ParsedInput::Char('j' | 'J')
        | ParsedInput::Arrow(b'B') => scroll(app, 1),
        ParsedInput::Byte(b'k' | b'K')
        | ParsedInput::Char('k' | 'K')
        | ParsedInput::Arrow(b'A') => scroll(app, -1),
        ParsedInput::PageDown => scroll(app, 10),
        ParsedInput::PageUp => scroll(app, -10),
        ParsedInput::Home => {
            if let Some(modal) = &app.bulletin.modal {
                modal.view.scroll_to_top();
            }
        }
        _ => {}
    }
}

fn scroll(app: &App, delta: i32) {
    if let Some(modal) = &app.bulletin.modal {
        modal.view.scroll(delta);
    }
}

/// True only for the close control. A track click pages by the body's
/// full height.
fn handle_mouse(modal: &BulletinModal, mouse: MouseEvent) -> bool {
    let page = i32::from(modal.view.viewport().body.height);
    match modal.view.handle_mouse(mouse) {
        ScrollMouse::Done => false,
        ScrollMouse::Close => true,
        ScrollMouse::PageUp => {
            modal.view.scroll(-page);
            false
        }
        ScrollMouse::PageDown => {
            modal.view.scroll(page);
            false
        }
    }
}
