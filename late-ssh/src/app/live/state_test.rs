use std::time::{Duration, Instant};

use chrono::{TimeZone, Utc};
use uuid::Uuid;

use super::*;
use crate::app::live::pick::LIVE_AIM_WINDOW;

/// One evening on the strip, from the stamps alone: a booth track and a
/// daily move take turns in the order they happened, each for its minimum,
/// the match's result joins the queue when it ends and opens nothing, and
/// the strip comes down when nothing is left. Each is fresh, drawn with its
/// picture, for its minimum, and its one row after.
#[test]
fn a_track_a_match_and_its_result_take_turns_then_the_strip_comes_down() {
    let start = Instant::now();
    let t0 = Utc.with_ymd_and_hms(2026, 9, 29, 21, 0, 0).unwrap();
    let track = LiveSource::BoothTrack(Uuid::from_u128(1));
    let chess = LiveSource::DailyMatch(Uuid::from_u128(2));
    let result = LiveSource::DailyResult(Uuid::from_u128(2));
    let candidate = |source, secs: i64| LiveCandidate {
        source,
        updated: t0 + chrono::Duration::seconds(secs),
        aimed_at: None,
    };
    let playing = [candidate(chess, 20), candidate(track, 0)];
    let finished = [candidate(result, 150), candidate(track, 0)];
    let mut live = LiveState::new();
    let mut step = |candidates: &[LiveCandidate], secs: u64| {
        let changed = live.refresh(
            candidates,
            start + Duration::from_secs(secs),
            t0 + chrono::Duration::seconds(secs as i64),
        );
        (changed, live.showing(), live.opens(), live.fresh())
    };

    assert_eq!(
        step(&playing, 5),
        (true, Some(track), Some(track), true),
        "the track somebody queued goes up"
    );
    assert_eq!(
        step(&playing, 119),
        (false, Some(track), Some(track), true),
        "the chess move waits out the track's two minutes"
    );
    assert_eq!(
        step(&playing, 120),
        (true, Some(chess), Some(chess), true),
        "then takes the strip"
    );
    assert_eq!(
        step(&finished, 150),
        (true, Some(result), None, true),
        "the match ends: its result takes its place and opens nothing"
    );
    assert_eq!(
        step(&finished, 209),
        (false, Some(result), None, true),
        "inside its minute it keeps its picture"
    );
    assert_eq!(
        step(&finished, 210),
        (true, Some(result), None, false),
        "a minute on, it folds to its row"
    );
    assert_eq!(
        step(&finished, 449),
        (false, Some(result), None, false),
        "nothing waiting: it stays"
    );
    assert_eq!(
        step(&finished, 450),
        (true, None, None, false),
        "five minutes up and nothing is waiting"
    );
}

/// A shot being lined up is happening now, whatever the queue's clock says:
/// the table is fresh while the cue moves and folds back once it is still.
#[test]
fn a_shot_being_aimed_is_fresh_until_the_cue_is_still() {
    let start = Instant::now();
    let t0 = Utc.with_ymd_and_hms(2026, 9, 29, 21, 0, 0).unwrap();
    let pool = LiveSource::DailyMatch(Uuid::from_u128(3));
    let at = |secs: i64| t0 + chrono::Duration::seconds(secs);
    let resting = [LiveCandidate {
        source: pool,
        updated: t0,
        aimed_at: None,
    }];
    let aimed = [LiveCandidate {
        source: pool,
        updated: t0,
        aimed_at: Some(start + Duration::from_secs(90)),
    }];
    let mut live = LiveState::new();

    assert!(live.refresh(&resting, start, at(1)));
    assert!(live.fresh());
    assert!(live.refresh(&resting, start + Duration::from_secs(90), at(90)));
    assert!(!live.fresh(), "past its minute, one row");
    assert!(live.refresh(&aimed, start + Duration::from_secs(91), at(91)));
    assert!(live.fresh() && live.aiming(), "the cue moves: the picture");
    let still = start + Duration::from_secs(90) + LIVE_AIM_WINDOW;
    assert!(live.refresh(&aimed, still, at(99)));
    assert!(!live.fresh(), "the cue is still: one row again");
}
