use std::collections::HashSet;

use chrono::{DateTime, TimeZone, Utc};
use late_core::models::chat_message::ChatMessage;
use uuid::Uuid;

use super::{Headline, Pin, Pins};

const LOUNGE: Uuid = Uuid::from_u128(1);
const DEV: Uuid = Uuid::from_u128(2);
const SYSTEM: Uuid = Uuid::from_u128(10);

fn at(minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 15, minute, 0).unwrap()
}

/// A message `id` posted in `room` at minute `posted`, pinned until minute
/// `until` when that is given.
fn message(id: u128, room: Uuid, posted: u32, until: Option<u32>, body: &str) -> ChatMessage {
    ChatMessage {
        id: Uuid::from_u128(id),
        created: at(posted),
        updated: at(posted),
        reply_to_message_id: None,
        reply_to_user_id: None,
        is_activity: false,
        pinned_until: until.map(at),
        room_id: room,
        user_id: SYSTEM,
        body: body.to_string(),
    }
}

fn pin(id: u128, room: Uuid, posted: u32, until: u32, line: &str) -> Pin {
    Pin {
        message_id: Uuid::from_u128(id),
        room_id: room,
        user_id: SYSTEM,
        created: at(posted),
        until: at(until),
        line: line.to_string(),
    }
}

/// The label is a metric's: two headlines sharing one would be counted as
/// one, and a label that moves breaks the dashboards reading it.
#[test]
fn every_headline_has_its_own_metric_label() {
    let all = [
        (Headline::PotDrawn, "pot_drawn"),
        (Headline::PotClosing, "pot_closing"),
        (Headline::ReferralRewarded, "referral_rewarded"),
        (Headline::WentLive, "went_live"),
        (Headline::EventStarting, "event_starting"),
        (Headline::RealmSeasonOpened, "realm_season_opened"),
        (Headline::RealmSeasonEnded, "realm_season_ended"),
        (Headline::FieldCleared, "field_cleared"),
        (Headline::FieldOpened, "field_opened"),
        (Headline::FeaturedProject, "featured_project"),
        (Headline::AwardRoll, "award_roll"),
        (Headline::VoteCall, "vote_call"),
    ];
    for (headline, label) in all {
        assert_eq!(headline.label(), label);
    }
    let labels: HashSet<&str> = all.iter().map(|(_, label)| *label).collect();
    assert_eq!(labels.len(), all.len());
}

/// A room's newest pin is the one that shows, by the first line of a body
/// that can run to several; a message that is not pinned changes nothing; and
/// the older pin comes back when the newer one runs out.
#[test]
fn a_room_shows_its_newest_pin_and_the_older_one_comes_back() {
    let mut pins = Pins::default();
    pins.note(&message(
        1,
        LOUNGE,
        0,
        Some(50),
        "\u{1F3C6} The November awards are in!\nChips: @mira\nCongrats!",
    ));
    pins.note(&message(2, LOUNGE, 10, Some(30), "@odd won the pot."));
    pins.note(&message(3, DEV, 20, Some(40), "dev's own"));
    pins.note(&message(4, LOUNGE, 25, None, "just a message"));
    // The same pin delivered twice (a tail after the live event) is no news.
    pins.note(&message(2, LOUNGE, 10, Some(30), "@odd won the pot."));

    assert_eq!(
        pins.pins,
        [
            pin(3, DEV, 20, 40, "dev's own"),
            pin(2, LOUNGE, 10, 30, "@odd won the pot."),
            pin(1, LOUNGE, 0, 50, "\u{1F3C6} The November awards are in!"),
        ]
    );
    assert_eq!(
        pins.current(LOUNGE),
        Some(&pin(2, LOUNGE, 10, 30, "@odd won the pot."))
    );

    // Nothing has run out a minute before the first deadline.
    assert!(!pins.expire(at(29)));
    // At its minute the pot's pin goes, and the awards are back on top.
    assert!(pins.expire(at(30)));
    assert_eq!(
        pins.current(LOUNGE),
        Some(&pin(
            1,
            LOUNGE,
            0,
            50,
            "\u{1F3C6} The November awards are in!"
        ))
    );
    assert!(pins.expire(at(50)));
    assert_eq!(pins.pins, []);
    assert_eq!(pins.current(LOUNGE), None);
}

/// What can change a pin after it landed: an edit rewrites its line, a
/// delete takes it down, a room load adds the pins this session had not
/// heard of, and an ignored author's pins go with their messages.
#[test]
fn a_pin_follows_its_message() {
    let mut pins = Pins::default();
    pins.note(&message(1, LOUNGE, 0, Some(50), "first words"));
    pins.note(&message(2, LOUNGE, 10, Some(50), "second"));
    pins.note(&message(3, DEV, 20, Some(50), "dev's own"));

    pins.note(&message(1, LOUNGE, 0, Some(50), "edited words"));
    pins.remove(Uuid::from_u128(2));
    pins.remove(Uuid::from_u128(2));
    let after_edit_and_delete = [
        pin(3, DEV, 20, 50, "dev's own"),
        pin(1, LOUNGE, 0, 50, "edited words"),
    ];
    assert_eq!(pins.pins, after_edit_and_delete);

    // The load read the same pin back: nothing moves.
    pins.merge_load(&[message(1, LOUNGE, 0, Some(50), "edited words")]);
    assert_eq!(pins.pins, after_edit_and_delete);
    // The load found a pin this session never heard of.
    pins.merge_load(&[message(5, LOUNGE, 30, Some(55), "from the load")]);
    let after_load = [
        pin(5, LOUNGE, 30, 55, "from the load"),
        pin(3, DEV, 20, 50, "dev's own"),
        pin(1, LOUNGE, 0, 50, "edited words"),
    ];
    assert_eq!(pins.pins, after_load);

    pins.drop_authors(&HashSet::from([Uuid::from_u128(99)]));
    assert_eq!(pins.pins, after_load);
    pins.drop_authors(&HashSet::from([SYSTEM]));
    assert_eq!(pins.pins, []);
}

/// A room load reads its pins a moment before it is delivered. A headline
/// posted in between has reached the session as a live event by then, and
/// the load, which never saw it, must not take it off the title.
#[test]
fn a_room_load_that_read_before_a_live_headline_keeps_it() {
    let mut pins = Pins::default();
    pins.note(&message(1, LOUNGE, 0, Some(50), "the older headline"));
    pins.note(&message(2, LOUNGE, 10, Some(55), "posted during the load"));

    pins.merge_load(&[message(1, LOUNGE, 0, Some(50), "the older headline")]);

    assert_eq!(
        pins.pins,
        [
            pin(2, LOUNGE, 10, 55, "posted during the load"),
            pin(1, LOUNGE, 0, 50, "the older headline"),
        ]
    );
    assert_eq!(
        pins.current(LOUNGE).map(|pin| pin.message_id),
        Some(Uuid::from_u128(2))
    );
}
