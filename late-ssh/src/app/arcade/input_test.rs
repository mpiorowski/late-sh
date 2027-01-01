use super::*;

/// The lobby walks one order (`LobbyCard::all()`): the shared board, the
/// dailies, then the score games, and wraps at both ends.
#[test]
fn lobby_navigation_walks_the_roster_order_and_wraps() {
    let mut forward = vec![LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::LeWord))];
    for _ in 0..16 {
        forward.push(next_lobby_selection(*forward.last().expect("a game")));
    }
    assert_eq!(
        forward,
        vec![
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::LeWord)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::WordWheel)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Quartets)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Sudoku)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Nonogram)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Minesweeper)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Netwalk)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::ChessPuzzle)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Solitaire)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Spider)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle)),
            LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::RubiksCube)),
            LobbyCard::Game(ArcadeGame::Score(ScoreGame::TwentyFortyEight)),
            LobbyCard::Game(ArcadeGame::Score(ScoreGame::Lateris)),
            LobbyCard::Game(ArcadeGame::Score(ScoreGame::Snake)),
            LobbyCard::Game(ArcadeGame::Score(ScoreGame::Traffic)),
            LobbyCard::Field,
        ]
    );
    assert_eq!(
        next_lobby_selection(LobbyCard::Field),
        LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::LeWord))
    );
    assert_eq!(
        prev_lobby_selection(LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::LeWord))),
        LobbyCard::Field
    );
    assert_eq!(
        prev_lobby_selection(LobbyCard::Game(ArcadeGame::Score(
            ScoreGame::TwentyFortyEight
        ))),
        LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::RubiksCube))
    );
}

#[tokio::test]
async fn sliding_puzzle_q_and_escape_return_to_arcade_lobby() {
    use crate::test_helpers::{make_app, new_test_db};
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "sliding-puzzle-exit-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "sliding-puzzle-exit-token");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle));

    for key in [b'q', 0x1B] {
        app.arcade.is_playing_game = true;
        assert!(handle_key(&mut app, key));
        assert!(!app.arcade.is_playing_game);
        assert_eq!(app.screen, Screen::Arcade);
    }
}

#[tokio::test]
async fn sliding_puzzle_left_click_moves_an_adjacent_tile_into_the_gap() {
    use crate::{
        app::input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput},
        test_helpers::{make_app, new_test_db},
    };
    use late_core::{models::chips::Difficulty, test_utils::create_test_user};

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "sliding-puzzle-click-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "sliding-puzzle-click-token");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle));
    app.arcade.is_playing_game = true;
    app.sliding_puzzle_state.set_board_for_test(
        Difficulty::Easy,
        vec![1, 2, 3, 4, 0, 5, 6, 7, 8],
        0,
    );

    let area = arcade_content_area(&app);
    let difficulty = app.sliding_puzzle_state.difficulty();
    let (x, y) = (0..area.height)
        .flat_map(|y| (0..area.width).map(move |x| (x, y)))
        .find(|&(x, y)| {
            crate::app::arcade::sliding_puzzle::ui::hit_test(
                area,
                difficulty,
                app.sliding_puzzle_state.art_tile_geometry(),
                x,
                y,
            ) == Some(7)
        })
        .expect("clickable tile");
    let event = ParsedInput::Mouse(MouseEvent {
        kind: MouseEventKind::Down,
        button: Some(MouseButton::Left),
        x: x + 1,
        y: y + 1,
        modifiers: Default::default(),
    });

    assert!(handle_event(&mut app, &event));
    assert_eq!(
        app.sliding_puzzle_state.board(),
        &[1, 2, 3, 4, 7, 5, 6, 0, 8]
    );
    assert_eq!(app.sliding_puzzle_state.moves(), 1);
}

#[tokio::test]
async fn le_word_s_types_a_letter_until_the_round_ends_then_copies_the_card() {
    use crate::test_helpers::{make_app, new_test_db};
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "le-word-share-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "le-word-share-token");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::LeWord));
    app.arcade.is_playing_game = true;
    app.le_word_state.daily_word_loaded = true;
    app.le_word_state.answer = "shade".to_string();

    assert!(handle_key(&mut app, b's'));
    assert_eq!(app.le_word_state.current_guess, "s");
    assert!(app.pending_clipboard.is_none());

    app.le_word_state.current_guess.clear();
    app.le_word_state.guesses = vec!["adieu".to_string(), "shade".to_string()];
    app.le_word_state.is_game_over = true;
    app.le_word_state.won = true;

    assert!(handle_key(&mut app, b's'));
    let card = app.pending_clipboard.take().expect("card copied");
    assert!(card.starts_with("late.sh Le Word #"), "{card}");
    assert!(
        card.contains("· 2/6\n🟨🟨⬛🟨⬛\n🟩🟩🟩🟩🟩\nssh late.sh"),
        "{card}"
    );
    assert_eq!(app.le_word_state.current_guess, "");
    assert!(app.arcade.is_playing_game);
}

#[tokio::test]
async fn lobby_s_copies_the_day_card() {
    use crate::test_helpers::{make_app, new_test_db};
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "day-card-share-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "day-card-share-token");
    app.set_screen(Screen::Arcade);
    app.arcade.is_playing_game = false;

    assert!(handle_key(&mut app, b's'));
    let card = app.pending_clipboard.take().expect("day card copied");
    assert!(card.starts_with("late.sh Daily #"), "{card}");
    assert!(
        card.contains("· 0/11\n⬛⬛⬛⬛⬛⬛⬛⬛⬛⬛⬛\n🔤🎡🔗🔢🎨💣🔌♟️🃏🧩🧊\nssh late.sh"),
        "{card}"
    );
}

/// The rules card owns the page while it is up: an arrow or a click meant
/// for the card must not play the board behind it, and in the lobby an
/// arrow must not swap the card to another game.
#[tokio::test]
async fn the_rules_card_holds_arrows_and_clicks_off_the_board() {
    use crate::{
        app::input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput},
        test_helpers::{make_app, new_test_db},
    };
    use late_core::{models::chips::Difficulty, test_utils::create_test_user};

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "rules-card-holds-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "rules-card-holds-token");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle));
    app.arcade.is_playing_game = true;
    let board = vec![1, 2, 3, 4, 0, 5, 6, 7, 8];
    app.sliding_puzzle_state
        .set_board_for_test(Difficulty::Easy, board.clone(), 0);

    let area = arcade_content_area(&app);
    let difficulty = app.sliding_puzzle_state.difficulty();
    let (x, y) = (0..area.height)
        .flat_map(|y| (0..area.width).map(move |x| (x, y)))
        .find(|&(x, y)| {
            crate::app::arcade::sliding_puzzle::ui::hit_test(
                area,
                difficulty,
                app.sliding_puzzle_state.art_tile_geometry(),
                x,
                y,
            ) == Some(7)
        })
        .expect("clickable tile");
    let click = ParsedInput::Mouse(MouseEvent {
        kind: MouseEventKind::Down,
        button: Some(MouseButton::Left),
        x: x + 1,
        y: y + 1,
        modifiers: Default::default(),
    });

    assert!(handle_key(&mut app, b'!'));
    assert!(handle_event(&mut app, &click));
    for arrow in *b"ABCD" {
        assert!(handle_arrow(&mut app, arrow));
    }
    assert_eq!(app.sliding_puzzle_state.board(), board.as_slice());
    assert_eq!(app.sliding_puzzle_state.moves(), 0);

    // Over the lobby the card stays on the game it was opened for.
    app.arcade.is_playing_game = false;
    assert!(handle_arrow(&mut app, b'B'));
    assert_eq!(
        app.arcade.game_selection,
        LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::SlidingPuzzle))
    );
}

/// `q` is one of the card's close keys. In the lobby it must close the card,
/// not reach the global quit behind it.
#[tokio::test]
async fn q_closes_a_rules_card_over_the_lobby_instead_of_quitting() {
    use crate::test_helpers::{make_app, new_test_db};
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "rules-card-q-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "rules-card-q-token");
    app.set_screen(Screen::Arcade);

    app.handle_input(b"!");
    assert!(app.arcade.rules_open);
    app.handle_input(b"q");
    assert!(!app.arcade.rules_open, "q closes the card");
    assert!(!app.show_quit_confirm, "q did not reach the global quit");
}

/// A real-time run stands still under the rules card and goes on once the
/// card is put away: the card swallows the steering keys, so a run that
/// kept moving would end unseen.
#[tokio::test]
async fn the_rules_card_stops_a_real_time_run() {
    use crate::test_helpers::{make_app, new_test_db};
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "rules-card-pause-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "rules-card-pause-token");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = LobbyCard::Game(ArcadeGame::Score(ScoreGame::Snake));
    app.arcade.is_playing_game = true;
    let lives = app.snake_state.cobra.lives;
    // An unsteered snake runs into something sooner or later: that is the
    // run going on, seen from outside.
    let run_went_on = |app: &mut crate::app::state::App| {
        (0..3000).any(|_| {
            app.tick();
            app.snake_state.cobra.lives != lives || app.snake_state.is_game_over
        })
    };

    assert!(handle_key(&mut app, b'!'));
    assert!(!run_went_on(&mut app), "the snake ran on under the card");

    assert!(handle_key(&mut app, b'!'));
    assert!(
        run_went_on(&mut app),
        "the run goes on once the card is down"
    );
}
