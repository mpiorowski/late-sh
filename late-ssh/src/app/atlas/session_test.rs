//! The atlas from a player's chair: the keys they press on a session of the
//! app, and what the screen says. The clock is moved on through the service.

use std::time::Instant;

use chrono::{Duration, Utc};
use late_core::models::user::User;

use super::svc_test::{House, house_with, sector};
use super::world::{Coord, Danger, HOME};
use crate::app::common::primitives::Screen;
use crate::app::door::hub::state::HubGame;
use crate::app::state::App;
use crate::test_helpers::{
    SessionWorld, make_app_in_world, render_plain, wait_for_render_contains,
};

/// A session of `user`'s on the house's one map.
fn session(house: &House, user: &User) -> App {
    make_app_in_world(
        house.test_db.db.clone(),
        user.id,
        &format!("{}-atlas-it", user.username),
        SessionWorld {
            username: Some(user.username.clone()),
            atlas_service: Some(house.svc.clone()),
            ..SessionWorld::default()
        },
    )
}

/// From the Games hub, by its card.
fn open_from_the_hub(app: &mut App) {
    app.set_screen(Screen::Games);
    let roster = HubGame::roster(app.is_runner());
    app.games_hub_state.select_game(roster, HubGame::Atlas);
    app.handle_input(b"\r");
    assert_eq!(app.screen, Screen::Atlas);
}

/// Esc on its own is told from the start of a sequence by the time after it.
fn escape(app: &mut App) {
    app.handle_input(b"\x1b");
    app.pending_escape_started_at = Some(Instant::now() - std::time::Duration::from_secs(1));
    crate::app::input::flush_pending_escape(app);
}

/// The cursor from home to `at`, a key a sector.
fn walk(app: &mut App, at: Coord) {
    for (from, to, less, more) in [
        (HOME.x(), at.x(), b"h", b"l"),
        (HOME.y(), at.y(), b"k", b"j"),
    ] {
        let key = match to < from {
            true => less,
            false => more,
        };
        app.handle_input(&key.repeat(usize::from(from.abs_diff(to))));
    }
}

#[tokio::test]
async fn the_page_waits_for_a_map_that_is_not_read_yet() {
    let house = house_with(&[]).await;
    let mut app = session(&house, &house.kira);
    open_from_the_hub(&mut app);
    wait_for_render_contains(&mut app, "Reading the map.").await;
    // No key does anything to a page that is not there, and Esc leaves.
    app.handle_input(b"o\r");
    assert_eq!(app.screen, Screen::Atlas);
    escape(&mut app);
    assert_eq!(app.screen, Screen::Games);
}

/// One whole trip: packed, launched, landed, named, and seen by the next
/// player along.
#[tokio::test]
async fn a_trip_ends_in_a_named_card_the_whole_house_sees() {
    let house = house_with(&[]).await;
    house.map(Utc::now()).await;
    let target = sector(2, Danger::Quiet);
    let there = format!("{},{}", target.x(), target.y());
    let mut kira = session(&house, &house.kira);
    open_from_the_hub(&mut kira);
    wait_for_render_contains(&mut kira, "The ship is home.").await;

    walk(&mut kira, target);
    // The scanner's point into the hold, so no luck decides what is found.
    kira.handle_input(b"\t\t\x1b[D\t\x1b[C\r");
    wait_for_render_contains(&mut kira, &format!("Launched for {there}.")).await;
    wait_for_render_contains(&mut kira, &format!("In flight to {there}: ")).await;
    kira.handle_input(b"\r");
    wait_for_render_contains(&mut kira, "Your ship is still out.").await;

    house.map(Utc::now() + Duration::minutes(1)).await;
    wait_for_render_contains(&mut kira, "Your ship is back.").await;
    wait_for_render_contains(&mut kira, "The ship is back. Press o.").await;
    // From the packing as from the map.
    kira.handle_input(b"\t");
    kira.handle_input(b"o");
    wait_for_render_contains(&mut kira, "Name: ").await;
    kira.handle_input(b"Why? m1\r");
    wait_for_render_contains(&mut kira, "Why? m1 is on the map.").await;

    escape(&mut kira);
    assert_eq!(kira.screen, Screen::Atlas, "Esc takes the card first");
    let page = render_plain(&mut kira);
    assert!(page.contains("The ship is home."), "{page}");
    assert!(page.contains("found by kira"), "{page}");
    escape(&mut kira);
    assert_eq!(kira.screen, Screen::Games, "and then the page");

    let mut ola = session(&house, &house.ola);
    open_from_the_hub(&mut ola);
    wait_for_render_contains(&mut ola, "The ship is home.").await;
    ola.handle_input(b"f");
    wait_for_render_contains(&mut ola, "Nothing has been found at 32,16.").await;
    walk(&mut ola, target);
    ola.handle_input(b"f");
    wait_for_render_contains(&mut ola, "Esc close").await;
    let card = render_plain(&mut ola);
    for part in ["Why? m1", "found by kira"] {
        assert!(card.contains(part), "no {part:?} in {card}");
    }
}
