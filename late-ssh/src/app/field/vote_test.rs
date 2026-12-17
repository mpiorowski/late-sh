use chrono::{DateTime, TimeZone, Utc};
use late_core::models::field::{FieldBoard, FieldGame, FieldSetup, FieldStatus, FieldVote};
use ratatui::text::Line;
use uuid::Uuid;

use super::state::Hit;
use super::vote::{VoteView, ballot};
use super::vote_ui::{Ballot, lines};

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 4, 6, 0, 0).unwrap()
}

/// The vote after a minefield, board 3: the mural was board 2 and nobody
/// has seen a quilt yet.
fn vote(votes: &[FieldGame]) -> (VoteView, Vec<Uuid>) {
    vote_with(votes, true)
}

fn vote_with(votes: &[FieldGame], new_picture: bool) -> (VoteView, Vec<Uuid>) {
    let voters: Vec<Uuid> = votes.iter().map(|_| Uuid::now_v7()).collect();
    let cleared = FieldBoard {
        id: Uuid::nil(),
        number: 3,
        rows: 6,
        cols: 8,
        setup: FieldSetup::Minefield {
            mines: 12,
            seed: 1,
            safe_cell: Some(0),
        },
        status: FieldStatus::Cleared,
        created: at(),
        opens_at: at(),
        announced_at: None,
        cleared_at: Some(at()),
    };
    let votes: Vec<FieldVote> = voters
        .iter()
        .zip(votes)
        .map(|(user_id, game)| FieldVote {
            user_id: *user_id,
            game: *game,
        })
        .collect();
    let last = [(FieldGame::Minefield, 3), (FieldGame::Mural, 2)];
    let closes_at = Utc.with_ymd_and_hms(2026, 12, 4, 20, 0, 0).unwrap();
    (
        VoteView::build(&cleared, closes_at, &last, new_picture, &votes),
        voters,
    )
}

#[test]
fn the_game_just_played_sits_out_and_the_mural_needs_a_new_picture() {
    use FieldGame::{Minefield, Mural, Quilt};
    let last = [(Minefield, 5), (Mural, 4), (Quilt, 3)];
    assert_eq!(ballot(Minefield, &last, true), [Quilt, Mural]);
    assert_eq!(ballot(Minefield, &last, false), [Quilt]);
    assert_eq!(ballot(Mural, &last, false), [Quilt, Minefield]);
    assert_eq!(ballot(Quilt, &last[..1], true), [Mural, Minefield]);
}

#[test]
fn the_most_votes_win_and_a_tie_goes_to_the_game_away_the_longest() {
    use FieldGame::{Mural, Quilt};
    assert_eq!(vote(&[Mural, Quilt, Mural]).0.winner(), Mural);
    assert_eq!(vote(&[Mural, Quilt]).0.winner(), Quilt);
    assert_eq!(vote(&[]).0.winner(), Quilt);
}

#[test]
fn the_ballot_shows_the_count_the_viewer_s_pick_and_when_it_closes() {
    use FieldGame::{Mural, Quilt};
    let (vote, voters) = vote(&[Mural, Quilt, Mural, Mural]);
    let text = |line: &Line<'_>| -> String {
        let text: String = line.spans.iter().map(|span| &*span.content).collect();
        text.trim_end().to_string()
    };
    let drawn: Vec<String> = lines(&vote, 1, vote.pick_of(voters[0]), at())
        .iter()
        .map(text)
        .collect();
    assert_eq!(
        drawn,
        [
            "  What do we play for board 4?",
            "",
            "  Quilt       \u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588} 1 vote",
            "  Sudokus sewn together at the corners.",
            "",
            "> Mural       \u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588}\u{2588} 3 votes  your vote",
            "  A hidden picture in nonograms. Nobody knows what it is.",
            "",
            "  Closes in 14h (20:00 UTC), and the winner opens right then.",
            "  We just played the Minefield, so it sits this one out.",
        ]
    );
}

/// Without a new picture one game is left after a minefield: the page says
/// it is next and asks nobody to vote.
#[test]
fn one_game_on_the_ballot_is_next_and_not_a_vote() {
    assert_eq!(vote(&[]).0.decided(), None);
    let (vote, _) = vote_with(&[], false);
    assert_eq!(vote.decided(), Some(FieldGame::Quilt));
    let drawn: Vec<String> = lines(&vote, 0, None, at())
        .iter()
        .map(|line| line.spans.iter().map(|span| &*span.content).collect())
        .collect();
    assert_eq!(
        drawn,
        [
            "  Board 4 is the Quilt.",
            "  Sudokus sewn together at the corners.",
            "",
            "  It opens in 14h (20:00 UTC).",
            "  No vote this time, the Mural has no new picture yet.",
        ]
    );
}

#[test]
fn a_click_finds_the_game_it_is_on() {
    let ballot = Ballot {
        area: ratatui::layout::Rect::new(10, 5, 64, 10),
        options: 2,
    };
    assert_eq!(ballot.hit(12, 5), None);
    assert_eq!(ballot.hit(12, 7), Some(Hit::Option(0)));
    assert_eq!(ballot.hit(12, 9), None, "the blank between them");
    assert_eq!(ballot.hit(12, 11), Some(Hit::Option(1)));
    assert_eq!(ballot.hit(12, 13), None);
}
