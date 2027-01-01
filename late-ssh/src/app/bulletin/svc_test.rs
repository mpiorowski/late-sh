use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use late_core::db::Db;
use late_core::models::bulletin::{BulletinItem, BulletinKind};
use late_core::models::chat_message::{ChatMessage, ChatMessageParams};
use late_core::models::chat_room::ChatRoom;
use late_core::models::chat_room_member::ChatRoomMember;
use late_core::models::profile::Profile;
use late_core::models::user::User;
use late_core::test_utils::create_test_user;
use uuid::Uuid;

use super::{BulletinEvent, BulletinService, EVENT_CHANNEL_CAP, Outcome, show};
use crate::app::bulletin::state::{Ask, BulletinModal, Trigger};
use crate::app::common::away::AWAY_AFTER;
use crate::app::profile::state::profile_params_from_profile;
use crate::app::state::App;
use crate::test_helpers::{
    SessionWorld, assert_render_not_contains_for, make_app_in_world, new_test_db, render_plain,
    wait_for_app, wait_for_render_contains, wait_for_render_not_contains, wait_until,
};

/// The modal's title; the `now` row and the footer say `bulletin` small.
const TITLE: &str = "The bulletin";

/// An account a month old, in #lounge: every item of the week is news to
/// it, which it is not to an account made a moment ago.
async fn regular(db: &Db, name: &str) -> User {
    let user = create_test_user(db, name).await;
    let client = db.get().await.expect("db client");
    client
        .execute(
            "UPDATE users SET created = created - interval '30 days' WHERE id = $1",
            &[&user.id],
        )
        .await
        .expect("age the account");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    ChatRoomMember::join(&client, lounge.id, user.id)
        .await
        .expect("join lounge");
    user
}

/// A message posted `ago` in `room_id`, listed on the bulletin as `kind`.
async fn post(
    db: &Db,
    room_id: Uuid,
    author: Uuid,
    body: &str,
    kind: BulletinKind,
    ago: TimeDelta,
) {
    let client = db.get().await.expect("db client");
    let message = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id,
            user_id: author,
            body: body.to_string(),
        },
    )
    .await
    .expect("message");
    client
        .execute(
            "UPDATE chat_messages SET created = $2 WHERE id = $1",
            &[&message.id, &(Utc::now() - ago)],
        )
        .await
        .expect("backdate the message");
    BulletinItem::record(&client, message.id, kind)
        .await
        .expect("record the item");
}

/// A note from two days back and an award roll from three: both posted
/// before the last pop hour, whatever the time the test runs at.
async fn a_week_with_news(db: &Db) {
    let operator = create_test_user(db, "bulletin-operator").await;
    let client = db.get().await.expect("db client");
    let announcements = ChatRoom::find_public_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    post(
        db,
        announcements.id,
        operator.id,
        "Voice rooms are live.",
        BulletinKind::Announcement,
        TimeDelta::days(2),
    )
    .await;
    post(
        db,
        lounge.id,
        operator.id,
        "The December awards are in!",
        BulletinKind::AwardRoll,
        TimeDelta::days(3),
    )
    .await;
}

/// One replica: a service with the week's stamps read, as the listener
/// leaves it, and the world its sessions share.
async fn replica(db: &Db) -> (BulletinService, SessionWorld) {
    let service = BulletinService::new(db.clone());
    service.refresh_stamps().await.expect("read the stamps");
    let world = SessionWorld {
        bulletin_service: Some(service.clone()),
        ..SessionWorld::default()
    };
    (service, world)
}

/// Nobody has touched the keys for a minute.
fn rest(app: &mut App) {
    app.last_active_at = Instant::now() - Duration::from_secs(60);
}

const A_MOMENT: Duration = Duration::from_millis(400);

/// The pop is owed from the start, and waits: for hands off the keys, for
/// the draft to be sent or dropped, for the person to be back. Then it
/// lists the week, announcements on top.
#[tokio::test]
async fn the_pop_waits_for_a_quiet_screen_then_lists_the_week() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-reader").await;
    a_week_with_news(&test_db.db).await;
    let (_service, world) = replica(&test_db.db).await;
    let mut app = make_app_in_world(test_db.db.clone(), reader.id, "bulletin-pop", world);
    wait_for_render_contains(&mut app, "lounge").await;

    // A hand on the keys.
    app.handle_input(b"\x1b");
    assert_render_not_contains_for(&mut app, TITLE, A_MOMENT).await;

    // A draft open, however long it has sat.
    app.handle_input(b"i");
    wait_for_render_contains(&mut app, "Compose (Enter send").await;
    rest(&mut app);
    assert_render_not_contains_for(&mut app, TITLE, A_MOMENT).await;
    app.handle_input(b"\x1b");

    // An empty chair.
    app.last_active_at = Instant::now() - AWAY_AFTER;
    assert_render_not_contains_for(&mut app, TITLE, A_MOMENT).await;

    // Back, and settled. Not Esc: a lone one is held a moment before it
    // is delivered (`PENDING_ESCAPE_FLUSH_DELAY`), and `rest` backdates
    // the key, so it would land on the pop and close it.
    app.handle_input(b"k");
    rest(&mut app);
    wait_for_render_contains(&mut app, TITLE).await;
    let frame = render_plain(&mut app);
    let order: Vec<usize> = [
        "ANNOUNCEMENTS",
        "Voice rooms are live.",
        "AROUND THE HOUSE",
        "The December awards are in!",
    ]
    .iter()
    .map(|words| {
        frame
            .find(words)
            .unwrap_or_else(|| panic!("{words:?} in {frame}"))
    })
    .collect();
    assert!(order.is_sorted(), "announcements on top: {frame}");
    assert_eq!(frame.matches("· new").count(), 2, "both are news: {frame}");
}

/// Closing the bulletin is what marks it read. A session that went away
/// with it open spent nothing, so the next one pops again; two awake
/// sessions both show it; the close stores the newest entry's moment,
/// shuts the sibling's copy, and a session that connects afterwards is
/// told it was read and stays quiet.
#[tokio::test]
async fn closing_it_marks_it_read_for_every_session_of_the_account() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-closer").await;
    a_week_with_news(&test_db.db).await;
    let (_service, world) = replica(&test_db.db).await;
    let session = |token: &str| {
        let mut app = make_app_in_world(test_db.db.clone(), reader.id, token, world.clone());
        rest(&mut app);
        app
    };
    let client = test_db.db.get().await.expect("db client");

    let mut lost = session("bulletin-lost");
    wait_for_render_contains(&mut lost, TITLE).await;
    drop(lost);
    assert_eq!(
        User::bulletin_reader(&client, reader.id)
            .await
            .expect("mark")
            .seen,
        None,
        "a bulletin nobody closed is not read"
    );

    let mut laptop = session("bulletin-laptop");
    let mut phone = session("bulletin-phone");
    wait_for_render_contains(&mut laptop, TITLE).await;
    wait_for_render_contains(&mut phone, TITLE).await;

    laptop.handle_input(b"\x1b");
    wait_for_render_not_contains(&mut laptop, TITLE).await;
    let newest = BulletinItem::list_entries_since(&client, Utc::now() - TimeDelta::days(7))
        .await
        .expect("entries")
        .first()
        .expect("an entry")
        .created;
    wait_until(
        || async {
            User::bulletin_reader(&client, reader.id)
                .await
                .expect("mark")
                .seen
                == Some(newest)
        },
        "the close stores the newest entry's moment",
    )
    .await;
    wait_for_render_not_contains(&mut phone, TITLE).await;
    assert_eq!(phone.bulletin.unread(), 0);

    // The mark is the account's, not the session's: nothing pops again
    // on this session or the sibling.
    rest(&mut laptop);
    rest(&mut phone);
    assert_render_not_contains_for(&mut laptop, TITLE, A_MOMENT).await;
    assert_render_not_contains_for(&mut phone, TITLE, A_MOMENT).await;

    // A session that connects later asks once, is told, and stays quiet.
    let mut later = session("bulletin-later");
    wait_for_app(&mut later, "the later session learns it was read", |app| {
        app.bulletin.unread() == 0 && app.bulletin.mark == Some(newest)
    })
    .await;
    assert_render_not_contains_for(&mut later, TITLE, A_MOMENT).await;
}

/// `/bulletin` and the `now` row open it by hand. An empty week says so;
/// a note posted after the pop hour does not pop, but counts on the row
/// until the bulletin is read.
#[tokio::test]
async fn the_command_and_the_now_row_open_it_and_reading_clears_the_row() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-hand").await;
    let operator = create_test_user(&test_db.db, "bulletin-hand-op").await;
    let (service, world) = replica(&test_db.db).await;
    let mut app = make_app_in_world(test_db.db.clone(), reader.id, "bulletin-hand", world);
    // Wide enough for Home's right column, where the `now` tile is.
    app.resize(200, 50).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    // The command opens it on the key itself, so the next key of the same
    // burst is the modal's and nothing else's.
    app.handle_input(b"i");
    app.handle_input(b"/bulletin\r");
    assert!(app.bulletin.modal_visible(), "open before any tick");
    wait_for_render_contains(&mut app, "Nothing on the bulletin this week.").await;
    app.handle_input(b"q");
    wait_for_render_not_contains(&mut app, TITLE).await;

    let client = test_db.db.get().await.expect("db client");
    let announcements = ChatRoom::find_public_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    post(
        &test_db.db,
        announcements.id,
        operator.id,
        "Voice rooms are live.",
        BulletinKind::Announcement,
        TimeDelta::zero(),
    )
    .await;
    service.refresh_stamps().await.expect("read the stamps");

    wait_for_render_contains(&mut app, "bulletin · 1 new").await;
    app.handle_input(b"s1");
    wait_for_render_contains(&mut app, "Voice rooms are live.").await;
    let frame = render_plain(&mut app);
    assert!(frame.contains(TITLE) && frame.contains("· new"), "{frame}");
    app.handle_input(b"\x1b");
    wait_for_render_not_contains(&mut app, "bulletin · 1 new").await;
    assert!(!render_plain(&mut app).contains(TITLE));

    // Read, it still opens, with nothing marked new.
    app.handle_input(b"i");
    app.handle_input(b"/bulletin\r");
    wait_for_render_contains(&mut app, "Voice rooms are live.").await;
    assert!(!render_plain(&mut app).contains("· new"));
}

/// Every answer on a replica rides one channel, and a session that falls
/// behind loses the oldest. An answer that survived the lag still opens;
/// one that did not is asked for again, at once for a spinner and after
/// the pause for a pop.
#[tokio::test]
async fn an_answer_lost_under_load_is_asked_for_again_and_one_that_survived_opens() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-lagged").await;
    let operator = create_test_user(&test_db.db, "bulletin-lagged-op").await;
    a_week_with_news(&test_db.db).await;
    let (service, world) = replica(&test_db.db).await;
    let mut app = make_app_in_world(test_db.db.clone(), reader.id, "bulletin-lagged", world);
    // A hand on the keys, so the session asks for nothing by itself yet.
    wait_for_render_contains(&mut app, "lounge").await;
    let flood = || {
        for _ in 0..EVENT_CHANNEL_CAP + 1 {
            let _ = service.event_tx.send(BulletinEvent::Seen {
                user_id: Uuid::now_v7(),
                mark: Utc::now(),
            });
        }
    };

    // A pop's answer that lands behind a flood: the session lagged, and
    // its answer is among what is left.
    let mut witness = service.event_tx.subscribe();
    let id = service.request(reader.id, Trigger::Pop);
    app.bulletin.awaiting = Some(Ask {
        trigger: Trigger::Pop,
        id,
    });
    flood();
    loop {
        match witness.recv().await {
            Ok(BulletinEvent::Open { ask, .. }) if ask == id => break,
            Ok(BulletinEvent::Open { .. } | BulletinEvent::Seen { .. }) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
            Err(tokio::sync::broadcast::error::RecvError::Closed) => panic!("service gone"),
        }
    }
    rest(&mut app);
    wait_for_render_contains(&mut app, "Voice rooms are live.").await;
    assert!(app.bulletin.retry_after.is_none(), "nothing was lost");
    app.handle_input(b"q");
    wait_for_render_not_contains(&mut app, TITLE).await;

    // An ask by hand whose answer was pushed out: sent again.
    app.bulletin.awaiting = Some(Ask {
        trigger: Trigger::Command,
        id: Uuid::now_v7(),
    });
    app.bulletin.modal = Some(BulletinModal::loading(Trigger::Command));
    flood();
    wait_for_render_contains(&mut app, "Voice rooms are live.").await;
    app.handle_input(b"q");
    wait_for_render_not_contains(&mut app, TITLE).await;

    // A pop's, with news still owed: the session stops waiting, pauses,
    // and the pop comes once the pause is over.
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    post(
        &test_db.db,
        lounge.id,
        operator.id,
        "A new minefield is open.",
        BulletinKind::FieldOpened,
        TimeDelta::days(1),
    )
    .await;
    service.refresh_stamps().await.expect("read the stamps");
    app.handle_input(b"k");
    app.bulletin.awaiting = Some(Ask {
        trigger: Trigger::Pop,
        id: Uuid::now_v7(),
    });
    flood();
    wait_for_app(&mut app, "the lost pop is no longer awaited", |app| {
        app.bulletin.awaiting.is_none() && app.bulletin.retry_after.is_some()
    })
    .await;
    assert!(
        !app.bulletin.modal_visible(),
        "not before the pause is over"
    );
    app.bulletin.retry_after = Some(Instant::now());
    rest(&mut app);
    wait_for_render_contains(&mut app, "A new minefield is open.").await;
}

/// Two sessions ask at once and one is read and closed before the other's
/// answer lands: that answer holds nothing the account has not read, and
/// opens nothing.
#[tokio::test]
async fn a_pop_answered_after_a_sibling_read_it_stays_shut() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-raced").await;
    a_week_with_news(&test_db.db).await;
    let (_service, world) = replica(&test_db.db).await;
    let mut app = make_app_in_world(test_db.db.clone(), reader.id, "bulletin-raced", world);
    rest(&mut app);
    wait_for_render_contains(&mut app, TITLE).await;
    let client = test_db.db.get().await.expect("db client");
    let entries = BulletinItem::list_entries_since(&client, Utc::now() - TimeDelta::days(7))
        .await
        .expect("entries");
    let newest = entries.first().expect("an entry").created;
    let asked_at_floor = Utc::now() - TimeDelta::days(7);

    // Its own pop, closed: read through the newest entry.
    app.handle_input(b"\x1b");
    wait_for_render_not_contains(&mut app, TITLE).await;
    assert_eq!(app.bulletin.mark, Some(newest));

    // The answer to an ask made before that, arriving now.
    rest(&mut app);
    show(
        &mut app,
        Trigger::Pop,
        Outcome::Ready {
            entries: std::sync::Arc::new(entries),
            floor: asked_at_floor,
            mark: None,
        },
    );
    assert!(!app.bulletin.modal_visible(), "nothing in it is news here");
}

/// The tweak turns the pop off and nothing else: the week's news still
/// counts on the `now` row, and the row still opens it.
#[tokio::test]
async fn the_tweak_turns_the_pop_off_and_leaves_the_bulletin_to_open_by_hand() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-tweak").await;
    a_week_with_news(&test_db.db).await;
    {
        let client = test_db.db.get().await.expect("db client");
        let profile = Profile::load(&client, reader.id).await.expect("profile");
        let mut params = profile_params_from_profile(&profile);
        params.bulletin_pop = false;
        Profile::update(&client, reader.id, params)
            .await
            .expect("save the tweak");
    }
    let (_service, world) = replica(&test_db.db).await;
    let mut app = make_app_in_world(test_db.db.clone(), reader.id, "bulletin-tweak", world);
    app.resize(200, 50).expect("resize test terminal");
    wait_for_app(&mut app, "the session reads its profile", |app| {
        !app.profile_state.profile().bulletin_pop
    })
    .await;

    rest(&mut app);
    assert_render_not_contains_for(&mut app, TITLE, A_MOMENT).await;
    assert!(app.bulletin.awaiting.is_none(), "no pop was even asked for");
    wait_for_render_contains(&mut app, "bulletin · 2 new").await;

    app.handle_input(b"s1");
    wait_for_render_contains(&mut app, "Voice rooms are live.").await;
    assert!(render_plain(&mut app).contains(TITLE));
}

/// The tweak is known from the session's first tick, off the login's read
/// of the row, before the session's own profile has loaded: a session just
/// moved by a handoff, idle from its first frame, never pops on a default.
/// And an account whose row says off is not popped by a session that has
/// not heard (one on another replica): the read itself refuses.
#[tokio::test]
async fn the_tweak_is_known_at_the_first_tick_and_read_again_at_the_row() {
    let test_db = new_test_db().await;
    let reader = regular(&test_db.db, "bulletin-seeded").await;
    a_week_with_news(&test_db.db).await;
    let (service, world) = replica(&test_db.db).await;
    let app = make_app_in_world(
        test_db.db.clone(),
        reader.id,
        "bulletin-seeded",
        SessionWorld {
            bulletin_pop: Some(false),
            ..world
        },
    );
    assert!(
        !app.profile_state.profile().bulletin_pop,
        "off before the profile has loaded"
    );

    // The row says off; a session that still believes it is on asks.
    {
        let client = test_db.db.get().await.expect("db client");
        let profile = Profile::load(&client, reader.id).await.expect("profile");
        let mut params = profile_params_from_profile(&profile);
        params.bulletin_pop = false;
        Profile::update(&client, reader.id, params)
            .await
            .expect("save the tweak");
    }
    let mut answers = service.event_tx.subscribe();
    let id = service.request(reader.id, Trigger::Pop);
    let outcome = loop {
        match answers.recv().await.expect("an answer") {
            BulletinEvent::Open { ask, outcome, .. } if ask == id => break outcome,
            BulletinEvent::Open { .. } | BulletinEvent::Seen { .. } => {}
        }
    };
    assert!(
        matches!(outcome, Outcome::NothingDue { .. }),
        "no pop for an account that turned it off: {outcome:?}"
    );
    // By hand it still opens.
    let id = service.request(reader.id, Trigger::Command);
    let outcome = loop {
        match answers.recv().await.expect("an answer") {
            BulletinEvent::Open { ask, outcome, .. } if ask == id => break outcome,
            BulletinEvent::Open { .. } | BulletinEvent::Seen { .. } => {}
        }
    };
    assert!(matches!(outcome, Outcome::Ready { .. }), "{outcome:?}");
}
