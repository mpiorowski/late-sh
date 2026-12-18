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

use super::board::{BoardView, CellView, FieldRules, GameView, Play, Ration, Stage, took};
use super::quilt::{Digit, Layout, Quilt, Stitch};
use super::svc::{FieldError, FieldRefusal, FieldService, MarkIntent, Opened, OpenedWhat, Raised};
use super::vote::VoteView;
use crate::app::activity::event::{ClearedField, FieldClearedStory, FieldOpenedStory};
use crate::app::games::mines;
use crate::test_helpers::{new_test_db, wait_until};

/// A board small enough to clear in a test and mined enough to stay in
/// pieces: three opens and two marks a day.
const RULES: FieldRules = FieldRules {
    rows: 6,
    cols: 8,
    mines: 12,
    quilt: Layout { across: 1, down: 1 },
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
        .open_at(kira.id, board.id, FIRST, Play::Open, now)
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
    let view = snapshot.board().expect("a standing board");
    assert_eq!(view.opened(), cells);
    assert_eq!(view.hands.len(), 1);
    assert_eq!(
        (
            view.hands[0].name.as_str(),
            view.hands[0].opens,
            view.hands[0].good
        ),
        // The flood is one good move, whatever it uncovered.
        (kira.username.as_str(), 1, 1)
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

    svc.open_at(kira.id, board.id, FIRST, Play::Open, now)
        .await
        .expect("1");
    for _ in 0..2 {
        let cell = next_safe(db, &board).await;
        svc.open_at(kira.id, board.id, cell, Play::Open, now)
            .await
            .expect("open");
    }
    let fourth = next_safe(db, &board).await;

    assert_eq!(
        refused(
            svc.open_at(kira.id, board.id, fourth, Play::Open, now)
                .await
        ),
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
        .open_at(kira.id, board.id, fourth, Play::Open, tomorrow)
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
    svc.open_at(kira.id, board.id, FIRST, Play::Open, now)
        .await
        .expect("1");
    let (safe, mined) = hidden(db, &board).await;
    let (safe, mine) = (safe[0], mined[0]);

    let hit = svc
        .open_at(kira.id, board.id, mine, Play::Open, now)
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
        refused(svc.open_at(kira.id, board.id, safe, Play::Open, now).await),
        FieldRefusal::CraterToday {
            game: FieldGame::Minefield
        }
    );
    assert_eq!(
        refused(svc.open_at(mo.id, board.id, mine, Play::Open, now).await),
        FieldRefusal::AlreadyOpen
    );
    // The mine cost the board nothing: anyone else plays on.
    svc.open_at(mo.id, board.id, safe, Play::Open, now)
        .await
        .expect("another hand opens the cell");

    svc.refresh().await.expect("refresh");
    let snapshot = svc.subscribe_snapshot().borrow().clone();
    let view = snapshot.board().expect("a standing board");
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
            Play::Open,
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
    svc.open_at(kira.id, board.id, FIRST, Play::Open, now)
        .await
        .expect("1");
    let (safe, mined) = hidden(db, &board).await;
    let flagged = safe[0];
    let flag = MarkIntent::Set(FieldMarkKind::Flag);

    svc.mark_at(mo.id, board.id, flagged, flag, now)
        .await
        .expect("flag");
    assert_eq!(
        refused(
            svc.open_at(kira.id, board.id, flagged, Play::Open, now)
                .await
        ),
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
    svc.open_at(kira.id, board.id, flagged, Play::Open, now)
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
async fn the_last_safe_cell_clears_the_board_pays_its_hands_and_opens_the_vote() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let zed = create_test_user(db, "zed").await;
    let (svc, board) = raised(db).await;
    let now = Utc::now();
    svc.open_at(mo.id, board.id, FIRST, Play::Open, now)
        .await
        .expect("1");
    let mine = hidden(db, &board).await.1[0];
    svc.open_at(mo.id, board.id, mine, Play::Open, now)
        .await
        .expect("mine");

    // zed opens one cell, a share short; kira the rest, one open a day,
    // so the ration never comes into it.
    let mut last = None;
    let mut kira_opens = 0;
    for day in 0u64.. {
        let (safe, _) = hidden(db, &board).await;
        let Some(cell) = safe.first() else { break };
        let hand = match day {
            0 => zed.id,
            _ => {
                kira_opens += 1;
                kira.id
            }
        };
        let at = now + Days::new(day);
        let opened = svc
            .open_at(hand, board.id, *cell, Play::Open, at)
            .await
            .expect("open");
        assert_eq!(
            opened.cleared.is_some(),
            safe.len() as u32 == opened_cells(&opened)
        );
        last = Some((opened, at));
    }

    let client = db.get().await.expect("db client");
    let (last, cleared_at) = last.expect("the board took an open to clear");
    // The hands with the most good moves, most first, as the headline
    // names them: mo's flood and mine are one good move, level with zed's
    // one open and ahead of it by joining first.
    let top = vec![
        (kira.username.clone(), kira_opens),
        (mo.username.clone(), 1),
        (zed.username.clone(), 1),
    ];
    assert_eq!(
        last.cleared,
        Some(FieldClearedStory {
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
            // No mural: this pool has no picture.
            next: vec![FieldGame::Quilt],
            vote_closes_at: RULES.next_opening(cleared_at),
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
    assert!(
        FieldBoard::find_standing(&**client)
            .await
            .expect("standing")
            .is_none(),
        "nothing stands while the house votes"
    );
    // The resync does not take it for a database with no board yet.
    svc.ensure_standing().await.expect("ensure");
    assert_eq!(voting(&svc).await.next_number, 2);

    // A session still looking at the old board is told, not charged.
    assert_eq!(
        refused(
            svc.open_at(mo.id, board.id, 0, Play::Open, now + Days::new(400))
                .await
        ),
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

/// The open vote, as a session reads it.
async fn voting(svc: &FieldService) -> VoteView {
    svc.refresh().await.expect("refresh");
    let snapshot = svc.subscribe_snapshot().borrow().clone();
    match &snapshot.stage {
        Stage::Vote(vote) => vote.clone(),
        other => panic!("the house is not voting: {other:?}"),
    }
}

/// The standing board, as a session reads it.
async fn standing(svc: &FieldService) -> BoardView {
    svc.refresh().await.expect("refresh");
    let snapshot = svc.subscribe_snapshot().borrow().clone();
    snapshot.board().cloned().expect("a standing board")
}

/// Open every safe cell of a minefield, one a day, and say when it fell.
async fn clear(
    db: &Db,
    svc: &FieldService,
    board: &FieldBoard,
    user_id: Uuid,
    from: DateTime<Utc>,
) -> DateTime<Utc> {
    svc.open_at(user_id, board.id, FIRST, Play::Open, from)
        .await
        .expect("the first open");
    let mut now = from;
    loop {
        now = now + Days::new(1);
        let cell = next_safe(db, board).await;
        let opened = svc
            .open_at(user_id, board.id, cell, Play::Open, now)
            .await
            .expect("open");
        if opened.cleared.is_some() {
            return now;
        }
    }
}

async fn add_picture(db: &Db, title: &str) {
    db.get()
        .await
        .expect("db client")
        .batch_execute(&MuralPicture::insert_sql(title, &little_picture()))
        .await
        .expect("add a picture");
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
        svc.open_at(kira.id, board.id, FIRST, Play::Open, now),
        svc.open_at(mo.id, board.id, FIRST, Play::Open, now),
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
    let view = snapshot.board().expect("a standing board");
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
    let view = snapshot.board().expect("a standing board");
    assert_eq!(
        view.mark(FIRST),
        None,
        "the published board is the later read, the flag gone"
    );
}

/// A board raised to open later stands locked until its hour: nothing opens
/// or marks on it before then, its opening is claimed for #lounge once it
/// comes, by one claim, and then it plays.
#[tokio::test]
async fn a_board_raised_to_open_later_opens_at_its_hour_and_is_told_once() {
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
        refused(
            svc.open_at(kira.id, board.id, FIRST, Play::Open, before)
                .await
        ),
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

    svc.open_at(kira.id, board.id, FIRST, Play::Open, opens_at)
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

/// While no board stands the house votes: everybody once, changing their
/// mind as they like, never on the game just played. At the house hour it
/// closes, and one board rises on what it picked.
#[tokio::test]
async fn the_house_votes_between_two_boards_and_the_winner_rises_once() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let zed = create_test_user(db, "zed").await;
    add_picture(db, "a small key").await;
    let (svc, board) = raised(db).await;
    assert_eq!(
        svc.settle_vote(Utc::now() + Days::new(30))
            .await
            .expect("settle"),
        None,
        "a board stands, so there is no vote"
    );
    let now = clear(db, &svc, &board, kira.id, Utc::now()).await;

    let vote = voting(&svc).await;
    let games: Vec<FieldGame> = vote.options.iter().map(|option| option.game).collect();
    assert_eq!(games, [FieldGame::Mural, FieldGame::Quilt]);
    assert_eq!(vote.closes_at, RULES.next_opening(now));

    for (user, game) in [
        (&kira, FieldGame::Mural),
        (&mo, FieldGame::Mural),
        (&zed, FieldGame::Quilt),
        (&kira, FieldGame::Quilt),
    ] {
        svc.vote_at(user.id, board.id, game, now)
            .await
            .expect("vote");
    }
    assert!(matches!(
        svc.vote_at(zed.id, board.id, FieldGame::Minefield, now)
            .await,
        Err(FieldError::Failed(_))
    ));
    let vote = voting(&svc).await;
    let counts: Vec<u32> = vote.options.iter().map(|option| option.votes).collect();
    assert_eq!(counts, [1, 2]);
    assert_eq!(vote.pick_of(kira.id), Some(FieldGame::Quilt));

    let before = vote.closes_at - chrono::Duration::seconds(1);
    assert_eq!(svc.settle_vote(before).await.expect("settle"), None);
    assert!(matches!(
        svc.vote_at(mo.id, board.id, FieldGame::Quilt, vote.closes_at)
            .await,
        Err(FieldError::Refused(FieldRefusal::VoteClosed))
    ));
    // Two replicas sweep at once: one of them raises.
    let late = vote.closes_at + chrono::Duration::seconds(20);
    let (one, two) = tokio::join!(svc.settle_vote(late), svc.settle_vote(late));
    let raised: Vec<Raised> = [one, two]
        .into_iter()
        .filter_map(|raised| raised.expect("settle"))
        .collect();
    assert_eq!(
        raised,
        [Raised {
            number: 2,
            game: FieldGame::Quilt,
            votes: 3,
            pictures_left: 1,
        }]
    );
    let quilt = standing(&svc).await;
    assert_eq!(quilt.kind(), FieldGame::Quilt);
    assert_eq!(quilt.opens_at, vote.closes_at);
    assert!(matches!(
        svc.vote_at(mo.id, board.id, FieldGame::Mural, now).await,
        Err(FieldError::Refused(FieldRefusal::VoteClosed))
    ));
}

/// A quilt takes a digit in a cell. The right one stays; a wrong one ends
/// the day and leaves the cell to the next hand, who cannot make the same
/// mistake; and one anybody can see is taken costs nothing.
#[tokio::test]
async fn a_wrong_digit_ends_the_day_and_leaves_the_cell_open() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    let (svc, board) = raised(db).await;
    let cleared = clear(db, &svc, &board, kira.id, Utc::now()).await;
    let now = RULES.next_opening(cleared);
    svc.settle_vote(now)
        .await
        .expect("settle")
        .expect("a board");

    let client = db.get().await.expect("db client");
    let row = FieldBoard::find_standing(&**client)
        .await
        .expect("read")
        .expect("a board");
    let FieldSetup::Quilt { cells } = &row.setup else {
        panic!("the quilt was the only game left to pick");
    };
    let view = standing(&svc).await;
    let answer = Quilt::parse(view.size, cells).expect("parse");
    let blanks: Vec<(u32, Digit)> = (0..view.size.area())
        .filter_map(|cell| match answer.stitch(cell) {
            Stitch::Blank(digit) => Some((cell, digit)),
            Stitch::Hole | Stitch::Given(_) => None,
        })
        .collect();
    assert_eq!(view.total, blanks.len() as u32);
    let place = |user: Uuid, cell: u32, digit: Digit, at: DateTime<Utc>| {
        svc.open_at(user, row.id, cell, Play::Place(digit), at)
    };
    let seen = |cell: u32, digit: Digit| {
        super::quilt::clash(view.size, |cell| view.digit(cell), cell, digit).is_some()
    };
    // A cell with a digit in its way, and one that could be wrong.
    let (cell, right) = blanks[0];
    let digits = || (1..=9).filter_map(Digit::new);
    let taken = digits().find(|digit| seen(cell, *digit)).expect("a peer");
    assert_eq!(
        refused(place(kira.id, cell, taken, now).await),
        FieldRefusal::DigitSeen { digit: taken }
    );
    let (tricky, wrong) = blanks
        .iter()
        .find_map(|(cell, right)| {
            let wrong = digits().find(|digit| digit != right && !seen(*cell, *digit))?;
            Some((*cell, wrong))
        })
        .expect("a cell with two digits open");
    assert_eq!(moves_on(db, kira.id, now).await, 0, "nothing was spent");

    let miss = place(mo.id, tricky, wrong, now).await.expect("a move");
    assert_eq!(miss.what, OpenedWhat::Crater);
    assert_eq!(miss.ration.opens_left, 0);
    assert_eq!(
        refused(place(kira.id, tricky, wrong, now).await),
        FieldRefusal::DigitTried { digit: wrong }
    );
    let after = standing(&svc).await;
    assert_eq!(after.cell(tricky), CellView::Hidden);
    assert_eq!(after.misses(tricky)[0].digit, wrong);
    assert_eq!((after.left(), after.craters()), (view.total, 1));

    // kira places every digit, three a day.
    let mut last = None;
    for (index, (cell, digit)) in blanks.iter().enumerate() {
        let day = now + Days::new(1 + index as u64 / 3);
        last = Some(place(kira.id, *cell, *digit, day).await.expect("a digit"));
    }
    let story = last
        .and_then(|opened| opened.cleared)
        .expect("the last one");
    assert_eq!(story.field, ClearedField::Quilt);
    assert_eq!(story.next, [FieldGame::Minefield]);
    assert_eq!((story.craters, story.paid), (1, 1));
    assert_eq!(view.digit(cell), None);
    let past = svc.board_by_number(2).await.expect("read").expect("kept");
    assert_eq!(past.digit(cell), Some(right));
}

/// On a mural a fill lands or smudges, a finished line
/// costs nobody a day, nothing a session is handed says what the picture
/// is, and the last fill tells it, pays and opens the vote.
#[tokio::test]
async fn a_mural_is_filled_in_and_says_what_it_was_at_the_end() {
    let test_db = new_test_db().await;
    let db = &test_db.db;
    let kira = create_test_user(db, "kira").await;
    let mo = create_test_user(db, "mo").await;
    add_picture(db, "a small key").await;
    let (svc, board) = raised(db).await;
    let cleared = clear(db, &svc, &board, kira.id, Utc::now()).await;
    // Nobody votes and neither game was ever played: the first in line.
    let raised = svc
        .settle_vote(RULES.next_opening(cleared))
        .await
        .expect("settle")
        .expect("a board");
    assert_eq!((raised.game, raised.pictures_left), (FieldGame::Mural, 0));
    let standing = || standing(&svc);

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
    let opened = svc
        .open_at(kira.id, mural.id, 0, Play::Open, now)
        .await
        .expect("fill");
    assert_eq!(opened.what, OpenedWhat::Cells(1));
    assert_eq!(opened.ration.opens_left, 2);

    // Row three's clue is empty and everybody can see it: a slip there is
    // refused and spends nothing.
    assert_eq!(
        refused(svc.open_at(kira.id, mural.id, 30, Play::Open, now).await),
        FieldRefusal::NothingThere
    );
    // A blank the clues do not settle yet is a smudge, and the day's end.
    let smudge = svc
        .open_at(mo.id, mural.id, 16, Play::Open, now)
        .await
        .expect("smudge");
    assert_eq!(smudge.what, OpenedWhat::Crater);
    assert_eq!(
        refused(svc.open_at(mo.id, mural.id, 1, Play::Open, now).await),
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
        refused(svc.open_at(kira.id, mural.id, 1, Play::Open, now).await),
        FieldRefusal::Flagged {
            game: FieldGame::Mural
        }
    );
    svc.mark_at(kira.id, mural.id, 1, MarkIntent::Clear, now)
        .await
        .expect("clear it");

    for cell in [1, 2] {
        let opened = svc.open_at(kira.id, mural.id, cell, Play::Open, now).await;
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
    let spent = refused(svc.open_at(kira.id, mural.id, 15, Play::Open, now).await);
    assert_eq!(
        spent.message(RULES),
        "You're out of fills today, you get 3 more at 00:00 UTC"
    );
    let tomorrow = now + Days::new(1);
    let last = svc
        .open_at(kira.id, mural.id, 15, Play::Open, tomorrow)
        .await
        .expect("the last fill");
    assert_eq!(
        last.cleared,
        Some(FieldClearedStory {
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
            next: vec![FieldGame::Quilt, FieldGame::Minefield],
            vote_closes_at: RULES.next_opening(tomorrow),
        })
    );
    let past = svc
        .board_by_number(2)
        .await
        .expect("read")
        .expect("the mural is kept");
    assert!(
        matches!(&past.game, GameView::Mural { title: Some(title), .. } if title == "a small key")
    );
}
