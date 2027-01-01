use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use super::bulletin::{BulletinEntry, BulletinItem, BulletinKind};
use crate::{
    models::{
        chat_message::{ChatMessage, ChatMessageParams},
        chat_room::ChatRoom,
    },
    test_utils::{create_test_user, test_db},
};

/// Every kind survives the column: what is written reads back.
#[test]
fn every_kind_round_trips_its_tag() {
    for kind in BulletinKind::ALL {
        assert_eq!(BulletinKind::from_db(kind.as_str()), kind);
    }
}

/// A message posted in `room_id`, listed on the bulletin as `kind`.
async fn post(
    client: &deadpool_postgres::Client,
    room_id: Uuid,
    user_id: Uuid,
    body: &str,
    kind: BulletinKind,
) -> ChatMessage {
    let message = ChatMessage::create(
        client,
        ChatMessageParams {
            room_id,
            user_id,
            body: body.to_string(),
        },
    )
    .await
    .expect("message");
    BulletinItem::record(client, message.id, kind)
        .await
        .expect("record");
    message
}

fn entry(kind: BulletinKind, message: &ChatMessage, author: &str) -> BulletinEntry {
    BulletinEntry {
        kind,
        created: message.created,
        author: author.to_string(),
        body: message.body.clone(),
    }
}

/// An item carries its message's own moment, reads back with the words and
/// the author as they stand now, follows an edit, and goes with the message
/// when it is deleted. A message in a private room and an item of a kind
/// this build does not know are never read.
#[tokio::test]
async fn items_follow_their_messages_and_keep_to_public_rooms_and_known_kinds() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let operator = create_test_user(&test_db.db, "bulletin-operator").await;
    let system = create_test_user(&test_db.db, "bulletin-system").await;
    let announcements = ChatRoom::find_public_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let private = ChatRoom::create_private_room(&client, "bulletin-private", operator.id)
        .await
        .expect("private room");
    let since = Utc::now() - Duration::hours(1);

    let note = post(
        &client,
        announcements.id,
        operator.id,
        "maintenance tonight",
        BulletinKind::Announcement,
    )
    .await;
    let awards = post(
        &client,
        lounge.id,
        system.id,
        "the awards are in",
        BulletinKind::AwardRoll,
    )
    .await;
    post(
        &client,
        private.id,
        operator.id,
        "behind a door",
        BulletinKind::Announcement,
    )
    .await;
    let unknown = post(
        &client,
        lounge.id,
        system.id,
        "from a newer pod",
        BulletinKind::VoteCall,
    )
    .await;
    client
        .execute(
            "UPDATE bulletin_items SET kind = 'not_a_kind_yet' WHERE message_id = $1",
            &[&unknown.id],
        )
        .await
        .expect("a newer pod's kind");

    let entries = BulletinItem::list_entries_since(&client, since)
        .await
        .expect("entries");
    assert_eq!(
        entries,
        [
            entry(BulletinKind::AwardRoll, &awards, "bulletin-system"),
            entry(BulletinKind::Announcement, &note, "bulletin-operator"),
        ],
        "newest first, each at its message's own moment"
    );
    let stamps: Vec<DateTime<Utc>> = BulletinItem::list_stamps_since(&client, since)
        .await
        .expect("stamps");
    assert_eq!(stamps, [awards.created, note.created]);
    assert!(
        BulletinItem::list_stamps_since(&client, Utc::now() + Duration::minutes(1))
            .await
            .expect("later")
            .is_empty()
    );

    // The words are the message's: an edit shows, a delete takes the item.
    client
        .execute(
            "UPDATE chat_messages SET body = 'maintenance tomorrow' WHERE id = $1",
            &[&note.id],
        )
        .await
        .expect("edit");
    ChatMessage::delete(&client, awards.id)
        .await
        .expect("delete");
    let entries = BulletinItem::list_entries_since(&client, since)
        .await
        .expect("entries after");
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.body.as_str())
            .collect::<Vec<_>>(),
        ["maintenance tomorrow"]
    );
}

/// The announcements read is the operator's notes alone, oldest first, the
/// newest `limit` of them, inside the range when one is given.
#[tokio::test]
async fn announcements_read_oldest_first_inside_their_range() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let operator = create_test_user(&test_db.db, "notes-operator").await;
    let announcements = ChatRoom::find_public_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let day = Utc::now() - Duration::days(3);

    let mut notes = Vec::new();
    for (index, body) in ["first", "second", "third"].into_iter().enumerate() {
        let note = post(
            &client,
            announcements.id,
            operator.id,
            body,
            BulletinKind::Announcement,
        )
        .await;
        // The backfill's shape: an item at its message's older moment.
        let created = day + Duration::minutes(index as i64);
        client
            .execute(
                "UPDATE bulletin_items SET created = $2 WHERE message_id = $1",
                &[&note.id, &created],
            )
            .await
            .expect("backdate");
        notes.push(note);
    }
    post(
        &client,
        lounge.id,
        operator.id,
        "a headline",
        BulletinKind::FieldOpened,
    )
    .await;
    let bodies =
        |page: Vec<BulletinEntry>| page.into_iter().map(|entry| entry.body).collect::<Vec<_>>();

    let all = BulletinItem::list_announcements(&client, None, 10)
        .await
        .expect("all");
    assert_eq!(bodies(all), ["first", "second", "third"]);
    let newest_two = BulletinItem::list_announcements(&client, None, 2)
        .await
        .expect("capped");
    assert_eq!(bodies(newest_two), ["second", "third"]);
    let window = (day + Duration::seconds(30), day + Duration::seconds(90));
    let inside = BulletinItem::list_announcements(&client, Some(window), 10)
        .await
        .expect("window");
    assert_eq!(bodies(inside), ["second"]);
}
