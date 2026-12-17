use chrono::Utc;
use late_core::models::{
    chat_room::ChatRoom,
    chat_room_member::ChatRoomMember,
    field::{FieldBoard, FieldGame},
    mural::MuralPicture,
};
use late_core::mural::Picture;
use late_core::test_utils::create_test_user;

use super::board::{CellView, FieldRules};
use super::quilt::{self, Digit, Layout};
use super::svc::FieldService;
use crate::app::arcade::state::LobbyCard;
use crate::app::common::primitives::Screen;
use crate::test_helpers::{
    SessionWorld, make_app_in_world, new_test_db, wait_for_app, wait_for_render_contains,
};

const RULES: FieldRules = FieldRules {
    rows: 6,
    cols: 8,
    mines: 12,
    quilt: Layout { across: 1, down: 1 },
    daily_opens: 3,
    daily_marks: 2,
    mural_marks: 4,
    lapse_days: 7,
    reward_chips: 1_000,
    reward_opens: 2,
    opens_time: FieldRules::HOUSE.opens_time,
};

/// The minefield end to end, as a session meets it: its card on top of
/// the Arcade lobby, Enter onto the board, a key that opens a cell, and
/// from then on a row on Home's `now` tile that the backtick walks to.
#[tokio::test]
async fn the_arcade_card_opens_the_board_and_an_open_puts_it_among_the_backtick_stops() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "field-flow-kira").await;
    let mut client = db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, kira.id)
        .await
        .expect("join lounge");
    let tx = client.transaction().await.expect("tx");
    FieldBoard::raise_in_tx(
        &tx,
        RULES.minefield_params(42),
        chrono::DateTime::UNIX_EPOCH,
    )
    .await
    .expect("raise a board");
    tx.commit().await.expect("commit");
    let svc = FieldService::new(db.clone(), RULES);
    svc.refresh().await.expect("refresh");
    let world = SessionWorld {
        field_service: Some(svc),
        ..SessionWorld::default()
    };
    let mut app = make_app_in_world(db.clone(), kira.id, "field-flow-it", world);
    app.resize(160, 50).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;
    let today = Utc::now().date_naive();

    // Somebody who never opened a cell is not reminded of the board.
    assert_eq!(app.field.opens_waiting(Utc::now()), None);

    // The card heads the lobby, one step up from the first daily.
    app.set_screen(Screen::Arcade);
    wait_for_render_contains(&mut app, "Shared Games").await;
    wait_for_render_contains(
        &mut app,
        "board 1 \u{b7} 36 cells left \u{b7} 0 players \u{b7} 3 opens left",
    )
    .await;
    app.handle_input(b"k\r");
    assert!(app.arcade.is_playing_game);
    assert_eq!(app.arcade.game_selection, LobbyCard::Field);
    wait_for_render_contains(&mut app, "revealed 0/36").await;
    wait_for_render_contains(&mut app, "D5: still hidden").await;

    // One step left, then open: the first open of a board is safe.
    app.handle_input(b"h\r");
    wait_for_app(&mut app, "the open to land", |app| {
        app.field.ration(today).opens_left == 2
    })
    .await;
    wait_for_render_contains(&mut app, &format!("D4: opened by {}", kira.username)).await;
    wait_for_render_contains(&mut app, "opens 2/3").await;

    // Now a player: the backtick hops home, where the tile holds the rest
    // of today's opens, and hops back onto the board.
    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Dashboard);
    assert!(!app.arcade.is_playing_game);
    wait_for_render_contains(&mut app, "minefield").await;
    wait_for_render_contains(&mut app, "15 left").await;
    wait_for_render_contains(&mut app, "2 moves").await;
    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Arcade);
    assert!(app.arcade.is_playing_game);
    assert_eq!(app.arcade.game_selection, LobbyCard::Field);

    app.handle_input(b"q");
    assert!(!app.arcade.is_playing_game, "q is back to the lobby");
    wait_for_render_contains(&mut app, "1 player \u{b7} 2 opens left").await;
}

/// A board raised to open later and not open yet, as a session meets it: the
/// lobby card counts down to it, the board says when it opens, a key on it
/// spends nothing and says why, and it is nobody's backtick stop.
#[tokio::test]
async fn a_board_that_has_not_opened_says_when_it_does_and_takes_no_open() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "field-wait-kira").await;
    let mut client = db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, kira.id)
        .await
        .expect("join lounge");
    let opens_at = Utc::now() + chrono::Duration::hours(5) + chrono::Duration::minutes(30);
    let tx = client.transaction().await.expect("tx");
    FieldBoard::raise_in_tx(&tx, RULES.minefield_params(42), opens_at)
        .await
        .expect("raise a board");
    tx.commit().await.expect("commit");
    let svc = FieldService::new(db.clone(), RULES);
    svc.refresh().await.expect("refresh");
    let world = SessionWorld {
        field_service: Some(svc),
        ..SessionWorld::default()
    };
    let mut app = make_app_in_world(db.clone(), kira.id, "field-wait-it", world);
    app.resize(160, 50).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    app.set_screen(Screen::Arcade);
    wait_for_render_contains(&mut app, "board 1 \u{b7} opens in 5h").await;
    app.handle_input(b"k\r");
    assert_eq!(app.arcade.game_selection, LobbyCard::Field);
    wait_for_render_contains(
        &mut app,
        &format!("BOARD 1 OPENS AT {}", opens_at.format("%H:%M UTC")),
    )
    .await;

    // The refusal names the day and the hour this board opens, not the
    // rules' hour.
    app.handle_input(b" ");
    wait_for_render_contains(
        &mut app,
        &format!("This board opens {} UTC", opens_at.format("%A at %H:%M")),
    )
    .await;
    assert_eq!(app.field.ration(Utc::now().date_naive()).opens_left, 3);
    assert_eq!(app.field.opens_waiting(Utc::now()), None);
}

/// Between two boards, as a session meets it: the lobby card says there is
/// a vote, Space casts one and it shows, and on the quilt it raises a
/// digit key places a digit instead of turning the page.
#[tokio::test]
async fn a_vote_is_cast_from_the_arcade_and_a_digit_lands_on_the_quilt_it_raises() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "field-vote-kira").await;
    let mut client = db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, kira.id)
        .await
        .expect("join lounge");
    // A picture nobody has played, so there are two games to pick from.
    let cells: String = (0..225)
        .map(|cell| if cell < 3 { '1' } else { '0' })
        .collect();
    let picture = Picture::parse(15, 15, &cells).expect("a picture");
    client
        .batch_execute(&MuralPicture::insert_sql("a bar", &picture))
        .await
        .expect("add a picture");
    let now = Utc::now();
    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(&tx, RULES.minefield_params(42), now)
        .await
        .expect("raise a board");
    FieldBoard::clear_in_tx(&tx, board.id, now)
        .await
        .expect("clear it");
    tx.commit().await.expect("commit");
    let svc = FieldService::new(db.clone(), RULES);
    svc.refresh().await.expect("refresh");
    let world = SessionWorld {
        field_service: Some(svc.clone()),
        ..SessionWorld::default()
    };
    let mut app = make_app_in_world(db.clone(), kira.id, "field-vote-it", world);
    app.resize(160, 50).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    app.set_screen(Screen::Arcade);
    wait_for_render_contains(&mut app, "0 votes in \u{b7} pick the next board").await;
    app.handle_input(b"k\r");
    wait_for_render_contains(&mut app, "What do we play for board 2?").await;
    app.handle_input(b"j ");
    wait_for_render_contains(&mut app, "your vote").await;

    svc.settle_vote(RULES.next_opening(now))
        .await
        .expect("settle")
        .expect("a board");
    // It opens at the house hour; a test does not wait for it.
    client
        .execute(
            "UPDATE field_boards SET opens_at = $1 WHERE number = 2",
            &[&now],
        )
        .await
        .expect("open it now");
    svc.refresh().await.expect("refresh");
    wait_for_app(&mut app, "the quilt is up", |app| {
        app.field.screen().game() == Some(FieldGame::Quilt)
    })
    .await;
    let view = app.field.shown().expect("the quilt");
    // The first digit nobody can see is taken, in the cursor's first empty
    // cell to the right or where it stands.
    let mut cell = app.field.cursor();
    while view.cell(cell) != CellView::Hidden {
        cell += 1;
    }
    let steps = cell - app.field.cursor();
    let digit = (1..=9)
        .filter_map(Digit::new)
        .find(|digit| quilt::clash(view.size, |at| view.digit(at), cell, *digit).is_none())
        .expect("every empty cell has a digit");
    app.handle_input("l".repeat(steps as usize).as_bytes());
    assert_eq!(app.field.cursor(), cell);
    app.handle_input(digit.get().to_string().as_bytes());
    wait_for_app(&mut app, "the digit spent a move", |app| {
        app.field.ration(now.date_naive()).opens_left < 3
    })
    .await;
    assert_eq!(
        app.screen,
        Screen::Arcade,
        "the digit did not turn the page"
    );
}
