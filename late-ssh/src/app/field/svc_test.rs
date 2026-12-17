//! The field's service against a real ephemeral DB: every rule of the
//! board lands in one transaction, so that is where they are tested.
//!
//! Each test raises its own board under a fixed seed, so the mines are
//! where they were the last time it ran.

use chrono::{DateTime, Days, TimeZone, Utc};
use late_core::db::Db;
use late_core::models::chips::{ChipMove, UserChips};
use late_core::models::field::{
    FieldBoard, FieldCell, FieldGame, FieldMark, FieldMarkKind, FieldMove, FieldSetup,
};
use late_core::models::mural::MuralPicture;
use late_core::mural::Picture;
use late_core::test_utils::create_test_user;
use uuid::Uuid;

use super::board::{CellView, FieldRules, GameView, Ration, took};
use super::svc::{
    Cleared, FieldError, FieldRefusal, FieldService, MarkIntent, Opened, OpenedWhat, RaisedNext,
};
use crate::app::activity::event::{ClearedField, FieldClearedStory, FieldOpenedStory};
use crate::app::games::mines;
use crate::test_helpers::{new_test_db, wait_until};

/// A board small enough to clear in a test and mined enough to stay in
/// pieces: three opens and two marks a day.
const RULES: FieldRules = FieldRules {
    rows: 6,
    cols: 8,
    mines: 12,
    daily_opens: 3,
    daily_marks: 2,
    mural_marks: 3,
    lapse_days: 7,
    reward_chips: 1_000,
    reward_opens: 2,
    opens_time: FieldRules::HOUSE.opens_time,
};

/// Where every test opens first: the middle, so the mines move off it.
const FIRST: u32 = 27;

/// A service with a board standing under a fixed seed.
async fn raised(db: &Db) -> (FieldService, FieldBoard) {
    let mut client = db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let board = FieldBoard::raise_in_tx(
        &tx,
        RULES.minefield_params(42),
        chrono::DateTime::UNIX_EPOCH,
    )
    .await
    .expect("raise a board");
    tx.commit().await.expect("commit");
    (FieldService::new(db.clone(), RULES), board)
}

/// The board's still-hidden cells, the safe ones then the mines, given
/// that its first open was `FIRST`. Only a test may know where the mines
/// are.
async fn hidden(db: &Db, board: &FieldBoard) -> (Vec<u32>, Vec<u32>) {
    let (rows, cols) = (usize::from(RULES.rows), usize::from(RULES.cols));
    let FieldSetup::Minefield { seed, .. } = board.setup else {
        panic!("board {} has no mines", board.number);
    };
    let mut map = mines::generate(seed as u64, rows, cols, RULES.mines as usize);
    mines::clear_first_click(
        &mut map,
        FIRST as usize / cols,
        FIRST as usize % cols,
        seed as u64,
    );
    let client = db.get().await.expect("db client");
    let uncovered: Vec<i32> = FieldCell::list(&**client, board.id)
        .await
        .expect("cells")
        .into_iter()
        .map(|cell| cell.cell)
        .collect();
    let (mut safe, mut mined) = (Vec::new(), Vec::new());
    for cell in 0..(rows * cols) as u32 {
        if uncovered.contains(&(cell as i32)) {
            continue;
        }
        match map[cell as usize / cols][cell as usize % cols] {
            true => mined.push(cell),
            false => safe.push(cell),
        }
    }
    (safe, mined)
}

async fn next_safe(db: &Db, board: &FieldBoard) -> u32 {
    *hidden(db, board)
        .await
        .0
        .first()
        .expect("a safe cell still hidden")
}

fn refused(result: Result<Opened, FieldError>) -> FieldRefusal {
    match result {
        Err(FieldError::Refused(refusal)) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

async fn moves_on(db: &Db, user_id: Uuid, now: DateTime<Utc>) -> i64 {
    let client = db.get().await.expect("db client");
    FieldMove::day_use_by_user(&**client, user_id, now.date_naive())
        .await
        .expect("day use")
        .opens
}

#[tokio::test]
async fn the_first_open_is_safe_and_a_flood_spends_one_open() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();

    let opened = svc
        .open_at(kira.id, board.id, FIRST, now)
        .await
        .expect("the first open");

    let OpenedWhat::Cells(cells) = opened.what else {
        panic!("the first open was a mine");
    };
    assert!(cells >= 9, "the first open floods its neighbours: {cells}");
    assert_eq!(
        opened.ration,
        Ration {
            opens_left: 2,
            crater: false
        }
    );
    assert_eq!(opened.cleared, None);

    svc.refresh().await.expect("refresh");
    let snapshot = svc.subscribe_snapshot().borrow().clone();
    let view = snapshot.board.as_ref().expect("a standing board");
    assert_eq!(view.opened(), cells);
    assert_eq!(view.hands.len(), 1);
    assert_eq!(
        (
            view.hands[0].name.as_str(),
            view.hands[0].opens,
            view.hands[0].cells
        ),
        (kira.username.as_str(), 1, cells)
    );
    assert_eq!(
        snapshot.ration(kira.id, now.date_naive(), RULES.daily_opens),
        opened.ration
    );
}

#[tokio::test]
async fn the_day_s_opens_run_out_unspent_cells_stay_hidden_and_tomorrow_they_are_back() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();

    svc.open_at(kira.id, board.id, FIRST, now).await.expect("1");
    for _ in 0..2 {
        let cell = next_safe(db, &board).await;
        svc.open_at(kira.id, board.id, cell, now)
            .await
            .expect("open");
    }
    let fourth = next_safe(db, &board).await;

    assert_eq!(
        refused(svc.open_at(kira.id, board.id, fourth, now).await),
        FieldRefusal::RationSpent {
            game: FieldGame::Minefield
        }
    );
    assert_eq!(moves_on(db, kira.id, now).await, 3);
    assert_eq!(
        next_safe(db, &board).await,
        fourth,
        "the cell stayed hidden"
    );

    let tomorrow = now + Days::new(1);
    let opened = svc
        .open_at(kira.id, board.id, fourth, tomorrow)
        .await
        .expect("tomorrow's first open");
    assert_eq!(opened.ration.opens_left, 2);
}

#[tokio::test]
async fn a_mine_ends_the_opener_s_day_and_leaves_a_crater_nobody_can_open_again() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();
    svc.open_at(kira.id, board.id, FIRST, now).await.expect("1");
    let (safe, mined) = hidden(db, &board).await;
    let (safe, mine) = (safe[0], mined[0]);

    let hit = svc
        .open_at(kira.id, board.id, mine, now)
        .await
        .expect("the open lands, on a mine");
    assert_eq!(hit.what, OpenedWhat::Crater);
    assert_eq!(
        hit.ration,
        Ration {
            opens_left: 0,
            crater: true
        }
    );
    assert_eq!(hit.cleared, None);

    // Two of the day's three opens were spent, and the third is gone too.
    assert_eq!(
        refused(svc.open_at(kira.id, board.id, safe, now).await),
        FieldRefusal::CraterToday {
            game: FieldGame::Minefield
        }
    );
    assert_eq!(
        refused(svc.open_at(mo.id, board.id, mine, now).await),
        FieldRefusal::AlreadyOpen
    );
    // The mine cost the board nothing: anyone else plays on.
    svc.open_at(mo.id, board.id, safe, now)
        .await
        .expect("another hand opens the cell");

    svc.refresh().await.expect("refresh");
    let snapshot = svc.subscribe_snapshot().borrow().clone();
    let view = snapshot.board.as_ref().expect("a standing board");
    assert_eq!(view.cell(mine), CellView::Crater { hand: 0 });
    assert_eq!(view.craters(), 1);
    assert_eq!(view.hands.len(), 2);
    assert!(
        snapshot
            .ration(kira.id, now.date_naive(), RULES.daily_opens)
            .crater
    );
    assert_eq!(
        svc.open_at(
            kira.id,
            board.id,
            next_safe(db, &board).await,
            now + Days::new(1)
        )
        .await
        .expect("the day after a mine")
        .ration
        .opens_left,
        2
    );
}

#[tokio::test]
async fn a_flag_holds_an_open_back_for_free_and_marks_are_capped_a_day() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();
    svc.open_at(kira.id, board.id, FIRST, now).await.expect("1");
    let (safe, mined) = hidden(db, &board).await;
    let flagged = safe[0];
    let flag = MarkIntent::Set(FieldMarkKind::Flag);

    svc.mark_at(mo.id, board.id, flagged, flag, now)
        .await
        .expect("flag");
    assert_eq!(
        refused(svc.open_at(kira.id, board.id, flagged, now).await),
        FieldRefusal::Flagged {
            game: FieldGame::Minefield
        }
    );
    assert_eq!(moves_on(db, kira.id, now).await, 1, "the refusal was free");

    // Anyone may change a mark, a question holds nothing back, and the
    // open takes the mark with it.
    svc.mark_at(
        kira.id,
        board.id,
        flagged,
        MarkIntent::Set(FieldMarkKind::Question),
        now,
    )
    .await
    .expect("anyone changes a mark");
    svc.open_at(kira.id, board.id, flagged, now)
        .await
        .expect("a question does not hold an open back");
    let client = db.get().await.expect("db client");
    assert!(
        FieldMark::list(&**client, board.id)
            .await
            .expect("marks")
            .is_empty()
    );

    // A mark on an open cell means nothing.
    assert!(matches!(
        svc.mark_at(mo.id, board.id, flagged, flag, now).await,
        Err(FieldError::Refused(FieldRefusal::AlreadyOpen))
    ));
    // Two a day in these rules, and clearing one frees its place.
    svc.mark_at(mo.id, board.id, mined[0], flag, now)
        .await
        .expect("mark 1");
    svc.mark_at(mo.id, board.id, mined[1], flag, now)
        .await
        .expect("mark 2");
    assert!(matches!(
        svc.mark_at(mo.id, board.id, mined[2], flag, now).await,
        Err(FieldError::Refused(FieldRefusal::MarkCap { marks: 2 }))
    ));
    svc.mark_at(kira.id, board.id, mined[0], MarkIntent::Clear, now)
        .await
        .expect("anyone clears a mark");
    svc.mark_at(mo.id, board.id, mined[2], flag, now)
        .await
        .expect("a cleared mark frees its place");
}

#[tokio::test]
async fn the_last_safe_cell_clears_the_board_pays_its_hands_and_raises_the_next() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let zed = create_test_user(db, "zed").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();
    svc.open_at(mo.id, board.id, FIRST, now).await.expect("1");
    let mine = hidden(db, &board).await.1[0];
    svc.open_at(mo.id, board.id, mine, now).await.expect("mine");

    // zed opens one cell, a share short; kira the rest, one open a day,
    // so the ration never comes into it.
    let mut last = None;
    for day in 0u64.. {
        let (safe, _) = hidden(db, &board).await;
        let Some(cell) = safe.first() else { break };
        let hand = match day {
            0 => zed.id,
            _ => kira.id,
        };
        let at = now + Days::new(day);
        let opened = svc.open_at(hand, board.id, *cell, at).await.expect("open");
        assert_eq!(
            opened.cleared.is_some(),
            safe.len() as u32 == opened_cells(&opened)
        );
        last = Some((opened, at));
    }

    let client = db.get().await.expect("db client");
    let (last, cleared_at) = last.expect("the board took an open to clear");
    // The hands that opened the most, most first, as the headline names
    // them.
    let mut top: Vec<(String, u32)> = FieldMove::hands(&**client, board.id)
        .await
        .expect("hands")
        .into_iter()
        .map(|hand| (hand.username.expect("named"), hand.cells as u32))
        .collect();
    top.sort_by_key(|(_, cells)| std::cmp::Reverse(*cells));
    assert_eq!(
        last.cleared,
        Some(Cleared {
            // It is the mural's turn, and this pool has no picture.
            raised: RaisedNext::MinefieldForWantOfAPicture,
            pictures_left: 0,
            story: FieldClearedStory {
                board_id: board.id,
                number: 1,
                field: ClearedField::Minefield,
                took: took(board.opens_at, cleared_at),
                hands: 3,
                cells: 36,
                craters: 1,
                top,
                paid: 2,
                reward_opens: 2,
                reward_chips: 1_000,
                next: FieldGame::Minefield,
                next_opens_at: RULES.next_opening(cleared_at),
            }
        })
    );
    // Two opens on the board is a share in it, the mine mo hit among them:
    // 1,000 chips once each, and none for zed's one.
    for (user, share) in [(&kira, 1), (&mo, 1), (&zed, 0)] {
        let paid: Vec<i64> = UserChips::recent_ledger(&client, user.id, 50)
            .await
            .expect("ledger")
            .into_iter()
            .filter(|entry| entry.chip_move() == Some(ChipMove::FieldCleared))
            .map(|entry| entry.delta)
            .collect();
        assert_eq!(paid, vec![1_000; share], "{}", user.username);
    }
    let next = FieldBoard::find_standing(&**client)
        .await
        .expect("standing")
        .expect("a board always stands");
    assert_eq!((next.number, next.game()), (2, FieldGame::Minefield));
    assert_ne!(next.id, board.id);
    // The next board stands at once, and opens at the house hour the day
    // after the clear.
    let opens_at = RULES.next_opening(cleared_at);
    assert_eq!(next.opens_at, opens_at);
    assert_eq!(
        opens_at.date_naive(),
        cleared_at.date_naive() + Days::new(1)
    );

    // A session still looking at the old board is told, not charged.
    assert_eq!(
        refused(svc.open_at(mo.id, board.id, 0, now + Days::new(400)).await),
        FieldRefusal::BoardMoved
    );
    // The cleared board stays on record, as it fell.
    let past = svc
        .board_by_number(1)
        .await
        .expect("read")
        .expect("board 1 is kept");
    assert!(past.cleared_at.is_some());
    assert_eq!((past.left(), past.craters(), past.hands.len()), (0, 1, 3));
    assert!(svc.board_by_number(9).await.expect("read").is_none());
    // And the profile counts it for both hands.
    let totals = FieldMove::totals_by_user(&**client, mo.id)
        .await
        .expect("totals");
    assert_eq!((totals.boards_cleared, totals.craters), (1, 1));
}

fn opened_cells(opened: &Opened) -> u32 {
    match opened.what {
        OpenedWhat::Cells(cells) => cells,
        OpenedWhat::Crater => panic!("a safe cell was a mine"),
    }
}

#[tokio::test]
async fn two_hands_on_one_cell_open_it_once() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();

    let (first, second) = tokio::join!(
        svc.open_at(kira.id, board.id, FIRST, now),
        svc.open_at(mo.id, board.id, FIRST, now),
    );

    let (won, lost) = match (first, second) {
        (Ok(opened), lost) => (opened, lost),
        (lost, Ok(opened)) => (opened, lost),
        (Err(a), Err(b)) => panic!("neither open landed: {a:?}, {b:?}"),
    };
    assert_eq!(refused(lost), FieldRefusal::AlreadyOpen);
    assert!(matches!(won.what, OpenedWhat::Cells(_)));
    assert_eq!(
        moves_on(db, kira.id, now).await + moves_on(db, mo.id, now).await,
        1
    );
}

#[tokio::test]
async fn a_database_with_no_board_gets_its_first_from_the_resync_and_only_one() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let svc = FieldService::new(db.clone(), RULES);

    let (a, b) = tokio::join!(svc.resync(), svc.resync());
    a.expect("resync");
    b.expect("resync");

    let snapshot = svc.subscribe_snapshot().borrow().clone();
    let view = snapshot.board.as_ref().expect("a standing board");
    assert_eq!((view.number, view.left()), (1, 36));
    let client = db.get().await.expect("db client");
    assert!(
        FieldBoard::find_by_number(&**client, 2)
            .await
            .expect("read")
            .is_none()
    );
}

/// How many of this database's connections wait for a lock on the moves.
async fn waiting_on_the_moves(db: &Db) -> i64 {
    let client = db.get().await.expect("db client");
    client
        .query_one(
            "SELECT COUNT(*) FROM pg_locks
             WHERE NOT granted
               AND relation = 'field_moves'::regclass
               AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
            &[],
        )
        .await
        .expect("lock waiters")
        .get(0)
}

#[tokio::test]
async fn a_refresh_that_started_first_does_not_land_over_a_later_one() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let (svc, board) = raised(db).await;

    let flag = MarkIntent::Set(FieldMarkKind::Flag);
    svc.mark_at(kira.id, board.id, FIRST, flag, Utc::now())
        .await
        .expect("flag");

    // Hold the first refresh in the middle of its read: it has taken its
    // view of the board, flag and all, and waits for the moves.
    let mut blocker = db.get().await.expect("db client");
    let held = blocker.transaction().await.expect("tx");
    held.batch_execute("LOCK TABLE field_moves IN ACCESS EXCLUSIVE MODE")
        .await
        .expect("lock the moves");
    let first = tokio::spawn({
        let svc = svc.clone();
        async move { svc.refresh().await }
    });
    wait_until(
        || async move { waiting_on_the_moves(db).await == 1 },
        "the first refresh to wait on its read",
    )
    .await;

    // A write the first read cannot see (clearing a mark reads no move),
    // then the refresh that follows it.
    svc.mark_at(kira.id, board.id, FIRST, MarkIntent::Clear, Utc::now())
        .await
        .expect("clear the flag");
    let second = tokio::spawn({
        let svc = svc.clone();
        async move { svc.refresh().await }
    });
    held.commit().await.expect("release the moves");
    first.await.expect("join").expect("the first refresh");
    second.await.expect("join").expect("the second refresh");

    let snapshot = svc.subscribe_snapshot().borrow().clone();
    let view = snapshot.board.as_ref().expect("a standing board");
    assert_eq!(
        view.mark(FIRST),
        None,
        "the published board is the later read, the flag gone"
    );
}

/// A board raised by a clear stands locked until the house hour the day
/// after: nothing opens or marks on it before then, its opening is claimed
/// for #lounge once it comes, by one claim, and then it plays.
#[tokio::test]
async fn the_next_board_opens_at_the_house_hour_and_is_told_once() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let svc = FieldService::new(db.clone(), RULES);
    let cleared = Utc.with_ymd_and_hms(2026, 12, 3, 14, 30, 0).unwrap();
    let opens_at = Utc.with_ymd_and_hms(2026, 12, 4, 20, 0, 0).unwrap();
    assert_eq!(RULES.next_opening(cleared), opens_at);
    let board = {
        let mut client = db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let board = FieldBoard::raise_in_tx(&tx, RULES.minefield_params(42), opens_at)
            .await
            .expect("raise a board");
        tx.commit().await.expect("commit");
        board
    };
    let before = opens_at - chrono::Duration::minutes(1);

    assert_eq!(
        refused(svc.open_at(kira.id, board.id, FIRST, before).await),
        FieldRefusal::NotOpenYet { opens_at }
    );
    match svc
        .mark_at(
            kira.id,
            board.id,
            FIRST,
            MarkIntent::Set(FieldMarkKind::Flag),
            before,
        )
        .await
    {
        Err(FieldError::Refused(FieldRefusal::NotOpenYet { .. })) => {}
        other => panic!("expected the board to be closed, got {other:?}"),
    }
    assert_eq!(moves_on(db, kira.id, before).await, 0, "nothing was spent");
    assert_eq!(svc.claim_opening(before).await.expect("claim"), None);

    let story = FieldOpenedStory {
        board_id: board.id,
        number: board.number,
        game: FieldGame::Minefield,
        daily_opens: u32::from(RULES.daily_opens),
        reward_opens: RULES.reward_opens,
        reward_chips: RULES.reward_chips,
    };
    assert_eq!(
        svc.claim_opening(opens_at).await.expect("claim"),
        Some(story)
    );
    assert_eq!(
        svc.claim_opening(opens_at + chrono::Duration::minutes(1))
            .await
            .expect("claim"),
        None,
        "a board's opening is told once"
    );

    svc.open_at(kira.id, board.id, FIRST, opens_at)
        .await
        .expect("the board plays from the house hour");
}

/// A picture one panel big: a bar of three on its top row and one cell
/// under the bar's left end.
fn little_picture() -> Picture {
    let cells: String = (0..225)
        .map(|cell| match cell {
            0..=2 | 15 => '1',
            _ => '0',
        })
        .collect();
    Picture::parse(15, 15, &cells).expect("a picture")
}

/// The two games take turns: a cleared minefield raises a mural on a
/// picture from the pool. On it a fill lands or smudges, a finished line
/// costs nobody a day, nothing a session is handed says what the picture
/// is, and the last fill tells it, pays, and raises a minefield again.
#[tokio::test]
async fn a_mural_follows_a_minefield_and_a_minefield_the_mural() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    db.get()
        .await
        .expect("db client")
        .batch_execute(&MuralPicture::insert_sql("a small key", &little_picture()))
        .await
        .expect("add a picture");
    let (svc, board) = raised(db).await;
    let mut now = Utc::now();
    svc.open_at(kira.id, board.id, FIRST, now).await.expect("1");
    let cleared = loop {
        now = now + Days::new(1);
        let cell = next_safe(db, &board).await;
        let opened = svc
            .open_at(kira.id, board.id, cell, now)
            .await
            .expect("open");
        if let Some(cleared) = opened.cleared {
            break cleared;
        }
    };
    assert_eq!(
        (cleared.raised, cleared.pictures_left, cleared.story.next),
        (RaisedNext::Mural, 0, FieldGame::Mural)
    );

    let standing = || async {
        svc.refresh().await.expect("refresh");
        let snapshot = svc.subscribe_snapshot().borrow().clone();
        snapshot.board.clone().expect("a standing board")
    };
    let mural = standing().await;
    assert_eq!(
        (mural.kind(), mural.number, mural.total),
        (FieldGame::Mural, 2, 4)
    );
    let GameView::Mural { title, clues } = &mural.game else {
        panic!("the standing board is not a mural");
    };
    assert_eq!(title, &None, "nobody is told what it is");
    assert_eq!(clues[0].rows[..3], [vec![3], vec![1], vec![]]);

    let now = mural.opens_at;
    let opened = svc.open_at(kira.id, mural.id, 0, now).await.expect("fill");
    assert_eq!(opened.what, OpenedWhat::Cells(1));
    assert_eq!(opened.ration.opens_left, 2);

    // Row three's clue is empty and everybody can see it: a slip there is
    // refused and spends nothing.
    assert_eq!(
        refused(svc.open_at(kira.id, mural.id, 30, now).await),
        FieldRefusal::NothingThere
    );
    // A blank the clues do not settle yet is a smudge, and the day's end.
    let smudge = svc.open_at(mo.id, mural.id, 16, now).await.expect("smudge");
    assert_eq!(smudge.what, OpenedWhat::Crater);
    assert_eq!(
        refused(svc.open_at(mo.id, mural.id, 1, now).await),
        FieldRefusal::CraterToday {
            game: FieldGame::Mural
        }
    );
    assert_eq!(standing().await.cell(16), CellView::Crater { hand: 1 });

    // Crossing out blanks is how a nonogram is worked: more of it a day
    // than on the minefield, and it holds a fill back.
    let cross = MarkIntent::Set(FieldMarkKind::Flag);
    for cell in [1, 15, 17] {
        svc.mark_at(mo.id, mural.id, cell, cross, now)
            .await
            .expect("cross out");
    }
    assert!(matches!(
        svc.mark_at(mo.id, mural.id, 2, cross, now).await,
        Err(FieldError::Refused(FieldRefusal::MarkCap { marks: 3 }))
    ));
    assert_eq!(
        refused(svc.open_at(kira.id, mural.id, 1, now).await),
        FieldRefusal::Flagged {
            game: FieldGame::Mural
        }
    );
    svc.mark_at(kira.id, mural.id, 1, MarkIntent::Clear, now)
        .await
        .expect("clear it");

    for cell in [1, 2] {
        let opened = svc.open_at(kira.id, mural.id, cell, now).await;
        assert_eq!(opened.expect("fill").cleared, None);
    }
    // The bar's last cell finished its column, and the cross in it went
    // with the line: nobody could see it or clear it, and it would still
    // count against mo's marks. One on a line still open stays.
    let board = standing().await;
    assert_eq!(board.mark(17), None);
    assert!(board.mark(15).is_some());
    assert!(matches!(
        svc.mark_at(mo.id, mural.id, 17, cross, now).await,
        Err(FieldError::Refused(FieldRefusal::NothingThere))
    ));
    svc.mark_at(kira.id, mural.id, 15, MarkIntent::Clear, now)
        .await
        .expect("clear the wrong one");
    let spent = refused(svc.open_at(kira.id, mural.id, 15, now).await);
    assert_eq!(
        spent.message(RULES),
        "You have used your 3 fills today, back at 00:00 UTC"
    );
    let tomorrow = now + Days::new(1);
    let last = svc
        .open_at(kira.id, mural.id, 15, tomorrow)
        .await
        .expect("the last fill");
    assert_eq!(
        last.cleared,
        Some(Cleared {
            raised: RaisedNext::Minefield,
            pictures_left: 0,
            story: FieldClearedStory {
                board_id: mural.id,
                number: 2,
                field: ClearedField::Mural {
                    title: "a small key".to_string()
                },
                took: "1d".to_string(),
                hands: 2,
                cells: 4,
                craters: 1,
                top: vec![(kira.username.clone(), 4), (mo.username.clone(), 0)],
                paid: 1,
                reward_opens: 2,
                reward_chips: 1_000,
                next: FieldGame::Minefield,
                next_opens_at: RULES.next_opening(tomorrow),
            }
        })
    );
    assert_eq!(standing().await.kind(), FieldGame::Minefield);
    let past = svc
        .board_by_number(2)
        .await
        .expect("read")
        .expect("the mural is kept");
    assert!(
        matches!(&past.game, GameView::Mural { title: Some(title), .. } if title == "a small key")
    );
}
