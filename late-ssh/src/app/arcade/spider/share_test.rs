use chrono::NaiveDate;

use crate::app::arcade::share::{Row, ShareCard};
use crate::app::arcade::spider::state::Suit;

use super::card;

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 4, 11).unwrap()
}

#[test]
fn card_lays_the_eight_runs_out_four_to_a_row() {
    let runs = [
        Suit::Spades,
        Suit::Hearts,
        Suit::Spades,
        Suit::Hearts,
        Suit::Spades,
        Suit::Hearts,
        Suit::Spades,
        Suit::Hearts,
    ];
    assert_eq!(
        card(day(), 2, &runs),
        ShareCard {
            title: "late.sh Spider #1 · 2-suit · 8 runs".to_string(),
            rows: vec![
                Row::Text("♠ ♥ ♠ ♥".to_string()),
                Row::Text("♠ ♥ ♠ ♥".to_string()),
            ],
        }
    );
}

/// The four-suit board brags about the suits as much as the finish: the
/// card shows which ones came off, not just how many.
#[test]
fn a_four_suit_card_names_its_suits() {
    let runs = [
        Suit::Spades,
        Suit::Hearts,
        Suit::Clubs,
        Suit::Diamonds,
        Suit::Spades,
        Suit::Hearts,
        Suit::Clubs,
        Suit::Diamonds,
    ];
    let card = card(day(), 4, &runs);
    assert_eq!(card.title, "late.sh Spider #1 · 4-suit · 8 runs");
    assert_eq!(
        card.rows,
        vec![
            Row::Text("♠ ♥ ♣ ♦".to_string()),
            Row::Text("♠ ♥ ♣ ♦".to_string()),
        ]
    );
}
