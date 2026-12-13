use crate::app::{
    bonsai::{
        render::branch_at,
        state::{BonsaiAction, BranchAction},
    },
    input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput},
    state::App,
};

pub(crate) fn handle_input(app: &mut App, event: ParsedInput) {
    if is_close_event(&event) {
        close(app);
        return;
    }

    match event {
        ParsedInput::Byte(b'?') | ParsedInput::Char('?') => open_help(app),
        ParsedInput::Byte(b'w' | b'W') | ParsedInput::Char('w' | 'W') => water(app),
        ParsedInput::Byte(b'x' | b'X') | ParsedInput::Char('x' | 'X') => {
            let _ = app
                .bonsai
                .request(BonsaiAction::Branch(BranchAction::Prune));
        }
        ParsedInput::Byte(b'p' | b'P') | ParsedInput::Char('p' | 'P') => {
            let _ = app
                .bonsai
                .request(BonsaiAction::Branch(BranchAction::Pinch));
        }
        ParsedInput::Byte(b's' | b'S') | ParsedInput::Char('s' | 'S') => {
            let _ = app
                .bonsai
                .request(BonsaiAction::Branch(BranchAction::Split));
        }
        ParsedInput::Byte(b'c' | b'C') | ParsedInput::Char('c' | 'C') => copy_snippet(app),
        ParsedInput::Byte(b'\t') => app.bonsai.tree.cycle_selection(1),
        ParsedInput::BackTab => app.bonsai.tree.cycle_selection(-1),
        ParsedInput::Byte(b'n' | b'N') | ParsedInput::Char('n' | 'N') => {
            app.bonsai.tree.cycle_selection(1);
        }
        ParsedInput::Byte(b'h' | b'H')
        | ParsedInput::Char('h' | 'H')
        | ParsedInput::Arrow(b'D') => steer(app, -1, 0),
        ParsedInput::Byte(b'l' | b'L')
        | ParsedInput::Char('l' | 'L')
        | ParsedInput::Arrow(b'C') => steer(app, 1, 0),
        ParsedInput::Byte(b'k' | b'K')
        | ParsedInput::Char('k' | 'K')
        | ParsedInput::Arrow(b'A') => steer(app, 0, 1),
        ParsedInput::Byte(b'j' | b'J')
        | ParsedInput::Char('j' | 'J')
        | ParsedInput::Arrow(b'B') => steer(app, 0, -1),
        ParsedInput::Byte(b'y' | b'Y') | ParsedInput::Char('y' | 'Y') => steer(app, -1, 1),
        ParsedInput::Byte(b'u' | b'U') | ParsedInput::Char('u' | 'U') => steer(app, 1, 1),
        ParsedInput::Mouse(mouse) => match mouse.kind {
            MouseEventKind::ScrollUp => app.bonsai.tree.cycle_selection(-1),
            MouseEventKind::ScrollDown => app.bonsai.tree.cycle_selection(1),
            MouseEventKind::Down => match mouse.button {
                Some(MouseButton::Left) => pick_at(app, mouse),
                Some(MouseButton::Middle | MouseButton::Right) | None => {}
            },
            MouseEventKind::Up
            | MouseEventKind::Drag
            | MouseEventKind::Moved
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight => {}
        },
        _ => {}
    }
}

/// A left click puts the cursor on the branch under it and does nothing
/// else: a cut cannot be undone, so it stays a key. The terminal reports
/// cells from 1, the frame counts from 0.
fn pick_at(app: &mut App, mouse: MouseEvent) {
    let (Some(column), Some(row)) = (mouse.x.checked_sub(1), mouse.y.checked_sub(1)) else {
        return;
    };
    let Some((x, y)) = app
        .bonsai
        .canvas_hit
        .get()
        .and_then(|hit| hit.canvas_cell(column, row))
    else {
        return;
    };
    if let Some(id) = branch_at(&app.bonsai.tree, x, y) {
        app.bonsai.tree.pick_branch(id);
    }
}

pub(crate) fn handle_escape(app: &mut App) {
    close(app);
}

fn steer(app: &mut App, dx: i8, dy: i8) {
    let _ = app
        .bonsai
        .request(BonsaiAction::Branch(BranchAction::Bend { dx, dy }));
}

/// A click on Home's bonsai tile, once the care box is open: a living tree
/// is watered, as `w` would. A dead one is left alone, so a replant stays a
/// deliberate key.
pub(crate) fn water_from_tile_click(app: &mut App) {
    if app.bonsai.tree.is_alive {
        water(app);
    }
}

fn water(app: &mut App) {
    // Waters, or replants a dead tree. The service decides which, and
    // whether today's chips are still unclaimed: another session may
    // already have watered. The status row says what happened when the
    // answer comes back.
    let _ = app.bonsai.request(BonsaiAction::Water);
}

fn is_close_event(event: &ParsedInput) -> bool {
    matches!(
        event,
        ParsedInput::Byte(0x1B | b'q' | b'Q') | ParsedInput::Char('q' | 'Q')
    )
}

fn close(app: &mut App) {
    app.show_bonsai_modal = false;
}

fn open_help(app: &mut App) {
    app.help_modal_state
        .open(crate::app::help_modal::data::HelpTopic::Bonsai);
    app.show_help = true;
}

fn copy_snippet(app: &mut App) {
    app.pending_clipboard = Some(app.bonsai.tree.share_snippet());
    app.banner = Some(crate::app::common::primitives::Banner::success(
        "Bonsai copied to clipboard!",
    ));
}

#[cfg(test)]
#[path = "modal_input_test.rs"]
mod modal_input_test;
