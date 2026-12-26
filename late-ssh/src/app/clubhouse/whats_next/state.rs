//! The box where the `Board` tour ends: a second thing to do, picked from a
//! short list, before the newcomer is left alone in the chat. This file is
//! the list and the box's open state; `input.rs` opens it and does what is
//! picked, `ui.rs` draws it.

use late_core::models::field::FieldGame;

/// The shared board as the box offers it: which game is up and how many of
/// today's moves this account still has on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseBoard {
    pub game: FieldGame,
    pub moves_left: u8,
}

/// One row of the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The shared board the whole house is clearing.
    HouseBoard(HouseBoard),
    /// Today's Minesweeper at this difficulty, by its place in the game's
    /// own table.
    Puzzle { difficulty: usize },
    /// The Games hub, on the roguelikes.
    Dungeon,
    /// The composer open in #lounge.
    SayHi,
}

/// How the box was answered. `pub` because `metrics` counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Took(Choice),
    /// Esc: into the chat with nothing picked.
    LookedAround,
}

/// What the box can offer this session right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    /// `None` between two boards, or with today's moves spent.
    pub house_board: Option<HouseBoard>,
    /// The easiest of today's Minesweeper boards not finished yet; `None`
    /// once all of them are.
    pub puzzle: Option<usize>,
}

impl Offer {
    /// The rows, best first: the first one is what a bare Enter takes.
    pub fn choices(self) -> Vec<Choice> {
        self.house_board
            .map(Choice::HouseBoard)
            .into_iter()
            .chain(self.puzzle.map(|difficulty| Choice::Puzzle { difficulty }))
            .chain([Choice::Dungeon, Choice::SayHi])
            .collect()
    }
}

/// The open box: its rows, fixed when it opened, and the one the cursor is
/// on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    choices: Vec<Choice>,
    cursor: usize,
}

impl Menu {
    pub fn new(offer: Offer) -> Self {
        Self {
            choices: offer.choices(),
            cursor: 0,
        }
    }

    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn picked(&self) -> Choice {
        self.choices[self.cursor]
    }

    pub fn up(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn down(&mut self) {
        self.cursor = (self.cursor + 1).min(self.choices.len() - 1);
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
