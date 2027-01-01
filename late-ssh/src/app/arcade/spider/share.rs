//! The Spider share card: the eight completed runs as suit glyphs over the
//! ten columns they were pulled out of. A card is only offered on a win,
//! since Spider never declares a loss.

use chrono::NaiveDate;

use crate::app::arcade::share::{self, Row, ShareCard};

use super::state::{FOUNDATIONS, Mode, State, Suit};

/// Whether a daily deal is won. Personal deals never get a card.
pub fn is_ready(state: &State) -> bool {
    state.mode == Mode::Daily && state.is_game_over
}

/// The card for a won daily deal, or `None` on a personal deal or while
/// the deal is still open.
pub fn from_state(state: &State) -> Option<ShareCard> {
    if !is_ready(state) {
        return None;
    }
    Some(card(
        state.daily_date(),
        state.suit_count(),
        &state.completed_suits(),
    ))
}

pub fn card(puzzle_date: NaiveDate, suit_count: usize, runs: &[Suit]) -> ShareCard {
    let number = share::puzzle_number(puzzle_date);
    let result = format!("{suit_count}-suit · {} runs", runs.len());
    // Two rows of four, the shape of the run slots on the board. A row is
    // only drawn once it has a run in it, so a card never shows empty slots.
    let rows = runs
        .chunks(FOUNDATIONS / 2)
        .map(|chunk| {
            Row::Text(
                chunk
                    .iter()
                    .map(|suit| suit.glyph().to_string())
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        })
        .collect();
    ShareCard {
        title: share::title("Spider", number, Some(&result)),
        rows,
    }
}

#[cfg(test)]
#[path = "share_test.rs"]
mod share_test;
