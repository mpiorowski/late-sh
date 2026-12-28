use super::VideoBlurb;
use crate::test_utils::test_db;

/// A video nobody asked about has no answer; one with nothing to say has
/// one, so it is never asked about again; and the first answer kept stays.
#[tokio::test]
async fn an_answer_is_kept_once_and_nothing_is_an_answer() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let find = async |id: &str| VideoBlurb::find(&client, id).await.expect("find");
    let about = VideoBlurb::About("A tour of a very small kitchen.".to_string());

    assert_eq!(find("aaaaaaaaaaa").await, None);

    about.keep(&client, "aaaaaaaaaaa").await.expect("keep");
    VideoBlurb::Nothing
        .keep(&client, "bbbbbbbbbbb")
        .await
        .expect("keep nothing");
    VideoBlurb::About("Something else.".to_string())
        .keep(&client, "aaaaaaaaaaa")
        .await
        .expect("keep again");

    assert_eq!(find("aaaaaaaaaaa").await, Some(about));
    assert_eq!(find("bbbbbbbbbbb").await, Some(VideoBlurb::Nothing));
}
