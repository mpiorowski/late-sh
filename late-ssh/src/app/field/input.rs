//! The shared board's keys and clicks while it is the Arcade's open board.
//! The Arcade routes them here (`arcade/input.rs`) and keeps the keys
//! every board shares: `q` and Esc, `!`, the backtick. The movement, open
//! and flag keys are the Arcade's Minesweeper's, and `x` marks as it does
//! in the Arcade's Nonograms, on every game; `1` to `9` place a digit on a
//! quilt, as they do in its Sudoku. Nothing here decides
//! anything about the board: every gesture is a call on `FieldState`.

use super::quilt::Digit;
use super::state::FieldState;
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind};

pub(crate) fn handle_key(field: &mut FieldState, byte: u8) -> bool {
    match byte {
        b'k' => field.move_cursor(-1, 0),
        b'j' => field.move_cursor(1, 0),
        b'l' => field.move_cursor(0, 1),
        b'h' => field.move_cursor(0, -1),
        b'K' => field.stride(-1, 0),
        b'J' => field.stride(1, 0),
        b'L' => field.stride(0, 1),
        b'H' => field.stride(0, -1),
        b' ' | b'\r' | b'\n' => field.open_cursor(),
        b'f' | b'F' | b'x' | b'X' => field.cycle_mark(),
        b'g' | b'G' => field.jump_to_latest(),
        b'[' => field.page(-1),
        b']' => field.page(1),
        b'1'..=b'9' => {
            return match Digit::new(byte - b'0') {
                Some(digit) => field.place_digit(digit),
                None => false,
            };
        }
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
