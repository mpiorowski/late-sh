use std::collections::HashSet;

use chrono::{DateTime, Duration, TimeZone, Utc};
use late_core::models::chat_message::ChatMessage;
use uuid::Uuid;

use super::{Headline, PIN_HOURS, Pin, Pins, pinned_until};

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

#[test]
fn every_headline_is_pinned_for_the_same_two_hours() {
    assert_eq!(PIN_HOURS, 2);
    assert_eq!(pinned_until(at(0)), at(0) + Duration::hours(2));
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

/// A room's title shows its newest pin, by the first line of a body that
/// can run to several; a message that is not pinned changes nothing; and
/// the older pin comes back when the newer one runs out.
#[test]
fn a_room_shows_its_newest_pin_and_the_older_one_comes_back() {
    let mut pins = Pins::default();
    assert!(pins.note(&message(
        1,
        LOUNGE,
        0,
        Some(50),
        "\u{1F3C6} The November awards are in!\nChips: @mira\nCongrats!"
    )));
    assert!(pins.note(&message(2, LOUNGE, 10, Some(30), "@odd won the pot.")));
    assert!(pins.note(&message(3, DEV, 20, Some(40), "dev's own")));
    assert!(!pins.note(&message(4, LOUNGE, 25, None, "just a message")));
    // The same pin delivered twice (a tail after the live event) is no news.
    assert!(!pins.note(&message(2, LOUNGE, 10, Some(30), "@odd won the pot.")));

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
/// delete takes it down, an ignored author's pins go with their messages,
/// and a room load replaces what was known of that room and nothing else.
#[test]
fn a_pin_follows_its_message() {
    let mut pins = Pins::default();
    pins.note(&message(1, LOUNGE, 0, Some(50), "first words"));
    pins.note(&message(2, LOUNGE, 10, Some(50), "second"));
    pins.note(&message(3, DEV, 20, Some(50), "dev's own"));

    assert!(pins.note(&message(1, LOUNGE, 0, Some(50), "edited words")));
    assert!(pins.remove(Uuid::from_u128(2)));
    assert!(!pins.remove(Uuid::from_u128(2)));
    assert_eq!(
        pins.pins,
        [
            pin(3, DEV, 20, 50, "dev's own"),
            pin(1, LOUNGE, 0, 50, "edited words"),
        ]
    );

    // The load read the same pin back: nothing to redraw.
    assert!(!pins.reload_room(LOUNGE, &[message(1, LOUNGE, 0, Some(50), "edited words")]));
    // The load found a pin this session never heard of, and no longer the
    // one it knew (deleted while it was not listening).
    assert!(pins.reload_room(LOUNGE, &[message(5, LOUNGE, 30, Some(55), "from the load")]));
    assert_eq!(
        pins.pins,
        [
            pin(5, LOUNGE, 30, 55, "from the load"),
            pin(3, DEV, 20, 50, "dev's own"),
        ]
    );

    assert!(!pins.drop_authors(&HashSet::from([Uuid::from_u128(99)])));
    assert!(pins.drop_authors(&HashSet::from([SYSTEM])));
    assert_eq!(pins.pins, []);
}
