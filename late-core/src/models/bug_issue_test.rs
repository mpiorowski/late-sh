use super::bug_issue::{
    BUG_ISSUE_MAX_ATTEMPTS, BugIssue, BugIssueSyncState, IssueStatus, parse_bug_issue_payload,
};
use crate::models::chat_message::{ChatMessage, ChatMessageParams};
use crate::models::chat_room::{ChatRoom, RoomVisibility};
use crate::models::user::{User, UserParams};
use crate::test_utils::test_db;
use chrono::{Duration, Utc};
use uuid::Uuid;

async fn setup_message(db: &crate::test_utils::TestDb) -> (User, ChatRoom, ChatMessage) {
    let client = db.db.get().await.unwrap();
    let user = User::create(
        &client,
        UserParams {
            fingerprint: format!("fp-{}", Uuid::now_v7()),
            username: format!("u{}", &Uuid::now_v7().simple().to_string()[..8]),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let room = ChatRoom::find_topic_room(&client, RoomVisibility::Public, "bugs")
        .await
        .unwrap()
        .expect("#bugs room seeded by migration 022");
    let msg = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: user.id,
            body: "---BUG--- something broke".to_string(),
        },
    )
    .await
    .unwrap();
    (user, room, msg)
}

#[test]
fn parse_payload_accepts_pair_and_rejects_junk() {
    let m = Uuid::now_v7();
    let r = Uuid::now_v7();
    assert_eq!(parse_bug_issue_payload(&format!("{m}:{r}")), Some((m, r)));
    assert_eq!(parse_bug_issue_payload("not-a-pair"), None);
    assert_eq!(parse_bug_issue_payload(&format!("{m}:bad")), None);
}

#[tokio::test]
async fn enqueue_is_once_per_message() {
    let db = test_db().await;
    let (user, room, msg) = setup_message(&db).await;
    let client = db.db.get().await.unwrap();

    let first = BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap();
    assert!(first.is_some());
    assert_eq!(first.unwrap().sync_state, BugIssueSyncState::Pending);

    let second = BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap();
    assert!(second.is_none());
}

#[tokio::test]
async fn claim_next_handles_stale_and_max_attempts() {
    let db = test_db().await;
    let (user, room, msg) = setup_message(&db).await;
    let client = db.db.get().await.unwrap();

    let row = BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap()
        .unwrap();

    let claimed = BugIssue::claim_next(&client).await.unwrap().unwrap();
    assert_eq!(claimed.id, row.id);
    assert_eq!(claimed.sync_state, BugIssueSyncState::Creating);
    assert_eq!(claimed.attempts, 1);

    // Fresh creating row is skipped.
    assert!(BugIssue::claim_next(&client).await.unwrap().is_none());

    // Backdate claimed_at past stale bound -> reclaimed.
    client
        .execute(
            "UPDATE bug_issues SET claimed_at = current_timestamp - interval '10 minutes' WHERE id = $1",
            &[&row.id],
        )
        .await
        .unwrap();
    let reclaimed = BugIssue::claim_next(&client).await.unwrap().unwrap();
    assert_eq!(reclaimed.id, row.id);
    assert_eq!(reclaimed.attempts, 2);

    // At max attempts, no longer claimable even if failed.
    let max_attempts = BUG_ISSUE_MAX_ATTEMPTS;
    client
        .execute(
            "UPDATE bug_issues SET sync_state = 'failed', attempts = $2 WHERE id = $1",
            &[&row.id, &max_attempts],
        )
        .await
        .unwrap();
    assert!(BugIssue::claim_next(&client).await.unwrap().is_none());
}

#[tokio::test]
async fn mark_synced_and_apply_issue_event_order_by_timestamp() {
    let db = test_db().await;
    let (user, room, msg) = setup_message(&db).await;
    let client = db.db.get().await.unwrap();

    let row = BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap()
        .unwrap();
    let t0 = Utc::now();
    assert!(
        BugIssue::mark_synced(
            &client,
            row.id,
            42,
            "https://github.com/late-sh/late-sh/issues/42",
            "open",
            None,
            t0,
        )
        .await
        .unwrap()
    );

    // Older event is ignored.
    let older = BugIssue::apply_issue_event(
        &client,
        "late-sh/late-sh",
        42,
        "closed",
        Some("completed"),
        t0 - Duration::seconds(10),
    )
    .await
    .unwrap();
    assert!(older.is_none());
    let summary = BugIssue::summary_for_message(&client, msg.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary.status, IssueStatus::Open);

    // Newer event applies.
    let newer = BugIssue::apply_issue_event(
        &client,
        "late-sh/late-sh",
        42,
        "closed",
        Some("not_planned"),
        t0 + Duration::seconds(10),
    )
    .await
    .unwrap();
    assert_eq!(newer, Some((msg.id, room.id)));
    let summary = BugIssue::summary_for_message(&client, msg.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(summary.status, IssueStatus::NotPlanned);
    assert_eq!(summary.number, Some(42));
}

#[tokio::test]
async fn deleting_message_cascades_bug_issue() {
    let db = test_db().await;
    let (user, room, msg) = setup_message(&db).await;
    let client = db.db.get().await.unwrap();

    BugIssue::enqueue(&client, msg.id, room.id, user.id, "late-sh/late-sh")
        .await
        .unwrap();
    client
        .execute("DELETE FROM chat_messages WHERE id = $1", &[&msg.id])
        .await
        .unwrap();
    assert!(
        BugIssue::summary_for_message(&client, msg.id)
            .await
            .unwrap()
            .is_none()
    );
}
