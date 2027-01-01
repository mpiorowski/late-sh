//! Share cards: the result a player pastes wherever they already talk.
//! Every card has the same shape, a `late.sh <Game> #<n>` header, at most
//! eleven body rows, and the footer `ssh late.sh`, never a URL, because the
//! command is the brand and the filter at once. No card needs a legend: a
//! body is the puzzle itself (a guess grid, a scramble above its solve, the
//! clues you were given) or plain words. The day card is the one exception
//! in spirit: its boxes mean nothing on their own, so an icon row beneath
//! names the daily under each box. Every card but one gives nothing away;
//! the Nonogram card is the finished picture by choice.
//!
//! This module owns the grammar (the card struct, the closed glyph set, the
//! renderer, the numbering: one count of Arcade days shared by every card)
//! and the day card. Each daily builds its
//! own card in a pure `share.rs` beside its `state.rs`; copying, the
//! banner, and telemetry stay in `arcade/input.rs`.

use chrono::NaiveDate;
use late_core::models::{daily_rung::STAR_GLYPH, leaderboard::DailyPuzzle};

/// The footer of every card. Never a URL.
pub const FOOTER: &str = "ssh late.sh";

/// The most body rows a card may carry, so it fits a phone screenshot: the
/// hard Sliding Puzzle's 5x5 scramble, its arrow row, and its 5x5 solve.
pub const MAX_ROWS: usize = 11;

/// How a card is written out. Emoji renders on every social network; ASCII
/// is for people who post in monospace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShareFormat {
    Emoji,
    Ascii,
}

/// The closed set of cells a card body may use. Each game maps its own
/// meaning onto these; the renderer only knows how each one prints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Glyph {
    Green,
    Yellow,
    Orange,
    Red,
    Blue,
    Purple,
    White,
    Dark,
    Flag,
    Boom,
}

impl Glyph {
    pub const fn emoji(self) -> &'static str {
        match self {
            Self::Green => "🟩",
            Self::Yellow => "🟨",
            Self::Orange => "🟧",
            Self::Red => "🟥",
            Self::Blue => "🟦",
            Self::Purple => "🟪",
            Self::White => "⬜",
            Self::Dark => "⬛",
            Self::Flag => "🚩",
            Self::Boom => "💥",
        }
    }

    pub const fn ascii(self) -> char {
        match self {
            Self::Green => '#',
            Self::Yellow => '+',
            Self::Orange => 'o',
            Self::Red => 'X',
            Self::Blue => '@',
            Self::Purple => '%',
            Self::White => '-',
            Self::Dark => '.',
            Self::Flag => 'F',
            Self::Boom => '*',
        }
    }
}

/// One body row: a run of glyphs, or plain text that prints the same in
/// both formats (a stat line, a half-block picture, a card-suit bar).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Row {
    Glyphs(Vec<Glyph>),
    Text(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShareCard {
    /// The header, e.g. `late.sh Le Word #214 · 4/6`.
    pub title: String,
    pub rows: Vec<Row>,
}

/// Which card was shared. Closed so the metric label set is finite: the
/// dailies' labels are their roster keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShareCardKind {
    /// A finished daily's own card.
    Daily(DailyPuzzle),
    /// The lobby's day card.
    Day,
    /// The undercity's road (`deadchannel/fight/share.rs`).
    Road,
}

/// Render a card as the text the player pastes.
pub fn render(card: &ShareCard, format: ShareFormat) -> String {
    let mut out = String::new();
    out.push_str(&card.title);
    out.push('\n');
    for row in &card.rows {
        match row {
            Row::Glyphs(glyphs) => match format {
                ShareFormat::Emoji => {
                    for glyph in glyphs {
                        out.push_str(glyph.emoji());
                    }
                }
                ShareFormat::Ascii => {
                    for glyph in glyphs {
                        out.push(glyph.ascii());
                    }
                }
            },
            Row::Text(text) => out.push_str(text),
        }
        out.push('\n');
    }
    out.push_str(FOOTER);
    out
}

/// The header line: `late.sh <Game> #<n> · <result>`, or just
/// `late.sh <Game> #<n>` when the body already tells the result.
pub fn title(game: &str, number: i64, result: Option<&str>) -> String {
    match result {
        Some(result) => format!("late.sh {game} #{number} · {result}"),
        None => format!("late.sh {game} #{number}"),
    }
}

/// The row between a puzzle's start and its solve: `⬇️ 36 moves`.
pub fn arrow_row(moves: u32) -> Row {
    Row::Text(format!("⬇️ {moves} moves"))
}

/// The first day the Arcade ran a daily. Every card counts from here, so
/// the number is the same across all of one day's cards: it is the day of
/// the Arcade, not of the game. Never move it: every card already pasted
/// would renumber.
pub const ARCADE_EPOCH: NaiveDate = date(2026, 4, 11);

/// Days since `ARCADE_EPOCH`, one-based: the epoch day is #1.
pub fn puzzle_number(day: NaiveDate) -> i64 {
    (day - ARCADE_EPOCH).num_days() + 1
}

/// The icon printed under a daily's box on the day card, so a reader can
/// tell which box is which without a legend. One full-width emoji each, so
/// the row lines up under the boxes wherever the card is pasted.
pub const fn icon(puzzle: DailyPuzzle) -> &'static str {
    match puzzle {
        DailyPuzzle::LeWord => "🔤",
        DailyPuzzle::RubiksCube => "🧊",
        DailyPuzzle::SlidingPuzzle => "🧩",
        DailyPuzzle::Sudoku => "🔢",
        DailyPuzzle::Nonogram => "🎨",
        DailyPuzzle::Minesweeper => "💣",
        DailyPuzzle::Solitaire => "🃏",
        DailyPuzzle::Spider => "🕷️",
        DailyPuzzle::Netwalk => "🔌",
        DailyPuzzle::ChessPuzzle => "♟️",
        DailyPuzzle::WordWheel => "🎡",
        DailyPuzzle::Quartets => "🔗",
    }
}

/// The day card: one glyph per daily in lobby order (`DailyPuzzle::ALL`),
/// filled for each won today, with each daily's icon beneath its box, plus
/// the daily streak and the stars. `won` answers for each puzzle.
pub fn day_card(
    day: NaiveDate,
    won: impl Fn(DailyPuzzle) -> bool,
    streak_days: i32,
    stars: i64,
) -> ShareCard {
    let marks: Vec<Glyph> = DailyPuzzle::ALL
        .iter()
        .map(|puzzle| {
            if won(*puzzle) {
                Glyph::Green
            } else {
                Glyph::Dark
            }
        })
        .collect();
    let icons: String = DailyPuzzle::ALL
        .iter()
        .map(|puzzle| icon(*puzzle))
        .collect();
    let won_count = marks.iter().filter(|g| **g == Glyph::Green).count();
    let number = puzzle_number(day);
    let mut result = format!("{won_count}/{}", DailyPuzzle::ALL.len());
    if streak_days > 0 {
        result.push_str(&format!(" · 🔥 {streak_days}"));
    }
    if stars > 0 {
        result.push_str(&format!(" · {STAR_GLYPH} {stars}"));
    }
    ShareCard {
        title: title("Daily", number, Some(&result)),
        rows: vec![Row::Glyphs(marks), Row::Text(icons)],
    }
}

/// A 0/1 picture as half-block text, two picture rows per text row, so a
/// 10x10 fits in five rows. `filled` is true for a dark cell. Leading
/// spaces are kept, since they place the picture; trailing spaces and
/// empty lines are dropped.
pub fn half_block_picture(filled: &[Vec<bool>]) -> Vec<Row> {
    filled
        .chunks(2)
        .filter_map(|pair| {
            let top = &pair[0];
            let bottom = pair.get(1);
            let text: String = top
                .iter()
                .enumerate()
                .map(|(col, &t)| {
                    let b = bottom.is_some_and(|row| row.get(col).copied().unwrap_or(false));
                    match (t, b) {
                        (true, true) => '█',
                        (true, false) => '▀',
                        (false, true) => '▄',
                        (false, false) => ' ',
                    }
                })
                .collect();
            let text = text.trim_end();
            if text.is_empty() {
                None
            } else {
                Some(Row::Text(text.to_string()))
            }
        })
        .collect()
}

const fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(year, month, day) {
        Some(d) => d,
        None => panic!("invalid epoch date"),
    }
}

#[cfg(test)]
#[path = "share_test.rs"]
mod share_test;
