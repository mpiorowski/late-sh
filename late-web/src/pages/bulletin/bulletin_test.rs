use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::{DateTime, TimeZone, Utc};
use late_core::{
    db::{Db, DbConfig},
    models::{
        bulletin::{BulletinEntry, BulletinItem, BulletinKind},
        chat_message::{ChatMessage, ChatMessageParams},
        chat_room::ChatRoom,
    },
    test_utils::{create_test_user, test_db},
};
use tower::ServiceExt;
use uuid::Uuid;

use super::{Day, Note, days};

/// A moment in September 2026, UTC.
fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, day, hour, minute, 0)
        .single()
        .expect("a real moment")
}

/// `uri` through `router`: the status and the body.
async fn get(router: &axum::Router, uri: &str) -> (StatusCode, String) {
    let response = router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

fn router(db: &Db) -> axum::Router {
    crate::app(crate::AppState {
        config: crate::config::Config {
            env: crate::config::Env::Dev,
            port: 0,
            ssh_internal_url: "http://127.0.0.1:9".into(),
            audio_base_url: "http://127.0.0.1:9".into(),
            public_base_url: "http://late.test".into(),
            db: DbConfig::default(),
        },
        db: db.clone(),
        http_client: reqwest::Client::new(),
    })
}

/// A message by `author` in `room_id` posted at `created`, listed on the
/// bulletin as `kind`.
async fn post(
    client: &late_core::db::PooledClient,
    room_id: Uuid,
    author: Uuid,
    created: DateTime<Utc>,
    kind: BulletinKind,
    body: &str,
) {
    let message = ChatMessage::create(
        client,
        ChatMessageParams {
            room_id,
            user_id: author,
            body: body.to_string(),
        },
    )
    .await
    .expect("create message");
    client
        .execute(
            "UPDATE chat_messages SET created = $2 WHERE id = $1",
            &[&message.id, &created],
        )
        .await
        .expect("backdate message");
    BulletinItem::record(client, message.id, kind)
        .await
        .expect("list it on the bulletin");
}

/// The page prints what the model hands it oldest first the other way
/// round, under the UTC day each note was posted on.
#[test]
fn notes_group_under_their_day_newest_first() {
    let entry = |created, body: &str| BulletinEntry {
        kind: BulletinKind::Announcement,
        created,
        author: "mat".to_string(),
        body: body.to_string(),
    };
    let note = |time: &str, lines: &[&str]| Note {
        author: "mat".to_string(),
        time: time.to_string(),
        lines: lines.iter().map(ToString::to_string).collect(),
    };
    assert_eq!(
        days(&[
            entry(at(1, 23, 59), "last thing on the first"),
            entry(
                at(2, 0, 0),
                "first thing on the second\n\nwith a second line"
            ),
            entry(at(2, 18, 30), "evening"),
        ]),
        [
            Day {
                path: "/bulletin/2026-09-02".to_string(),
                dateline: "Wednesday, 2 September 2026".to_string(),
                notes: vec![
                    note("18:30", &["evening"]),
                    note(
                        "00:00",
                        &["first thing on the second", "with a second line"]
                    ),
                ],
            },
            Day {
                path: "/bulletin/2026-09-01".to_string(),
                dateline: "Tuesday, 1 September 2026".to_string(),
                notes: vec![note("23:59", &["last thing on the first"])],
            },
        ]
    );
}

/// `/bulletin` is every announcement, newest first, each day linking its
/// own page; `/bulletin/DATE` is that UTC day's alone, with a card that
/// quotes it. The house's headlines never go out, and a day with no
/// announcement, or a path that is not a date, is 404.
#[tokio::test]
async fn the_bulletin_prints_the_operators_announcements_and_nothing_else() {
    let test = test_db().await;
    let client = test.db.get().await.unwrap();
    let operator = create_test_user(&test.db, "operator").await;
    let announcements = ChatRoom::find_public_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    post(
        &client,
        announcements.id,
        operator.id,
        at(2, 9, 5),
        BulletinKind::Announcement,
        "Voice rooms are live.\nTry <them> & see.",
    )
    .await;
    post(
        &client,
        announcements.id,
        operator.id,
        at(3, 21, 0),
        BulletinKind::Announcement,
        "Maintenance tonight.",
    )
    .await;
    post(
        &client,
        lounge.id,
        operator.id,
        at(3, 12, 0),
        BulletinKind::AwardRoll,
        "The August awards are in! Chips: @someone",
    )
    .await;
    let router = router(&test.db);

    let (status, html) = get(&router, "/bulletin").await;
    assert_eq!(status, StatusCode::OK);
    // The page itself, under the head (whose card quotes the newest note).
    let body = &html[html.find("<h1").expect("the heading")..];
    let order: Vec<usize> = [
        r#"href="/bulletin/2026-09-03""#,
        "Thursday, 3 September 2026",
        "Maintenance tonight.",
        r#"href="/bulletin/2026-09-02""#,
        "Voice rooms are live.",
        "Try &#60;them&#62; &#38; see.",
    ]
    .iter()
    .map(|needle| body.find(needle).unwrap_or_else(|| panic!("{needle}")))
    .collect();
    assert!(order.is_sorted(), "newest day first: {order:?}");
    assert!(html.contains(r#"<meta property="og:description" content="Maintenance tonight.">"#));
    assert!(html.contains("@operator"));
    assert!(
        !html.contains("The August awards are in!"),
        "the house's headlines stay inside"
    );
    assert!(html.contains(r#"<meta property="og:url" content="http://late.test/bulletin">"#));

    let (status, html) = get(&router, "/bulletin/2026-09-02").await;
    assert_eq!(status, StatusCode::OK);
    for needle in [
        "Wednesday, 2 September 2026",
        "09:05",
        "Voice rooms are live.",
        r#"<meta property="og:url" content="http://late.test/bulletin/2026-09-02">"#,
        r#"<meta property="og:title" content="The bulletin, 2 September 2026">"#,
        r#"<meta property="og:description" content="Voice rooms are live.">"#,
    ] {
        assert!(html.contains(needle), "{needle}");
    }
    assert!(!html.contains("Maintenance tonight."));

    let (status, html) = get(&router, "/bulletin/2026-09-04").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(html.contains("Nothing on the bulletin for this page."));
    let (status, _) = get(&router, "/bulletin/yesterday").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
