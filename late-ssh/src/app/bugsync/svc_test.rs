use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::Utc;
use late_core::models::bug_issue::{BugIssue, BugIssueSyncState, IssueStatus};
use late_core::models::chat_message::{ChatMessage, ChatMessageParams};
use late_core::models::chat_room::{ChatRoom, RoomVisibility};
use late_core::models::chat_room_member::ChatRoomMember;
use late_core::models::user::{User, UserParams};
use late_core::test_utils::{TestDb, test_db};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use uuid::Uuid;

use super::svc::{BugSyncService, WebhookOutcome};
use crate::config::GithubBugsConfig;

#[derive(Clone, Default)]
struct FakeGithub {
    state: Arc<Mutex<FakeState>>,
}

#[derive(Default)]
struct FakeState {
    next_status: Option<StatusCode>,
    created: Vec<Value>,
    existing: Vec<Value>,
}

async fn start_fake_github(fake: FakeGithub) -> String {
    let app = Router::new()
        .route(
            "/repos/{owner}/{repo}/issues",
            post(handle_create).get(handle_list),
        )
        .route("/repos/{owner}/{repo}/issues/{number}", get(handle_get))
        .with_state(fake);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

async fn handle_create(
    State(fake): State<FakeGithub>,
    Json(payload): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let mut s = fake.state.lock().unwrap();
    if let Some(status) = s.next_status.take() {
        return (status, Json(json!({ "message": "boom" })));
    }
    let number = (s.created.len() + s.existing.len() + 1) as i32;
    let issue = json!({
        "number": number,
        "html_url": format!("https://github.com/late-sh/late-sh/issues/{number}"),
        "state": "open",
        "state_reason": null,
        "body": payload.get("body").cloned().unwrap_or(Value::Null),
        "updated_at": Utc::now().to_rfc3339(),
    });
    s.created.push(issue.clone());
    (StatusCode::CREATED, Json(issue))
}

async fn handle_list(State(fake): State<FakeGithub>) -> (StatusCode, Json<Value>) {
    let s = fake.state.lock().unwrap();
    let mut all = s.existing.clone();
    all.extend(s.created.iter().cloned());
    (StatusCode::OK, Json(Value::Array(all)))
}

async fn handle_get(
    State(fake): State<FakeGithub>,
    Path((_o, _r, number)): Path<(String, String, i32)>,
) -> (StatusCode, Json<Value>) {
    let s = fake.state.lock().unwrap();
    let found = s
        .created
        .iter()
        .chain(s.existing.iter())
        .find(|i| i.get("number").and_then(Value::as_i64) == Some(number as i64))
        .cloned();
    match found {
        Some(issue) => (StatusCode::OK, Json(issue)),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "not found" })),
        ),
    }
}

fn test_cfg(api_base: String) -> GithubBugsConfig {
    GithubBugsConfig {
        repo: "late-sh/late-sh".to_string(),
        token: "test-token".to_string(),
        webhook_secret: "test-secret".to_string(),
        labels: vec!["bug".to_string(), "from-late.sh".to_string()],
        api_base,
    }
}

async fn setup_bug_message(db: &TestDb) -> (User, ChatRoom, ChatMessage) {
    let client = db.db.get().await.unwrap();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: format!("fp-{}", Uuid::now_v7()),
            username: format!("u{}", &Uuid::now_v7().simple().to_string()[..8]),
            settings: json!({}),
        },
    )
    .await
    .unwrap();
    let room = ChatRoom::find_topic_room(&client, RoomVisibility::Public, "bugs")
        .await
        .unwrap()
        .expect("#bugs room seeded by migration 022");
    ChatRoomMember::join(&client, room.id, user.id)
        .await
        .unwrap();
    let msg = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: user.id,
            body: "---BUG--- tetris freezes on drop".to_string(),
        },
    )
    .await
    .unwrap();
    (user, room, msg)
}

#[tokio::test]
async fn work_one_creates_issue_and_marks_synced() {
    let db = test_db().await;
    let fake = FakeGithub::default();
    let api_base = start_fake_github(fake.clone()).await;
    let svc = BugSyncService::new(db.db.clone(), test_cfg(api_base));
    let (user, room, msg) = setup_bug_message(&db).await;

    let client = db.db.get().await.unwrap();
    BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap();
    drop(client);

    assert!(svc.work_one().await.unwrap());
    assert!(!svc.work_one().await.unwrap());
    assert_eq!(fake.state.lock().unwrap().created.len(), 1);

    let client = db.db.get().await.unwrap();
    let summary = BugIssue::summary_for_message(&client, msg.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary.status, IssueStatus::Open);
    assert_eq!(summary.number, Some(1));
}

#[tokio::test]
async fn work_one_retries_after_500_and_adopts_stale_claim_without_second_post() {
    let db = test_db().await;
    let fake = FakeGithub::default();
    let api_base = start_fake_github(fake.clone()).await;
    let svc = BugSyncService::new(db.db.clone(), test_cfg(api_base));
    let (user, room, msg) = setup_bug_message(&db).await;

    let client = db.db.get().await.unwrap();
    let row = BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap()
        .unwrap();
    drop(client);

    // First attempt returns 500 -> failed.
    fake.state.lock().unwrap().next_status = Some(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(svc.work_one().await.unwrap());
    let client = db.db.get().await.unwrap();
    let summary = BugIssue::summary_for_message(&client, msg.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary.status, IssueStatus::Failed);

    // Simulate that GitHub actually created the issue carrying our marker.
    fake.state.lock().unwrap().existing.push(json!({
        "number": 99,
        "html_url": "https://github.com/late-sh/late-sh/issues/99",
        "state": "open",
        "state_reason": null,
        "body": super::state::issue_marker(msg.id),
        "updated_at": Utc::now().to_rfc3339(),
    }));

    assert!(svc.work_one().await.unwrap());
    assert_eq!(fake.state.lock().unwrap().created.len(), 0);
    let summary = BugIssue::summary_for_message(&client, msg.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary.status, IssueStatus::Open);
    assert_eq!(summary.number, Some(99));
    let _ = row;
    let _ = BugIssueSyncState::Synced;
}

#[tokio::test]
async fn apply_webhook_updates_status_and_handles_ping() {
    let db = test_db().await;
    let fake = FakeGithub::default();
    let api_base = start_fake_github(fake).await;
    let svc = BugSyncService::new(db.db.clone(), test_cfg(api_base));
    let (user, room, msg) = setup_bug_message(&db).await;

    let client = db.db.get().await.unwrap();
    let row = BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap()
        .unwrap();
    let t0 = Utc::now();
    BugIssue::mark_synced(
        &client,
        row.id,
        7,
        "https://github.com/late-sh/late-sh/issues/7",
        "open",
        None,
        t0,
    )
    .await
    .unwrap();
    drop(client);

    assert_eq!(
        svc.apply_webhook("ping", b"{}").await.unwrap(),
        WebhookOutcome::Ignored
    );

    let closed_payload = serde_json::to_vec(&json!({
        "action": "closed",
        "repository": { "full_name": "late-sh/late-sh" },
        "issue": {
            "number": 7,
            "state": "closed",
            "state_reason": "completed",
            "updated_at": (t0 + chrono::Duration::seconds(5)).to_rfc3339(),
        }
    }))
    .unwrap();
    assert_eq!(
        svc.apply_webhook("issues", &closed_payload).await.unwrap(),
        WebhookOutcome::Applied
    );

    let client = db.db.get().await.unwrap();
    let summary = BugIssue::summary_for_message(&client, msg.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary.status, IssueStatus::Fixed);
}

#[tokio::test]
async fn api_webhook_rejects_bad_signature_and_accepts_good() {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let db = test_db().await;
    let fake = FakeGithub::default();
    let api_base = start_fake_github(fake).await;
    let svc = BugSyncService::new(db.db.clone(), test_cfg(api_base));

    let payload = Bytes::from_static(br#"{"zen":"keep it simple"}"#);
    assert!(!svc.verify(Some("sha256=bad"), &payload));

    let mut mac = Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap();
    mac.update(&payload);
    let sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
    assert!(svc.verify(Some(&sig), &payload));
}
