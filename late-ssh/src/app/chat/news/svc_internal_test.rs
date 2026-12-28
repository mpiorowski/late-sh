use super::{
    ArticleExtraction, ThumbnailSlot, TweetIdentity, YoutubeSummary, awaits_fetch, display_author,
    handle_from_author_url, is_ai_blocklisted_url, is_youtube_url, land_thumbnail, plan_thumbnails,
    ready_thumbnails, truncate_for_chat, tweet_date_from_oembed_html, tweet_status_id,
    tweet_summary, tweet_text_from_oembed_html, tweet_title, video_stories,
};
use late_core::models::article::{Article, ArticleFeedItem};
use late_core::models::article_body::BodyStatus;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

/// The exact `html` X returns for a post with a video attached, entities and
/// all. Everything the card shows is parsed back out of this one string.
const OEMBED_HTML: &str = "<blockquote class=\"twitter-tweet\" data-dnt=\"true\"><p lang=\"en\" dir=\"ltr\">This is GPT-6 Astra.<br><br>Anything you can do on a computer, Astra can do for you. Fast. <a href=\"https://t.co/gDd0IsewJw\">pic.twitter.com/gDd0IsewJw</a></p>&mdash; OpenAI (@OpenAI) <a href=\"https://x.com/OpenAI/status/2095595741528125780?ref_src=twsrc%5Etfw\">September 3, 2026</a></blockquote>";

#[test]
fn youtube_url_detection_covers_common_hosts() {
    assert!(is_youtube_url("https://www.youtube.com/watch?v=abc"));
    assert!(is_youtube_url("https://youtu.be/abc"));
    assert!(is_youtube_url("https://m.youtube.com/watch?v=abc"));
    assert!(!is_youtube_url("https://vimeo.com/123"));
}

#[test]
fn ai_blocklist_covers_cyberspace_and_nothing_else() {
    assert!(is_ai_blocklisted_url("https://cyberspace.online/odd/post"));
    assert!(is_ai_blocklisted_url(
        "https://api.cyberspace.online/v1/posts"
    ));
    assert!(!is_ai_blocklisted_url(
        "https://example.com/cyberspace.online"
    ));
    assert!(!is_ai_blocklisted_url("https://notcyberspace.online/post"));
}

#[test]
fn display_author_prefers_username() {
    let user_id = Uuid::now_v7();
    let mut usernames = HashMap::new();
    usernames.insert(user_id, "mat".to_string());
    assert_eq!(display_author(&usernames, user_id), "mat");
}

#[test]
fn display_author_falls_back_to_short_id() {
    let user_id = Uuid::now_v7();
    let usernames = HashMap::new();
    assert_eq!(
        display_author(&usernames, user_id),
        user_id.to_string()[..8]
    );
}

// --- truncate_for_chat ---

#[test]
fn truncate_for_chat_returns_short_string_unchanged() {
    assert_eq!(truncate_for_chat("hello", 10), "hello");
}

#[test]
fn truncate_for_chat_at_exact_limit() {
    assert_eq!(truncate_for_chat("abcde", 5), "abcde");
}

#[test]
fn truncate_for_chat_adds_ellipsis_when_over_limit() {
    assert_eq!(truncate_for_chat("abcdefghij", 7), "abcd...");
}

// --- edge cases for existing functions ---

#[test]
fn display_author_ignores_whitespace_only_username() {
    let user_id = Uuid::now_v7();
    let mut usernames = HashMap::new();
    usernames.insert(user_id, "   ".to_string());
    assert_eq!(
        display_author(&usernames, user_id),
        user_id.to_string()[..8]
    );
}

#[test]
fn is_youtube_url_detects_nocookie_domain() {
    assert!(is_youtube_url("https://www.youtube-nocookie.com/embed/abc"));
}

#[test]
fn is_youtube_url_rejects_invalid_url() {
    assert!(!is_youtube_url("not a url at all"));
}

#[test]
fn tweet_url_detection_covers_post_shapes_only() {
    assert_eq!(
        tweet_status_id("https://twitter.com/user/status/123").as_deref(),
        Some("123")
    );
    assert_eq!(
        tweet_status_id("https://x.com/user/status/123").as_deref(),
        Some("123")
    );
    assert_eq!(
        tweet_status_id("https://mobile.twitter.com/user/status/123").as_deref(),
        Some("123")
    );
    assert_eq!(
        tweet_status_id("https://x.com/i/web/status/123").as_deref(),
        Some("123")
    );
    assert_eq!(tweet_status_id("https://youtube.com/watch?v=abc"), None);
    assert_eq!(tweet_status_id("not a url at all"), None);
}

/// A profile, search, or list URL has no post for oEmbed to resolve, so it
/// has to stay on the generic AI path rather than fail the share outright.
#[test]
fn non_post_x_urls_stay_off_the_tweet_path() {
    assert_eq!(tweet_status_id("https://x.com/OpenAI"), None);
    assert_eq!(tweet_status_id("https://x.com/search?q=rust"), None);
    assert_eq!(tweet_status_id("https://x.com/i/lists/123"), None);
    assert_eq!(
        tweet_status_id("https://x.com/OpenAI/status/not-an-id"),
        None
    );
}

#[test]
fn tweet_status_id_ignores_trailing_segments_and_tracking_params() {
    assert_eq!(
        tweet_status_id("https://x.com/OpenAI/status/2095595741528125780?s=20"),
        Some("2095595741528125780".to_string())
    );
    assert_eq!(
        tweet_status_id("https://x.com/OpenAI/status/2095595741528125780/video/1"),
        Some("2095595741528125780".to_string())
    );
}

#[test]
fn oembed_html_yields_the_posts_own_words() {
    assert_eq!(
        tweet_text_from_oembed_html(OEMBED_HTML),
        vec![
            "This is GPT-6 Astra.",
            "Anything you can do on a computer, Astra can do for you. Fast."
        ]
    );
}

#[test]
fn oembed_html_yields_the_post_date() {
    assert_eq!(
        tweet_date_from_oembed_html(OEMBED_HTML),
        Some("September 3, 2026".to_string())
    );
}

/// A link the author typed is part of what they said; `pic.twitter.com/...`
/// is X's own media shortlink and only adds noise to the card.
#[test]
fn post_text_keeps_authored_links_and_drops_media_shortlinks() {
    let html = "<blockquote><p lang=\"en\">Read <a href=\"https://t.co/x\">example.com/post</a> now <a href=\"https://t.co/y\">pic.x.com/abc</a></p>&mdash; A (@a) <a href=\"https://x.com/a/status/1\">May 1, 2026</a></blockquote>";
    assert_eq!(
        tweet_text_from_oembed_html(html),
        vec!["Read example.com/post now"]
    );
}

#[test]
fn post_text_decodes_entities_without_double_decoding() {
    let html = "<blockquote><p lang=\"en\">Rust &amp; C&#39;s &lt;stdio.h&gt; &amp;lt;stays&amp;gt;</p></blockquote>";
    assert_eq!(
        tweet_text_from_oembed_html(html),
        vec!["Rust & C's <stdio.h> &lt;stays&gt;"]
    );
}

#[test]
fn post_without_text_yields_nothing_rather_than_a_blank_card() {
    let profile_html =
        "<a class=\"twitter-timeline\" href=\"https://x.com/OpenAI\">Posts by OpenAI</a>";
    assert!(tweet_text_from_oembed_html(profile_html).is_empty());
    assert_eq!(tweet_date_from_oembed_html(profile_html), None);
}

#[test]
fn handle_comes_from_the_structured_author_url() {
    assert_eq!(handle_from_author_url("https://x.com/OpenAI"), "OpenAI");
    assert_eq!(handle_from_author_url("not a url"), "");
}

#[test]
fn post_card_leads_with_the_author_and_the_opening_line() {
    assert_eq!(
        tweet_title("OpenAI", "This is GPT-6 Astra."),
        "OpenAI on X: This is GPT-6 Astra."
    );
}

#[test]
fn post_card_summary_is_the_post_then_the_attribution() {
    let identity = TweetIdentity {
        author_name: "OpenAI".to_string(),
        handle: "OpenAI".to_string(),
        lines: vec![
            "This is GPT-6 Astra.".to_string(),
            "Anything you can do, Astra can do.".to_string(),
        ],
        date: Some("September 3, 2026".to_string()),
    };

    assert_eq!(
        tweet_summary(&identity),
        "• This is GPT-6 Astra.\n• Anything you can do, Astra can do.\n• Posted by OpenAI (@OpenAI) on X, September 3, 2026."
    );
}

/// A post that oEmbed answers for but whose author or date did not parse
/// still has to produce a readable card rather than dangling punctuation.
#[test]
fn post_card_survives_missing_author_and_date() {
    let identity = TweetIdentity {
        author_name: String::new(),
        handle: String::new(),
        lines: vec!["hello".to_string()],
        date: None,
    };

    assert_eq!(tweet_title("", "hello"), "hello");
    assert_eq!(
        tweet_summary(&identity),
        "• hello\n• Posted by an X account on X."
    );
}

fn shared(id: u128, url: &str, minutes: i64) -> ArticleFeedItem {
    let created = chrono::DateTime::parse_from_rfc3339("2026-09-23T12:00:00Z")
        .expect("a date")
        .with_timezone(&chrono::Utc)
        + chrono::Duration::minutes(minutes);
    ArticleFeedItem {
        article: Article {
            id: Uuid::from_u128(id),
            created,
            updated: created,
            lounge_message_id: None,
            user_id: Uuid::from_u128(900),
            url: url.to_string(),
            title: "Title".to_string(),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
        author_username: "author".to_string(),
        body: BodyStatus::Unavailable,
    }
}

/// Only a story that is one video gets a thumbnail: a page and a YouTube
/// channel get none. The newest share comes first, since that is the order
/// they are fetched in.
#[test]
fn the_video_stories_are_the_single_videos_newest_first() {
    let items = [
        shared(1, "https://example.com/page", 40),
        shared(2, "https://www.youtube.com/watch?v=9_ZcoRae1kk", 10),
        shared(3, "https://youtu.be/dQw4w9WgXcQ", 30),
        shared(4, "https://www.youtube.com/@somechannel", 20),
    ];

    assert_eq!(
        video_stories(items.iter()),
        vec![
            (Uuid::from_u128(3), "dQw4w9WgXcQ".to_string()),
            (Uuid::from_u128(2), "9_ZcoRae1kk".to_string()),
        ]
    );
}

/// A story's thumbnail is fetched once, when it first shows up: a story in
/// both the feed and the cards is one fetch, and one that is fetching,
/// landed or failed is left alone. A story that left is forgotten, so it is
/// fetched again when it comes back.
#[test]
fn a_thumbnail_is_fetched_once_and_forgotten_when_its_story_leaves() {
    let (first, second) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let videos = vec![
        (first, "aaa".to_string()),
        (second, "bbb".to_string()),
        (first, "aaa".to_string()),
    ];
    let mut slots = HashMap::new();
    let ready = |slots: &HashMap<Uuid, ThumbnailSlot>| {
        ready_thumbnails(slots).into_keys().collect::<Vec<_>>()
    };

    assert_eq!(plan_thumbnails(&mut slots, &videos), videos[..2]);
    assert!(plan_thumbnails(&mut slots, &videos).is_empty(), "fetching");
    assert!(ready(&slots).is_empty());

    slots.insert(
        first,
        ThumbnailSlot::Ready(Arc::new(image::RgbaImage::new(1, 1))),
    );
    slots.insert(second, ThumbnailSlot::Failed);
    assert!(plan_thumbnails(&mut slots, &videos).is_empty());
    assert_eq!(ready(&slots), vec![first]);

    assert!(plan_thumbnails(&mut slots, &videos[1..2]).is_empty());
    assert!(ready(&slots).is_empty(), "the story that left is forgotten");
    assert_eq!(plan_thumbnails(&mut slots, &videos), videos[..1]);
}

/// A fetch answers only for a story still waiting on one. A story that left
/// the snapshot is neither fetched nor given its answer, and a story that
/// left and came back while an older fetch was out keeps the first answer:
/// a late failure never takes a landed thumbnail away.
#[test]
fn a_thumbnail_lands_once_and_only_while_its_story_waits() {
    let (story, gone) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let landed = || ThumbnailSlot::Ready(Arc::new(image::RgbaImage::new(1, 1)));
    let ready = |slots: &HashMap<Uuid, ThumbnailSlot>| {
        ready_thumbnails(slots).into_keys().collect::<Vec<_>>()
    };
    let mut slots = HashMap::new();
    plan_thumbnails(&mut slots, &[(story, "aaa".to_string())]);

    assert!(awaits_fetch(&slots, story));
    assert!(
        !awaits_fetch(&slots, gone),
        "a story that left is not fetched"
    );
    land_thumbnail(&mut slots, gone, landed());
    assert!(ready(&slots).is_empty(), "and its answer lands nowhere");

    land_thumbnail(&mut slots, story, landed());
    assert!(!awaits_fetch(&slots, story), "answered");
    land_thumbnail(&mut slots, story, ThumbnailSlot::Failed);
    assert_eq!(ready(&slots), vec![story], "a late failure changes nothing");
}

/// The blurb is a garnish on the model's reply: missing, null or the wrong
/// shape, the title and the summary still make a story.
#[test]
fn a_misshapen_blurb_never_fails_the_reply() {
    let blurb_of = |tail: &str| {
        serde_json::from_str::<ArticleExtraction>(&format!(
            r#"{{"title": "T", "image_url": null, "summary": "S"{tail}}}"#
        ))
        .expect("the reply parses")
        .blurb
    };
    assert_eq!(
        blurb_of(r#", "blurb": "One line.""#),
        Some("One line.".to_string())
    );
    assert_eq!(blurb_of(""), None);
    assert_eq!(blurb_of(r#", "blurb": null"#), None);
    assert_eq!(blurb_of(r#", "blurb": ["One line."]"#), None);

    let video = serde_json::from_str::<YoutubeSummary>(
        r#"{"summary": ["a", "b"], "blurb": {"text": "One line."}}"#,
    )
    .expect("the reply parses");
    assert_eq!(video.summary, "• a\n• b");
    assert_eq!(video.blurb, None);
}
