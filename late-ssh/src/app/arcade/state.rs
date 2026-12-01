use late_core::models::leaderboard::{ArcadeGame, DailyPuzzle};

/// The Arcade page's own state: which game the lobby has selected, whether
/// its board is open, and the two cards that draw over either. `App` holds
/// one and hands it on whole; the per-game boards are their own states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArcadeState {
    /// The lobby's selected game, and the open board while
    /// `is_playing_game`.
    pub game_selection: ArcadeGame,
    pub is_playing_game: bool,
    /// The lobby's solvers roster (`o`) is open over the selected daily.
    pub solvers_open: bool,
    /// The selected or open game's rules card (`!`) is up, over the lobby
    /// or over the board. One flag for the whole roster: while it is up the
    /// card owns every key, arrow and click, and the real-time games stand
    /// still (`input.rs::owns_input`, `App::tick`).
    pub rules_open: bool,
}

/// The page as a session first finds it: the lobby, on its first game.
impl Default for ArcadeState {
    fn default() -> Self {
        Self {
            game_selection: ArcadeGame::Puzzle(DailyPuzzle::LeWord),
            is_playing_game: false,
            solvers_open: false,
            rules_open: false,
        }
    }
}
