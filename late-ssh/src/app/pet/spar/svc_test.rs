use chrono::{DateTime, TimeZone, Utc};
use late_core::models::chat_room::ChatRoom;
use late_core::models::chat_room_member::ChatRoomMember;
use late_core::models::chips::{CHIP_FLOOR, ChipMove, UserChips};
use late_core::models::pet::{Form, PetCompanion, PetSpecies};
use late_core::models::pet_spar::{CornerOutcome, PetRug, PetSpar, SparCorner, SparStake};
use late_core::models::user::User;
use late_core::test_utils::{TestDb, create_test_user};
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

use super::{
    Paid, Rung, SparCard, SparRefusal, SparService, SparStartOutcome, SparTarget, Staked,
    rug_defenses,
};
use crate::app::activity::event::ActivityEvent;
use crate::app::chat::notifications::svc::NotificationService;
use crate::app::chat::svc::ChatService;
use crate::app::pet::spar::state::{
    BOUT_SECS, Bout, Crowd, DEFENSE_CHIPS, Fighter, LONGEST_BOUT_SECS, Opening, REST_SECS,
    STAKE_CHIPS, SparReplay, WEIGH_IN_SECS, simulate,
};
use crate::app::pet::state::Growth;
use crate::app::pet::svc::{PetCommand, PetService};
use crate::pg_listener::{PgListener, Signal};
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

/// `owner`'s pet row, out.
async fn pet_row(test_db: &TestDb, owner: &User) -> PetCompanion {
    let client = test_db.db.get().await.expect("db client");
    PetCompanion::find_out(&**client, owner.id)
        .await
        .expect("read pet")
        .expect("a pet that is out")
}

/// `owner`'s pet as the service will send it into a bout: what decides one
/// is read off the row, the rest is not looked at.
async fn fighter(test_db: &TestDb, owner: &User) -> Fighter {
    let pet = pet_row(test_db, owner).await;
    Fighter {
        user_id: owner.id,
        username: owner.username.clone(),
        name: String::new(),
        species: pet.species(),
        form: Form::Baby,
        treat: None,
        bond_days: pet.bond_days,
        restless: Growth::from_row(&pet).unplayed_days().is_some(),
    }
}

/// A seed whose bout between these two, from `opening` with nobody backing
/// either, `winner` wins.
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
            simulate(*seed, a.clone(), d.clone(), opening, Crowd::default())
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

/// The defenses `owner`'s sheet and profile show at `at`, while their pet
/// holds the rug.
async fn rug_defenses_of(test_db: &TestDb, owner: &User, at: DateTime<Utc>) -> Option<i32> {
    let client = test_db.db.get().await.expect("db client");
    let pet = PetCompanion::ensure(&client, owner.id).await.expect("pet");
    rug_defenses(&**client, &pet, at)
        .await
        .expect("read rug defenses")
}

/// Ring `card`'s bell: the bout as the house's cards play it from then,
/// and when its card shows how it ended.
async fn rung(svc: &SparService, card: &SparCard) -> (SparReplay, DateTime<Utc>) {
    assert_eq!(svc.ring(card.id).await.expect("ring"), Rung::Rolled);
    svc.refresh_cards().await.expect("read the cards");
    let cards = svc.subscribe_cards().borrow().clone();
    match &cards.get(&card.message_id).expect("the bout's card").bout {
        Bout::Rolled(replay) => {
            let shown = card.created + chrono::Duration::seconds(replay.settles_after());
            (replay.clone(), shown)
        }
        Bout::Billed(_) => panic!("not rolled at its bell"),
    }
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
    // Posted and not rolled: nothing has moved, and nothing will before
    // the bell.
    assert!(matches!(card.bout, Bout::Billed(_)));
    assert_eq!(rug(&test_db, turn(1)).await, None);
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(rug(&test_db, shown - second).await, None);
    assert_eq!(rug(&test_db, shown).await, Some((ada.id, 0)));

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
    let (replay, shown) = rung(&svc, &card).await;
    assert_eq!(
        (
            card.stake,
            card.bout.fighter(SparCorner::Defender).user_id,
            card.holder_id,
            card.holder_defenses,
            replay.opening
        ),
        (SparStake::Title, ada.id, Some(ada.id), 0, -1)
    );
    assert_eq!(rug(&test_db, shown - second).await, Some((ada.id, 0)));
    assert_eq!(rug(&test_db, shown).await, Some((ada.id, 1)));
    // Its owner's sheet and profile count them with the card, and nobody
    // else's shows a rug.
    assert_eq!(
        rug_defenses_of(&test_db, &ada, shown - second).await,
        Some(0)
    );
    assert_eq!(rug_defenses_of(&test_db, &ada, shown).await, Some(1));
    assert_eq!(rug_defenses_of(&test_db, &bo, shown).await, None);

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
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(rug(&test_db, shown - second).await, Some((ada.id, 1)));
    assert_eq!(rug(&test_db, shown).await, Some((cy.id, 0)));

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
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(rug(&test_db, shown).await, Some((cy.id, 0)));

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
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(rug(&test_db, shown).await, Some((bo.id, 0)));
}

/// A pet that beats the rug's holder takes the rug, whoever started the
/// bout: a holder who challenges another pet stands in the defender's
/// corner of a bout for the rug, and rests as the one who started it.
#[tokio::test]
async fn a_pet_that_beats_the_rugs_holder_takes_the_rug_whoever_started_the_bout() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "own-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "own-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let user = |name: &str| SparTarget::User(name.to_string());

    let seed = seed_won_by(&test_db, &ada, &bo, Opening::Center, SparCorner::Challenger).await;
    let card = started(
        svc.start_spar(ada.id, &ada.username, user(&bo.username), turn(0), seed)
            .await
            .expect("spar"),
    );
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(rug(&test_db, shown).await, Some((ada.id, 0)));

    // The holder challenges bo: the rug is on the line, and bo wins it.
    let seed = seed_won_by(
        &test_db,
        &bo,
        &ada,
        Opening::HoldersRug,
        SparCorner::Challenger,
    )
    .await;
    let card = started(
        svc.start_spar(ada.id, &ada.username, user(&bo.username), rested(1), seed)
            .await
            .expect("spar"),
    );
    let (replay, shown) = rung(&svc, &card).await;
    assert_eq!(
        (
            card.stake,
            card.bout.fighter(SparCorner::Challenger).user_id,
            card.bout.fighter(SparCorner::Defender).user_id,
            card.holder_id,
            replay.opening
        ),
        (SparStake::Title, bo.id, ada.id, Some(ada.id), -1)
    );
    assert_eq!(rug(&test_db, shown).await, Some((bo.id, 0)));

    // ada started it, so ada's pet is the one that rests.
    let next = rested(1) + chrono::Duration::seconds(BOUT_SECS + 1);
    let outcome = svc
        .start_spar(ada.id, &ada.username, user(&bo.username), next, 1)
        .await
        .expect("spar");
    assert_eq!(
        refused(outcome),
        SparRefusal::Resting(REST_SECS - (BOUT_SECS + 1))
    );
    let card = started(
        svc.start_spar(bo.id, &bo.username, user(&ada.username), next, 1)
            .await
            .expect("spar"),
    );
    assert_eq!(
        (
            card.stake,
            card.bout.fighter(SparCorner::Defender).user_id,
            card.holder_id
        ),
        (SparStake::Title, bo.id, Some(bo.id))
    );
}

/// Everybody in a test's lounge, so their pets may be sent to the rug.
async fn in_the_lounge(test_db: &TestDb, members: &[&User]) {
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    for member in members {
        ChatRoomMember::join(&client, lounge.id, member.id)
            .await
            .expect("join the lounge");
    }
}

/// The bout is rolled at its bell with the corners as they stand then:
/// every backer counts for their pet, and nobody joins a corner after.
#[tokio::test]
async fn a_bell_rolls_the_bout_once_with_the_corners_as_they_stand() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "bell-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "bell-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let mut fans = Vec::new();
    for name in ["bell-fan-1", "bell-fan-2", "bell-fan-3", "bell-late"] {
        fans.push(create_test_user(&test_db.db, name).await);
    }

    // Posted now, so the house's clock has its weigh-in open. A seed as
    // wide as they come: the bell reads it back off the stored bill.
    let seed = u64::MAX - 7;
    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            Utc::now(),
            seed,
        )
        .await
        .expect("spar"),
    );
    for (fan, corner) in [
        (&fans[0], SparCorner::Challenger),
        (&fans[1], SparCorner::Challenger),
        (&fans[2], SparCorner::Defender),
    ] {
        assert_eq!(
            svc.pick_corner(card.id, fan.id, corner)
                .await
                .expect("pick"),
            Staked::Outcome(CornerOutcome::Picked)
        );
    }

    let (replay, _) = rung(&svc, &card).await;
    assert_eq!(replay.crowd, Crowd::of(2, 1));
    assert_eq!(
        replay,
        simulate(
            seed,
            replay.challenger.clone(),
            replay.defender.clone(),
            Opening::Center,
            Crowd::of(2, 1)
        ),
        "the bout its seed gives before that crowd"
    );

    // The weigh-in's seconds have not run out, and the corners are closed.
    assert_eq!(
        svc.pick_corner(card.id, fans[3].id, SparCorner::Defender)
            .await
            .expect("pick"),
        Staked::Outcome(CornerOutcome::Closed)
    );
    // A second bell, from another replica say, finds it rolled.
    assert_eq!(svc.ring(card.id).await.expect("ring"), Rung::Already);

    // Every session's card is the rolled bout.
    svc.refresh_cards().await.expect("refresh");
    let cards = svc.subscribe_cards().borrow().clone();
    let shown = cards.get(&card.message_id).expect("the card");
    assert_eq!(shown.bout, Bout::Rolled(replay));
    assert_eq!(
        (
            shown.corner_names(SparCorner::Challenger),
            shown.corner_names(SparCorner::Defender)
        ),
        (vec!["bell-fan-1", "bell-fan-2"], vec!["bell-fan-3"])
    );
}

/// A pet nobody played with fights its bout restless, and the spar its
/// owner started is the play that settles it after.
#[tokio::test]
async fn a_restless_pet_fights_restless_and_its_own_spar_settles_it() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let pets = PetService::new(
        test_db.db.clone(),
        broadcast::channel::<ActivityEvent>(16).0,
    );
    let ada = hatched(&test_db, "late-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "late-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;

    // Three more days together for ada, none of them with a play.
    let at = noon() + chrono::Duration::days(1);
    for n in -1..=1 {
        let day = (noon() + chrono::Duration::days(n)).date_naive();
        pets.act(ada.id, PetCommand::CountDay, day)
            .await
            .expect("count a day");
    }
    assert_eq!(
        Growth::from_row(&pet_row(&test_db, &ada).await).unplayed_days(),
        Some(3)
    );

    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            at,
            1,
        )
        .await
        .expect("spar"),
    );
    let Bout::Billed(bill) = &card.bout else {
        panic!("a new card is billed");
    };
    assert_eq!(
        (bill.challenger.restless, bill.defender.restless),
        (true, false),
        "ada's pet fights restless, bo's played with at its hatch does not"
    );
    assert_eq!(
        Growth::from_row(&pet_row(&test_db, &ada).await).unplayed_days(),
        None,
        "the spar was the play that settles it"
    );
}

/// A spar that reaches the row before the day's first key is counted
/// fights on the count that day will have: a pet on its third day together
/// with no play is restless whichever of the two commands lands first.
#[tokio::test]
async fn a_spar_ahead_of_the_days_count_still_fights_restless() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let pets = PetService::new(
        test_db.db.clone(),
        broadcast::channel::<ActivityEvent>(16).0,
    );
    let ada = hatched(&test_db, "late-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "late-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;

    // Two days together counted for ada with no play, and a third begun:
    // its first key is not counted yet when the spar lands.
    let at = noon() + chrono::Duration::days(1);
    for n in -1..=0 {
        let day = (noon() + chrono::Duration::days(n)).date_naive();
        pets.act(ada.id, PetCommand::CountDay, day)
            .await
            .expect("count a day");
    }
    assert_eq!(
        Growth::from_row(&pet_row(&test_db, &ada).await).unplayed_days(),
        None,
        "two days counted: the row alone is not restless yet"
    );

    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            at,
            1,
        )
        .await
        .expect("spar"),
    );
    let Bout::Billed(bill) = &card.bout else {
        panic!("a new card is billed");
    };
    assert_eq!(
        (bill.challenger.restless, bill.defender.restless),
        (true, false),
        "today is ada's third day with no play, counted or not"
    );
}

/// A replica gone mid weigh-in rings no bell. The next spar rolls the bout
/// left waiting before it reads the rug that bout moved.
#[tokio::test]
async fn a_bout_whose_bell_nobody_rang_is_rolled_before_the_next_one_starts() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "late-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "late-bo", PetSpecies::Dog).await;
    let cy = hatched(&test_db, "late-cy", PetSpecies::Bird).await;
    in_the_lounge(&test_db, &[&ada, &bo, &cy]).await;

    let seed = seed_won_by(&test_db, &ada, &bo, Opening::Center, SparCorner::Challenger).await;
    let first = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            turn(0),
            seed,
        )
        .await
        .expect("spar"),
    );

    // Nobody rang it. A bare /spar finds the rug that bout gave ada.
    let card = started(
        svc.start_spar(cy.id, &cy.username, SparTarget::RugHolder, turn(1), 1)
            .await
            .expect("spar"),
    );
    assert_eq!(
        (
            card.stake,
            card.bout.fighter(SparCorner::Defender).user_id,
            card.holder_id
        ),
        (SparStake::Title, ada.id, Some(ada.id))
    );
    assert_eq!(svc.ring(first.id).await.expect("ring"), Rung::Already);
    let client = test_db.db.get().await.expect("db client");
    let record = PetSpar::record_for_user(&client, ada.id, turn(1))
        .await
        .expect("record");
    assert_eq!((record.wins, record.losses, record.draws), (1, 0, 0));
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

/// The chips `user` holds.
async fn chips(test_db: &TestDb, user: &User) -> i64 {
    let client = test_db.db.get().await.expect("db client");
    UserChips::ensure(&client, user.id)
        .await
        .expect("chips")
        .balance
}

/// A pick of a side is a stake: taken with the pick or not at all, paid
/// back double to a pick of the winner once the card has shown the result,
/// and paid once.
#[tokio::test]
async fn a_pick_is_a_stake_paid_double_for_the_winner_once_the_card_has_played() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "stake-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "stake-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let right = create_test_user(&test_db.db, "stake-right").await;
    let wrong = create_test_user(&test_db.db, "stake-wrong").await;
    let broke = create_test_user(&test_db.db, "stake-broke").await;
    assert_eq!(chips(&test_db, &broke).await, STAKE_CHIPS);
    {
        let client = test_db.db.get().await.expect("db client");
        UserChips::apply(
            &**client,
            broke.id,
            ChipMove::ShopPurchase,
            1,
            "a test's sku",
        )
        .await
        .expect("spend")
        .expect("a chip to spend");
    }

    // A bout ada wins with one backer in each corner.
    let (a, d) = (fighter(&test_db, &ada).await, fighter(&test_db, &bo).await);
    let seed = (1..10_000)
        .find(|seed| {
            simulate(
                *seed,
                a.clone(),
                d.clone(),
                Opening::Center,
                Crowd::of(1, 1),
            )
            .finish
            .winner()
                == Some(SparCorner::Challenger)
        })
        .expect("a seed the challenger wins");
    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            Utc::now(),
            seed,
        )
        .await
        .expect("spar"),
    );

    for (fan, corner) in [
        (&right, SparCorner::Challenger),
        (&wrong, SparCorner::Defender),
    ] {
        assert_eq!(
            svc.pick_corner(card.id, fan.id, corner)
                .await
                .expect("pick"),
            Staked::Outcome(CornerOutcome::Picked)
        );
        assert_eq!(chips(&test_db, fan).await, 0, "the stake is taken");
    }
    // Short of the stake: no pick, and nothing taken.
    assert_eq!(
        svc.pick_corner(card.id, broke.id, SparCorner::Challenger)
            .await
            .expect("pick"),
        Staked::Broke
    );
    assert_eq!(chips(&test_db, &broke).await, STAKE_CHIPS - 1);

    let (replay, shown) = rung(&svc, &card).await;
    assert_eq!(
        replay.crowd,
        Crowd::of(1, 1),
        "the broke viewer backs nobody"
    );
    assert_eq!(replay.finish.winner(), Some(SparCorner::Challenger));

    // Nothing is paid while the card still plays: a balance says no result
    // before the card does.
    let second = chrono::Duration::seconds(1);
    assert_eq!(
        svc.pay(card.id, shown - second).await.expect("pay"),
        Paid::Already
    );
    assert_eq!(chips(&test_db, &right).await, 0);

    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Settled);
    assert_eq!(chips(&test_db, &right).await, STAKE_CHIPS * 2);
    assert_eq!(
        chips(&test_db, &wrong).await,
        CHIP_FLOOR,
        "a lost stake is gone, and its owner is back on the floor"
    );

    // A second payout, from another replica say, pays nothing more.
    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Already);
    assert_eq!(chips(&test_db, &right).await, STAKE_CHIPS * 2);
}

/// A shot at the holder's rug is a stake on the challenger's own pet:
/// taken with the bout or not at all, paid double when it takes the rug,
/// and otherwise gone with the holder paid a cut for the defense. A bout
/// the holder starts, and one for no rug, costs nobody anything.
#[tokio::test]
async fn a_shot_at_the_rug_is_a_stake_paid_double_or_lost_with_a_cut_to_the_holder() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "shot-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "shot-bo", PetSpecies::Dog).await;
    let cy = hatched(&test_db, "shot-cy", PetSpecies::Bird).await;
    in_the_lounge(&test_db, &[&ada, &bo, &cy]).await;
    let user = |name: &str| SparTarget::User(name.to_string());

    // A free rug costs nothing to fight for: ada takes it from bo.
    let seed = seed_won_by(&test_db, &ada, &bo, Opening::Center, SparCorner::Challenger).await;
    let card = started(
        svc.start_spar(ada.id, &ada.username, user(&bo.username), turn(0), seed)
            .await
            .expect("spar"),
    );
    assert_eq!((card.stake, card.challenger_stake), (SparStake::Claim, 0));
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Settled);
    assert_eq!(chips(&test_db, &ada).await, STAKE_CHIPS);

    // bo's shot at it is taken as the bout is posted. ada sees it off: the
    // stake is gone, bo is back on the floor, and ada has her cut.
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
        (card.stake, card.challenger_stake),
        (SparStake::Title, STAKE_CHIPS)
    );
    assert_eq!(chips(&test_db, &bo).await, 0, "the stake is taken");
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Settled);
    assert_eq!(chips(&test_db, &bo).await, CHIP_FLOOR);
    assert_eq!(chips(&test_db, &ada).await, STAKE_CHIPS + DEFENSE_CHIPS);
    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Already);
    assert_eq!(chips(&test_db, &ada).await, STAKE_CHIPS + DEFENSE_CHIPS);

    // Short of the stake, bo has no shot: nothing is posted or taken.
    let outcome = svc
        .start_spar(bo.id, &bo.username, SparTarget::RugHolder, rested(2), 1)
        .await
        .expect("spar");
    assert_eq!(refused(outcome), SparRefusal::Broke);
    assert_eq!(chips(&test_db, &bo).await, CHIP_FLOOR);

    // cy takes the rug, and twice the stake.
    let seed = seed_won_by(
        &test_db,
        &cy,
        &ada,
        Opening::HoldersRug,
        SparCorner::Challenger,
    )
    .await;
    let card = started(
        svc.start_spar(cy.id, &cy.username, user(&ada.username), rested(2), seed)
            .await
            .expect("spar"),
    );
    assert_eq!(chips(&test_db, &cy).await, 0, "the stake is taken");
    let (_, shown) = rung(&svc, &card).await;
    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Settled);
    assert_eq!(chips(&test_db, &cy).await, STAKE_CHIPS * 2);
    assert_eq!(chips(&test_db, &ada).await, STAKE_CHIPS + DEFENSE_CHIPS);
    assert_eq!(rug(&test_db, shown).await, Some((cy.id, 0)));

    // Rested, the holder puts the rug up for nothing, and bo, short of a
    // stake, can still be met for it.
    let later = rested(2) + chrono::Duration::seconds(REST_SECS);
    let card = started(
        svc.start_spar(cy.id, &cy.username, user(&bo.username), later, 1)
            .await
            .expect("spar"),
    );
    assert_eq!((card.stake, card.challenger_stake), (SparStake::Title, 0));
    assert_eq!(chips(&test_db, &cy).await, STAKE_CHIPS * 2);
    assert_eq!(chips(&test_db, &bo).await, CHIP_FLOOR);
}

/// A replica of the build before the challenger's stake marks a bout
/// `paid` knowing nothing of it: the bout still waits, and the stake is
/// paid by a replica that knows, the picks not paid again.
#[tokio::test]
async fn a_bout_an_older_replica_marked_paid_still_pays_its_challengers_stake() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "older-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "older-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let fan = create_test_user(&test_db.db, "older-fan").await;
    let seed = seed_won_by(&test_db, &ada, &bo, Opening::Center, SparCorner::Challenger).await;
    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            Utc::now() - chrono::Duration::seconds(REST_SECS + BOUT_SECS),
            seed,
        )
        .await
        .expect("spar"),
    );
    rung(&svc, &card).await;

    // bo's shot at ada's rug, which bo wins with a backer beside it.
    let (a, d) = (fighter(&test_db, &bo).await, fighter(&test_db, &ada).await);
    let seed = (1..10_000)
        .find(|seed| {
            simulate(
                *seed,
                a.clone(),
                d.clone(),
                Opening::HoldersRug,
                Crowd::of(1, 0),
            )
            .finish
            .winner()
                == Some(SparCorner::Challenger)
        })
        .expect("a seed the challenger wins");
    let card = started(
        svc.start_spar(bo.id, &bo.username, SparTarget::RugHolder, Utc::now(), seed)
            .await
            .expect("spar"),
    );
    assert_eq!(
        svc.pick_corner(card.id, fan.id, SparCorner::Challenger)
            .await
            .expect("pick"),
        Staked::Outcome(CornerOutcome::Picked)
    );
    let (_, shown) = rung(&svc, &card).await;
    {
        // What that build's payout leaves behind: the pick paid, `paid` set.
        let client = test_db.db.get().await.expect("db client");
        UserChips::apply(
            &**client,
            fan.id,
            ChipMove::PetSparPayout,
            STAKE_CHIPS * 2,
            &card.id.to_string(),
        )
        .await
        .expect("pay the pick");
        client
            .execute(
                "UPDATE pet_spars SET paid = TRUE WHERE id = $1",
                &[&card.id],
            )
            .await
            .expect("mark paid");
    }

    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Settled);
    assert_eq!(chips(&test_db, &bo).await, STAKE_CHIPS * 2);
    assert_eq!(
        chips(&test_db, &fan).await,
        STAKE_CHIPS * 2,
        "the pick is not paid again"
    );
    assert_eq!(svc.pay(card.id, shown).await.expect("pay"), Paid::Already);
}

/// Nobody settles a bout by hand: the worker every replica runs rings the
/// bell and then pays the stakes, as each falls due.
#[tokio::test]
async fn a_replicas_worker_settles_the_stakes_once_the_card_has_played() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "paid-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "paid-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let (signals_tx, signals) = mpsc::unbounded_channel();
    let _worker = svc.start_notify_worker(signals);

    // Posted long enough ago that its card has played out.
    let posted = Utc::now() - chrono::Duration::seconds(LONGEST_BOUT_SECS + 1);
    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            posted,
            7,
        )
        .await
        .expect("spar"),
    );
    signals_tx.send(Signal::Resync).expect("a running worker");

    let db = test_db.db.clone();
    crate::test_helpers::wait_until(
        || {
            let db = db.clone();
            async move {
                let client = db.get().await.expect("db client");
                PetSpar::recent(&client, 1)
                    .await
                    .expect("read the bout")
                    .iter()
                    .any(|row| row.id == card.id && row.rolled && row.paid)
            }
        },
        "the bout is rolled and its stakes settled",
    )
    .await;
}

/// Wait for `cards` to hold `card` rolled.
async fn shown_rolled(cards: &mut tokio::sync::watch::Receiver<super::SparCards>, card: &SparCard) {
    let rolled = |cards: &super::SparCards| {
        cards
            .get(&card.message_id)
            .is_some_and(|shown| matches!(shown.bout, Bout::Rolled(_)))
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), cards.wait_for(rolled))
        .await
        .expect("the card plays its rolled bout")
        .expect("the service holds its cards");
}

/// Nobody presses anything at the bell: the worker every replica runs
/// rings it when the weigh-in runs out.
#[tokio::test]
async fn a_replicas_worker_rings_the_bell_when_the_weigh_in_runs_out() {
    let test_db = new_test_db().await;
    let svc = spar_service(&test_db);
    let ada = hatched(&test_db, "ring-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "ring-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let (signals_tx, signals) = mpsc::unbounded_channel();
    let _worker = svc.start_notify_worker(signals);
    let mut cards = svc.subscribe_cards();

    // Posted with a second of its weigh-in left.
    let posted = Utc::now() - chrono::Duration::seconds(WEIGH_IN_SECS - 1);
    let card = started(
        svc.start_spar(
            ada.id,
            &ada.username,
            SparTarget::User(bo.username.clone()),
            posted,
            7,
        )
        .await
        .expect("spar"),
    );
    assert!(matches!(card.bout, Bout::Billed(_)));
    // The post's notify, as the listener hands it to the worker.
    signals_tx.send(Signal::Resync).expect("a running worker");

    shown_rolled(&mut cards, &card).await;
    assert_eq!(svc.ring(card.id).await.expect("ring"), Rung::Already);
}

/// The roll is an update of the bout's row, and it tells every replica: one
/// that did not ring the bell plays the rolled bout too.
#[tokio::test]
async fn a_roll_reaches_a_replica_that_did_not_ring_the_bell() {
    let test_db = new_test_db().await;
    let ringer = spar_service(&test_db);
    let other_replica = spar_service(&test_db);
    let ada = hatched(&test_db, "tell-ada", PetSpecies::Cat).await;
    let bo = hatched(&test_db, "tell-bo", PetSpecies::Dog).await;
    in_the_lounge(&test_db, &[&ada, &bo]).await;
    let mut pg_listener = PgListener::new();
    let _worker = other_replica.start_notify_worker(pg_listener.subscribe(SparService::CHANNELS));
    let _listener = pg_listener.start(test_db.db.config().clone());
    let mut cards = other_replica.subscribe_cards();

    // Posted now: the other replica's own bell is a whole weigh-in away.
    let card = started(
        ringer
            .start_spar(
                ada.id,
                &ada.username,
                SparTarget::User(bo.username.clone()),
                Utc::now(),
                7,
            )
            .await
            .expect("spar"),
    );
    rung(&ringer, &card).await;

    shown_rolled(&mut cards, &card).await;
}
