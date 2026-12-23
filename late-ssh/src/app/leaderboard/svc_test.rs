use super::*;
use late_core::db::{Db, DbConfig};
use late_core::models::leaderboard::RankedEntry;
use uuid::Uuid;

/// The refresh loop's gate. These assert the observable contract: a service
/// nobody is watching does no leaderboard work, and one live session is enough
/// to turn it back on. No DB access is needed to exercise the gate itself.
fn inert_service() -> LeaderboardService {
    let db = Db::new(&DbConfig::default()).expect("inert pool");
    LeaderboardService::new(db)
}

#[test]
fn skips_refresh_when_nobody_is_watching() {
    let service = inert_service();

    assert!(
        !service.has_subscribers(),
        "a service with no sessions attached must not refresh"
    );
}

#[test]
fn refreshes_while_a_session_is_watching() {
    let service = inert_service();
    let session = service.subscribe();

    assert!(
        service.has_subscribers(),
        "one subscribed session must be enough to keep the loop refreshing"
    );

    drop(session);

    assert!(
        !service.has_subscribers(),
        "the loop must go quiet again once the last session disconnects"
    );
}

/// The trap that made every new session render empty leaderboard panels:
/// `watch::Sender::subscribe` records the *current* version as already seen, so
/// `has_changed()` is false against a snapshot that is sitting right there.
/// `tick.rs` only copies on `has_changed()`, which is why `App::new` has to seed
/// from `borrow()` instead of waiting for the next send.
#[test]
fn subscribing_does_not_report_the_published_snapshot_as_changed() {
    let service = inert_service();
    let mut session = service.subscribe();

    assert!(
        !session.has_changed().expect("sender is alive"),
        "a fresh subscriber must not be relied on to report existing data as changed"
    );
    assert!(
        session.borrow_and_update().today_champions.is_empty(),
        "borrow is the only way to reach the seeded snapshot"
    );
}

#[test]
fn initial_snapshot_is_retained_without_subscribers() {
    let service = inert_service();
    let expected = RankedEntry {
        username: "first-player".to_string(),
        user_id: Uuid::from_u128(1),
        value: 42,
        rank: 1,
        note: None,
    };

    service.publish(LeaderboardData {
        monthly_chip_earners: vec![expected.clone()],
        ..LeaderboardData::default()
    });
    let session = service.subscribe();
    let snapshot = session.borrow();
    let actual = snapshot
        .monthly_chip_earners
        .first()
        .expect("published entry retained");

    assert_eq!(snapshot.monthly_chip_earners.len(), 1);
    assert_eq!(actual.username, expected.username);
    assert_eq!(actual.user_id, expected.user_id);
    assert_eq!(actual.value, expected.value);
    assert_eq!(actual.rank, expected.rank);
}

#[test]
fn timer_wake_refreshes_whenever_anyone_is_watching() {
    assert!(should_refresh(Wake::Timer, true, None));
    assert!(should_refresh(
        Wake::Timer,
        true,
        Some(Duration::from_secs(0))
    ));
}

#[test]
fn no_wake_refreshes_without_subscribers() {
    assert!(!should_refresh(Wake::Timer, false, None));
    assert!(!should_refresh(Wake::Connect, false, None));
}

#[test]
fn connecting_to_a_stale_snapshot_earns_a_refresh() {
    // The quiet-server case: the loop skipped every pass while nobody was on, so
    // the first session back seeds from whatever the last one left behind.
    assert!(
        should_refresh(Wake::Connect, true, None),
        "a process that has never refreshed must rebuild for its first session"
    );
    assert!(
        should_refresh(Wake::Connect, true, Some(REFRESH_INTERVAL)),
        "a snapshot exactly one interval old has aged out"
    );
}

#[test]
fn connecting_to_a_warm_snapshot_costs_no_queries() {
    // The busy-server case, and the reason the connect path is age-bounded: this
    // fires once per session, so an unbounded version would put the refresh back
    // on the hot path that #474 took it off.
    assert!(!should_refresh(
        Wake::Connect,
        true,
        Some(Duration::from_secs(0))
    ));
    assert!(!should_refresh(
        Wake::Connect,
        true,
        Some(REFRESH_INTERVAL - Duration::from_millis(1))
    ));
}

#[test]
fn refresh_interval_stays_coarse() {
    // Guards the 2026-07-26 fix: this loop was 13% of all DB execution time at
    // 30s. If a future change wants it hot again, the chip-balance path in
    // app/tick.rs and the SCALE.md ranking both need revisiting first.
    assert!(
        REFRESH_INTERVAL >= Duration::from_secs(60),
        "leaderboard refresh is a background timer, not a live feed"
    );
}

fn month(year: i32, month: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, 1).expect("valid month")
}

/// The award snapshot gate: the periodic tick must query the DB only at startup,
/// on a UTC month rollover, or on the daily fallback.
#[test]
fn award_snapshot_runs_at_startup() {
    assert!(should_snapshot_awards(month(2026, 8), None));
}

#[test]
fn award_snapshot_runs_when_the_month_rolls_over() {
    // Last pass wrote July, the clock now says August is the previous month:
    // run regardless of how recently the last pass ran.
    assert!(should_snapshot_awards(
        month(2026, 8),
        Some((month(2026, 7), Duration::from_secs(60)))
    ));
}

#[test]
fn award_snapshot_skips_a_warm_same_month_pass() {
    assert!(!should_snapshot_awards(
        month(2026, 8),
        Some((
            month(2026, 8),
            AWARD_SNAPSHOT_FALLBACK - Duration::from_secs(1)
        ))
    ));
}

#[test]
fn award_snapshot_falls_back_to_daily() {
    assert!(should_snapshot_awards(
        month(2026, 8),
        Some((month(2026, 8), AWARD_SNAPSHOT_FALLBACK))
    ));
}

fn utc(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(2026, 9, day)
        .and_then(|d| d.and_hms_opt(hour, minute, 0))
        .expect("valid time")
        .and_utc()
}

#[test]
fn award_roll_waits_for_the_posting_hour_on_the_first() {
    assert!(!award_roll_due(utc(1, 0, 5)));
    assert!(!award_roll_due(utc(1, AWARD_ROLL_HOUR_UTC - 1, 59)));
    assert!(award_roll_due(utc(1, AWARD_ROLL_HOUR_UTC, 0)));
}

#[test]
fn award_roll_catches_up_after_the_first() {
    // A process that was down at the posting hour still posts the next day.
    assert!(award_roll_due(utc(2, 0, 0)));
    assert!(award_roll_due(utc(15, 3, 0)));
}

#[test]
fn previous_utc_month_steps_back_within_a_year() {
    let today = NaiveDate::from_ymd_opt(2026, 9, 1).expect("valid date");
    assert_eq!(previous_utc_month(today), month(2026, 8));
}

#[test]
fn previous_utc_month_crosses_the_year_boundary() {
    let today = NaiveDate::from_ymd_opt(2026, 1, 15).expect("valid date");
    assert_eq!(previous_utc_month(today), month(2025, 12));
}

fn at(day: u32, hour: u32, second: u32) -> DateTime<Utc> {
    use chrono::TimeZone;
    let (month, day) = match day {
        0 => (8, 31),
        day => (9, day),
    };
    Utc.with_ymd_and_hms(2026, month, day, hour, 0, second)
        .single()
        .expect("fixture time")
}

#[test]
fn late_time_checkpoints_one_continuous_stretch_of_activity() {
    let tracker = OnlineTimeTracker::default();
    let user_id = Uuid::from_u128(10);
    let secs = chrono::Duration::seconds;
    // At the keys on the last evening of August.
    let start = at(0, 23, 0);
    let august = month(2026, 8);
    let september = month(2026, 9);
    let span = |month_start, span_start, span_end| OnlineTimeIncrement {
        user_id,
        month_start,
        span_start,
        span_end,
    };

    tracker.note_active(user_id, start, start + secs(6));
    // A second session reporting the same seconds adds nothing.
    tracker.note_active(user_id, start + secs(2), start + secs(5));
    tracker.note_active(user_id, start + secs(6), start + secs(10));
    let first = tracker.begin_batch().expect("first checkpoint");
    assert!(!first.was_retry);
    assert_eq!(
        first.batch.increments,
        vec![span(august, start, start + secs(10))]
    );

    // Half a second of clock drift does not break the stretch.
    let drift = chrono::Duration::milliseconds(500);
    tracker.note_active(user_id, start + secs(10) + drift, start + secs(15));
    let retry = tracker.begin_batch().expect("retained uncertain batch");
    assert!(retry.was_retry);
    assert_eq!(retry.batch.id, first.batch.id);
    assert_eq!(retry.batch.increments, first.batch.increments);

    tracker.acknowledge(retry.batch.id);
    let follow_up = tracker
        .begin_batch()
        .expect("time accrued while batch was uncertain");
    assert_eq!(
        follow_up.batch.increments,
        vec![span(august, start + secs(10), start + secs(15))],
        "the next span starts where the checkpoint left off"
    );
    tracker.acknowledge(follow_up.batch.id);

    // Across midnight at a month's end: each month gets its own seconds.
    let midnight = at(1, 0, 0);
    tracker.note_active(user_id, midnight - secs(10), midnight + secs(20));
    let across = tracker.begin_batch().expect("the stretch across midnight");
    assert_eq!(
        across.batch.increments,
        vec![
            span(august, midnight - secs(10), midnight),
            span(september, midnight, midnight + secs(20)),
        ]
    );
    tracker.acknowledge(across.batch.id);
    tracker.note_active(user_id, midnight + secs(20), midnight + secs(45));
    let next = tracker.begin_batch().expect("a September segment");
    assert_eq!(
        next.batch.increments,
        vec![span(september, midnight + secs(20), midnight + secs(45))]
    );
    tracker.acknowledge(next.batch.id);

    assert!(
        tracker.begin_batch().is_none(),
        "an idle user has nothing to flush"
    );
}

/// Two stretches with a gap between them are reported as two spans: the
/// flush credits a span's whole wall clock, so the idle gap must not be
/// inside one.
#[test]
fn late_time_leaves_the_idle_gap_between_two_stretches_out() {
    let tracker = OnlineTimeTracker::default();
    let user_id = Uuid::from_u128(11);
    let secs = chrono::Duration::seconds;
    let start = at(2, 12, 0);
    let september = month(2026, 9);

    tracker.note_active(user_id, start, start + secs(10));
    tracker.note_active(user_id, start + secs(20), start + secs(25));

    let batch = tracker.begin_batch().expect("two stretches");
    let span = |from: i64, to: i64| OnlineTimeIncrement {
        user_id,
        month_start: september,
        span_start: start + secs(from),
        span_end: start + secs(to),
    };
    assert_eq!(batch.batch.increments, vec![span(0, 10), span(20, 25)]);
}

/// Two sessions report on their own clocks, so the later span can land
/// first: an IRC message's five minutes, then the seconds a TUI session had
/// just finished. Either order credits the same stretch.
#[test]
fn late_time_counts_the_same_whichever_report_lands_first() {
    let user_id = Uuid::from_u128(12);
    let secs = chrono::Duration::seconds;
    let start = at(2, 12, 0);
    let reports = [
        (start, start + secs(6)),
        (start + secs(5), start + secs(305)),
    ];
    let credited = |order: [usize; 2]| {
        let tracker = OnlineTimeTracker::default();
        for index in order {
            let (span_start, span_end) = reports[index];
            tracker.note_active(user_id, span_start, span_end);
        }
        tracker.begin_batch().expect("one stretch").batch.increments
    };
    let whole = vec![OnlineTimeIncrement {
        user_id,
        month_start: month(2026, 9),
        span_start: start,
        span_end: start + secs(305),
    }];

    assert_eq!(credited([0, 1]), whole);
    assert_eq!(credited([1, 0]), whole);
}

fn placement(username: &str, category: &str, rank: i32, score_value: i64) -> AwardRollEntry {
    AwardRollEntry {
        username: username.to_string(),
        category: category.to_string(),
        rank,
        score_value,
    }
}

/// The whole #lounge roll from a fixed month: boards in badge order whatever
/// order the rows came in, medals in rank order, a shared first place shown
/// twice, the gallery's prizes, the single-holder awards (Late Time, Top
/// Drinkers) worded as such, and
/// a board nobody placed on (Snake) left out.
#[test]
fn award_roll_body_reads_as_one_message_per_month() {
    let roll = AwardRoll {
        period_month: month(2026, 9),
        entries: vec![
            placement("mira", "top_chips", 1, 120_500),
            placement("ada", "arcade_wins", 1, 340),
            placement("kai", "arcade_wins", 1, 340),
            placement("rex", "tetris", 1, 45_000),
            placement("ada", "artboard", 1, 12),
            placement("owl", "late_time", 1, 133_979_000),
            placement("barfly", "top_drinkers", 1, 12_400),
            placement("bo", "top_chips", 2, 98_000),
            placement("zed", "twenty_forty_eight", 2, 2_048),
            placement("kai", "artboard", 2, 9),
            placement("cy", "top_chips", 3, 50_000),
        ],
    };

    assert_eq!(
        award_roll_body(&roll),
        "\u{1F3C6} The September 2026 awards are in! Winners wear their badges all October.\n\
         Arcade Wins: \u{1F947} @ada 340 pts \u{00B7} \u{1F947} @kai 340 pts\n\
         Top Chips: \u{1F947} @mira 120,500 chips \u{00B7} \u{1F948} @bo 98,000 chips \u{00B7} \u{1F949} @cy 50,000 chips\n\
         Lateris: \u{1F947} @rex 45,000\n\
         2048: \u{1F948} @zed 2,048\n\
         Artboard Gallery: \u{1F947} @ada 12 applause (+40,000 chips) \u{00B7} \u{1F948} @kai 9 applause (+15,000 chips)\n\
         Late Time: \u{1F319} @owl with 37h 12m active\n\
         Top Drinkers: \u{1F37A} @barfly with 12,400 buzz\n\
         Congrats! Full standings on the Leaderboards page."
    );
}
