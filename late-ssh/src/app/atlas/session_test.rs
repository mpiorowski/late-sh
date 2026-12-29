//! The atlas from a player's chair: the keys they press on a session of the
//! app, and what the screen says. A flight of hours is moved on through the
//! service, and the middle of a fight is flown by the autopilot.

use std::time::{Duration, Instant};

use chrono::Utc;
use late_core::models::user::User;

use super::fight::model::FightEnd;
use super::fight::{autopilot, engine};
use super::service::fixture::{House, a_nest, fight, house, sector_with, sky};
use super::ship::captain::{Captain, Whereabouts};
use super::svc::AtlasService;
use super::unit::HullPoints;
use super::voyage::encounter;
use super::voyage::model::{Encounter, Situation};
use super::world::{Coord, HOME};
use crate::app::common::primitives::Screen;
use crate::app::door::hub::state::{HubGame, roster_of};
use crate::app::state::App;
use crate::test_helpers::{
    SessionWorld, make_app_in_world, render_plain, wait_for_render_contains, wait_until,
};

/// A session of `user`'s on the house's one map.
fn session(house: &House, user: &User) -> App {
    session_with(house, user, house.svc.clone())
}

fn session_with(house: &House, user: &User, svc: AtlasService) -> App {
    make_app_in_world(
        house.test_db.db.clone(),
        user.id,
        &format!("{}-atlas-it", user.username),
        SessionWorld {
            username: Some(user.username.clone()),
            atlas_service: Some(svc),
            ..SessionWorld::default()
        },
    )
}

fn pick_the_card(app: &mut App) {
    app.set_screen(Screen::Games);
    let roster = roster_of(app);
    app.games_hub_state.select_game(roster, HubGame::Atlas);
}

/// From the Games hub, by its card.
fn open_from_the_hub(app: &mut App) {
    pick_the_card(app);
    app.handle_input(b"\r");
    assert_eq!(app.screen, Screen::Atlas);
}

/// Esc on its own is told from the start of a sequence by the time after it.
fn escape(app: &mut App) {
    app.handle_input(b"\x1b");
    app.pending_escape_started_at = Some(Instant::now() - Duration::from_secs(1));
    crate::app::input::flush_pending_escape(app);
}

/// The cursor of the chart from one sector to another, an arrow a sector.
fn look(app: &mut App, from: Coord, to: Coord) {
    for (from, to, less, more) in [
        (from.x(), to.x(), b"\x1b[D", b"\x1b[C"),
        (from.y(), to.y(), b"\x1b[A", b"\x1b[B"),
    ] {
        let key = match to < from {
            true => less,
            false => more,
        };
        app.handle_input(&key.repeat(usize::from(from.abs_diff(to))));
    }
}

/// The cursor on `to`, and Enter.
async fn jump(app: &mut App, from: Coord, to: Coord) {
    look(app, from, to);
    app.handle_input(b"\r");
}

fn out_at(at: Coord) -> String {
    format!("out at {},{}", at.x(), at.y())
}

/// Fly a fight on to the beat before it is won. The foe is on its last plate
/// and cannot run, and nothing it does to the ship lasts, so that luck has no
/// say in how it ends.
fn to_the_brink(captain: &mut Captain) {
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        panic!("expected a trip by hand");
    };
    let Situation::Fight { fight, .. } = &mut voyage.now else {
        panic!("expected a fight");
    };
    fight.foe.hull = HullPoints(1);
    let start = fight.clone();
    loop {
        let mut next = fight.clone();
        next.foe.drive = start.foe.drive;
        next.captain.hull = start.captain.hull;
        next.captain.rooms.clone_from(&start.captain.rooms);
        next.captain.people.clone_from(&start.captain.people);
        autopilot::fly(&mut next);
        engine::beat(&mut next);
        match next.end {
            None => *fight = next,
            Some(FightEnd::Won) => return,
            Some(other) => panic!("the autopilot let it come to {other:?}"),
        }
    }
}

#[tokio::test]
async fn the_page_waits_for_a_map_that_is_not_read_yet() {
    let house = house().await;
    let unread = AtlasService::new(house.test_db.db.clone(), Duration::from_secs(5));
    let mut app = session_with(&house, &house.kira, unread);
    open_from_the_hub(&mut app);
    wait_for_render_contains(&mut app, "Reading the map.").await;
    // No key does anything to a page that is not there, and Esc leaves.
    app.handle_input(b"o\r");
    assert_eq!(app.screen, Screen::Atlas);
    escape(&mut app);
    assert_eq!(app.screen, Screen::Games);
}

/// The whole game once round, by its keys: launch, jump, a fight that is
/// left in the middle and picked up again, a find named, the dock, an
/// expedition and its report.
#[tokio::test]
async fn a_trip_from_the_hub_and_back_with_a_report_read_after_it() {
    let house = house().await;
    let now = Utc::now();
    let nest = a_nest();
    // Nobody waits on the way there.
    let near = nest
        .neighbours()
        .find(|at| {
            at.distance(HOME).0 == 1 && encounter::holds(&sky(), *at).encounter == Encounter::Still
        })
        .expect("a quiet way to the nest");
    let kira = &house.kira;
    let mut app = session(&house, kira);

    open_from_the_hub(&mut app);
    wait_for_render_contains(&mut app, "Launch from home").await;
    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, &out_at(HOME)).await;
    jump(&mut app, HOME, near).await;
    let quiet = format!("{},{} is still", near.x(), near.y());
    wait_for_render_contains(&mut app, &quiet).await;
    escape(&mut app);
    wait_for_render_contains(&mut app, &out_at(near)).await;
    jump(&mut app, near, nest).await;
    wait_for_render_contains(&mut app, "PAUSED").await;

    // It waits. Leave it, and the card on the hub says where the ship is.
    escape(&mut app);
    assert_eq!(app.screen, Screen::Games);
    let is_left = async || house.captain(kira, now).await.helm.is_none();
    wait_until(is_left, "the helm to be left").await;
    let waits = format!("Your ship waits for you at {},{}.", nest.x(), nest.y());
    wait_for_render_contains(&mut app, &waits).await;
    house.edit(kira, now, to_the_brink).await;
    let brink = fight(&house.captain(kira, now).await.captain).beat;

    open_from_the_hub(&mut app);
    wait_for_render_contains(&mut app, "PAUSED").await;
    assert_eq!(fight(&house.captain(kira, now).await.captain).beat, brink);
    // The clock, every gun, and a slip that would end the session elsewhere.
    app.handle_input(b" fq");
    assert_eq!(app.screen, Screen::Atlas);
    assert!(app.running);
    // A fight nobody presses a key in still gets every tick.
    app.last_input_at = Instant::now() - Duration::from_secs(600);
    assert!(app.wake_hint() <= crate::app::tick::HOT_TICK);
    // The hand that was on the guns is still there on the last beat.
    wait_for_render_contains(&mut app, "The sector is yours.").await;
    app.handle_input(b"\t\x1b[Z");
    assert_eq!(app.screen, Screen::Atlas);
    // The board keeps its place until the player has seen how it ended.
    wait_for_render_contains(&mut app, "any key go on").await;
    assert!(render_plain(&mut app).contains("The sector is yours."));
    // A key puts it away, and one goes on from what came of it.
    app.handle_input(b"\x1b[Z");
    assert_eq!(app.screen, Screen::Atlas);
    wait_for_render_contains(&mut app, "is lit, for everyone.").await;
    wait_for_render_contains(&mut app, "Enter name it").await;
    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, "Name: ").await;
    // The app's own chords are the name's too while it is typed.
    for chord in *b"\x05\x0f\x07\x13\x14\x16\x1f" {
        app.handle_input(&[chord]);
        assert_eq!(app.screen, Screen::Atlas, "{chord:#x}");
        assert!(!app.foreground_overlay_open(), "{chord:#x}");
    }
    app.handle_input(b"Why? r1\r");
    wait_for_render_contains(&mut app, "Why? r1 is on the map.").await;
    escape(&mut app);
    assert_eq!(app.screen, Screen::Atlas, "Esc takes the card first");

    wait_for_render_contains(&mut app, &out_at(nest)).await;
    jump(&mut app, nest, near).await;
    wait_for_render_contains(&mut app, &out_at(near)).await;
    jump(&mut app, near, HOME).await;
    wait_for_render_contains(&mut app, &out_at(HOME)).await;
    app.handle_input(b"d");
    wait_for_render_contains(&mut app, "docked at home").await;

    // The sheet of the trip, the chart, and somewhere nobody lives.
    app.handle_input(b"\r");
    let still = sector_with(2, |holds| holds == Encounter::Still);
    app.handle_input(b"\t\t\t\t");
    look(&mut app, HOME, still);
    app.handle_input(b"e");
    wait_for_render_contains(&mut app, "Enter yes").await;
    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, "The expedition is away.").await;
    house.house(Utc::now() + chrono::Duration::hours(1)).await;
    wait_for_render_contains(&mut app, "The expedition is back.").await;
    app.handle_input(b"o");
    let lit = format!("{},{} is lit, for everyone.", still.x(), still.y());
    wait_for_render_contains(&mut app, &lit).await;
    app.handle_input(b"q");
    escape(&mut app);
    escape(&mut app);
    assert_eq!(app.screen, Screen::Games);

    // The next player along finds it on their own map.
    let mut ola = session(&house, &house.ola);
    open_from_the_hub(&mut ola);
    wait_for_render_contains(&mut ola, "Launch from home").await;
    ola.handle_input(b"\t\t\t\t");
    look(&mut ola, HOME, nest);
    wait_for_render_contains(&mut ola, "Why? r1").await;
}

/// Two sessions of one player: the second only looks, until it takes the
/// helm.
#[tokio::test]
async fn the_second_session_of_a_player_looks_on_until_it_takes_the_helm() {
    let house = house().await;
    let mut first = session(&house, &house.kira);
    open_from_the_hub(&mut first);
    wait_for_render_contains(&mut first, "Launch from home").await;
    let mut second = session(&house, &house.kira);
    open_from_the_hub(&mut second);
    let note = "Another session of yours is at the helm.";
    wait_for_render_contains(&mut second, note).await;
    assert!(!render_plain(&mut first).contains(note));
    second.handle_input(b"\r");
    let page = render_plain(&mut second);
    assert!(page.contains("docked at home"), "{page}");

    second.handle_input(b"r");
    wait_for_render_contains(&mut first, "Another session of yours took the helm.").await;
    wait_for_render_contains(&mut first, note).await;
    // It has heard so itself.
    for _ in 0..500 {
        second.tick();
        if !render_plain(&mut second).contains(note) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    second.handle_input(b"\r");
    wait_for_render_contains(&mut second, &out_at(HOME)).await;
}

/// Under a modal of the app's, or on a terminal too small to draw it, the
/// clock stops, and it is the player who starts it again.
#[tokio::test]
async fn a_fight_nobody_can_see_does_not_run() {
    let house = house().await;
    house.left_in_a_fight(&house.kira, Utc::now()).await;
    let mut app = session(&house, &house.kira);
    open_from_the_hub(&mut app);
    wait_for_render_contains(&mut app, "PAUSED").await;
    let size = app.size;

    app.handle_input(b" ");
    wait_for_render_contains(&mut app, "RUNNING").await;
    app.handle_input(b"?");
    assert!(app.show_help);
    app.tick();
    app.last_input_at = Instant::now() - Duration::from_secs(600);
    assert!(app.wake_hint() > crate::app::tick::HOT_TICK);
    app.show_help = false;
    wait_for_render_contains(&mut app, "PAUSED").await;

    app.handle_input(b" ");
    wait_for_render_contains(&mut app, "RUNNING").await;
    app.resize(60, 16).expect("resize");
    render_plain(&mut app);
    app.tick();
    app.resize(size.0, size.1).expect("resize");
    wait_for_render_contains(&mut app, "PAUSED").await;
}

#[tokio::test]
async fn a_player_can_leave_while_an_order_is_on_its_way() {
    let house = house().await;
    let mut app = session(&house, &house.kira);
    for way_out in [b"\x1b".as_slice(), b"q", b"3"] {
        open_from_the_hub(&mut app);
        wait_for_render_contains(&mut app, "Launch from home").await;
        // No tick in between, so no answer either.
        app.handle_input(b"\r");
        match way_out {
            b"\x1b" => escape(&mut app),
            key => app.handle_input(key),
        }
        assert_eq!(app.screen, Screen::Games, "{way_out:?}");
        assert!(!app.show_quit_confirm);

        // The order was done all the same. Back to the dock for the next.
        let is_out = async || {
            let state = house.captain(&house.kira, Utc::now()).await;
            state.helm.is_none() && matches!(state.captain.whereabouts, Whereabouts::Voyage(_))
        };
        wait_until(is_out, "the ship to be out").await;
        house
            .edit(&house.kira, Utc::now(), |captain| {
                captain.whereabouts = Whereabouts::Docked { at: HOME };
            })
            .await;
    }
}

/// What the last frame showed is not there to be clicked once the terminal
/// has another size.
#[tokio::test]
async fn a_click_before_the_first_frame_of_a_new_size_does_nothing() {
    let house = house().await;
    let mut app = session(&house, &house.kira);
    let sweep = |app: &mut App| {
        for y in 2..6 {
            for x in 2..80 {
                app.handle_input(format!("\x1b[<0;{x};{y}M").as_bytes());
            }
        }
    };
    open_from_the_hub(&mut app);
    wait_for_render_contains(&mut app, "Launch from home").await;
    app.resize(app.size.0, app.size.1).expect("resize");
    sweep(&mut app);
    assert!(render_plain(&mut app).contains("Launch from home"));
    sweep(&mut app);
    assert!(!render_plain(&mut app).contains("Launch from home"));
}
