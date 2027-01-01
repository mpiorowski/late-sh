use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use late_core::models::bulletin::{BulletinEntry, BulletinKind};

use super::{Ink, Quiet, SETTLE, boundary, floor, is_command, lay_out, pop_due, unread};
use crate::app::common::primitives::Screen;

/// A moment in January 2027, UTC.
fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2027, 1, day, hour, minute, 0)
        .single()
        .expect("a real moment")
}

/// New to an account is after its mark, and never before the account
/// existed or more than a week back: an account with no mark starts at its
/// own first day, an old one at the week.
#[test]
fn the_floor_is_the_mark_held_inside_the_account_and_the_week() {
    let now = at(20, 12, 0);
    let week = at(13, 12, 0);
    for (mark, account_created, expected, why) in [
        (None, at(1, 0, 0), week, "an old account with no mark"),
        (None, at(18, 9, 0), at(18, 9, 0), "a new account"),
        (Some(at(19, 18, 5)), at(1, 0, 0), at(19, 18, 5), "a mark"),
        (
            Some(at(2, 0, 0)),
            at(1, 0, 0),
            week,
            "a mark older than a week",
        ),
        (
            Some(at(15, 0, 0)),
            at(18, 9, 0),
            at(18, 9, 0),
            "a mark from before the account's day",
        ),
    ] {
        assert_eq!(floor(mark, account_created, now), expected, "{why}");
    }
}

/// The pop is at 18:15 UTC: before it the day's boundary is yesterday's.
#[test]
fn the_boundary_is_the_last_quarter_past_six_in_the_evening_utc() {
    for (now, expected) in [
        (at(20, 18, 14), at(19, 18, 15)),
        (at(20, 18, 15), at(20, 18, 15)),
        (at(20, 23, 30), at(20, 18, 15)),
        (at(21, 0, 10), at(20, 18, 15)),
    ] {
        assert_eq!(boundary(now), expected, "at {now}");
    }
}

/// A pop is owed for news posted by the last pop time and not yet read.
/// News posted after it waits for the next one, but counts as unread at
/// once. What the house posts on the hour (the award roll, a vote call, a
/// few minutes past 18:00) makes that evening's pop.
#[test]
fn a_pop_is_due_for_unread_news_posted_by_the_pop_time() {
    let morning = at(20, 9, 0);
    let on_the_hour = at(20, 18, 4);
    let evening = at(20, 19, 0);
    let stamps = [evening, on_the_hour, morning];
    let read_yesterday = at(19, 18, 15);
    for (floor, now, due, count, why) in [
        (read_yesterday, at(20, 17, 0), false, 1, "before the time"),
        (read_yesterday, at(20, 18, 14), false, 2, "a minute before"),
        (read_yesterday, at(20, 18, 15), true, 2, "on the time"),
        (
            morning,
            at(20, 18, 15),
            true,
            1,
            "the house's six o'clock post makes this evening's pop",
        ),
        (
            read_yesterday,
            at(20, 20, 0),
            true,
            3,
            "after it, with more since",
        ),
        (
            on_the_hour,
            at(20, 20, 0),
            false,
            1,
            "the day's read, the evening's waits",
        ),
        (
            on_the_hour,
            at(21, 18, 15),
            true,
            1,
            "the evening's, a day on",
        ),
        (evening, at(21, 18, 15), false, 0, "all read"),
    ] {
        let posted: Vec<DateTime<Utc>> = stamps.iter().copied().filter(|s| *s <= now).collect();
        assert_eq!(pop_due(&posted, floor, now), due, "{why}");
        assert_eq!(unread(&posted, floor), count, "{why}");
    }
}

fn quiet_on(screen: Screen) -> Quiet {
    Quiet {
        opening_done: true,
        overlay_open: false,
        composing: false,
        watching: false,
        away: false,
        idle: SETTLE,
        screen,
    }
}

/// A pop lands only on the Clubhouse and Home, and only with nothing open,
/// typed, watched, or just touched, on a session that is here.
#[test]
fn a_pop_takes_a_quiet_clubhouse_or_home_and_nothing_else() {
    let takes: Vec<Screen> = [
        Screen::Dashboard,
        Screen::Arcade,
        Screen::Games,
        Screen::Lateania,
        Screen::Rebels,
        Screen::Nethack,
        Screen::Dcss,
        Screen::Brogue,
        Screen::Dopewars,
        Screen::Bashquest,
        Screen::Codekeep,
        Screen::Zork,
        Screen::Usurper,
        Screen::GreenDragon,
        Screen::Darkroom,
        Screen::Artboard,
        Screen::Profiles,
        Screen::Leaderboard,
        Screen::Calendars,
        Screen::Clubhouse,
        Screen::Nightcap,
        Screen::City,
        Screen::DailyMatch,
        Screen::HouseTable,
        Screen::Realm,
        Screen::Scratchpad,
    ]
    .into_iter()
    .filter(|screen| quiet_on(*screen).holds())
    .collect();
    assert_eq!(takes, [Screen::Dashboard, Screen::Clubhouse]);

    let home = quiet_on(Screen::Dashboard);
    for (busy, why) in [
        (
            Quiet {
                opening_done: false,
                ..home
            },
            "the splash or the tour",
        ),
        (
            Quiet {
                overlay_open: true,
                ..home
            },
            "a modal",
        ),
        (
            Quiet {
                composing: true,
                ..home
            },
            "a draft",
        ),
        (
            Quiet {
                watching: true,
                ..home
            },
            "a video or a voice room",
        ),
        (Quiet { away: true, ..home }, "an empty chair"),
        (
            Quiet {
                idle: SETTLE - Duration::from_millis(1),
                ..home
            },
            "a hand on the keys",
        ),
    ] {
        assert!(!busy.holds(), "{why} holds the pop");
    }
}

fn entry(kind: BulletinKind, created: DateTime<Utc>, author: &str, body: &str) -> BulletinEntry {
    BulletinEntry {
        kind,
        created,
        author: author.to_string(),
        body: body.to_string(),
    }
}

/// The whole modal: the operator's announcements on top, then the house's
/// headlines, newest first in each, every entry dated in UTC and the ones
/// after the floor marked new.
#[test]
fn the_bulletin_lists_announcements_then_the_house_and_marks_what_is_new() {
    let entries = [
        entry(
            BulletinKind::FieldCleared,
            at(20, 14, 5),
            "graybeard",
            "The field is cleared!",
        ),
        entry(
            BulletinKind::Announcement,
            at(20, 9, 30),
            "mat",
            "Voice rooms are live.\nTry /voice.",
        ),
        entry(
            BulletinKind::AwardRoll,
            at(19, 0, 0),
            "graybeard",
            "The December awards are in!",
        ),
        entry(
            BulletinKind::Announcement,
            at(18, 21, 0),
            "mat",
            "Maintenance tonight.",
        ),
    ];
    let text: Vec<String> = lay_out(&entries, at(19, 18, 0))
        .iter()
        .map(|line| {
            line.iter()
                .map(|span| span.text.as_str())
                .collect::<String>()
        })
        .collect();
    assert_eq!(
        text,
        [
            "",
            "ANNOUNCEMENTS",
            "",
            "@mat · Jan 20 09:30 UTC · new",
            "Voice rooms are live.",
            "Try /voice.",
            "",
            "@mat · Jan 18 21:00 UTC",
            "Maintenance tonight.",
            "",
            "AROUND THE HOUSE",
            "",
            "Jan 20 14:05 UTC · new",
            "The field is cleared!",
            "",
            "Jan 19 00:00 UTC",
            "The December awards are in!",
        ]
    );

    let empty = lay_out(&[], at(19, 18, 0));
    assert_eq!(
        empty
            .iter()
            .flatten()
            .map(|span| (span.text.as_str(), span.ink))
            .collect::<Vec<_>>(),
        [("Nothing on the bulletin this week.", Ink::Faint)]
    );
}

#[test]
fn the_command_is_the_bare_word() {
    assert!(is_command("/bulletin"));
    assert!(is_command("  /bulletin  "));
    assert!(!is_command("/bulletins"));
    assert!(!is_command("/bulletin now"));
    assert!(!is_command("bulletin"));
}
