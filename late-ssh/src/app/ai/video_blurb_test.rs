use late_core::db::{Db, DbConfig};
use late_core::models::video_blurb::VideoBlurb;

use super::{Resolution, VideoBlurbEvent, VideoBlurbService, one_line};
use crate::app::ai::svc::AiService;
use crate::app::audio::youtube::{VideoText, YoutubeClient};
use crate::test_helpers::new_test_db;

/// A model that always answers `reply`.
async fn model_saying(reply: &'static str) -> AiService {
    let app = axum::Router::new().route(
        "/v1beta/models/{call}",
        axum::routing::post(move || async move {
            axum::Json(serde_json::json!({
                "candidates": [{"content": {"parts": [{"text": reply}]}}]
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    AiService::at_endpoint(true, Some("test-key".to_string()), format!("http://{addr}"))
}

#[test]
fn one_line_is_one_row_of_words_and_never_a_link() {
    assert_eq!(
        one_line("  A tour\nof a\u{1b} small   kitchen. "),
        Some("A tour of a small kitchen.".to_string())
    );
    assert_eq!(one_line(" \n "), None);
    assert_eq!(one_line("Deals at https://example.com today"), None);
    assert_eq!(one_line("Deals at WWW.example.com today"), None);
    assert_eq!(
        one_line("Diagrams drawn in draw.io, start to finish."),
        Some("Diagrams drawn in draw.io, start to finish.".to_string())
    );
    let cut = one_line(&"word ".repeat(60)).expect("a long line");
    assert_eq!(cut.chars().count(), 140);
    assert!(cut.ends_with('…'), "{cut}");
}

/// The model's sentence is the video's line, and an empty one says the
/// description had nothing in it.
#[tokio::test]
async fn the_model_writes_the_line_or_says_there_is_none() {
    let text = VideoText {
        title: "Kitchen tour".to_string(),
        description: "I show you round my kitchen.".to_string(),
    };
    let write = async |reply: &'static str| {
        // Writing a line touches no database: the inert pool.
        let db = Db::new(&DbConfig::default()).expect("inert pool");
        VideoBlurbService::new(db, model_saying(reply).await, YoutubeClient::new(None))
            .write(&text)
            .await
            .expect("write")
    };

    assert_eq!(
        write(r#"{"blurb": "A walk round a small kitchen."}"#).await,
        VideoBlurb::About("A walk round a small kitchen.".to_string())
    );
    assert_eq!(write(r#"{"blurb": ""}"#).await, VideoBlurb::Nothing);
}

/// A video asked about before is answered from what was kept, with no AI
/// and no YouTube key; one never asked about is refused, not failed.
#[tokio::test]
async fn a_kept_line_is_served_without_the_apis() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    assert!(
        VideoBlurb::claim(&client, "kept", chrono::Utc::now())
            .await
            .expect("claim")
    );
    VideoBlurb::About("A small kitchen.".to_string())
        .answer(&client, "kept")
        .await
        .expect("answer");
    let service = VideoBlurbService::new(
        test_db.db.clone(),
        AiService::new(false, None),
        YoutubeClient::new(None),
    );
    let mut events = service.subscribe();

    service.request("kept".to_string());
    let event = tokio::time::timeout(std::time::Duration::from_secs(5), events.recv())
        .await
        .expect("event before timeout")
        .expect("channel open");
    assert_eq!(
        event,
        VideoBlurbEvent {
            video_id: "kept".to_string(),
            blurb: "A small kitchen.".to_string(),
        }
    );
    assert!(matches!(
        service.resolve_inner("new").await.expect("resolve"),
        Resolution::Unavailable
    ));
}

/// A video whose claim is out is left to whoever holds it: no call is made
/// here, and there is nothing to say yet.
#[tokio::test]
async fn a_video_claimed_elsewhere_is_not_asked_about_again() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    assert!(
        VideoBlurb::claim(&client, "held", chrono::Utc::now())
            .await
            .expect("claim")
    );
    let service = VideoBlurbService::new(
        test_db.db.clone(),
        model_saying(r#"{"blurb": "Never asked for."}"#).await,
        YoutubeClient::new(Some("key".to_string())),
    );

    assert!(matches!(
        service.resolve_inner("held").await.expect("resolve"),
        Resolution::ClaimedElsewhere
    ));
    assert_eq!(VideoBlurb::find(&client, "held").await.expect("find"), None);
}
