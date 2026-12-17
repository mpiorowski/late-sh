use late_core::models::field::FieldGame;
use late_core::models::leaderboard::{ArcadeGame, DailyPuzzle};

use crate::app::field::state::FieldState;

/// One card of the lobby, and the board it opens. Every per-card site in
/// the Arcade matches on it with no wildcard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyCard {
    /// The one board the whole house plays, the minefield or the mural by
    /// turns (`app/field`).
    Field,
    /// A game of the late-core rosters.
    Game(ArcadeGame),
}

impl LobbyCard {
    /// Every card in lobby order: the shared board, then the rosters.
    pub fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::Field).chain(ArcadeGame::all().map(Self::Game))
    }

    /// The card's name on the page's title, its lobby row and its rules.
    /// `shared` is the shared board's game (`ArcadeState::shared_game`),
    /// which is what that card is called.
    pub fn title(self, shared: Option<FieldGame>) -> &'static str {
        match self {
            Self::Field => crate::app::field::ui::title(shared),
            Self::Game(game) => game.title(),
        }
    }
}

/// The Arcade page's own state: which game the lobby has selected, whether
/// its board is open, and the two cards that draw over either. `App` holds
/// one and hands it on whole; the per-game boards are their own states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArcadeState {
    /// The lobby's selected card, and the open board while
    /// `is_playing_game`.
    pub game_selection: LobbyCard,
    pub is_playing_game: bool,
    /// The lobby's solvers roster (`o`) is open over the selected daily.
    pub solvers_open: bool,
    /// The selected or open game's rules card (`!`) is up, over the lobby
    /// or over the board. One flag for the whole roster: while it is up the
    /// card owns every key, arrow and click, and the real-time games stand
    /// still (`input.rs::owns_input`, `App::tick`).
    pub rules_open: bool,
}

impl ArcadeState {
    /// The shared board's game as the page names it: with a board open, the
    /// one on show, which may be one paged back to; in the lobby, the one
    /// that stands.
    pub fn shared_game(&self, field: &FieldState) -> Option<FieldGame> {
        match self.is_playing_game {
            true => field.game(),
            false => field.standing_game(),
        }
    }
}

/// The page as a session first finds it: the lobby, on its first game.
impl Default for ArcadeState {
    fn default() -> Self {
        Self {
            game_selection: LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::LeWord)),
            is_playing_game: false,
            solvers_open: false,
            rules_open: false,
        }
    }
}
