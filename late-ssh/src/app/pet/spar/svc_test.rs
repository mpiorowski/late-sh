use chrono::{DateTime, TimeZone, Utc};
use late_core::models::chat_room::ChatRoom;
use late_core::models::chat_room_member::ChatRoomMember;
use late_core::models::pet::{Form, PetCompanion, PetSpecies};
use late_core::models::pet_spar::{PetRug, SparCorner, SparStake};
use late_core::models::user::User;
use late_core::test_utils::{TestDb, create_test_user};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::{SparCard, SparRefusal, SparService, SparStartOutcome, SparTarget};
use crate::app::activity::event::ActivityEvent;
use crate::app::chat::notifications::svc::NotificationService;
use crate::app::chat::svc::ChatService;
use crate::app::pet::spar::state::{BOUT_SECS, Fighter, Opening, REST_SECS, simulate};
use crate::app::pet::svc::{PetCommand, PetService};
use crate::test_helpers::new_test_db;

/// A service wired the way `main.rs` wires it, with the chat it posts cards
/// through.
fn spar_service(test_db: &TestDb) -> SparService {
    let chat = ChatService::new(
        test_db.db.clone(),
        NotificationService::new(test_db.db.clone()),
    );
    SparService::new(test_db.db.clone(), chat)
}

/// Noon, so a test's spars a minute apart all fall on one UTC day.
fn noon() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap()
}

/// The `n`th spar of a test: far enough after the one before that its bout
/// has played out.
fn turn(n: i64) -> DateTime<Utc> {
    noon() + chrono::Duration::seconds(n * (BOUT_SECS + 1))
}

/// The same turn once every pet that sparred before it has rested.
fn rested(n: i64) -> DateTime<Utc> {
    turn(n) + chrono::Duration::seconds(REST_SECS)
}

/// An owner whose egg hatched as `species`, the way a session hatches one:
/// two days together, then the pick.
async fn hatched(test_db: &TestDb, handle: &str, species: PetSpecies) -> User {
    let pets = PetService::new(
        test_db.db.clone(),
        broadcast::channel::<ActivityEvent>(16).0,
    );
    let user = create_test_user(&test_db.db, handle).await;
    pets.bootstrap(user.id).await.expect("bootstrap");
    let day = |n: i64| noon().date_naive() - chrono::Duration::days(3 - n);
    for n in 0..2 {
        pets.act(user.id, PetCommand::CountDay, day(n))
            .await
            .expect("count a day");
    }
    pets.act(user.id, PetCommand::Hatch(species), day(1))
        .await
        .expect("hatch");
    user
}

/// `owner`'s pet as the service will send it into a bout: what decides one
/// is read off the row, the rest is not looked at.
async fn fighter(test_db: &TestDb, owner: &User) -> Fighter {
    let client = test_db.db.get().await.expect("db client");
    let pet = PetCompanion::find_out(&**client, owner.id)
        .await
        .expect("read pet")
        .expect("a pet that is out");
    Fighter {
        user_id: owner.id,
        username: owner.username.clone(),
        name: String::new(),
        species: pet.species(),
        form: Form::Baby,
        treat: None,
        bond_days: pet.bond_days,
        style: pet.spar_style(),
    }
}

/// A seed whose bout between these two, from `opening`, `winner` wins.
async fn seed_won_by(
    test_db: &TestDb,
    challenger: &User,
    defender: &User,
    opening: Opening,
    winner: SparCorner,
) -> u64 {
    let (a, d) = (
        fighter(test_db, challenger).await,
        fighter(test_db, defender).await,
    );
    (1..10_000)
        .find(|seed| {
            simulate(*seed, a.clone(), d.clone(), opening)
                .finish
                .winner()
                == Some(winner)
        })
        .expect("a seed either pet wins")
}

/// The rug as the house has been shown it at `at`: its holder and their
/// defenses.
async fn rug(test_db: &TestDb, at: DateTime<Utc>) -> Option<(Uuid, i32)> {
    let client = test_db.db.get().await.expect("db client");
    PetRug::find(&**client)
        .await
        .expect("read rug")
        .and_then(|rug| rug.standing_at(at))
        .map(|standing| (standing.holder_id, standing.defenses))
}

/// When `card` shows how its bout ended.
fn shown(card: &SparCard) -> DateTime<Utc> {
    card.created + chrono::Duration::seconds(card.replay.settles_after())
}

fn started(outcome: SparStartOutcome) -> SparCard {
    match outcome {
        SparStartOutcome::Started { card, .. } => *card,
        SparStartOutcome::Refused(refusal) => panic!("refused: {refusal:?}"),
        SparStartOutcome::Failed => panic!("failed"),
    }
}

fn refused(outcome: SparStartOutcome) -> SparRefusal {
    match outcome {
        SparStartOutcome::Refused(refusal) => refusal,
        SparStartOutcome::Started { card, .. } => panic!("started: {:?}", card.stake),
        SparStartOutcome::Failed => panic!("failed"),
    }
}

#[tokio::test]
async fn the_rug_goes_to_the_first_winner_and_moves_only_when_its_holder_is_beaten_for_it() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let lounge = {
        let client = test_db.db.get().await.expect("db client");
        ChatRoom::ensure_lounge(&client).await.expect("lounge")
    };
    let ada = hatched(&test_db, "rug-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "rug-bo", PetSpecies::Dog).await;
    let cy = hatched(&test_db, "rug-cy", PetSpecies::Bird).await;
    {
        let client = test_db.db.get().await.expect("db client");
        for member in [&ada, &bo, &cy] {
            ChatRoomMember::join(&client, lounge.id, member.id)
                .await
                .expect("join the lounge");
        }
    }
    let user = |name: &str| SparTarget::User(name.to_string());
    let second = chrono::Duration::seconds(1);

    // Nobody holds it: a bare /spar has nobody to challenge.
    let outcome = svc
        .start_spar(ada.id, &ada.username, SparTarget::RugHolder, turn(0), 1)
        .await
        .expect("spar");
    assert_eq!(refused(outcome), SparRefusal::RugVacant);

    // The first winner takes it, once the lounge has watched them win: the
    // card is posted there wherever the /spar was typed.
    let seed = seed_won_by(&test_db, &ada, &bo, Opening::Center, SparCorner::Challenger).await;
    let card = started(
        svc.start_spar(ada.id, &ada.username, user(&bo.username), turn(0), seed)
            .await
            .expect("spar"),
    );
    assert_eq!(
        (card.stake, card.room_id, card.holder_id),
        (SparStake::Claim, lounge.id, None)
    );
    assert_eq!(rug(&test_db, shown(&card) - second).await, None);
    assert_eq!(rug(&test_db, shown(&card)).await, Some((ada.id, 0)));

    // One bout at a time, whoever asks.
    let outcome = svc
        .start_spar(
            cy.id,
            &cy.username,
            SparTarget::RugHolder,
            turn(0) + chrono::Duration::seconds(10),
            1,
        )
        .await
        .expect("spar");
    assert_eq!(refused(outcome), SparRefusal::RugBusy(BOUT_SECS - 10));

    // The holder has nobody to challenge for a rug that is theirs.
    let outcome = svc
        .start_spar(ada.id, &ada.username, SparTarget::RugHolder, turn(1), 1)
        .await
        .expect("spar");
    assert_eq!(refused(outcome), SparRefusal::YouHoldRug(0));

    // A bare /spar is a shot at the holder, who starts a step up. Seeing it
    // off is a defense, counted when the card has shown it.
    let seed = seed_won_by(
        &test_db,
        &bo,
        &ada,
        Opening::HoldersRug,
        SparCorner::Defender,
    )
    .await;
    let card = started(
        svc.start_spar(bo.id, &bo.username, SparTarget::RugHolder, turn(1), seed)
            .await
            .expect("spar"),
    );
    assert_eq!(
        (
            card.stake,
            card.defender_id,
            card.holder_id,
            card.holder_defenses,
            card.replay.opening
        ),
        (SparStake::Title, ada.id, Some(ada.id), 0, -1)
    );
    assert_eq!(
        rug(&test_db, shown(&card) - second).await,
        Some((ada.id, 0))
    );
    assert_eq!(rug(&test_db, shown(&card)).await, Some((ada.id, 1)));

    // A pet rests after a spar its owner started, whoever it would meet.
    let outcome = svc
        .start_spar(bo.id, &bo.username, user(&cy.username), turn(2), 1)
        .await
        .expect("spar");
    assert_eq!(
        refused(outcome),
        SparRefusal::Resting(REST_SECS - (BOUT_SECS + 1))
    );

    // A challenger who wins takes it, with no defenses yet.
    let seed = seed_won_by(
        &test_db,
        &cy,
        &ada,
        Opening::HoldersRug,
        SparCorner::Challenger,
    )
    .await;
    let card = started(
        svc.start_spar(cy.id, &cy.username, SparTarget::RugHolder, turn(2), seed)
            .await
            .expect("spar"),
    );
    assert_eq!((card.stake, card.holder_defenses), (SparStake::Title, 1));
    assert_eq!(
        rug(&test_db, shown(&card) - second).await,
        Some((ada.id, 1))
    );
    assert_eq!(rug(&test_db, shown(&card)).await, Some((cy.id, 0)));

    // Rested, bo spars again. A spar the holder is not challenged in moves
    // nothing, whoever wins, and its card still knows whose the rug is.
    let seed = seed_won_by(&test_db, &bo, &ada, Opening::Center, SparCorner::Challenger).await;
    let card = started(
        svc.start_spar(bo.id, &bo.username, user(&ada.username), rested(3), seed)
            .await
            .expect("spar"),
    );
    assert_eq!(
        (card.stake, card.holder_id),
        (SparStake::Friendly, Some(cy.id))
    );
    assert_eq!(rug(&test_db, shown(&card)).await, Some((cy.id, 0)));

    // A holder whose pet is put away holds nothing: the rug is free again.
    {
        let client = test_db.db.get().await.expect("db client");
        PetCompanion::set_enabled(&client, cy.id, false)
            .await
            .expect("put away");
    }
    let seed = seed_won_by(&test_db, &ada, &bo, Opening::Center, SparCorner::Defender).await;
    let card = started(
        svc.start_spar(ada.id, &ada.username, user(&bo.username), rested(4), seed)
            .await
            .expect("spar"),
    );
    assert_eq!((card.stake, card.holder_id), (SparStake::Claim, None));
    assert_eq!(rug(&test_db, shown(&card)).await, Some((bo.id, 0)));
}

/// Two owners who start a bout in the same moment get one bout between
/// them: the second start waits for the first, then finds the rug busy.
#[tokio::test]
async fn two_spars_started_at_once_are_one_bout() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let lounge = {
        let client = test_db.db.get().await.expect("db client");
        ChatRoom::ensure_lounge(&client).await.expect("lounge")
    };
    let ada = hatched(&test_db, "once-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "once-bo", PetSpecies::Dog).await;
    let cy = hatched(&test_db, "once-cy", PetSpecies::Bird).await;
    let di = hatched(&test_db, "once-di", PetSpecies::Cat).await;
    {
        let client = test_db.db.get().await.expect("db client");
        for member in [&ada, &bo, &cy, &di] {
            ChatRoomMember::join(&client, lounge.id, member.id)
                .await
                .expect("join the lounge");
        }
    }
    let user = |name: &str| SparTarget::User(name.to_string());

    let (first, second) = tokio::join!(
        svc.start_spar(ada.id, &ada.username, user(&bo.username), turn(0), 1),
        svc.start_spar(cy.id, &cy.username, user(&di.username), turn(0), 2),
    );

    let outcomes = [first.expect("spar"), second.expect("spar")];
    let started = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, SparStartOutcome::Started { .. }))
        .count();
    let busy = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, SparStartOutcome::Refused(SparRefusal::RugBusy(_))))
        .count();
    assert_eq!((started, busy), (1, 1));
}
