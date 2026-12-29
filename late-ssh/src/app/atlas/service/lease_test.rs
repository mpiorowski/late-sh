//! One session at a helm, and a fight that outlives it.

use chrono::{Duration, Utc};
use late_core::models::atlas::{AtlasWorld, AtlasWreck, AtlasWreckParams};
use uuid::Uuid;

use super::command::{CaptainAnswer, CaptainCommand, CaptainDone, CaptainEvent, CaptainRefusal};
use super::fixture::{a_nest, ended, fight, house, voyage};
use super::lease::{Checkpoint, Grip, LEASE, Reached, TakeOver};
use super::queue::Queue;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::records::spot;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::ExpeditionId;
use crate::app::atlas::voyage::model::{HelmOrder, Situation, Told};
use crate::app::atlas::world::HOME;

fn played(fight: &Fight, beats: u32) -> Fight {
    let mut fight = fight.clone();
    for _ in 0..beats {
        engine::beat(&mut fight);
    }
    fight
}

#[tokio::test]
async fn one_session_has_the_helm_until_another_takes_it() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let (first, reached) = house.reach(kira, TakeOver::IfFree, now).await;
    assert_eq!(reached, Reached::Taken { from: None });

    let later = now + Duration::seconds(5);
    let (_, reached) = house.reach(kira, TakeOver::IfFree, later).await;
    let Reached::Held(by) = reached else {
        panic!("expected the helm to be held, got {reached:?}");
    };
    assert_eq!((by.lease, by.since), (first, now));
    assert_eq!(house.captain(kira, later).await.helm, Some(by));

    let (second, reached) = house.reach(kira, TakeOver::Always, later).await;
    assert_eq!(reached, Reached::Taken { from: Some(first) });
    let kept = house.svc.keep_helm_at(kira.id, first, later).await;
    assert_eq!(kept.expect("keep"), Grip::Lost);
    let launch = HelmOrder::Launch { from: HOME };
    assert_eq!(
        house.order(kira, first, launch, later).await,
        Err(CaptainRefusal::NotAtTheHelm)
    );
    house
        .order(kira, second, launch, later)
        .await
        .expect("the one at the helm flies");

    // The one that lost it leaves, and takes nothing with it.
    house
        .svc
        .leave_helm_at(kira.id, house.under(first), None)
        .await
        .expect("leave");
    let kept = house.svc.keep_helm_at(kira.id, second, later).await;
    assert_eq!(kept.expect("keep"), Grip::Kept);
    house
        .svc
        .leave_helm_at(kira.id, house.under(second), None)
        .await
        .expect("leave");
    assert_eq!(house.captain(kira, later).await.helm, None);
}

#[tokio::test]
async fn the_helm_of_a_session_that_is_gone_is_free_once_its_time_is_up() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let first = house.helm(kira, now).await;
    let lease = Duration::from_std(LEASE).expect("a lease");
    let word = now + Duration::seconds(30);
    let kept = house.svc.keep_helm_at(kira.id, first, word).await;
    assert_eq!(kept.expect("keep"), Grip::Kept);

    let (_, early) = house.reach(kira, TakeOver::IfFree, now + lease).await;
    assert!(matches!(early, Reached::Held(_)), "{early:?}");
    let ((_, one), (_, two)) = tokio::join!(
        house.reach(kira, TakeOver::IfFree, word + lease),
        house.reach(kira, TakeOver::IfFree, word + lease)
    );
    let taken = [one, two]
        .iter()
        .filter(|reached| **reached == Reached::Taken { from: Some(first) })
        .count();
    assert_eq!(taken, 1, "{one:?} {two:?}");
}

#[tokio::test]
async fn a_fight_is_found_where_the_last_checkpoint_left_it() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let captain = house
        .into_fight(kira, lease, a_nest(), Salvage(0), now)
        .await;
    let (early, late) = (played(fight(&captain), 4), played(fight(&captain), 9));

    // Sent in order and stored the other way round.
    let (sent_first, sent_second) = (house.under(lease), house.under(lease));
    let store = async |under, fight: &Fight| {
        house
            .svc
            .checkpoint_at(kira.id, under, fight, now)
            .await
            .expect("checkpoint")
    };
    assert_eq!(store(sent_second, &late).await, Checkpoint::Stored);
    assert_eq!(store(sent_first, &early).await, Checkpoint::Overtaken);

    // The session is gone. Another one finds the fight, and nothing else
    // of the captain has moved.
    let second = house.helm(kira, now).await;
    let found = house.captain(kira, now).await.captain;
    assert_eq!(fight(&found), &late);
    let mut expected = captain.clone();
    if let Whereabouts::Voyage(voyage) = &mut expected.whereabouts
        && let Situation::Fight { fight, .. } = &mut voyage.now
    {
        **fight = late.clone();
    }
    assert_eq!(found, expected);

    // The first one was only slow. Its word counts for nothing now.
    let ghost = house.under(lease);
    assert_eq!(store(ghost, &early).await, Checkpoint::HelmLost);
    let further = played(&late, 3);
    assert_eq!(
        store(house.under(second), &further).await,
        Checkpoint::Stored
    );
    assert_eq!(
        fight(&house.captain(kira, now).await.captain),
        &further,
        "it goes on from there"
    );

    // And it closes the page, a beat later.
    let last = played(&further, 1);
    house
        .svc
        .leave_helm_at(kira.id, house.under(second), Some(&last))
        .await
        .expect("leave");
    let left = house.captain(kira, now).await;
    assert_eq!((fight(&left.captain), left.helm), (&last, None));
}

#[tokio::test]
async fn the_end_of_a_fight_counts_once() {
    let house = house().await;
    let (kira, now, nest) = (&house.kira, house.start, a_nest());
    let lease = house.helm(kira, now).await;
    let captain = house.into_fight(kira, lease, nest, Salvage(0), now).await;
    assert_eq!(
        house
            .ask(
                kira,
                lease,
                CaptainCommand::FinishFight {
                    fight: Box::new(fight(&captain).clone())
                },
                now
            )
            .await,
        Err(CaptainRefusal::NoFight),
        "it has not ended"
    );
    let stray = house.under(lease);
    let won = ended(&captain, FightEnd::Won);
    let (one, two) = tokio::join!(
        house.ask(kira, lease, won.clone(), now),
        house.ask(kira, lease, won.clone(), now)
    );
    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused, [CaptainRefusal::NoFight]);

    let map = house.house(now).await;
    assert!(map.map.chart.is_lit(nest));
    let after = house.captain(kira, now).await.captain;
    assert_eq!(voyage(&after).now, Situation::Clear);
    assert_eq!(voyage(&after).lit, [nest]);

    // A checkpoint of it that was still on its way.
    let late = house
        .svc
        .checkpoint_at(kira.id, stray, fight(&captain), now)
        .await;
    assert_eq!(late.expect("checkpoint"), Checkpoint::Overtaken);
    assert_eq!(house.captain(kira, now).await.captain, after);
}

#[tokio::test]
async fn a_session_is_told_of_its_own_helm_and_of_losing_it() {
    let house = house().await;
    let kira = &house.kira;
    let mut events = house.svc.subscribe_captain_events();
    let mut next = async || {
        let event = events.recv().await.expect("an event");
        assert_eq!(event.user_id(), kira.id);
        event
    };
    let take = |take_over| {
        house
            .svc
            .take_helm_task(&Queue::default(), kira.id, kira.username.clone(), take_over)
    };

    let first = take(TakeOver::IfFree);
    match next().await {
        CaptainEvent::HelmTaken { lease, state, .. } => {
            assert_eq!(lease, first);
            let helm = state.expect("a captain").helm;
            assert_eq!(helm.map(|helm| helm.lease), Some(first));
        }
        other => panic!("expected the helm, got {other:?}"),
    }

    let second = take(TakeOver::IfFree);
    assert!(matches!(
        next().await,
        CaptainEvent::HelmHeld { lease, by, .. } if lease == second && by.lease == first
    ));

    let third = take(TakeOver::Always);
    assert!(matches!(next().await, CaptainEvent::HelmLost { lease, .. } if lease == first));
    assert!(matches!(next().await, CaptainEvent::HelmTaken { lease, .. } if lease == third));
    house.svc.keep_helm_task(kira.id, first, Utc::now());
    assert!(matches!(next().await, CaptainEvent::HelmLost { lease, .. } if lease == first));

    let asked = house.svc.command_task(
        &Queue::default(),
        kira.id,
        kira.username.clone(),
        Some(third),
        CaptainCommand::Helm(HelmOrder::Launch { from: HOME }),
    );
    match next().await {
        CaptainEvent::Answer {
            ask, answer, state, ..
        } => {
            assert_eq!(ask, asked);
            assert_eq!(
                answer,
                CaptainAnswer::Done(CaptainDone::Helm(Told::Launched))
            );
            assert_eq!(voyage(&state.expect("a captain").captain).at, HOME);
        }
        other => panic!("expected an answer, got {other:?}"),
    }
}

/// The checkpoint is a single write and waits for nothing, so one that was
/// sent after the end of the fight may well be there first.
#[tokio::test]
async fn a_checkpoint_that_overtakes_the_end_of_its_fight_does_not_undo_it() {
    let house = house().await;
    let (kira, now, nest) = (&house.kira, house.start, a_nest());
    let lease = house.helm(kira, now).await;
    let captain = house.into_fight(kira, lease, nest, Salvage(0), now).await;
    let (end, later) = (house.under(lease), house.under(lease));
    let stored = house
        .svc
        .checkpoint_at(kira.id, later, &played(fight(&captain), 3), now)
        .await;
    assert_eq!(stored.expect("checkpoint"), Checkpoint::Stored);

    let won = ended(&captain, FightEnd::Won);
    let told = house.ask_under(kira, Some(end), won, now).await;
    assert!(told.is_ok(), "{told:?}");
    let after = house.captain(kira, now).await.captain;
    assert_eq!(voyage(&after).now, Situation::Clear);
}

#[tokio::test]
async fn a_word_that_was_held_up_does_not_shorten_the_lease() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let fresh = now + Duration::seconds(40);
    for said_at in [fresh, now] {
        let kept = house.svc.keep_helm_at(kira.id, lease, said_at).await;
        assert_eq!(kept.expect("keep"), Grip::Kept);
    }
    let launch = CaptainCommand::Helm(HelmOrder::Launch { from: HOME });
    house.ask(kira, lease, launch, now).await.expect("launch");
    let past_the_first = now + LEASE + Duration::seconds(1);
    let (_, reached) = house.reach(kira, TakeOver::IfFree, past_the_first).await;
    assert!(matches!(reached, Reached::Held(by) if by.lease == lease));
}

/// One failure is one line: the captain is not read after it.
#[tokio::test]
async fn a_command_that_failed_is_answered_without_a_captain() {
    let house = house().await;
    let kira = &house.kira;
    let mut events = house.svc.subscribe_captain_events();
    {
        // A wreck nobody can read is in the way of every command, and of no
        // captain.
        let mut client = house.test_db.db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        let world = AtlasWorld::lock_open(&tx)
            .await
            .expect("lock")
            .expect("a world");
        let wreck = AtlasWreckParams {
            world_id: world.id,
            owner_id: kira.id,
            at: spot(a_nest()),
            cargo: "a hold full of nothing".into(),
            fell_at: house.start,
        };
        AtlasWreck::create_in_tx(&tx, &wreck)
            .await
            .expect("a wreck");
        tx.commit().await.expect("commit");
    }
    let read = CaptainCommand::ReadReport {
        id: ExpeditionId(Uuid::now_v7()),
    };
    let asked = house.svc.command_task(
        &Queue::default(),
        kira.id,
        kira.username.clone(),
        None,
        read,
    );
    match events.recv().await.expect("an answer") {
        CaptainEvent::Answer {
            ask, answer, state, ..
        } => {
            assert_eq!((ask, answer), (asked, CaptainAnswer::Failed));
            assert!(state.is_none());
        }
        other => panic!("expected an answer, got {other:?}"),
    }
}
