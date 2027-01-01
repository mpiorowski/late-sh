//! What the tables of the atlas hold to by themselves.

use chrono::{Duration, TimeZone, Utc};

use super::atlas::{AtlasBearings, AtlasWorld, AtlasWorldState};
use crate::test_utils::test_db;

/// The next number on a later day, and nothing else, until there is a fix.
#[tokio::test]
async fn a_bearing_out_of_turn_is_refused() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let start = Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap();
    let day = |days| (start + Duration::days(days)).date_naive();
    let tx = client.transaction().await.expect("tx");
    let world = AtlasWorld::raise_in_tx(&tx, 7, start).await;
    let world = world.expect("a world").id;
    let has = async || {
        let state = AtlasWorldState::find(&*tx, world).await;
        state.expect("state").bearings
    };
    let take = async |nth, days| {
        let taken = AtlasWorldState::take_bearing_in_tx(&tx, world, nth, day(days)).await;
        taken.expect("take")
    };
    let none = AtlasBearings {
        taken: 0,
        last: None,
        has_fix: false,
    };
    assert_eq!(has().await, none);
    assert!(!take(2, 1).await, "there is no first");
    assert!(take(1, 1).await);
    let one = AtlasBearings {
        taken: 1,
        last: Some(day(1)),
        has_fix: false,
    };
    for (nth, days) in [(1, 2), (2, 1), (2, 0), (3, 2)] {
        assert!(!take(nth, days).await, "number {nth} on day {days}");
        assert_eq!(has().await, one);
    }
    assert!(take(2, 3).await);

    assert!(
        AtlasWorldState::make_fix_in_tx(&tx, world)
            .await
            .expect("fix")
    );
    let fixed = AtlasBearings {
        taken: 2,
        last: Some(day(3)),
        has_fix: true,
    };
    assert_eq!(has().await, fixed);
    assert!(!take(3, 4).await, "it has its fix");
    assert!(
        !AtlasWorldState::make_fix_in_tx(&tx, world)
            .await
            .expect("fix")
    );
    assert_eq!(has().await, fixed);
}
