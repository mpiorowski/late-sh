use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use crate::db::Db;
use crate::models::chat_message::{ChatMessage, ChatMessageParams};
use crate::models::chat_room::ChatRoom;
use crate::models::pet_spar::{
    CornerOutcome, PetRug, PetSpar, PetSparParams, PetSparRoll, SparCorner, SparRecord, SparStake,
};
use crate::test_utils::{create_test_user, test_db};

/// How long a weigh-in is in these tests: the service owns the real number.
const WEIGH_IN_SECS: i64 = 20;
/// What a pick costs in these tests.
const STAKE: i64 = 1_000;

/// How long after it is posted a test's bout shows its result.
const SETTLE_SECS: i64 = 60;

/// A moment by which every bout a test has posted has shown its result.
fn all_shown() -> chrono::DateTime<Utc> {
    Utc::now() + chrono::Duration::seconds(SETTLE_SECS)
}

/// A bout posted just now and not rolled: its weigh-in is open.
async fn posted(
    db: &Db,
    room_id: Uuid,
    challenger_id: Uuid,
    defender_id: Uuid,
    stake: SparStake,
) -> PetSpar {
    let client = db.get().await.expect("db client");
    let message = ChatMessage::create_house_card(
        &client,
        ChatMessageParams {
            room_id,
            user_id: challenger_id,
            body: "a spar".to_string(),
        },
    )
    .await
    .expect("house card");
    let created = Utc::now();
    PetSpar::create(
        &client,
        PetSparParams {
            id: Uuid::now_v7(),
            room_id,
            message_id: message.id,
            challenger_id,
            defender_id,
            started_by: challenger_id,
            bill: &json!({"seed": 1}),
            stake,
            holder_id: None,
            holder_defenses: 0,
            challenger_stake: 0,
            created,
            settles_by: created + chrono::Duration::seconds(SETTLE_SECS),
        },
    )
    .await
    .expect("create spar")
}

/// A bout posted and rolled at its bell, `winner_id` winning it.
async fn spar(
    db: &Db,
    room_id: Uuid,
    challenger_id: Uuid,
    defender_id: Uuid,
    winner_id: Option<Uuid>,
    stake: SparStake,
) -> PetSpar {
    let bout = posted(db, room_id, challenger_id, defender_id, stake).await;
    let client = db.get().await.expect("db client");
    PetSpar::roll(
        &client,
        bout.id,
        PetSparRoll {
            winner_id,
            replay: &json!({"beats": []}),
            settles_at: bout.settles_at,
        },
    )
    .await
    .expect("roll spar")
}

#[tokio::test]
async fn record_counts_wins_losses_and_draws_from_both_corners() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-record-a").await;
    let b = create_test_user(&test_db.db, "spar-record-b").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");

    spar(
        &test_db.db,
        room.id,
        a.id,
        b.id,
        Some(a.id),
        SparStake::Claim,
    )
    .await;
    spar(
        &test_db.db,
        room.id,
        b.id,
        a.id,
        Some(a.id),
        SparStake::Title,
    )
    .await;
    spar(&test_db.db, room.id, b.id, a.id, None, SparStake::Friendly).await;

    assert_eq!(
        PetSpar::record_for_user(&client, a.id, all_shown())
            .await
            .unwrap(),
        SparRecord {
            wins: 2,
            losses: 0,
            draws: 1
        }
    );
    assert_eq!(
        PetSpar::record_for_user(&client, b.id, all_shown())
            .await
            .unwrap(),
        SparRecord {
            wins: 0,
            losses: 2,
            draws: 1
        }
    );
    assert_eq!(PetSpar::recent(&client, 10).await.unwrap().len(), 3);
}

/// The winner is stored at the bell, before the card has played a beat: the
/// record says nothing of it until the card has shown it.
#[tokio::test]
async fn a_bout_is_not_on_the_record_until_its_card_has_shown_the_result() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-shown-a").await;
    let b = create_test_user(&test_db.db, "spar-shown-b").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let bout = spar(
        &test_db.db,
        room.id,
        a.id,
        b.id,
        Some(a.id),
        SparStake::Friendly,
    )
    .await;

    let still_playing = bout.settles_at - chrono::Duration::seconds(1);
    assert_eq!(
        PetSpar::record_for_user(&client, a.id, still_playing)
            .await
            .unwrap(),
        SparRecord {
            wins: 0,
            losses: 0,
            draws: 0
        }
    );
    assert_eq!(
        PetSpar::record_for_user(&client, a.id, bout.settles_at)
            .await
            .unwrap(),
        SparRecord {
            wins: 1,
            losses: 0,
            draws: 0
        }
    );
}

/// The card is a chat line its challenger wrote and may delete. The bout
/// stays: the loss is still on the record and the pet still rests.
#[tokio::test]
async fn deleting_a_bouts_card_keeps_the_bout_its_record_and_the_challengers_rest() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-card-a").await;
    let b = create_test_user(&test_db.db, "spar-card-b").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let bout = spar(
        &test_db.db,
        room.id,
        a.id,
        b.id,
        Some(b.id),
        SparStake::Friendly,
    )
    .await;
    let card = bout.message_id.expect("a posted bout has its card");

    let deleted = ChatMessage::delete_by_author(&client, card, a.id)
        .await
        .expect("delete the card");
    assert_eq!(deleted, 1);

    assert_eq!(
        PetSpar::recent(&client, 10).await.unwrap(),
        vec![PetSpar {
            message_id: None,
            ..bout.clone()
        }]
    );
    assert_eq!(
        PetSpar::last_started_by(&client, a.id).await.unwrap(),
        Some(bout.created)
    );
    assert_eq!(
        PetSpar::record_for_user(&client, a.id, all_shown())
            .await
            .unwrap(),
        SparRecord {
            wins: 0,
            losses: 1,
            draws: 0
        }
    );
}

#[tokio::test]
async fn a_pet_rests_from_the_last_spar_its_owner_started_not_one_it_was_challenged_to() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-rest-a").await;
    let b = create_test_user(&test_db.db, "spar-rest-b").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");

    assert_eq!(PetSpar::last_started_by(&client, a.id).await.unwrap(), None);

    let first = spar(&test_db.db, room.id, a.id, b.id, None, SparStake::Friendly).await;
    assert_eq!(
        PetSpar::last_started_by(&client, a.id).await.unwrap(),
        Some(first.created)
    );
    assert_eq!(PetSpar::last_started_by(&client, b.id).await.unwrap(), None);

    let second = spar(&test_db.db, room.id, b.id, a.id, None, SparStake::Friendly).await;
    assert_eq!(
        PetSpar::last_started_by(&client, a.id).await.unwrap(),
        Some(first.created)
    );
    assert_eq!(
        PetSpar::latest(&client).await.unwrap(),
        Some(second),
        "one bout at a time, whoever started it"
    );
}

#[tokio::test]
async fn a_corner_pick_is_final_and_only_for_onlookers_during_the_weigh_in() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-corner-a").await;
    let b = create_test_user(&test_db.db, "spar-corner-b").await;
    let fan = create_test_user(&test_db.db, "spar-corner-fan").await;
    let late = create_test_user(&test_db.db, "spar-corner-late").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let bout = posted(&test_db.db, room.id, a.id, b.id, SparStake::Claim).await;

    assert_eq!(
        PetSpar::pick_corner(
            &client,
            bout.id,
            fan.id,
            SparCorner::Defender,
            WEIGH_IN_SECS,
            STAKE
        )
        .await
        .unwrap(),
        CornerOutcome::Picked
    );
    assert_eq!(
        PetSpar::pick_corner(
            &client,
            bout.id,
            fan.id,
            SparCorner::Challenger,
            WEIGH_IN_SECS,
            STAKE
        )
        .await
        .unwrap(),
        CornerOutcome::AlreadyPicked(SparCorner::Defender)
    );
    assert_eq!(
        PetSpar::pick_corner(
            &client,
            bout.id,
            a.id,
            SparCorner::Challenger,
            WEIGH_IN_SECS,
            STAKE
        )
        .await
        .unwrap(),
        CornerOutcome::OwnSpar
    );
    // A weigh-in of no length is one that is already over.
    assert_eq!(
        PetSpar::pick_corner(&client, bout.id, late.id, SparCorner::Challenger, 0, STAKE)
            .await
            .unwrap(),
        CornerOutcome::Closed
    );
    assert_eq!(
        PetSpar::pick_corner(
            &client,
            Uuid::now_v7(),
            fan.id,
            SparCorner::Challenger,
            WEIGH_IN_SECS,
            STAKE
        )
        .await
        .unwrap(),
        CornerOutcome::NotFound
    );

    let corners = PetSpar::corners(&client, &[bout.id]).await.unwrap();
    assert_eq!(corners.len(), 1);
    assert_eq!(corners[0].user_id, fan.id);
    assert_eq!(corners[0].username, fan.username);
    assert_eq!(corners[0].corner, SparCorner::Defender);
}

/// A bout is posted with no result and rolled once, at its bell. The roll
/// closes the corners, whatever the clock says, so the corners it read are
/// the ones that stand.
#[tokio::test]
async fn a_bout_has_no_result_until_its_one_roll_which_closes_the_corners() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-roll-a").await;
    let b = create_test_user(&test_db.db, "spar-roll-b").await;
    let late = create_test_user(&test_db.db, "spar-roll-late").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let bout = posted(&test_db.db, room.id, a.id, b.id, SparStake::Friendly).await;

    assert_eq!((bout.winner_id, bout.rolled), (None, false));
    assert_eq!(
        PetSpar::record_for_user(&client, a.id, all_shown())
            .await
            .unwrap(),
        SparRecord {
            wins: 0,
            losses: 0,
            draws: 0
        },
        "a bout not rolled is no draw"
    );

    // It settles sooner than the latest it could have.
    let settles_at = bout.settles_at - chrono::Duration::seconds(9);
    let tx = client.transaction().await.expect("transaction");
    assert_eq!(
        PetSpar::lock_unrolled(&tx, bout.id).await.unwrap(),
        Some(bout.clone())
    );
    let stored = PetSpar::roll(
        &tx,
        bout.id,
        PetSparRoll {
            winner_id: Some(b.id),
            replay: &json!({"beats": []}),
            settles_at,
        },
    )
    .await
    .unwrap();
    tx.commit().await.expect("commit");
    assert_eq!(
        stored,
        PetSpar {
            winner_id: Some(b.id),
            replay: json!({"beats": []}),
            rolled: true,
            settles_at,
            ..bout.clone()
        }
    );

    assert_eq!(
        PetSpar::lock_unrolled(&client, bout.id).await.unwrap(),
        None
    );
    assert_eq!(
        PetSpar::pick_corner(
            &client,
            bout.id,
            late.id,
            SparCorner::Challenger,
            WEIGH_IN_SECS,
            STAKE
        )
        .await
        .unwrap(),
        CornerOutcome::Closed
    );
    assert_eq!(
        PetSpar::record_for_user(&client, a.id, settles_at)
            .await
            .unwrap(),
        SparRecord {
            wins: 0,
            losses: 1,
            draws: 0
        }
    );
}

#[tokio::test]
async fn the_rug_stands_as_it_did_until_the_bout_that_moved_it_has_been_shown() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-rug-a").await;
    let b = create_test_user(&test_db.db, "spar-rug-b").await;
    let start = Utc::now();
    let shown = |bout: i64| start + chrono::Duration::minutes(bout);
    let standing = |rug: &PetRug, at| {
        rug.standing_at(at)
            .map(|standing| (standing.holder_id, standing.defenses))
    };

    assert_eq!(PetRug::find(&**client).await.unwrap(), None);

    // Free until the bout that takes it has played out.
    PetRug::crown(&client, a.id, shown(1)).await.unwrap();
    let rug = PetRug::find(&**client).await.unwrap().expect("rug");
    assert_eq!(standing(&rug, start), None);
    assert_eq!(standing(&rug, shown(1)), Some((a.id, 0)));

    PetRug::defended(&client, a.id, shown(2)).await.unwrap();
    PetRug::defended(&client, a.id, shown(3)).await.unwrap();
    // A defense by somebody who does not hold it counts for nobody.
    PetRug::defended(&client, b.id, shown(4)).await.unwrap();
    let rug = PetRug::find(&**client).await.unwrap().expect("rug");
    assert_eq!(standing(&rug, shown(2)), Some((a.id, 1)));
    assert_eq!(standing(&rug, shown(3)), Some((a.id, 2)));

    // It changes hands when the card says so, and the count starts over.
    PetRug::crown(&client, b.id, shown(5)).await.unwrap();
    let rug = PetRug::find(&**client).await.unwrap().expect("rug");
    assert_eq!(standing(&rug, shown(4)), Some((a.id, 2)));
    assert_eq!(standing(&rug, shown(5)), Some((b.id, 0)));
}

/// Stakes are found by a read of their own, never through the recent
/// cards: the bout that has waited longest is the next to pay, and one not
/// rolled has nothing to pay yet.
#[tokio::test]
async fn the_oldest_bout_rolled_and_not_paid_is_the_next_to_settle() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let a = create_test_user(&test_db.db, "spar-unpaid-a").await;
    let b = create_test_user(&test_db.db, "spar-unpaid-b").await;
    let room = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    let rolled = |winner_id| {
        spar(
            &test_db.db,
            room.id,
            a.id,
            b.id,
            winner_id,
            SparStake::Friendly,
        )
    };
    let unpaid = || async {
        PetSpar::oldest_unpaid(&client)
            .await
            .expect("oldest unpaid")
            .map(|bout| bout.id)
    };
    assert_eq!(unpaid().await, None);

    let first = rolled(Some(a.id)).await;
    let second = rolled(None).await;
    let waiting = posted(&test_db.db, room.id, a.id, b.id, SparStake::Friendly).await;
    assert_eq!(unpaid().await, Some(first.id));

    PetSpar::mark_paid(&client, first.id).await.expect("paid");
    assert_eq!(unpaid().await, Some(second.id));

    PetSpar::mark_paid(&client, second.id).await.expect("paid");
    assert_eq!(unpaid().await, None, "{} is not rolled", waiting.id);
}
