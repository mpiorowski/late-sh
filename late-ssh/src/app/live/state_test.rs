use chrono::{TimeZone, Utc};
use uuid::Uuid;

use super::*;

/// One evening on the strip, from the stamps alone: a booth track and a
/// daily move take turns in the order they happened, each for its minimum
/// (the track's is its whole five minutes),
/// the match's result joins the queue when it ends and opens nothing, and
/// the strip comes down when nothing is left. Each is fresh, drawn with its
/// picture, for its minimum, and its one row after.
#[test]
fn a_track_a_match_and_its_result_take_turns_then_the_strip_comes_down() {
    let t0 = Utc.with_ymd_and_hms(2026, 9, 29, 21, 0, 0).unwrap();
    let track = LiveSource::BoothTrack(Uuid::from_u128(1));
    let chess = LiveSource::DailyMatch(Uuid::from_u128(2));
    let result = LiveSource::DailyResult(Uuid::from_u128(2));
    let candidate = |source, secs: i64| LiveCandidate {
        source,
        updated: t0 + chrono::Duration::seconds(secs),
    };
    let playing = [candidate(chess, 20), candidate(track, 0)];
    let finished = [candidate(result, 330), candidate(track, 0)];
    let mut live = LiveState::new();
    let mut step = |candidates: &[LiveCandidate], secs: u64| {
        let changed = live.refresh(candidates, t0 + chrono::Duration::seconds(secs as i64));
        (changed, live.showing(), live.opens(), live.fresh())
    };

    assert_eq!(
        step(&playing, 5),
        (true, Some(track), Some(track), true),
        "the track somebody queued goes up"
    );
    assert_eq!(
        step(&playing, 299),
        (false, Some(track), Some(track), true),
        "the chess move waits out the track's five minutes, its picture up throughout"
    );
    assert_eq!(
        step(&playing, 300),
        (true, Some(chess), Some(chess), true),
        "then takes the strip"
    );
    assert_eq!(
        step(&finished, 330),
        (true, Some(result), None, true),
        "the match ends: its result takes its place and opens nothing"
    );
    assert_eq!(
        step(&finished, 389),
        (false, Some(result), None, true),
        "inside its minute it keeps its picture"
    );
    assert_eq!(
        step(&finished, 390),
        (true, Some(result), None, false),
        "a minute on, it folds to its row"
    );
    assert_eq!(
        step(&finished, 629),
        (false, Some(result), None, false),
        "nothing waiting: it stays"
    );
    assert_eq!(
        step(&finished, 630),
        (true, None, None, false),
        "five minutes up and nothing is waiting"
    );
}
