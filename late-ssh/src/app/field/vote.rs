//! The vote: while no board stands, the house picks which game is next.
//! Pure. It follows the last cleared board and closes at the hour the next
//! one opens; the game just played sits it out.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use late_core::models::field::{FieldBoard, FieldGame, FieldVote};
use uuid::Uuid;

/// One game on the ballot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoteOption {
    pub game: FieldGame,
    pub votes: u32,
}

/// An open vote as every session reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoteView {
    /// The cleared board it follows, which names it.
    pub after: Uuid,
    pub played: FieldGame,
    /// The number the board it raises will have.
    pub next_number: i64,
    pub closes_at: DateTime<Utc>,
    /// The game away the longest first, never empty.
    pub options: Vec<VoteOption>,
    picks: HashMap<Uuid, FieldGame>,
}

impl VoteView {
    /// The vote that follows `cleared`. `last` is the number of the last
    /// board of each game; `new_picture` whether the mural has one to play.
    pub fn build(
        cleared: &FieldBoard,
        closes_at: DateTime<Utc>,
        last: &[(FieldGame, i64)],
        new_picture: bool,
        votes: &[FieldVote],
    ) -> Self {
        Self {
            after: cleared.id,
            played: cleared.game(),
            next_number: cleared.number + 1,
            closes_at,
            options: ballot(cleared.game(), last, new_picture)
                .into_iter()
                .map(|game| VoteOption {
                    game,
                    votes: votes.iter().filter(|vote| vote.game == game).count() as u32,
                })
                .collect(),
            picks: votes.iter().map(|vote| (vote.user_id, vote.game)).collect(),
        }
    }

    pub fn is_open(&self, now: DateTime<Utc>) -> bool {
        now < self.closes_at
    }

    pub fn pick_of(&self, user_id: Uuid) -> Option<FieldGame> {
        self.picks.get(&user_id).copied()
    }

    pub fn votes(&self) -> u32 {
        self.picks.len() as u32
    }

    /// The only game on the ballot, when there is one: nothing to vote on.
    pub fn decided(&self) -> Option<FieldGame> {
        match self.options.as_slice() {
            [only] => Some(only.game),
            _ => None,
        }
    }

    /// The most votes; a tie, or no vote at all, goes to the game higher up,
    /// which has been away longer.
    pub fn winner(&self) -> FieldGame {
        let most = self.options.iter().map(|option| option.votes).max();
        self.options
            .iter()
            .find(|option| Some(option.votes) == most)
            .map(|option| option.game)
            .expect("there is always a game that was not just played")
    }
}

/// What the house can pick from after `played`, the game away the longest
/// first: every other game, the mural only while it has a new picture.
pub fn ballot(played: FieldGame, last: &[(FieldGame, i64)], new_picture: bool) -> Vec<FieldGame> {
    let mut games: Vec<FieldGame> = FieldGame::ALL
        .into_iter()
        .filter(|game| *game != played)
        .filter(|game| match game {
            FieldGame::Mural => new_picture,
            FieldGame::Minefield | FieldGame::Quilt => true,
        })
        .collect();
    // A game never played sorts before any number.
    games.sort_by_key(|game| {
        last.iter()
            .find(|(played, _)| played == game)
            .map(|(_, number)| *number)
    });
    games
}
