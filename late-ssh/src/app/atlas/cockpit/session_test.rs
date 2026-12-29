//! A session at the helm against the real service and a real database. The
//! clock is handed in and stands still while an answer is on its way, so
//! nothing here depends on how fast the database is.

use std::time::Duration;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::session::{Asked, Cockpit, Helm, News, OwnCaptain};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::autopilot;
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::fight::screen::state::Alarms;
use crate::app::atlas::fight::screen::ui::Drawn;
use crate::app::atlas::house::model::Deed;
use crate::app::atlas::service::command::{
    CaptainAnswer, CaptainCommand, CaptainDone, CaptainEvent,
};
use crate::app::atlas::service::fixture::{House, a_nest, fight, house, sector_with, voyage};
use crate::app::atlas::service::queue::Queue;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::svc::AtlasService;
use crate::app::atlas::unit::{BEAT, Beats, ExpeditionId, HullPoints};
use crate::app::atlas::voyage::model::{Encounter, HelmOrder, Situation, Told};
use crate::app::atlas::world::{Coord, HOME};
use crate::app::input::ParsedInput;
use crate::pg_listener::PgListener;
use crate::test_helpers::wait_until;

const QUIET: Alarms = Alarms {
    system_down: false,
    boarders: false,
    crew_hurt: false,
};

fn open(house: &House, now: DateTime<Utc>) -> Cockpit {
    let kira = &house.kira;
    Cockpit::open(
        house.svc.clone(),
        Queue::default(),
        kira.id,
        kira.username.clone(),
        QUIET,
        now,
    )
}

/// Tick on a clock that stands still until what is waited for is there; the
/// news on the way.
async fn until(
    cockpit: &mut Cockpit,
    now: DateTime<Utc>,
    label: &str,
    wanted: impl Fn(&Cockpit, &[News]) -> bool,
) -> Vec<News> {
    let mut news = Vec::new();
    for _ in 0..1000 {
        news.extend(cockpit.tick(now).news);
        if wanted(cockpit, &news) {
            return news;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {label}, news: {news:?}");
}

async fn at_the_helm(cockpit: &mut Cockpit, now: DateTime<Utc>) {
    until(cockpit, now, "the helm", |cockpit, _| {
        cockpit.helm() == Helm::Ours && matches!(cockpit.captain(), OwnCaptain::Known(_))
    })
    .await;
}

async fn order(cockpit: &mut Cockpit, order: HelmOrder, now: DateTime<Utc>) -> Told {
    assert_eq!(cockpit.ask(CaptainCommand::Helm(order), now), Asked::Taken);
    let news = until(cockpit, now, "an answer", |_, news| !news.is_empty()).await;
    match news.as_slice() {
        [News::Answer(CaptainAnswer::Done(CaptainDone::Helm(told)))] => told.clone(),
        other => panic!("expected {order:?} to be done, got {other:?}"),
    }
}

fn own(cockpit: &Cockpit) -> &Captain {
    match cockpit.captain() {
        OwnCaptain::Known(state) => &state.captain,
        OwnCaptain::Waiting | OwnCaptain::Unread => panic!("no captain yet"),
    }
}

fn running(cockpit: &mut Cockpit) -> &mut Fight {
    &mut cockpit.fight.as_mut().expect("a fight").fight
}

fn press_space(cockpit: &mut Cockpit, now: DateTime<Utc>) {
    assert!(cockpit.press_fight(&Drawn::default(), &ParsedInput::Byte(b' '), now));
}

/// Play this many beats on the autopilot's orders.
async fn play(cockpit: &mut Cockpit, now: &mut DateTime<Utc>, beats: u32) {
    for _ in 0..beats {
        autopilot::fly(running(cockpit));
        *now += BEAT;
        let _ = cockpit.tick(*now);
        tokio::task::yield_now().await;
    }
}

/// The way to the nest: the sector beside it that is nearest to home.
fn near(nest: Coord) -> Coord {
    nest.neighbours()
        .min_by_key(|near| near.distance(HOME))
        .expect("a neighbour")
}

#[tokio::test]
async fn a_short_trip_from_the_dock_through_a_fight_and_back() {
    let house = house().await;
    let mut now = Utc::now();
    let nest = a_nest();
    let mut cockpit = open(&house, now);
    assert_eq!(cockpit.helm(), Helm::Reaching);
    at_the_helm(&mut cockpit, now).await;

    let launch = HelmOrder::Launch { from: HOME };
    assert_eq!(cockpit.ask(CaptainCommand::Helm(launch), now), Asked::Taken);
    assert_eq!(cockpit.ask(CaptainCommand::Helm(launch), now), Asked::Busy);
    until(&mut cockpit, now, "the launch", |_, news| !news.is_empty()).await;
    assert_eq!(voyage(own(&cockpit)).at, HOME);
    order(&mut cockpit, HelmOrder::Jump { to: near(nest) }, now).await;
    let told = order(&mut cockpit, HelmOrder::Jump { to: nest }, now).await;
    assert!(
        matches!(told, Told::Arrived { met: Some(_), .. }),
        "{told:?}"
    );

    // It waits for the player, and nothing else can be asked meanwhile.
    assert!(cockpit.fight().is_some(), "it starts with the answer");
    assert!(cockpit.wakes_in().is_none());
    let _ = cockpit.tick(now + BEAT);
    assert_eq!(running(&mut cockpit).beat, Beats(0));
    assert_eq!(
        cockpit.ask(CaptainCommand::Helm(HelmOrder::HandOver), now),
        Asked::Busy
    );

    // A foe on its last plate, so that luck has no say in who wins.
    running(&mut cockpit).foe.hull = HullPoints(1);
    press_space(&mut cockpit, now);
    assert!(cockpit.wakes_in().is_some());
    let mut beats = 0;
    while running(&mut cockpit).end.is_none() {
        play(&mut cockpit, &mut now, 1).await;
        beats += 1;
        assert!(beats < 2000, "the fight does not end");
    }
    assert_eq!(running(&mut cockpit).end, Some(FightEnd::Won));
    let news = until(&mut cockpit, now, "the end to count", |cockpit, _| {
        cockpit.fight().is_some_and(|fight| fight.is_settled)
    })
    .await;
    assert!(
        matches!(
            news.as_slice(),
            [News::Answer(CaptainAnswer::Done(CaptainDone::Helm(
                Told::Fought {
                    end: FightEnd::Won,
                    ..
                }
            )))]
        ),
        "{news:?}"
    );
    cockpit.put_fight_away();
    assert!(cockpit.fight().is_none());
    assert_eq!(voyage(own(&cockpit)).now, Situation::Clear);

    order(&mut cockpit, HelmOrder::Jump { to: near(nest) }, now).await;
    order(&mut cockpit, HelmOrder::Jump { to: HOME }, now).await;
    order(&mut cockpit, HelmOrder::Dock, now).await;
    assert_eq!(own(&cockpit).whereabouts, Whereabouts::Docked { at: HOME });
    assert!(cockpit.fight().is_none() && cockpit.wakes_in().is_none());
    let house = house.house(now).await;
    let lit = house
        .log
        .iter()
        .filter(|line| line.deed == Deed::Lit { at: nest })
        .count();
    assert_eq!(lit, 1);
}

#[tokio::test]
async fn a_page_that_closes_in_a_fight_is_opened_on_the_same_beat() {
    let house = house().await;
    let mut now = Utc::now();
    house.left_in_a_fight(&house.kira, now).await;
    let mut cockpit = open(&house, now);
    until(&mut cockpit, now, "the fight", |cockpit, _| {
        cockpit.fight().is_some()
    })
    .await;
    press_space(&mut cockpit, now);
    play(&mut cockpit, &mut now, 7).await;
    let left = running(&mut cockpit).clone();
    assert_eq!(left.beat, Beats(7));
    drop(cockpit);
    let is_free = async || house.captain(&house.kira, now).await.helm.is_none();
    wait_until(is_free, "the helm to be left").await;

    let mut cockpit = open(&house, now);
    until(&mut cockpit, now, "the fight again", |cockpit, _| {
        cockpit.fight().is_some()
    })
    .await;
    let _ = cockpit.tick(now + BEAT);
    assert_eq!(running(&mut cockpit), &left);
    assert!(cockpit.wakes_in().is_none(), "it waits");
}

#[tokio::test]
async fn a_second_session_takes_over_at_the_last_checkpoint() {
    let house = house().await;
    let mut now = Utc::now();
    house.left_in_a_fight(&house.kira, now).await;
    let mut first = open(&house, now);
    until(&mut first, now, "the fight", |cockpit, _| {
        cockpit.fight().is_some()
    })
    .await;
    press_space(&mut first, now);
    play(&mut first, &mut now, 6).await;
    let is_stored = async || fight(&house.captain(&house.kira, now).await.captain).beat == Beats(5);
    wait_until(is_stored, "the checkpoint").await;

    let mut second = open(&house, now);
    until(&mut second, now, "the other session", |cockpit, _| {
        cockpit.helm() == Helm::Elsewhere
    })
    .await;
    assert!(second.fight().is_none());
    assert_eq!(
        second.ask(CaptainCommand::Helm(HelmOrder::HandOver), now),
        Asked::NotAtTheHelm
    );
    second.take_over(now);
    until(&mut second, now, "the fight taken over", |cockpit, _| {
        cockpit.fight().is_some()
    })
    .await;
    assert_eq!(running(&mut second).beat, Beats(5));

    let news = until(&mut first, now, "the helm lost", |cockpit, _| {
        cockpit.helm() == Helm::Elsewhere
    })
    .await;
    assert_eq!(news, [News::HelmLost]);
    assert!(first.fight().is_none());
}

#[tokio::test]
async fn a_stored_fight_that_was_over_is_finished_on_opening() {
    let house = house().await;
    let now = Utc::now();
    house.left_in_a_fight(&house.kira, now).await;
    house
        .edit(&house.kira, now, |captain| {
            if let Whereabouts::Voyage(voyage) = &mut captain.whereabouts
                && let Situation::Fight { fight, .. } = &mut voyage.now
            {
                fight.end = Some(FightEnd::Won);
            }
        })
        .await;
    let mut cockpit = open(&house, now);
    let news = until(&mut cockpit, now, "the end to count", |cockpit, _| {
        cockpit.fight().is_some_and(|fight| fight.is_settled)
    })
    .await;
    assert_eq!(news.len(), 1, "{news:?}");
    assert_eq!(voyage(own(&cockpit)).now, Situation::Clear);
}

/// A lease is of one world. The next one is reached for without a key.
#[tokio::test]
async fn the_helm_goes_along_into_the_next_world() {
    let house = house().await;
    let now = Utc::now();
    let mut cockpit = open(&house, now);
    at_the_helm(&mut cockpit, now).await;
    house.end_world(now).await;
    house.svc.refresh_house_at(now).await.expect("the next one");

    until(&mut cockpit, now, "the helm to go", |cockpit, _| {
        cockpit.helm() == Helm::Reaching
    })
    .await;
    at_the_helm(&mut cockpit, now).await;
    assert!(house.captain(&house.kira, now).await.helm.is_some());
}

/// The helm of a page that was closed before it had it is nobody's.
#[tokio::test]
async fn a_page_closed_as_soon_as_it_opens_leaves_the_helm_free() {
    let house = house().await;
    let now = Utc::now();
    let mut events = house.svc.subscribe_captain_events();
    drop(open(&house, now));
    let taken = events.recv().await.expect("an event");
    assert!(matches!(taken, CaptainEvent::HelmTaken { .. }), "{taken:?}");
    let is_free = async || house.captain(&house.kira, now).await.helm.is_none();
    wait_until(is_free, "the helm to be left").await;
}

/// Closing the page on the beat that wins it does not get ahead of the win.
#[tokio::test]
async fn a_page_closed_on_the_last_beat_leaves_a_fight_that_counted() {
    let house = house().await;
    let mut now = Utc::now();
    house.left_in_a_fight(&house.kira, now).await;
    let mut cockpit = open(&house, now);
    until(&mut cockpit, now, "the fight", |cockpit, _| {
        cockpit.fight().is_some()
    })
    .await;
    running(&mut cockpit).end = Some(FightEnd::Won);
    now += BEAT;
    let _ = cockpit.tick(now);
    drop(cockpit);
    let is_free = async || house.captain(&house.kira, now).await.helm.is_none();
    wait_until(is_free, "the helm to be left").await;
    let captain = house.captain(&house.kira, now).await.captain;
    assert_eq!(voyage(&captain).now, Situation::Clear);
}

#[tokio::test]
async fn a_clock_started_between_two_slow_ticks_owes_no_beat() {
    let house = house().await;
    let mut now = Utc::now();
    house.left_in_a_fight(&house.kira, now).await;
    let mut cockpit = open(&house, now);
    until(&mut cockpit, now, "the fight", |cockpit, _| {
        cockpit.fight().is_some()
    })
    .await;
    press_space(&mut cockpit, now);
    now += BEAT * 7 / 8;
    let _ = cockpit.tick(now);
    press_space(&mut cockpit, now);
    now += BEAT / 8;
    let _ = cockpit.tick(now);
    // Idle ticks are far apart, and Space comes just before one.
    now += BEAT;
    press_space(&mut cockpit, now);
    let _ = cockpit.tick(now + BEAT / 8);
    assert_eq!(running(&mut cockpit).beat, Beats(0));
    let _ = cockpit.tick(now + BEAT);
    assert_eq!(running(&mut cockpit).beat, Beats(1));
}

/// Another replica: a service of its own on the same database, which hears
/// of the first one through Postgres and in no other way.
#[tokio::test]
async fn a_session_on_another_replica_hears_what_its_captain_did_elsewhere() {
    let house = house().await;
    let (kira, now) = (&house.kira, Utc::now());
    let lease = house.helm(kira, now).await;
    let id = ExpeditionId(Uuid::now_v7());
    let target = sector_with(2, |holds| holds == Encounter::Still);
    house
        .order(kira, lease, HelmOrder::SendOut { id, target }, now)
        .await
        .expect("away");
    let now = now + chrono::Duration::days(1);
    house.house(now).await;
    let at = Coord::new(i32::from(HOME.x()) - 7, HOME.y().into()).expect("on the map");
    house.light([at], now).await;
    house
        .order(kira, lease, HelmOrder::Launch { from: HOME }, now)
        .await
        .expect("launch");
    house
        .edit(kira, now, |captain| {
            captain.bank = Salvage(40);
            if let Whereabouts::Voyage(voyage) = &mut captain.whereabouts {
                voyage.at = at;
            }
        })
        .await;
    let left = house.svc.leave_helm_at(kira.id, house.under(lease), None);
    left.await.expect("leave");

    let replica = AtlasService::new(house.test_db.db.clone(), Duration::from_secs(5));
    let mut listener = PgListener::new();
    let worker = replica.start_notify_worker(listener.subscribe(AtlasService::CHANNELS));
    let connection = listener.start(house.test_db.db.config().clone());
    let mut cockpit = Cockpit::open(
        replica,
        Queue::default(),
        kira.id,
        kira.username.clone(),
        QUIET,
        now,
    );
    at_the_helm(&mut cockpit, now).await;
    let held = |cockpit: &Cockpit| match cockpit.captain() {
        OwnCaptain::Known(state) => (state.captain.bank, state.reports.len()),
        OwnCaptain::Waiting | OwnCaptain::Unread => panic!("no captain"),
    };
    assert_eq!(held(&cockpit), (Salvage(40), 1));

    let give = CaptainCommand::StartOutpost {
        at,
        salvage: Salvage(10),
    };
    house.stand_at(kira, at, now).await;
    house.ask_under(kira, None, give, now).await.expect("given");
    until(&mut cockpit, now, "the gift", |cockpit, _| {
        held(cockpit) == (Salvage(30), 1)
    })
    .await;
    let read = CaptainCommand::ReadReport { id };
    house.ask_under(kira, None, read, now).await.expect("read");
    until(&mut cockpit, now, "the report read", |cockpit, _| {
        held(cockpit) == (Salvage(30), 0)
    })
    .await;
    connection.abort();
    worker.abort();
}
