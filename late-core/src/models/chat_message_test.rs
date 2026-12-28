use uuid::Uuid;

use crate::{
    models::{
        chat_message::{ChatMessage, ChatMessageParams, HistoryDirection, escape_like_pattern},
        chat_message_reaction::{ChatMessageReaction, ChatMessageReactionAction},
        chat_room::ChatRoom,
        user::{User, UserParams},
    },
    test_utils::{create_test_user, test_db},
};

#[test]
fn escape_like_pattern_escapes_metacharacters() {
    assert_eq!(escape_like_pattern("plain query"), "plain query");
    assert_eq!(escape_like_pattern("100%"), "100\\%");
    assert_eq!(escape_like_pattern("snake_case"), "snake\\_case");
    assert_eq!(escape_like_pattern("back\\slash"), "back\\\\slash");
}

#[tokio::test]
async fn test_chat_message() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge");

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "msg-user-1".to_string(),
            username: "u1".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();

    let msg1 = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: user.id,
            body: "Hello world".to_string(),
        },
    )
    .await
    .unwrap();
    assert_eq!(msg1.reply_to_message_id, None);

    let msgs = ChatMessage::list_recent(&client, room.id, 10)
        .await
        .unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].id, msg1.id);

    let edited = ChatMessage::edit_after_authorization(&client, msg1.id, "Hello modified")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(edited.body, "Hello modified");
    assert!(edited.updated > edited.created);

    ChatMessage::delete_by_author(&client, msg1.id, user.id)
        .await
        .unwrap();

    let msgs_after_delete = ChatMessage::list_recent(&client, room.id, 10)
        .await
        .unwrap();
    assert!(msgs_after_delete.is_empty());
}

#[tokio::test]
async fn chat_message_can_reference_reply_target() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge");

    let user = User::create(
        &client,
        UserParams {
            fingerprint: "reply-user-1".to_string(),
            username: "replyuser".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();

    let original = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: user.id,
            body: "original".to_string(),
        },
    )
    .await
    .unwrap();
    let reply = ChatMessage::create_with_reply_to(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: user.id,
            body: "> @replyuser: original\nreply".to_string(),
        },
        Some(original.id),
    )
    .await
    .unwrap();

    assert_eq!(reply.reply_to_message_id, Some(original.id));

    let msgs = ChatMessage::list_recent(&client, room.id, 10)
        .await
        .unwrap();
    let listed_reply = msgs
        .iter()
        .find(|message| message.id == reply.id)
        .expect("reply listed");
    assert_eq!(listed_reply.reply_to_message_id, Some(original.id));
}

#[tokio::test]
async fn chat_message_reactions_toggle_and_summarize() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge");

    let author = User::create(
        &client,
        UserParams {
            fingerprint: "reaction-author".to_string(),
            username: "author".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let viewer = User::create(
        &client,
        UserParams {
            fingerprint: "reaction-viewer".to_string(),
            username: "viewer".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();

    let message = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: author.id,
            body: "react to me".to_string(),
        },
    )
    .await
    .unwrap();

    let author_react = ChatMessageReaction::toggle(&client, message.id, author.id, "👍")
        .await
        .unwrap();
    assert_eq!(author_react.action, ChatMessageReactionAction::React);
    assert_eq!(author_react.previous_icon, None);
    let viewer_react = ChatMessageReaction::toggle(&client, message.id, viewer.id, "😂")
        .await
        .unwrap();
    assert_eq!(viewer_react.action, ChatMessageReactionAction::React);
    let kaomoji = "(╯`Д´)╯︵ ┻━┻";
    let viewer_replace = ChatMessageReaction::toggle(&client, message.id, viewer.id, kaomoji)
        .await
        .unwrap();
    assert_eq!(viewer_replace.action, ChatMessageReactionAction::Replace);
    assert_eq!(viewer_replace.previous_icon.as_deref(), Some("😂"));
    let viewer_unreact = ChatMessageReaction::toggle(&client, message.id, viewer.id, kaomoji)
        .await
        .unwrap();
    assert_eq!(viewer_unreact.action, ChatMessageReactionAction::Unreact);
    assert_eq!(viewer_unreact.previous_icon.as_deref(), Some(kaomoji));
    let viewer_react = ChatMessageReaction::toggle(&client, message.id, viewer.id, kaomoji)
        .await
        .unwrap();
    assert_eq!(viewer_react.action, ChatMessageReactionAction::React);
    assert_eq!(
        ChatMessageReaction::unreact_matching(&client, message.id, viewer.id, "👍")
            .await
            .unwrap(),
        None
    );
    let viewer_unreact =
        ChatMessageReaction::unreact_matching(&client, message.id, viewer.id, kaomoji)
            .await
            .unwrap()
            .expect("matching unreact should remove reaction");
    assert_eq!(viewer_unreact.action, ChatMessageReactionAction::Unreact);
    assert_eq!(viewer_unreact.icon, kaomoji);
    let viewer_react = ChatMessageReaction::toggle(&client, message.id, viewer.id, kaomoji)
        .await
        .unwrap();
    assert_eq!(viewer_react.action, ChatMessageReactionAction::React);

    let summaries = ChatMessageReaction::list_summaries_for_messages(&client, &[message.id])
        .await
        .unwrap();
    let reactions = summaries.get(&message.id).expect("reactions");
    assert_eq!(reactions.len(), 2);
    assert_eq!(reactions[0].icon, "👍");
    assert_eq!(reactions[0].count, 1);
    assert_eq!(reactions[1].icon, kaomoji);
    assert_eq!(reactions[1].count, 1);

    let owners = ChatMessageReaction::list_owners_for_message(&client, message.id)
        .await
        .unwrap();
    assert_eq!(owners.len(), 2);
    assert_eq!(owners[0].icon, "👍");
    assert_eq!(owners[0].user_ids, vec![author.id]);
    assert_eq!(owners[1].icon, kaomoji);
    assert_eq!(owners[1].user_ids, vec![viewer.id]);
}

/// Search and context windows must skip bot replies directed at an ignored
/// user, not just messages the ignored user authored (the cannot-be-heard-
/// by-proxy invariant).
#[tokio::test]
async fn search_and_context_exclude_replies_to_ignored_users() {
    use crate::models::chat_room_member::ChatRoomMember;

    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge");

    let mut users = Vec::new();
    for (fingerprint, username) in [
        ("ignore-viewer", "iviewer"),
        ("ignore-target", "itarget"),
        ("ignore-bot", "ibot"),
    ] {
        users.push(
            User::create(
                &client,
                UserParams {
                    fingerprint: fingerprint.to_string(),
                    username: username.to_string(),
                    settings: serde_json::json!({}),
                },
            )
            .await
            .unwrap(),
        );
    }
    let (viewer, ignored, bot) = (&users[0], &users[1], &users[2]);
    ChatRoomMember::join(&client, room.id, viewer.id)
        .await
        .unwrap();

    let plain = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: bot.id,
            body: "deploy finished".to_string(),
        },
    )
    .await
    .unwrap();
    let reply_to_ignored = ChatMessage::create_with_reply_targets(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: bot.id,
            body: "deploy failed for you".to_string(),
        },
        None,
        Some(ignored.id),
    )
    .await
    .unwrap();
    let anchor = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: bot.id,
            body: "deploy anchor".to_string(),
        },
    )
    .await
    .unwrap();

    let hits = ChatMessage::search_for_user(&client, viewer.id, "deploy", None, &[ignored.id], 50)
        .await
        .unwrap();
    let hit_ids: Vec<_> = hits.iter().map(|m| m.id).collect();
    assert!(hit_ids.contains(&plain.id));
    assert!(hit_ids.contains(&anchor.id));
    assert!(!hit_ids.contains(&reply_to_ignored.id));

    let (before, after) = ChatMessage::list_around(
        &client,
        room.id,
        viewer.id,
        anchor.created,
        anchor.id,
        &[ignored.id],
        10,
    )
    .await
    .unwrap();
    let window_ids: Vec<_> = before.iter().chain(after.iter()).map(|m| m.id).collect();
    assert!(window_ids.contains(&plain.id));
    assert!(!window_ids.contains(&reply_to_ignored.id));
}

/// The read boundary that used to sit in caller code and now lives in the
/// query. A caller passing a room id it has no business reading must come
/// back empty rather than with content.
#[tokio::test]
async fn history_pages_admit_public_rooms_but_not_private_ones_to_non_members() {
    use crate::models::chat_room_member::ChatRoomMember;

    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let make_user = async |fingerprint: &str, username: &str| {
        User::create(
            &client,
            UserParams {
                fingerprint: fingerprint.to_string(),
                username: username.to_string(),
                settings: serde_json::json!({}),
            },
        )
        .await
        .expect("create user")
    };
    let member = make_user("page-member", "pagemember").await;
    let outsider = make_user("page-outsider", "pageoutsider").await;

    let public = ChatRoom::get_or_create_public_room(&client, "page-public")
        .await
        .expect("public room");
    let private = ChatRoom::create_private_room(&client, "page-private", member.id)
        .await
        .expect("private room");
    ChatRoomMember::join(&client, private.id, member.id)
        .await
        .expect("join private");

    for room_id in [public.id, private.id] {
        ChatMessage::create(
            &client,
            ChatMessageParams {
                room_id,
                user_id: member.id,
                body: "secret plans".to_string(),
            },
        )
        .await
        .expect("create message");
    }

    let page = async |viewer: Uuid, room_id: Uuid| {
        ChatMessage::list_page_for_viewer(
            &client,
            room_id,
            viewer,
            None,
            HistoryDirection::Older,
            &[],
            50,
        )
        .await
        .expect("page")
    };

    // A public non-game room reads for anyone: a mention can point a
    // non-member at it, and refusing would strand them.
    assert_eq!(page(outsider.id, public.id).await.len(), 1);
    assert_eq!(page(member.id, public.id).await.len(), 1);
    // The private room reads only for its member. The outsider holds a valid
    // room id and still gets nothing.
    assert_eq!(page(member.id, private.id).await.len(), 1);
    assert!(page(outsider.id, private.id).await.is_empty());
}

/// Walking the room in pages must reconstruct it exactly: every message once,
/// in order, no gap or repeat at the seams. The messages are written in a
/// tight loop so several land on the same `created` value, which is the case
/// a `created`-only cursor gets wrong.
#[tokio::test]
async fn history_pages_walk_the_room_without_gaps_or_repeats() {
    use crate::models::chat_room_member::ChatRoomMember;

    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let viewer = User::create(
        &client,
        UserParams {
            fingerprint: "page-walker".to_string(),
            username: "pagewalker".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .expect("create user");
    let room = ChatRoom::get_or_create_public_room(&client, "page-walk")
        .await
        .expect("room");
    ChatRoomMember::join(&client, room.id, viewer.id)
        .await
        .expect("join");

    let mut expected = Vec::new();
    for index in 0..25 {
        let message = ChatMessage::create(
            &client,
            ChatMessageParams {
                room_id: room.id,
                user_id: viewer.id,
                body: format!("walk {index}"),
            },
        )
        .await
        .expect("create message");
        expected.push((message.created, message.id));
    }

    // Page back from the tail in sevens, so the final page is deliberately
    // short and the loop has to stop on an empty page rather than a short one.
    let mut cursor = None;
    let mut walked: Vec<Uuid> = Vec::new();
    loop {
        let page = ChatMessage::list_page_for_viewer(
            &client,
            room.id,
            viewer.id,
            cursor,
            HistoryDirection::Older,
            &[],
            7,
        )
        .await
        .expect("page");
        let Some(first) = page.first() else {
            break;
        };
        cursor = Some((first.created, first.id));
        // Pages arrive oldest first, so each one prefixes what we have.
        let mut merged: Vec<Uuid> = page.iter().map(|message| message.id).collect();
        merged.extend(walked);
        walked = merged;
    }
    let expected_ids: Vec<Uuid> = expected.iter().map(|(_, id)| *id).collect();
    assert_eq!(walked, expected_ids);

    // Forward from the oldest message reconstructs the same run minus itself.
    let forward = ChatMessage::list_page_for_viewer(
        &client,
        room.id,
        viewer.id,
        Some(expected[0]),
        HistoryDirection::Newer,
        &[],
        50,
    )
    .await
    .expect("forward page");
    let forward_ids: Vec<Uuid> = forward.iter().map(|message| message.id).collect();
    assert_eq!(forward_ids, expected_ids[1..].to_vec());
}

#[tokio::test]
async fn list_public_room_since_scopes_to_public_members_and_window() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let member = User::create(
        &client,
        UserParams {
            fingerprint: "sum-member".to_string(),
            username: "summember".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let peer = User::create(
        &client,
        UserParams {
            fingerprint: "sum-peer".to_string(),
            username: "sumpeer".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    crate::models::chat_room_member::ChatRoomMember::join(&client, room.id, member.id)
        .await
        .unwrap();
    crate::models::chat_room_member::ChatRoomMember::join(&client, room.id, peer.id)
        .await
        .unwrap();

    let early = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: peer.id,
            body: "before the window".to_string(),
        },
    )
    .await
    .unwrap();
    let late = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: peer.id,
            body: "inside the window".to_string(),
        },
    )
    .await
    .unwrap();
    let own = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: member.id,
            body: "my own reply".to_string(),
        },
    )
    .await
    .unwrap();

    // Floor between the two peer messages: only the later two qualify, own
    // messages included, oldest first.
    let page =
        ChatMessage::list_public_room_since(&client, room.id, member.id, early.created, &[], 100)
            .await
            .unwrap();
    let ids: Vec<Uuid> = page.iter().map(|message| message.id).collect();
    assert_eq!(ids, vec![late.id, own.id]);

    // Over-cap backlogs keep the newest end.
    let capped =
        ChatMessage::list_public_room_since(&client, room.id, member.id, early.created, &[], 1)
            .await
            .unwrap();
    let capped_ids: Vec<Uuid> = capped.iter().map(|message| message.id).collect();
    assert_eq!(capped_ids, vec![own.id]);

    // An ignored author disappears from the transcript.
    let filtered = ChatMessage::list_public_room_since(
        &client,
        room.id,
        member.id,
        early.created,
        &[peer.id],
        100,
    )
    .await
    .unwrap();
    let filtered_ids: Vec<Uuid> = filtered.iter().map(|message| message.id).collect();
    assert_eq!(filtered_ids, vec![own.id]);

    // A non-member gets nothing: membership is the auth boundary even for a
    // public room, because /summary runs from rooms the caller sits in.
    let outsider = User::create(
        &client,
        UserParams {
            fingerprint: "sum-outsider".to_string(),
            username: "sumoutsider".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let outside =
        ChatMessage::list_public_room_since(&client, room.id, outsider.id, early.created, &[], 100)
            .await
            .unwrap();
    assert!(outside.is_empty());
}

#[tokio::test]
async fn list_public_room_since_never_reads_private_rooms() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let owner = User::create(
        &client,
        UserParams {
            fingerprint: "sum-priv-owner".to_string(),
            username: "sumprivowner".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let room = ChatRoom::create_private_room(&client, "sum-private", owner.id)
        .await
        .unwrap();
    crate::models::chat_room_member::ChatRoomMember::join(&client, room.id, owner.id)
        .await
        .unwrap();
    ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: owner.id,
            body: "private words".to_string(),
        },
    )
    .await
    .unwrap();

    // Even the room's own member gets an empty page: private content must
    // never reach the summarizer, membership or not.
    let floor = chrono::Utc::now() - chrono::Duration::hours(1);
    let page = ChatMessage::list_public_room_since(&client, room.id, owner.id, floor, &[], 100)
        .await
        .unwrap();
    assert!(page.is_empty());
}

#[tokio::test]
async fn first_unread_after_finds_the_oldest_foreign_message_past_the_cutoff() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let member = User::create(
        &client,
        UserParams {
            fingerprint: "unread-member".to_string(),
            username: "unreadmember".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let peer = User::create(
        &client,
        UserParams {
            fingerprint: "unread-peer".to_string(),
            username: "unreadpeer".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    crate::models::chat_room_member::ChatRoomMember::join(&client, room.id, member.id)
        .await
        .unwrap();
    crate::models::chat_room_member::ChatRoomMember::join(&client, room.id, peer.id)
        .await
        .unwrap();

    let read = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: peer.id,
            body: "already read".to_string(),
        },
    )
    .await
    .unwrap();
    // The member's own message past the cutoff must not count as unread.
    ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: member.id,
            body: "my own message".to_string(),
        },
    )
    .await
    .unwrap();
    let first_unread = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: peer.id,
            body: "first unread".to_string(),
        },
    )
    .await
    .unwrap();

    let found = ChatMessage::first_unread_after(&client, room.id, member.id, read.created, &[])
        .await
        .unwrap()
        .expect("first unread found");
    assert_eq!(found.id, first_unread.id);

    // Ignoring the only unread author leaves nothing to point at.
    let none =
        ChatMessage::first_unread_after(&client, room.id, member.id, read.created, &[peer.id])
            .await
            .unwrap();
    assert!(none.is_none());
}

/// The paper's room transcript leaves the house's #lounge cards out (the
/// paper prints shares on its own reading page, and a piece's line is only
/// a title and a link) and keeps what people say about them.
#[tokio::test]
async fn list_public_room_between_leaves_out_house_cards() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    let sharer = create_test_user(&test_db.db, "paper-card-sharer").await;
    ChatMessage::create_house_card(
        &client,
        ChatMessageParams {
            room_id: lounge.id,
            user_id: sharer.id,
            body: "📰 Card story https://example.com/card".to_string(),
        },
    )
    .await
    .expect("post card");
    ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: lounge.id,
            user_id: sharer.id,
            body: "worth a read".to_string(),
        },
    )
    .await
    .expect("say something");

    let floor = chrono::Utc::now() - chrono::Duration::hours(1);
    let ceiling = chrono::Utc::now() + chrono::Duration::minutes(1);
    let transcript = ChatMessage::list_public_room_between(&client, lounge.id, floor, ceiling, 10)
        .await
        .expect("transcript");
    assert_eq!(
        transcript
            .iter()
            .map(|message| message.body.as_str())
            .collect::<Vec<_>>(),
        vec!["worth a read"]
    );
}

/// Only a line the house wrote is its card: a typed line is not, and
/// neither is a message that is gone.
#[tokio::test]
async fn is_house_card_holds_only_for_the_house_cards_lines() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    let sharer = create_test_user(&test_db.db, "house-card-sharer").await;
    let card = ChatMessage::create_house_card(
        &client,
        ChatMessageParams {
            room_id: lounge.id,
            user_id: sharer.id,
            body: "🎨 \"dawn\" https://example.com/gallery/pieces/1".to_string(),
        },
    )
    .await
    .expect("post card");
    let typed = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: lounge.id,
            user_id: sharer.id,
            body: "🎨 \"dawn\" https://example.com/gallery/pieces/1".to_string(),
        },
    )
    .await
    .expect("type the same line");

    let marks = (
        ChatMessage::is_house_card(&client, card.id)
            .await
            .expect("card"),
        ChatMessage::is_house_card(&client, typed.id)
            .await
            .expect("typed"),
        ChatMessage::is_house_card(&client, Uuid::now_v7())
            .await
            .expect("gone"),
    );

    assert_eq!(marks, (true, false, false));
}

#[tokio::test]
async fn list_public_room_between_with_author_reads_the_window_oldest_first_for_everyone() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");

    let room = ChatRoom::find_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    let admin = User::create(
        &client,
        UserParams {
            fingerprint: "between-admin".to_string(),
            username: "betweenadmin".to_string(),
            settings: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    let floor = chrono::Utc::now() - chrono::Duration::days(1);
    let ceiling = chrono::Utc::now() + chrono::Duration::minutes(1);
    let base = chrono::Utc::now() - chrono::Duration::hours(2);
    for (index, body) in ["before the window", "first", "second"]
        .into_iter()
        .enumerate()
    {
        let message = ChatMessage::create(
            &client,
            ChatMessageParams {
                room_id: room.id,
                user_id: admin.id,
                body: body.to_string(),
            },
        )
        .await
        .unwrap();
        let created = if index == 0 {
            floor - chrono::Duration::hours(1)
        } else {
            base + chrono::Duration::seconds(index as i64)
        };
        client
            .execute(
                "UPDATE chat_messages SET created = $2 WHERE id = $1",
                &[&message.id, &created],
            )
            .await
            .unwrap();
    }

    // No viewer: the author's own posts come back too, and the message
    // before the window does not.
    let page =
        ChatMessage::list_public_room_between_with_author(&client, room.id, floor, ceiling, 10)
            .await
            .unwrap();
    assert_eq!(
        page.iter()
            .map(|message| (message.author.as_str(), message.body.as_str()))
            .collect::<Vec<_>>(),
        vec![("betweenadmin", "first"), ("betweenadmin", "second")]
    );

    // The cap keeps the newest, still handed back oldest first.
    let capped =
        ChatMessage::list_public_room_between_with_author(&client, room.id, floor, ceiling, 1)
            .await
            .unwrap();
    assert_eq!(capped.len(), 1);
    assert_eq!(capped[0].body, "second");

    // A private room never comes back, whatever the window.
    let private = ChatRoom::create_private_room(&client, "between-secret", admin.id)
        .await
        .unwrap();
    ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: private.id,
            user_id: admin.id,
            body: "secret".to_string(),
        },
    )
    .await
    .unwrap();
    let hidden =
        ChatMessage::list_public_room_between_with_author(&client, private.id, floor, ceiling, 10)
            .await
            .unwrap();
    assert!(hidden.is_empty());
}

/// The bar out back (`chat_room::HIDDEN_ROOM_KINDS`) seats every account,
/// so membership is no gate there. Neither the cross-room search nor the
/// history pager may read it: what is said at the bar is only ever seen
/// from its own screen.
#[tokio::test]
async fn search_and_history_never_read_a_hidden_room() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    // Accounts first, then the ensure: its backfill seats both of them,
    // so the viewer is a member and membership alone would let them read.
    let patron = create_test_user(&test_db.db, "hidden-patron").await;
    let viewer = create_test_user(&test_db.db, "hidden-viewer").await;
    let bar = ChatRoom::ensure_nightcap(&client)
        .await
        .expect("ensure nightcap");

    let said = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: bar.id,
            user_id: patron.id,
            body: "nightcap secret handshake".to_string(),
        },
    )
    .await
    .expect("say it at the bar");

    let hits = ChatMessage::search_for_user(&client, viewer.id, "secret handshake", None, &[], 50)
        .await
        .expect("search");
    assert!(hits.is_empty(), "search surfaced the bar: {hits:?}");

    let page = ChatMessage::list_page_for_viewer(
        &client,
        bar.id,
        viewer.id,
        None,
        HistoryDirection::Older,
        &[],
        10,
    )
    .await
    .expect("page");
    assert!(page.is_empty(), "history paged the bar: {page:?}");
    assert!(
        ChatMessage::list_page_for_viewer(
            &client,
            bar.id,
            patron.id,
            Some((said.created, said.id)),
            HistoryDirection::Newer,
            &[],
            10,
        )
        .await
        .expect("page newer")
        .is_empty(),
        "the speaker gets no scrollback either"
    );
}

/// The `system` user writes two kinds of line into #lounge: the ambient
/// activity feed (a join, a solve), kept to the ticker, and headlines (the
/// monthly award roll, a pot draw), which are messages. Every reader that
/// skips the feed still returns the headlines.
#[tokio::test]
async fn system_headlines_read_like_messages_everywhere() {
    use crate::models::chat_room_member::ChatRoomMember;

    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let room = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge");
    let viewer = create_test_user(&test_db.db, "headline-viewer").await;
    let system = User::create(
        &client,
        UserParams {
            fingerprint: "headline-system".to_string(),
            username: "headline-system".to_string(),
            settings: serde_json::json!({ "bot": true, "system": true }),
        },
    )
    .await
    .expect("create system user");
    ChatRoomMember::join(&client, room.id, viewer.id)
        .await
        .expect("join viewer");
    let before = chrono::Utc::now() - chrono::Duration::seconds(1);

    let headline = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: system.id,
            body: "The November awards are in!".to_string(),
        },
    )
    .await
    .expect("create headline");
    // The feed line about the same thing, which every reader below leaves
    // out: each one returns the headline alone.
    let activity = ChatMessage::create_activity_line(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: system.id,
            body: "· mira collected the November awards".to_string(),
        },
    )
    .await
    .expect("create activity line");
    assert!(activity.is_activity);
    assert!(!headline.is_activity);

    let hits = ChatMessage::search_for_user(&client, viewer.id, "awards", None, &[], 50)
        .await
        .expect("search");
    assert_eq!(hits.iter().map(|m| m.id).collect::<Vec<_>>(), [headline.id]);

    let page = ChatMessage::list_page_for_viewer(
        &client,
        room.id,
        viewer.id,
        None,
        HistoryDirection::Older,
        &[],
        50,
    )
    .await
    .expect("history page");
    assert_eq!(page.iter().map(|m| m.id).collect::<Vec<_>>(), [headline.id]);

    let unread = ChatMessage::first_unread_after(&client, room.id, viewer.id, before, &[])
        .await
        .expect("first unread");
    assert_eq!(unread.map(|m| m.id), Some(headline.id));

    let since = ChatMessage::list_public_room_since(&client, room.id, viewer.id, before, &[], 50)
        .await
        .expect("summary window");
    assert_eq!(
        since.iter().map(|m| m.id).collect::<Vec<_>>(),
        [headline.id]
    );

    let printed = ChatMessage::list_public_room_between(
        &client,
        room.id,
        before,
        chrono::Utc::now() + chrono::Duration::seconds(1),
        50,
    )
    .await
    .expect("paper window");
    assert_eq!(
        printed.iter().map(|m| m.id).collect::<Vec<_>>(),
        [headline.id]
    );
}

/// A pod of the release before `is_activity` writes its feed lines through
/// the plain insert for as long as it drains. The database marks those
/// itself (migration 296's trigger), by that release's rule: the `system`
/// user and a body starting with `· `. Nobody else's line is marked,
/// whatever it starts with, and neither is the rest of what `system` writes.
#[tokio::test]
async fn an_unmarked_feed_line_from_an_older_pod_is_stored_marked() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let room = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge");
    let person = create_test_user(&test_db.db, "prefix-typist").await;
    let system = User::create(
        &client,
        UserParams {
            fingerprint: "legacy-feed-system".to_string(),
            username: "legacy-feed-system".to_string(),
            settings: serde_json::json!({ "bot": true, "system": true }),
        },
    )
    .await
    .expect("create system user");

    let legacy_line = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: system.id,
            body: "· mira sat down at poker".to_string(),
        },
    )
    .await
    .expect("create legacy feed line");
    let headline = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: system.id,
            body: "The November awards are in!".to_string(),
        },
    )
    .await
    .expect("create headline");
    let typed = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: person.id,
            body: "· not a feed line".to_string(),
        },
    )
    .await
    .expect("create typed line");

    assert!(
        legacy_line.is_activity,
        "an older pod's feed line is an activity line"
    );
    assert!(!headline.is_activity, "a headline is a message");
    assert!(
        !typed.is_activity,
        "a person's line is a message, whatever it starts with"
    );
}

/// A room's pins are its own headlines whose time has not come, newest
/// first: one that ran out, one in another room and a plain message are
/// all left out. The pinned message is otherwise a message like any other.
#[tokio::test]
async fn list_pinned_returns_a_rooms_live_headlines_newest_first() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let system = create_test_user(&test_db.db, "pin-system").await;
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let other = ChatRoom::get_or_create_public_room(&client, "pin-other")
        .await
        .expect("other room");
    let now = chrono::Utc::now();
    let params = |room_id: Uuid, body: &str| ChatMessageParams {
        room_id,
        user_id: system.id,
        body: body.to_string(),
    };

    let ran_out = ChatMessage::create_headline(
        &client,
        params(lounge.id, "ran out"),
        now - chrono::Duration::minutes(1),
    )
    .await
    .expect("expired headline");
    let older = ChatMessage::create_headline(
        &client,
        params(lounge.id, "older"),
        now + chrono::Duration::hours(2),
    )
    .await
    .expect("older headline");
    let newer = ChatMessage::create_headline(
        &client,
        params(lounge.id, "newer"),
        now + chrono::Duration::hours(1),
    )
    .await
    .expect("newer headline");
    let elsewhere = ChatMessage::create_headline(
        &client,
        params(other.id, "elsewhere"),
        now + chrono::Duration::hours(2),
    )
    .await
    .expect("other room's headline");
    let plain = ChatMessage::create(&client, params(lounge.id, "plain"))
        .await
        .expect("plain message");

    assert_eq!(plain.pinned_until, None);
    assert!(
        !older.is_activity,
        "a headline is a message, not a feed line"
    );

    let pinned = ChatMessage::list_pinned(&client, lounge.id, now, 8)
        .await
        .expect("lounge pins");
    assert_eq!(
        pinned.iter().map(|m| m.id).collect::<Vec<_>>(),
        [newer.id, older.id],
        "newest first, without {} or {}",
        ran_out.id,
        elsewhere.id
    );

    let capped = ChatMessage::list_pinned(&client, lounge.id, now, 1)
        .await
        .expect("capped pins");
    assert_eq!(capped.iter().map(|m| m.id).collect::<Vec<_>>(), [newer.id]);
}
