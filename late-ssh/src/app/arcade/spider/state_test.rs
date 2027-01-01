use super::*;

/// A session with both daily boards dealt and nothing played. Shared with
/// `input_test.rs` and `ui_test.rs`.
pub(crate) fn test_state() -> State {
    let db = late_core::db::Db::new(&late_core::db::DbConfig::default()).expect("lazy db");
    State::new(
        Uuid::nil(),
        SpiderService::new(db, tokio::sync::broadcast::channel(4).0),
        Vec::new(),
    )
}

/// A board with `cards` face up on column 0 and nothing anywhere else, so a
/// rule can be put under the microscope without dealing 104 cards around it.
fn board_with(columns: &[&[Card]]) -> State {
    let mut state = test_state();
    state.stock.clear();
    state.foundations = array::from_fn(|_| Vec::new());
    state.tableau = array::from_fn(|_| Vec::new());
    for (col, cards) in columns.iter().enumerate() {
        state.tableau[col] = cards
            .iter()
            .map(|card| TableauCard {
                card: *card,
                face_up: true,
            })
            .collect();
    }
    state
}

fn card(suit: Suit, rank: u8) -> Card {
    Card { suit, rank }
}

/// King down to ace in one suit: the run a foundation takes.
fn full_run(suit: Suit) -> Vec<Card> {
    (1..=RUN_LEN as u8)
        .rev()
        .map(|rank| card(suit, rank))
        .collect()
}

/// Seven runs banked and the eighth lying whole and face up on column 0:
/// one collection away from a won board. Shared with `ui_test.rs`, which
/// needs a board that can be finished in one call.
pub(crate) fn almost_won_state() -> State {
    let mut state = test_state();
    state.mode = Mode::Personal;
    state.stock.clear();
    state.tableau = array::from_fn(|_| Vec::new());
    state.foundations = array::from_fn(|slot| {
        if slot < FOUNDATIONS - 1 {
            full_run(Suit::Spades)
        } else {
            Vec::new()
        }
    });
    state.tableau[0] = full_run(Suit::Hearts)
        .into_iter()
        .map(|card| TableauCard {
            card,
            face_up: true,
        })
        .collect();
    state
}

/// The same board with the last run collected and the win counted. The
/// collection and the win check are private to this module, so the
/// renderer's tests get the finished board from here.
pub(crate) fn won_state() -> State {
    let mut state = almost_won_state();
    state.collect_completed_runs();
    state.check_for_win();
    state
}

#[test]
fn reset_confirmation_is_per_action_kind() {
    let mut state = test_state();

    // Two presses of the same key confirm and fire.
    assert!(!state.request_reset(ResetKind::Reset));
    assert!(state.request_reset(ResetKind::Reset));
    assert_eq!(state.reset_pending, None);

    // A press for a different kind re-arms for that kind instead of
    // firing the originally-armed action.
    assert!(!state.request_reset(ResetKind::NewBoard));
    assert!(!state.request_reset(ResetKind::Reset));
    assert_eq!(state.reset_pending, Some(ResetKind::Reset));
    assert!(state.request_reset(ResetKind::Reset));
    assert_eq!(state.reset_pending, None);
}

#[test]
fn seeded_deal_lays_out_two_packs() {
    for difficulty_key in DIFFICULTIES {
        let snapshot = snapshot_from_seed(42, difficulty_key);
        let count = snapshot.stock.len()
            + snapshot.foundations.iter().map(Vec::len).sum::<usize>()
            + snapshot.tableau.iter().map(Vec::len).sum::<usize>();
        assert_eq!(count, DECK_SIZE, "{difficulty_key}");
        assert_eq!(snapshot.stock.len(), 50, "{difficulty_key}");

        let heights: Vec<usize> = snapshot.tableau.iter().map(Vec::len).collect();
        assert_eq!(
            heights,
            vec![6, 6, 6, 6, 5, 5, 5, 5, 5, 5],
            "{difficulty_key}"
        );

        // Exactly the last card of each column shows.
        for pile in &snapshot.tableau {
            let face_up: Vec<bool> = pile.iter().map(|entry| entry.face_up).collect();
            let mut expected = vec![false; pile.len()];
            *expected.last_mut().expect("a dealt column") = true;
            assert_eq!(face_up, expected, "{difficulty_key}");
        }
    }
}

#[test]
fn the_deck_holds_eight_whole_runs_of_the_boards_suits() {
    for (difficulty_key, suits) in [("2-suit", 2usize), ("4-suit", 4)] {
        let deck = deck(difficulty_key);
        assert_eq!(deck.len(), DECK_SIZE);

        let dealt: std::collections::HashSet<Suit> = deck.iter().map(|card| card.suit).collect();
        assert_eq!(dealt.len(), suits, "{difficulty_key}");

        // Every rank of every suit the same number of times, so the pack
        // splits into exactly eight king-to-ace runs.
        let copies = DECK_SIZE / (RUN_LEN * suits);
        for suit in dealt {
            for rank in 1..=RUN_LEN as u8 {
                let found = deck
                    .iter()
                    .filter(|card| card.suit == suit && card.rank == rank)
                    .count();
                assert_eq!(found, copies, "{difficulty_key} {suit:?} {rank}");
            }
        }
    }
}

#[test]
fn a_run_lifts_only_when_it_is_one_suit_in_order() {
    // Spades 9-8-7 in order: the whole run lifts from any card in it.
    let state = board_with(&[&[
        card(Suit::Spades, 9),
        card(Suit::Spades, 8),
        card(Suit::Spades, 7),
    ]]);
    assert!(state.liftable(0, 0));
    assert!(state.liftable(0, 1));
    assert!(state.liftable(0, 2));

    // A heart in the middle breaks it: only the tail below the break lifts.
    let state = board_with(&[&[
        card(Suit::Spades, 9),
        card(Suit::Hearts, 8),
        card(Suit::Hearts, 7),
    ]]);
    assert!(!state.liftable(0, 0));
    assert!(state.liftable(0, 1));

    // A gap in rank breaks it too, even in one suit.
    let state = board_with(&[&[card(Suit::Spades, 9), card(Suit::Spades, 7)]]);
    assert!(!state.liftable(0, 0));
    assert!(state.liftable(0, 1));
}

#[test]
fn a_face_down_card_never_lifts() {
    let mut state = board_with(&[&[card(Suit::Spades, 9), card(Suit::Spades, 8)]]);
    state.tableau[0][0].face_up = false;
    assert!(!state.liftable(0, 0));
    assert!(state.liftable(0, 1));
}

#[test]
fn a_card_lands_on_the_next_rank_up_in_any_suit() {
    let mut state = board_with(&[&[card(Suit::Spades, 7)], &[card(Suit::Hearts, 8)]]);
    assert!(state.try_move_to_tableau(Selection { col: 0, row: 0 }, 1));
    assert_eq!(state.tableau[0].len(), 0);
    assert_eq!(state.tableau[1].len(), 2);

    // The wrong rank is refused whatever the suit.
    let mut state = board_with(&[&[card(Suit::Spades, 7)], &[card(Suit::Spades, 10)]]);
    assert!(!state.try_move_to_tableau(Selection { col: 0, row: 0 }, 1));
}

#[test]
fn any_card_fills_an_empty_column() {
    // Klondike's king-only rule must not apply here: a lone five moves into
    // the gap just as happily.
    let mut state = board_with(&[&[card(Suit::Hearts, 5)]]);
    assert!(state.try_move_to_tableau(Selection { col: 0, row: 0 }, 3));
    assert_eq!(state.tableau[3].len(), 1);
    assert_eq!(state.tableau[3][0].card.rank, 5);
}

#[test]
fn moving_off_a_column_turns_the_card_beneath() {
    let mut state = board_with(&[
        &[card(Suit::Clubs, 4), card(Suit::Spades, 7)],
        &[card(Suit::Hearts, 8)],
    ]);
    state.tableau[0][0].face_up = false;
    assert!(state.try_move_to_tableau(Selection { col: 0, row: 1 }, 1));
    assert!(state.tableau[0][0].face_up);
}

#[tokio::test]
async fn the_stock_deals_a_card_onto_every_column() {
    let mut state = test_state();
    let before: Vec<usize> = state.tableau.iter().map(Vec::len).collect();
    let stock_before = state.stock.len();

    assert!(state.deal_row());

    let after: Vec<usize> = state.tableau.iter().map(Vec::len).collect();
    assert_eq!(
        after,
        before.iter().map(|len| len + 1).collect::<Vec<_>>(),
        "every column gains one"
    );
    assert_eq!(state.stock.len(), stock_before - COLUMNS);
    // Every card the stock lays down is face up.
    assert!(
        state
            .tableau
            .iter()
            .all(|pile| { pile.last().expect("a dealt column").face_up })
    );
}

#[tokio::test]
async fn the_stock_is_refused_while_a_column_is_empty() {
    let mut state = test_state();
    state.tableau[4] = Vec::new();
    let stock_before = state.stock.len();

    assert!(!state.deal_row(), "a gap on the table holds the stock back");
    assert_eq!(state.stock.len(), stock_before);

    // Fill the gap and the same press goes through.
    state.tableau[4].push(TableauCard {
        card: card(Suit::Spades, 2),
        face_up: true,
    });
    assert!(state.deal_row());
}

#[tokio::test]
async fn an_exhausted_stock_deals_nothing() {
    let mut state = test_state();
    for _ in 0..5 {
        assert!(state.deal_row(), "five rows is the whole stock");
    }
    assert_eq!(state.stock.len(), 0);
    assert_eq!(state.deals_left(), 0);
    assert!(!state.deal_row());
}

#[test]
fn a_completed_run_takes_itself_off_the_table() {
    let mut run = vec![card(Suit::Clubs, 4)];
    run.extend(full_run(Suit::Spades));
    let mut state = board_with(&[&run]);
    state.tableau[0][0].face_up = false;

    assert!(state.collect_completed_runs());
    assert_eq!(state.runs_complete(), 1);
    assert_eq!(state.score(), RUN_LEN);
    assert_eq!(state.completed_suits(), vec![Suit::Spades]);
    // The run is gone and the card it was sitting on has turned over.
    assert_eq!(state.tableau[0].len(), 1);
    assert!(state.tableau[0][0].face_up);
}

#[test]
fn a_run_of_mixed_suits_is_not_complete() {
    let mut run = full_run(Suit::Spades);
    run[6] = card(Suit::Hearts, run[6].rank);
    let mut state = board_with(&[&run]);

    assert!(!state.collect_completed_runs());
    assert_eq!(state.runs_complete(), 0);
    assert_eq!(state.tableau[0].len(), RUN_LEN);
}

#[test]
fn eight_runs_wins_the_board() {
    let mut state = almost_won_state();
    assert!(!state.is_game_over);

    state.collect_completed_runs();
    state.check_for_win();

    assert!(state.is_game_over);
    assert_eq!(state.runs_complete(), FOUNDATIONS);
    assert_eq!(state.score(), DECK_SIZE);
}

#[test]
fn a_win_undone_and_replayed_is_not_a_second_finish() {
    let mut state = almost_won_state();

    state.collect_completed_runs();
    state.check_for_win();
    assert!(state.finish_recorded);

    // Crossing the line again on the same board is the same win.
    state.check_for_win();
    assert!(state.finish_recorded);
    assert!(state.is_game_over);
}

#[tokio::test]
async fn a_new_deal_starts_uncounted() {
    let mut state = test_state();
    state.mode = Mode::Personal;
    state.finish_recorded = true;
    state.is_game_over = true;

    state.reroll();

    assert!(!state.finish_recorded);
    assert!(!state.is_game_over);
    assert_eq!(state.runs_complete(), 0);
}

#[test]
fn auto_move_prefers_its_own_suit_then_a_stranger_then_a_gap() {
    // A seven with three homes: spades-8 (its suit), hearts-8, and a gap.
    let mut state = board_with(&[
        &[card(Suit::Spades, 7)],
        &[card(Suit::Hearts, 8)],
        &[card(Suit::Spades, 8)],
    ]);
    assert_eq!(state.best_landing(Selection { col: 0, row: 0 }), Some(2));

    // Without its own suit on the table, any rank match beats the gap.
    state.tableau[2] = Vec::new();
    assert_eq!(state.best_landing(Selection { col: 0, row: 0 }), Some(1));

    // With nothing to land on, the gap is the last resort.
    state.tableau[1] = Vec::new();
    assert_eq!(state.best_landing(Selection { col: 0, row: 0 }), Some(1));
}

#[test]
fn picking_up_inside_a_broken_run_takes_the_part_that_lifts() {
    // The cursor sits on the nine, but only 8-7 is a run, so that is what
    // comes up rather than nothing at all.
    let mut state = board_with(&[&[
        card(Suit::Spades, 9),
        card(Suit::Hearts, 8),
        card(Suit::Hearts, 7),
    ]]);
    state.cursor = Focus::Tableau(0, 0);
    assert_eq!(
        state.selection_from_focus(),
        Some(Selection { col: 0, row: 1 })
    );
}

#[tokio::test]
async fn a_fresh_daily_deal_reads_as_untouched() {
    let mut state = test_state();
    assert!(state.is_fresh_deal());
    assert_eq!(state.first_unfinished_daily(), None);

    state.deal_row();
    assert!(!state.is_fresh_deal());
    assert_eq!(state.first_unfinished_daily(), Some(0));
}

#[test]
fn the_daily_deal_for_a_difficulty_is_the_same_every_time() {
    let state = test_state();
    let seed = state.svc.get_daily_seed("2-suit");
    let first = snapshot_from_seed(seed, "2-suit");
    let second = snapshot_from_seed(seed, "2-suit");
    assert_eq!(first.tableau, second.tableau);
    assert_eq!(first.stock, second.stock);

    // The two boards of a day are different deals.
    let four = snapshot_from_seed(state.svc.get_daily_seed("4-suit"), "4-suit");
    assert_ne!(first.tableau, four.tableau);
}
