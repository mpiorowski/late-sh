//! Opening the box and its keys: up and down pick, Enter goes, Esc leaves
//! the newcomer in the chat underneath. Everything else holds, like the
//! tour's stops, so a stray key never takes the box off the screen.

use chrono::Utc;

use crate::app::chat::state::RoomSlot;
use crate::app::clubhouse::state::TourStart;
use crate::app::common::primitives::{Banner, Screen};
use crate::app::door::hub::state::HubGame;
use crate::app::input::{ParsedInput, switch_page_globally};
use crate::app::state::App;

use super::state::{Answer, Choice, HouseBoard, Menu, Offer};

/// Put the box up over the chat the tour just landed in. It takes the
/// paper's place that day: one box after the opening, never two.
pub(in crate::app::clubhouse) fn open(app: &mut App) {
    app.paper.disarm_login_pop();
    app.clubhouse.whats_next = Some(Menu::new(offer(app)));
}

fn offer(app: &App) -> Offer {
    Offer {
        house_board: app
            .field
            .opens_left(Utc::now())
            .map(|(game, moves_left)| HouseBoard { game, moves_left }),
        puzzle: app.minesweeper_state.easiest_open_daily(),
    }
}

pub(crate) fn handle_input(app: &mut App, event: &ParsedInput) {
    let Some(menu) = app.clubhouse.whats_next.as_mut() else {
        return;
    };
    match event {
        ParsedInput::Arrow(b'A') | ParsedInput::Char('k') | ParsedInput::Byte(b'k') => menu.up(),
        ParsedInput::Arrow(b'B') | ParsedInput::Char('j') | ParsedInput::Byte(b'j') => menu.down(),
        ParsedInput::Byte(b'\r' | b'\n') => {
            let choice = menu.picked();
            answer(app, Answer::Took(choice));
        }
        ParsedInput::Byte(0x1B) => answer(app, Answer::LookedAround),
        _ => {}
    }
}

/// A lone Esc, which the root flushes on its own path. Returns whether the
/// box was up to take it.
pub(crate) fn handle_escape(app: &mut App) -> bool {
    match app.clubhouse.whats_next {
        Some(_) => {
            answer(app, Answer::LookedAround);
            true
        }
        None => false,
    }
}

/// Close the box, count the answer on a first visit's tour (a `/onboard`
/// rerun is a regular), and go where it says.
fn answer(app: &mut App, answer: Answer) {
    app.clubhouse.whats_next = None;
    match app.clubhouse.tour_start() {
        TourStart::FirstVisit => crate::metrics::record_whats_next(answer),
        TourStart::Rerun => {}
    }
    match answer {
        Answer::Took(Choice::HouseBoard(_)) => {
            switch_page_globally(app, Screen::Arcade);
            crate::app::arcade::input::open_field(app);
        }
        Answer::Took(Choice::Puzzle { difficulty }) => {
            switch_page_globally(app, Screen::Arcade);
            crate::app::arcade::input::open_daily_minesweeper(app, difficulty);
        }
        Answer::Took(Choice::Dungeon) => {
            app.games_hub_state
                .select_game(HubGame::roster(app.is_runner()), HubGame::Dcss);
            switch_page_globally(app, Screen::Games);
        }
        Answer::Took(Choice::SayHi) => say_hi(app),
        Answer::LookedAround => {}
    }
}

/// #lounge with the composer open, in the chat tile already showing it when
/// one does, so no other tile is bound over. A Home arranged without a chat
/// tile has nowhere to draw a composer and only says so.
fn say_hi(app: &mut App) {
    // With no room list landed yet, Home keeps whatever it had.
    let Some(room_id) = app.chat.lounge_room_id() else {
        return;
    };
    if crate::app::zen::input::home_chat_rooms(app).is_empty() {
        app.banner = Some(Banner::info("Add a chat tile to Home to say hi here"));
        return;
    }
    app.chat.select_room_slot(RoomSlot::Room(room_id));
    crate::app::zen::input::focus_chat_on_rail(app);
    app.chat.start_composing_in_room(room_id);
}

#[cfg(test)]
#[path = "input_test.rs"]
mod input_test;
