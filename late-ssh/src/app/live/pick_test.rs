use chrono::{DateTime, TimeZone, Utc};
use uuid::Uuid;

use super::*;

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 28, 14, 0, 0).unwrap()
}

fn at(secs: i64) -> DateTime<Utc> {
    t0() + chrono::Duration::seconds(secs)
}

fn candidate(source: LiveSource, secs: i64) -> LiveCandidate {
    LiveCandidate {
        source,
        updated: at(secs),
    }
}

fn up(source: LiveSource, secs: i64) -> Option<Featured> {
    Some(Featured {
        source,
        since: at(secs),
    })
}

/// One busy stretch from the stamps alone, as a session that just connected
/// sees it at each moment: each source goes up in the order it happened,
/// keeps its minimum (a track's is the whole five minutes), and the last
/// one up comes down `LIVE_MAX_UP` after it went up.
#[test]
fn the_queue_hands_over_at_each_minimum_oldest_first() {
    let track = LiveSource::BoothTrack(Uuid::from_u128(1));
    let chess = LiveSource::DailyMatch(Uuid::from_u128(2));
    let pool = LiveSource::DailyMatch(Uuid::from_u128(3));
    let candidates = [
        candidate(track, 0),
        candidate(chess, 30),
        candidate(pool, 100),
    ];
    let pick = |secs| pick_queued(None, &candidates, at(secs));

    assert_eq!(pick(-1), None, "nothing has happened yet");
    assert_eq!(pick(0), up(track, 0));
    assert_eq!(
        pick(299),
        up(track, 0),
        "the track keeps its five minutes though two moves wait"
    );
    assert_eq!(pick(300), up(chess, 300), "then the move, oldest first");
    assert_eq!(pick(359), up(chess, 300), "which keeps its minute");
    assert_eq!(pick(360), up(pool, 360));
    assert_eq!(pick(659), up(pool, 360), "nothing waiting: it stays");
    assert_eq!(pick(660), None, "five minutes up, and the strip comes down");
}

/// Booth tracks wait in their own lane, and the strip takes from it first:
/// a track queued after a move and a stream goes up ahead of both, without
/// cutting short what is up, and the rest carry on in order once the track
/// has had its five minutes.
#[test]
fn a_booth_track_goes_up_ahead_of_everything_else_waiting() {
    let chess = LiveSource::DailyMatch(Uuid::from_u128(1));
    let pool = LiveSource::DailyMatch(Uuid::from_u128(2));
    let stream = LiveSource::Stream(Uuid::from_u128(3));
    let track = LiveSource::BoothTrack(Uuid::from_u128(4));
    let candidates = [
        candidate(chess, 0),
        candidate(pool, 10),
        candidate(stream, 20),
        candidate(track, 30),
    ];
    let pick = |secs| pick_queued(None, &candidates, at(secs));

    assert_eq!(pick(59), up(chess, 0), "what is up keeps its minute");
    assert_eq!(
        pick(60),
        up(track, 60),
        "the track goes ahead of the move and the stream that waited longer"
    );
    assert_eq!(pick(359), up(track, 60), "and keeps its five minutes");
    assert_eq!(pick(360), up(pool, 360), "then the rest, oldest first");
    assert_eq!(pick(420), up(stream, 420));
}

/// A stream that goes live waits its turn in its lane behind the booth
/// track that is up, then keeps its own two minutes before handing over.
#[test]
fn a_stream_going_live_waits_its_turn_and_keeps_two_minutes() {
    let track = LiveSource::BoothTrack(Uuid::from_u128(1));
    let stream = LiveSource::Stream(Uuid::from_u128(2));
    let chess = LiveSource::DailyMatch(Uuid::from_u128(3));
    let candidates = [
        candidate(track, 0),
        candidate(stream, 10),
        candidate(chess, 20),
    ];
    let pick = |secs| pick_queued(None, &candidates, at(secs));

    assert_eq!(pick(299), up(track, 0), "the track keeps its five minutes");
    assert_eq!(pick(300), up(stream, 300), "the stream went live first");
    assert_eq!(pick(419), up(stream, 300), "and keeps its two minutes");
    assert_eq!(pick(420), up(chess, 420));
}

/// A burst of booth tracks: each gets its five minutes in turn, and the ones
/// that would have waited past `LIVE_MAX_WAIT` are dropped rather than shown
/// late.
#[test]
fn an_entry_that_waited_too_long_is_dropped() {
    let track = |n: i64| LiveSource::BoothTrack(Uuid::from_u128(n as u128));
    let candidates: Vec<LiveCandidate> = (0..7).map(|n| candidate(track(n), n * 10)).collect();
    let pick = |secs| pick_queued(None, &candidates, at(secs));

    assert_eq!(pick(300), up(track(1), 300));
    assert_eq!(
        pick(600),
        up(track(2), 600),
        "waited 580s, under ten minutes"
    );
    assert_eq!(
        pick(899),
        up(track(2), 600),
        "and it keeps its five minutes"
    );
    assert_eq!(
        pick(900),
        None,
        "the other four waited past ten minutes: dropped, so nothing takes over"
    );
}

/// The replay reads only each candidate's latest stamp, so a match that
/// moves again rewrites the history. A session keeps what it has up for its
/// minimum, then follows the replay.
#[test]
fn a_session_keeps_its_minimum_when_a_match_moves_again() {
    let (a, b) = (
        LiveSource::DailyMatch(Uuid::from_u128(1)),
        LiveSource::DailyMatch(Uuid::from_u128(2)),
    );
    let before = [candidate(a, 0), candidate(b, 10)];
    let showing = pick_queued(None, &before, at(5));
    assert_eq!(showing, up(a, 0));

    // A moves again at 30: the replay now reads B from 10, then A.
    let after = [candidate(a, 30), candidate(b, 10)];
    assert_eq!(pick_queued(None, &after, at(30)), up(b, 10));
    assert_eq!(
        pick_queued(showing, &after, at(59)),
        showing,
        "the session keeps A its minute"
    );
    assert_eq!(
        pick_queued(showing, &after, at(60)),
        up(b, 60),
        "then follows the replay"
    );

    // What the session had up is gone (the track was skipped): no hold.
    assert_eq!(pick_queued(showing, &[candidate(b, 10)], at(20)), up(b, 20));
}
