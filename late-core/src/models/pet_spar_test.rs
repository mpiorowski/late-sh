use chrono::Utc;
use serde_json::json;

use crate::models::chat_message::{ChatMessage, ChatMessageParams};
use crate::models::chat_room::ChatRoom;
use crate::models::pet_spar::{CheerOutcome, PetSpar, RugStreak, SparRecord};
use crate::test_utils::{create_test_user, test_db};

#[tokio::test]
async fn create_cheer_record_and_rug_streak() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-model-a").await;
    let b = create_test_user(&test_db.db, "spar-model-b").await;
    let fan = create_test_user(&test_db.db, "spar-model-fan").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let today = Utc::now().date_naive();

    assert!(!PetSpar::fought_on_day(&client, a.id, today).await.unwrap());

    let msg1 = ChatMessage::create_house_card(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: a.id,
            body: "spar 1".to_string(),
        },
    )
    .await
    .expect("msg1");
    let s1 = PetSpar::create(
        &client,
        room.id,
        msg1.id,
        a.id,
        b.id,
        Some(a.id),
        &json!({"beats": []}),
    )
    .await
    .expect("create spar 1");
    assert_eq!(s1.cheers, 0);
    assert!(PetSpar::fought_on_day(&client, a.id, today).await.unwrap());

    assert_eq!(
        PetSpar::cheer(&client, s1.id, fan.id).await.unwrap(),
        CheerOutcome::Cheered(1)
    );
    assert_eq!(
        PetSpar::cheer(&client, s1.id, fan.id).await.unwrap(),
        CheerOutcome::AlreadyCheered(1)
    );
    assert!(PetSpar::has_cheered(&client, s1.id, fan.id).await.unwrap());

    let msg2 = ChatMessage::create_house_card(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: b.id,
            body: "spar 2".to_string(),
        },
    )
    .await
    .expect("msg2");
    PetSpar::create(
        &client,
        room.id,
        msg2.id,
        b.id,
        a.id,
        Some(a.id),
        &json!({"beats": []}),
    )
    .await
    .expect("create spar 2");

    assert_eq!(
        PetSpar::record_for_user(&client, a.id).await.unwrap(),
        SparRecord {
            wins: 2,
            losses: 0,
            draws: 0
        }
    );
    assert_eq!(
        PetSpar::record_for_user(&client, b.id).await.unwrap(),
        SparRecord {
            wins: 0,
            losses: 2,
            draws: 0
        }
    );
    assert_eq!(
        PetSpar::room_rug_streak(&client, room.id, today)
            .await
            .unwrap(),
        Some(RugStreak {
            winner_id: a.id,
            wins: 2
        })
    );
    let recent = PetSpar::recent(&client, 10).await.unwrap();
    assert_eq!(recent.len(), 2);
}
