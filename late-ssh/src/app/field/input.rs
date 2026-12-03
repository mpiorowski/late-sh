//! The minefield's keys and clicks while it is the Arcade's open board.
//! The Arcade routes them here (`arcade/input.rs`) and keeps the keys
//! every board shares: `q` and Esc, `!`, the backtick. The movement, open
//! and flag keys are the Arcade's Minesweeper's. Nothing here decides
//! anything about the board: every gesture is a call on `FieldState`.

use super::state::FieldState;
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind};

pub(crate) fn handle_key(field: &mut FieldState, byte: u8) -> bool {
    match byte {
        b'k' | b'K' => field.move_cursor(-1, 0),
        b'j' | b'J' => field.move_cursor(1, 0),
        b'l' | b'L' => field.move_cursor(0, 1),
        b'h' | b'H' => field.move_cursor(0, -1),
        b' ' | b'\r' | b'\n' => field.open_cursor(),
        b'f' | b'F' => field.cycle_mark(),
        b'g' | b'G' => field.jump_to_latest(),
        b'[' => field.page(-1),
        b']' => field.page(1),
        _ => return false,
    }
    true
}

pub(crate) fn handle_arrow(field: &mut FieldState, key: u8) -> bool {
    match key {
        b'A' => field.move_cursor(-1, 0),
        b'B' => field.move_cursor(1, 0),
        b'C' => field.move_cursor(0, 1),
        b'D' => field.move_cursor(0, -1),
        _ => return false,
    }
    true
}

/// A left click moves the cursor and, on the cell it is already on, opens
/// it; a right click steps the cell's mark. The terminal reports cells
/// from 1, the frame's rects count from 0.
pub(crate) fn handle_mouse(field: &mut FieldState, mouse: MouseEvent) -> bool {
    if mouse.kind != MouseEventKind::Down {
        return false;
    }
    let (Some(x), Some(y)) = (mouse.x.checked_sub(1), mouse.y.checked_sub(1)) else {
        return false;
    };
    match mouse.button {
        Some(MouseButton::Left) => field.click(x, y),
        Some(MouseButton::Right) => field.right_click(x, y),
        Some(MouseButton::Middle) | None => false,
    }
}
