//! The `!` rules card, one per Arcade game.
//!
//! One exhaustive match over the roster ("One tree" in `CONTEXT.md`), so a
//! new game fails the build here until it has a page. A lobby row carries
//! its game's title and what changes about it and nothing else, so this is
//! where a player reads how a game is played (`DESIGN_GUIDE.md` §4.5).
//!
//! A page states rules, and every number in it is read from the source of
//! truth rather than written out, so a card cannot drift from the rules it
//! describes: the chips come from `DailyPuzzle::tiers`, the way the lobby
//! marks and the Arcade Wins points do, and lives and board sizes from the
//! game's own constants.

use late_core::models::chips::Difficulty;
use late_core::models::field::FieldGame;
use late_core::models::leaderboard::{ArcadeGame, DailyPuzzle, ScoreGame, Tiers};
use ratatui::text::Line;

use super::state::LobbyCard;
use crate::app::field::board::FieldRules;

/// A game's rules page: the card's title and its body. The frame, the close
/// line and the sizing are `ui.rs::draw_rules_card`'s.
pub(super) struct Rules {
    pub(super) title: String,
    pub(super) body: Vec<Line<'static>>,
}

/// The rules card for `card`. The shared board's numbers are the rules its
/// service plays by, handed in as `field`, and `game` is which of its
/// games the card is about; `None` is what they all share, with no board on
/// show.
pub(super) fn rules_for(card: LobbyCard, field: FieldRules, game: Option<FieldGame>) -> Rules {
    match card {
        // The shared board keeps its own copy, as the word games do.
        LobbyCard::Field => Rules {
            title: format!("{} Rules", game.map_or("Shared Board", FieldGame::title)),
            body: crate::app::field::ui::rules_lines(field, game),
        },
        LobbyCard::Game(ArcadeGame::Puzzle(puzzle)) => daily_rules(puzzle),
        LobbyCard::Game(ArcadeGame::Score(score)) => score_rules(score),
    }
}

fn daily_rules(puzzle: DailyPuzzle) -> Rules {
    let mut body = match puzzle {
        // The games that already had a page keep their own copy; it is the
        // body that is theirs, not the frame.
        DailyPuzzle::LeWord => super::le_word::ui::rules_lines(),
        DailyPuzzle::WordWheel => super::word_wheel::ui::rules_lines(),
        DailyPuzzle::Quartets => super::quartets::ui::rules_lines(),
        DailyPuzzle::Sudoku => lines(&[
            "Fill the grid so that every row, every column and every 3x3 box holds the digits 1 to 9 exactly once.",
            "",
            "A digit you entered turns red when it repeats inside its row, column or box. Pencil marks hold the candidates you have not committed to.",
        ]),
        DailyPuzzle::Nonogram => lines(&[
            "Fill the cells the clues describe. Each number is a run of filled cells in that row or column, the runs in the order given, with at least one empty cell between them.",
            "",
            "A clue turns green once the line satisfies it and red once no filling of the line can. Every shipped puzzle is solvable by line logic alone and has one answer, so nothing here needs a guess.",
        ]),
        DailyPuzzle::Minesweeper => lines(&[
            "Open every cell that is not a mine. A number counts the mines touching that cell; flag the ones you have worked out.",
            "",
            &format!(
                "On an open number whose flags account for it, one key opens the rest of its neighbours. Opening a mine costs one of {} lives, and the board ends on the last.",
                super::minesweeper::state::MAX_LIVES
            ),
        ]),
        DailyPuzzle::Solitaire => lines(&[
            "Klondike. Build the four foundations up from ace to king in a suit, and the tableau down in alternating colours. Only a king fills an empty column.",
            "",
            "Draw one and draw three are separate boards and separate wins.",
        ]),
        DailyPuzzle::Spider => lines(&[
            "Two packs over ten columns. Build down by rank in any suit, and a whole king-to-ace run of one suit leaves the table. Eight runs wins, and any card fills an empty column.",
            "",
            "A run only lifts when it is already one suit in order, so the suits are the difficulty: 2-suit pays 250 chips, 4-suit 500. The stock lays a card on every column at once, and refuses while any column is empty.",
        ]),
        DailyPuzzle::RubiksCube => lines(&[
            "Turn the faces until every side is one colour. Everyone gets the same scramble for the day, and there is no personal cube.",
            "",
            "Slices turn a middle layer and count as one move: M turns like L, E like D, S like F.",
            "",
            "The view rotates without touching the cube. Reset returns the day's scramble, and is refused once the cube is solved.",
        ]),
        DailyPuzzle::SlidingPuzzle => lines(&[
            &format!(
                "Slide tiles into the gap until the board is in order. Easy, medium and hard are {} including the gap.",
                board_sizes(super::sliding_puzzle::state::board_dimension)
            ),
            "",
            "The day's board carries a piece from the Artboard gallery; numbers overlay it until it is solved. Personal boards are random, save, and pay nothing.",
        ]),
        DailyPuzzle::Netwalk => lines(&[
            &format!(
                "Turn each tile until the whole network is lit from the source in the middle. Easy, medium and hard are {}.",
                board_sizes(super::netwalk::state::board_dimension)
            ),
            "",
            "Turning never changes how many arms a tile has, so any wiring that lights every tile wins, not only the one it was dealt from. Lock a tile you are sure of.",
        ]),
        DailyPuzzle::ChessPuzzle => lines(&[
            "Find the winning line of a real game. The opponent plays the setup move, then answers each move you find.",
            "",
            &format!(
                "A wrong move is taken back and costs one of {} lives; the board ends on the last and names the line you missed. Any checkmate wins, on the line or off it.",
                super::chess_puzzle::state::LIVES
            ),
        ]),
    };
    body.push(Line::from(""));
    body.push(payout_line(puzzle));
    Rules {
        title: format!("{} Rules", puzzle.title()),
        body,
    }
}

fn score_rules(game: ScoreGame) -> Rules {
    let body = match game {
        ScoreGame::TwentyFortyEight => lines(&[
            "Every move slides the whole board one way, and two touching tiles of the same number merge into their sum. One new tile appears after each move.",
            "",
            "A merge scores the tile it makes. The run ends when no move is left.",
        ]),
        ScoreGame::Lateris => lines(&[
            "Fit the falling pieces into full rows. A full row clears and scores; the pieces fall faster as you go.",
            "",
            "A piece that lands rests half a second before it locks, time to slide or turn it; a hard drop locks at once.",
            "",
            "A piece can be held back for later, one at a time. The run ends when a new piece has no room.",
        ]),
        ScoreGame::Snake => lines(&[
            "Steer the snake into food to grow and score. It never stops moving, and it speeds up as the level rises.",
            "",
            "Hitting a rock, an edge or your own body ends the run. The score a pickup pays rises with the level, and doubles while you are powered up.",
        ]),
        ScoreGame::Traffic => lines(&[
            "Overtake traffic and reach the end of the track. Crashing ends the run, and a track you do not finish scores nothing.",
            "",
            "Each track is graded on how fast you finished it, so every track is worth the same at its best. Your score is the sum of your best on each track.",
        ]),
    };
    Rules {
        title: format!("{} Rules", game.title()),
        body,
    }
}

/// What the daily pays, read from `DailyPuzzle::tiers` so the card, the
/// lobby marks and the payout stay one number.
fn payout_line(puzzle: DailyPuzzle) -> Line<'static> {
    let tiers = puzzle.tiers();
    let text = match tiers {
        Tiers::Single(tier) => format!("Pays {} chips, once a UTC day.", tier.chips()),
        Tiers::Keyed(_) => {
            let boards: Vec<String> = tiers
                .list()
                .iter()
                .map(|(key, tier)| format!("{key} {}", tier.chips()))
                .collect();
            format!(
                "Chips, each once a UTC day: {}. A replay is practice.",
                boards.join(" · ")
            )
        }
    };
    Line::from(text)
}

/// The three boards of a game sized by difficulty, as `3x3, 4x4 and 5x5`,
/// read from the game's own `board_dimension`.
fn board_sizes(dimension: fn(Difficulty) -> usize) -> String {
    let [easy, medium, hard] =
        [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard].map(dimension);
    format!("{easy}x{easy}, {medium}x{medium} and {hard}x{hard}")
}

fn lines(rows: &[&str]) -> Vec<Line<'static>> {
    rows.iter().map(|row| Line::from(row.to_string())).collect()
}

#[cfg(test)]
#[path = "rules_test.rs"]
mod rules_test;
