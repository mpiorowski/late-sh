use std::future::poll_fn;
use std::time::Duration;

use chrono::{NaiveDate, SubsecRound, Utc};
use tokio_postgres::{AsyncMessage, NoTls, Transaction};
use uuid::Uuid;

use crate::{
    models::field::{
        FIELD_CHANGED_CHANNEL, FieldBoard, FieldBoardParams, FieldCell, FieldDayUse,
        FieldGameParams, FieldHand, FieldMark, FieldMarkKind, FieldMove, FieldMoveParams,
        FieldOutcome, FieldSetup, FieldStatus, FieldTotals,
    },
    test_utils::{create_test_user, test_db},
};

const PARAMS: FieldBoardParams = FieldBoardParams {
    rows: 4,
    cols: 6,
    game: FieldGameParams::Minefield { mines: 5, seed: 42 },
};

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).expect("a day")
}

async fn open(
    tx: &Transaction<'_>,
    board: &FieldBoard,
    user_id: Uuid,
    cell: i32,
    outcome: FieldOutcome,
    on: NaiveDate,
) -> Option<Uuid> {
    let cells = match outcome {
        FieldOutcome::Opened => 1,
        FieldOutcome::Crater => 0,
    };
    let move_id = FieldMove::claim_in_tx(
        tx,
        FieldMoveParams {
            board_id: board.id,
            user_id,
            cell,
            digit: None,
            outcome,
            cells,
            day: on,
        },
        3,
    )
    .await
    .expect("claim")?;
    FieldCell::insert_in_tx(
        tx,
        board.id,
        move_id,
        &[cell],
        &[1],
        outcome == FieldOutcome::Crater,
    )
    .await
    .expect("cells");
    Some(move_id)
}

/// A board's opening is told once: not before it opens, then by the one
/// claim that lands.
#[tokio::test]
async fn a_board_s_opening_is_claimed_once_and_only_once_it_is_open() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let opens_at = Utc::now();

    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(&tx, PARAMS, opens_at)
        .await
        .expect("raise");
    tx.commit().await.expect("commit");
    assert_eq!(board.announced_at, None);

    let before = opens_at - chrono::Duration::minutes(1);
    assert!(
        !FieldBoard::claim_announcement(&**client, board.id, before)
            .await
            .expect("claim"),
        "a board is not told before it opens"
    );
    assert!(
        FieldBoard::claim_announcement(&**client, board.id, opens_at)
            .await
            .expect("claim")
    );
    assert!(
        !FieldBoard::claim_announcement(&**client, board.id, opens_at)
            .await
            .expect("claim"),
        "a board is told once"
    );
    let told = FieldBoard::find_standing(&**client)
        .await
        .expect("standing")
        .expect("a standing board");
    assert_eq!(told.opens_at, opens_at.trunc_subsecs(6));
    assert_eq!(told.announced_at, Some(opens_at.trunc_subsecs(6)));
}

/// One board stands at a time, the table holds that itself, and the
/// boards count up from one.
#[tokio::test]
async fn one_board_stands_and_the_next_is_numbered_after_it() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");

    let tx = client.transaction().await.expect("tx");
    assert_eq!(FieldBoard::lock_standing(&tx).await.expect("lock"), None);
    let first = FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");
    tx.commit().await.expect("commit");
    assert_eq!(first.number, 1);
    assert_eq!(first.status, FieldStatus::Standing);
    assert_eq!(
        first.setup,
        FieldSetup::Minefield {
            mines: 5,
            seed: 42,
            safe_cell: None
        }
    );

    // A second standing board is refused by the index, not by the caller.
    let tx = client.transaction().await.expect("tx");
    assert!(
        FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
            .await
            .is_err()
    );
    drop(tx);

    let tx = client.transaction().await.expect("tx");
    let standing = FieldBoard::lock_standing(&tx)
        .await
        .expect("lock")
        .expect("a standing board");
    assert_eq!(standing.id, first.id);
    assert!(
        FieldBoard::set_safe_cell_in_tx(&tx, first.id, 7)
            .await
            .expect("safe cell")
    );
    assert!(
        !FieldBoard::set_safe_cell_in_tx(&tx, first.id, 9)
            .await
            .expect("safe cell"),
        "the first open is recorded once"
    );
    let now = Utc::now();
    let cleared = FieldBoard::clear_in_tx(&tx, first.id, now)
        .await
        .expect("clear")
        .expect("cleared once");
    assert_eq!(cleared.status, FieldStatus::Cleared);
    assert_eq!(
        cleared.setup,
        FieldSetup::Minefield {
            mines: 5,
            seed: 42,
            safe_cell: Some(7)
        }
    );
    assert_eq!(
        FieldBoard::clear_in_tx(&tx, first.id, now)
            .await
            .expect("clear"),
        None,
        "a board is cleared once"
    );
    let second = FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");
    tx.commit().await.expect("commit");
    assert_eq!(second.number, 2);

    assert_eq!(
        FieldBoard::find_standing(&**client)
            .await
            .expect("standing")
            .map(|board| board.id),
        Some(second.id)
    );
    assert_eq!(
        FieldBoard::find_by_number(&**client, 1)
            .await
            .expect("by number")
            .map(|board| board.status),
        Some(FieldStatus::Cleared)
    );
}

/// The ration is held by the insert: the cap, the crater that ends a day,
/// and the next day starting clean.
#[tokio::test]
async fn the_ration_is_refused_in_the_query() {
    let test_db = test_db().await;
    let careful = create_test_user(&test_db.db, "field-careful").await.id;
    let unlucky = create_test_user(&test_db.db, "field-unlucky").await.id;
    let mut client = test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");

    for cell in 0..3 {
        assert!(
            open(&tx, &board, careful, cell, FieldOutcome::Opened, day(1))
                .await
                .is_some()
        );
    }
    assert_eq!(
        open(&tx, &board, careful, 3, FieldOutcome::Opened, day(1)).await,
        None,
        "the fourth open of a three-open day is refused"
    );
    assert!(
        open(&tx, &board, careful, 3, FieldOutcome::Opened, day(2))
            .await
            .is_some(),
        "the ration comes back with the day"
    );

    assert!(
        open(&tx, &board, unlucky, 10, FieldOutcome::Crater, day(1))
            .await
            .is_some()
    );
    assert_eq!(
        open(&tx, &board, unlucky, 11, FieldOutcome::Opened, day(1)).await,
        None,
        "a mine ends the day with opens still unspent"
    );
    tx.commit().await.expect("commit");

    assert_eq!(
        FieldMove::day_use_by_user(&**client, careful, day(1))
            .await
            .expect("day use"),
        FieldDayUse {
            opens: 3,
            crater: false
        }
    );
    assert_eq!(
        FieldMove::day_use_by_user(&**client, unlucky, day(1))
            .await
            .expect("day use"),
        FieldDayUse {
            opens: 1,
            crater: true
        }
    );
    let days = FieldMove::days_since(&**client, day(2))
        .await
        .expect("days");
    assert_eq!(days.len(), 1, "only the open made on or after the day");
    assert_eq!((days[0].user_id, days[0].day), (careful, day(2)));
}

/// A cell opens once: the primary key is the witness, whatever the caller
/// believed.
#[tokio::test]
async fn a_cell_cannot_be_uncovered_twice() {
    let test_db = test_db().await;
    let user = create_test_user(&test_db.db, "field-twice").await.id;
    let mut client = test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");
    let move_id = open(&tx, &board, user, 5, FieldOutcome::Opened, day(1))
        .await
        .expect("an open");
    assert!(
        FieldCell::insert_in_tx(&tx, board.id, move_id, &[5], &[2], false)
            .await
            .is_err()
    );
}

/// Hands come back in the order they joined, a flood counting as one good
/// open however many cells it uncovered, the log newest first, a deleted
/// account leaves its cells open and nameless, and the profile's totals
/// count only boards that were cleared.
#[tokio::test]
async fn a_board_reads_back_as_who_did_what() {
    let test_db = test_db().await;
    let first = create_test_user(&test_db.db, "field-first").await;
    let second = create_test_user(&test_db.db, "field-second").await;
    let mut client = test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");
    let flood = FieldMove::claim_in_tx(
        &tx,
        FieldMoveParams {
            board_id: board.id,
            user_id: first.id,
            cell: 0,
            digit: None,
            outcome: FieldOutcome::Opened,
            cells: 3,
            day: day(1),
        },
        3,
    )
    .await
    .expect("claim")
    .expect("an open");
    FieldCell::insert_in_tx(&tx, board.id, flood, &[0, 1, 2], &[0, 1, 2], false)
        .await
        .expect("cells");
    open(&tx, &board, second.id, 9, FieldOutcome::Crater, day(1)).await;
    open(&tx, &board, first.id, 4, FieldOutcome::Opened, day(1)).await;
    tx.commit().await.expect("commit");

    let hand = |user: &crate::models::user::User, opens, good, craters| FieldHand {
        user_id: Some(user.id),
        username: Some(user.username.clone()),
        opens,
        good,
        craters,
    };
    assert_eq!(
        FieldMove::hands(&**client, board.id).await.expect("hands"),
        vec![hand(&first, 2, 2, 0), hand(&second, 1, 0, 1)]
    );
    let log = FieldMove::recent(&**client, board.id, 2)
        .await
        .expect("log");
    assert_eq!(
        log.iter()
            .map(|row| (row.cell, row.outcome, row.cells))
            .collect::<Vec<_>>(),
        vec![(4, FieldOutcome::Opened, 1), (9, FieldOutcome::Crater, 0)]
    );
    let cells = FieldCell::list(&**client, board.id).await.expect("cells");
    assert_eq!(
        cells
            .iter()
            .map(|cell| (cell.cell, cell.adjacent, cell.crater, cell.user_id))
            .collect::<Vec<_>>(),
        vec![
            (0, 0, false, Some(first.id)),
            (1, 1, false, Some(first.id)),
            (2, 2, false, Some(first.id)),
            (4, 1, false, Some(first.id)),
            (9, 1, true, Some(second.id)),
        ]
    );

    // Standing boards are not counted as cleared.
    assert_eq!(
        FieldMove::totals_by_user(&**client, first.id)
            .await
            .expect("totals"),
        FieldTotals {
            boards_cleared: 0,
            good: 2,
            craters: 0
        }
    );
    let tx = client.transaction().await.expect("tx");
    FieldBoard::clear_in_tx(&tx, board.id, Utc::now())
        .await
        .expect("clear");
    tx.commit().await.expect("commit");
    assert_eq!(
        FieldMove::totals_by_user(&**client, first.id)
            .await
            .expect("totals"),
        FieldTotals {
            boards_cleared: 1,
            good: 2,
            craters: 0
        }
    );
    assert_eq!(
        FieldMove::totals_by_user(&**client, second.id)
            .await
            .expect("totals"),
        FieldTotals {
            boards_cleared: 0,
            good: 0,
            craters: 1
        },
        "a crater alone did not help clear the board"
    );

    // The opener's account goes; the board keeps its cells.
    client
        .execute("DELETE FROM users WHERE id = $1", &[&first.id])
        .await
        .expect("delete user");
    let cells = FieldCell::list(&**client, board.id).await.expect("cells");
    assert_eq!(cells.len(), 5);
    assert!(cells.iter().take(4).all(|cell| cell.user_id.is_none()));
    let hands = FieldMove::hands(&**client, board.id).await.expect("hands");
    assert_eq!(hands[0].user_id, None);
    assert_eq!(hands[0].username, None);
    assert_eq!(hands[0].good, 2);
}

/// The mark cap counts the marks a person set today on this board, lets
/// them change their own, and a mark is taken over by whoever sets it next.
#[tokio::test]
async fn marks_are_capped_per_day_and_held_by_the_last_setter() {
    let test_db = test_db().await;
    let flagger = create_test_user(&test_db.db, "field-flagger").await;
    let other = create_test_user(&test_db.db, "field-other").await;
    let mut client = test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");
    let set =
        |cell, user_id, kind, on| FieldMark::set_in_tx(&tx, board.id, cell, user_id, kind, on, 2);

    assert!(
        set(1, flagger.id, FieldMarkKind::Flag, day(1))
            .await
            .expect("set")
    );
    assert!(
        set(2, flagger.id, FieldMarkKind::Flag, day(1))
            .await
            .expect("set")
    );
    assert!(
        !set(3, flagger.id, FieldMarkKind::Flag, day(1))
            .await
            .expect("set"),
        "a third mark on a two-mark day is refused"
    );
    assert!(
        set(2, flagger.id, FieldMarkKind::Question, day(1))
            .await
            .expect("set"),
        "changing your own mark is not a new one"
    );
    assert!(
        set(3, flagger.id, FieldMarkKind::Flag, day(2))
            .await
            .expect("set"),
        "yesterday's marks do not count against today"
    );
    assert!(
        set(1, other.id, FieldMarkKind::Question, day(2))
            .await
            .expect("set")
    );
    assert_eq!(
        FieldMark::find_in_tx(&tx, board.id, 1).await.expect("find"),
        Some(FieldMarkKind::Question)
    );
    assert_eq!(
        FieldMark::find_in_tx(&tx, board.id, 9).await.expect("find"),
        None
    );

    assert_eq!(
        FieldMark::clear_in_tx(&tx, board.id, &[2, 9])
            .await
            .expect("clear"),
        1
    );
    tx.commit().await.expect("commit");

    let marks = FieldMark::list(&**client, board.id).await.expect("marks");
    assert_eq!(
        marks
            .iter()
            .map(|mark| (mark.cell, mark.kind, mark.username.as_str(), mark.day))
            .collect::<Vec<_>>(),
        vec![
            (1, FieldMarkKind::Question, other.username.as_str(), day(2)),
            (3, FieldMarkKind::Flag, flagger.username.as_str(), day(2)),
        ]
    );
}

/// Every write to the field tells every replica, through the triggers and
/// on the channel the listener subscribes to; a write that rolls back tells
/// nobody.
#[tokio::test]
async fn a_committed_write_notifies_on_the_field_channel() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");

    let cfg = test_db.db.config();
    let mut listener_config = tokio_postgres::Config::new();
    listener_config
        .host(&cfg.host)
        .port(cfg.port)
        .user(&cfg.user)
        .password(&cfg.password)
        .dbname(&cfg.dbname);
    let (listener, mut connection) = listener_config
        .connect(NoTls)
        .await
        .expect("listener connection");
    let listen_statement = format!("LISTEN {FIELD_CHANGED_CHANNEL};");
    let listen = listener.batch_execute(&listen_statement);
    tokio::pin!(listen);
    let mut listen_done = false;
    while !listen_done {
        tokio::select! {
            result = &mut listen, if !listen_done => {
                result.expect("listen");
                listen_done = true;
            }
            message = poll_fn(|cx| connection.poll_message(cx)) => {
                let _ = message.expect("connection open").expect("connection ok");
            }
        }
    }

    let rolled_back = client.transaction().await.expect("tx");
    FieldBoard::raise_in_tx(&rolled_back, PARAMS, Utc::now())
        .await
        .expect("raise");
    drop(rolled_back);

    let tx = client.transaction().await.expect("tx");
    FieldBoard::raise_in_tx(&tx, PARAMS, Utc::now())
        .await
        .expect("raise");
    tx.commit().await.expect("commit");

    let notification = loop {
        let message = tokio::time::timeout(
            Duration::from_secs(5),
            poll_fn(|cx| connection.poll_message(cx)),
        )
        .await
        .expect("field notification")
        .expect("connection open")
        .expect("connection ok");
        if let AsyncMessage::Notification(notification) = message {
            break notification;
        }
    };
    assert_eq!(notification.channel(), FIELD_CHANGED_CHANNEL);
    assert_eq!(notification.payload(), "");
    assert_eq!(
        FieldBoard::find_standing(&**client)
            .await
            .expect("standing")
            .map(|board| board.number),
        Some(1),
        "the rolled-back board never existed"
    );
}
