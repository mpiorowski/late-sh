use late_core::models::field::{FieldBoard, FieldGame};
use late_core::test_utils::create_test_user;

use super::open;
use crate::app::arcade::netwalk::state::LENT_DIFFICULTY;
use crate::app::clubhouse::state::Tutorial;
use crate::app::common::primitives::Screen;
use crate::app::door::hub::state::HubGame;
use crate::app::field::{board::FieldRules, svc::FieldService};
use crate::test_helpers::{
    SessionWorld, chat_compose_app, make_app_in_world, new_test_db, render_plain, wait_for_app,
};

/// The Enter that ends the tour puts the box over the chat with the shared
/// board first, and Enter on it opens that board.
#[tokio::test]
async fn the_tour_ends_on_the_box_and_enter_opens_the_house_board() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let rules = FieldRules::HOUSE;
    let mut client = db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    FieldBoard::raise_in_tx(
        &tx,
        rules.minefield_params(42),
        chrono::DateTime::UNIX_EPOCH,
    )
    .await
    .expect("raise a board");
    tx.commit().await.expect("commit");
    let svc = FieldService::new(db.clone(), rules);
    svc.refresh().await.expect("refresh");
    let user = create_test_user(db, "whats-next-board-it").await;
    let world = SessionWorld {
        field_service: Some(svc),
        ..SessionWorld::default()
    };
    let mut app = make_app_in_world(db.clone(), user.id, "whats-next-board", world);
    app.resize(80, 24).expect("resize test terminal");
    app.skip_splash_for_tests();
    wait_for_app(&mut app, "the shared board is read", |app| {
        app.field.snapshot().board().is_some()
    })
    .await;

    app.clubhouse.tutorial = Tutorial::VisitWeek;
    app.handle_input(b"\r");
    assert_eq!(app.clubhouse.tutorial, Tutorial::Done);
    assert_eq!(app.screen, Screen::Dashboard);
    let frame = render_plain(&mut app);
    assert!(frame.contains("what next?"), "{frame}");
    assert!(
        frame.contains("one minefield we all work on, 10 moves today"),
        "{frame}"
    );
    assert!(frame.contains("[Esc] just look around"), "{frame}");

    // The page keys and Tab hold while it is up.
    app.handle_input(b"3\t");
    assert_eq!(app.screen, Screen::Dashboard);

    app.handle_input(b"\r");
    assert!(app.clubhouse.whats_next.is_none());
    assert_eq!(app.screen, Screen::Arcade);
    assert!(app.arcade.is_playing_game);
    assert_eq!(app.field.screen().game(), Some(FieldGame::Minefield));
    let frame = render_plain(&mut app);
    assert!(!frame.contains("what next?"), "{frame}");
}

/// With no shared board up the puzzle leads, and every other row goes where
/// it says; Esc stays in the chat.
#[tokio::test]
async fn every_other_row_goes_where_it_says_and_esc_stays_in_the_chat() {
    let (_test_db, mut app) = chat_compose_app("whats-next-rows").await;
    app.chat.reset_composer();

    open(&mut app);
    app.handle_input(b"\r");
    assert_eq!(app.screen, Screen::Arcade);
    assert!(app.arcade.is_playing_game);
    assert!(app.minesweeper_state.is_daily_active());
    assert_eq!(
        app.minesweeper_state.difficulty_key(),
        LENT_DIFFICULTY.key()
    );
    app.arcade.is_playing_game = false;

    app.set_screen(Screen::Dashboard);
    open(&mut app);
    app.handle_input(b"\x1b[B\r");
    assert_eq!(app.screen, Screen::Games);
    assert_eq!(
        app.games_hub_state.selected_game(HubGame::roster(false)),
        HubGame::Dcss
    );

    app.set_screen(Screen::Dashboard);
    open(&mut app);
    app.handle_input(b"jj\r");
    assert_eq!(app.screen, Screen::Dashboard);
    assert!(app.chat.composing);
    assert_eq!(app.chat.selected_room_id, app.chat.lounge_room_id());
    app.chat.reset_composer();

    open(&mut app);
    app.handle_input(b"\x1b");
    app.pending_escape_started_at =
        Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    crate::app::input::flush_pending_escape(&mut app);
    assert!(app.clubhouse.whats_next.is_none());
    assert_eq!(app.screen, Screen::Dashboard);
    assert!(!app.chat.composing);
}
