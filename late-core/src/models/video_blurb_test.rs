use super::VideoBlurb;
use crate::test_utils::test_db;
use chrono::{Duration, Utc};

/// The first to ask wins the claim and nobody else does while it is out; a
/// claim is not an answer; the answer, a line or nothing, is kept for good
/// and closes the claim.
#[tokio::test]
async fn one_asker_wins_the_claim_and_its_answer_is_kept() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let find = async |id: &str| VideoBlurb::find(&client, id).await.expect("find");
    let claim = async |id: &str| {
        VideoBlurb::claim(&client, id, Utc::now() - Duration::minutes(10))
            .await
            .expect("claim")
    };
    let about = VideoBlurb::About("A tour of a very small kitchen.".to_string());

    assert_eq!(find("aaaaaaaaaaa").await, None);
    assert!(claim("aaaaaaaaaaa").await);
    assert!(!claim("aaaaaaaaaaa").await);
    assert_eq!(find("aaaaaaaaaaa").await, None);

    about.answer(&client, "aaaaaaaaaaa").await.expect("answer");
    assert!(claim("bbbbbbbbbbb").await);
    VideoBlurb::Nothing
        .answer(&client, "bbbbbbbbbbb")
        .await
        .expect("answer nothing");
    VideoBlurb::About("Something else.".to_string())
        .answer(&client, "aaaaaaaaaaa")
        .await
        .expect("answer again");

    assert_eq!(find("aaaaaaaaaaa").await, Some(about));
    assert_eq!(find("bbbbbbbbbbb").await, Some(VideoBlurb::Nothing));
    assert!(!claim("aaaaaaaaaaa").await);
    assert!(!claim("bbbbbbbbbbb").await);
}

/// A claim nobody answered can be taken again once it is stale, and counts
/// once toward the day however often it is taken.
#[tokio::test]
async fn a_stale_claim_is_taken_again_and_counted_once() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let day_start = Utc::now() - Duration::hours(1);
    let claimed = async || {
        VideoBlurb::claimed_since(&client, day_start)
            .await
            .expect("count")
    };

    assert_eq!(claimed().await, 0);
    assert!(
        VideoBlurb::claim(&client, "ccccccccccc", Utc::now() - Duration::minutes(10))
            .await
            .expect("claim")
    );
    assert_eq!(claimed().await, 1);

    // Stale as of a moment from now: the claim above is older than that.
    assert!(
        VideoBlurb::claim(&client, "ccccccccccc", Utc::now() + Duration::minutes(1))
            .await
            .expect("claim again")
    );
    assert_eq!(claimed().await, 1);
    assert_eq!(
        VideoBlurb::claimed_since(&client, Utc::now() + Duration::minutes(1))
            .await
            .expect("count later"),
        0
    );
}
