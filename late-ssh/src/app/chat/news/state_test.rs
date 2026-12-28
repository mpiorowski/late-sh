use super::{
    Reads, State, clamp_index, display_order, has_fresh_unread_from_others, is_unread,
    is_unread_at, move_index, news_unread_label, unread_in_snapshot,
};
use crate::app::ai::svc::AiService;
use crate::app::chat::news::svc::{ArticleService, NewsSaveOutcome, ThumbnailSource};
use crate::app::chat::notifications::svc::NotificationService;
use crate::app::chat::svc::ChatService;
use crate::test_helpers::{new_test_db, wait_until};
use chrono::{DateTime, Duration, Utc};
use late_core::models::article::{
    Article, ArticleEvent, ArticleFeedItem, ArticleParams, NEWS_FEED_LIMIT,
};
use late_core::models::article_read::{ArticleReadRow, WatchPosition};
use late_core::models::article_save::{ArticleSave, NEWS_SAVED_LIMIT};
use late_core::models::chat_room::ChatRoom;
use late_core::test_utils::create_test_user;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const READER: Uuid = Uuid::from_u128(100);
const OTHER: Uuid = Uuid::from_u128(200);

fn article_service(db: late_core::db::Db) -> ArticleService {
    let chat = ChatService::new(db.clone(), NotificationService::new(db.clone()));
    ArticleService::new(db, AiService::new(false, None), chat, ThumbnailSource::Off)
}

fn at(minutes: i64) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-09-23T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
        + Duration::minutes(minutes)
}

fn read(ids: &[u128]) -> HashSet<Uuid> {
    ids.iter().map(|id| Uuid::from_u128(*id)).collect()
}

/// A loaded read with no video position.
fn read_row(article_id: Uuid) -> ArticleReadRow {
    ArticleReadRow {
        article_id,
        watch_position: None,
    }
}

fn article(id: u128, author: Uuid, created_minutes: i64) -> ArticleFeedItem {
    let created = at(created_minutes);
    ArticleFeedItem {
        article: Article {
            id: Uuid::from_u128(id),
            created,
            updated: created,
            lounge_message_id: None,
            user_id: author,
            url: format!("https://example.com/{id}"),
            title: format!("Article {id}"),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
        author_username: "author".to_string(),
        body: late_core::models::article_body::BodyStatus::Pending,
    }
}

/// Unread is a snapshot article without a read, your own shares included;
/// a read is one article and no other.
#[test]
fn unread_counts_the_snapshot_articles_without_a_read_including_your_own() {
    let feed = [
        article(3, READER, 30),
        article(2, OTHER, 20),
        article(1, OTHER, 10),
    ];

    assert_eq!(unread_in_snapshot(&feed, &read(&[])), 3);
    assert_eq!(unread_in_snapshot(&feed, &read(&[1])), 2);
    assert_eq!(unread_in_snapshot(&feed, &read(&[1, 2, 3])), 0);
    assert!(!is_unread(&feed[2], &read(&[1])));
    assert!(is_unread(&feed[1], &read(&[1])));
}

/// Nothing is unread until the reads have loaded, so no mark ever guesses.
#[test]
fn nothing_is_unread_while_the_reads_load() {
    let item = article(1, OTHER, 10);

    assert!(!is_unread_at(&item, &Reads::Loading));
    assert!(is_unread_at(&item, &Reads::Loaded(read(&[]))));
    assert!(!is_unread_at(&item, &Reads::Loaded(read(&[1]))));
}

/// Two writes' loads landing in the wrong order: the fuller one first, then
/// one taken before the second write. Reads only grow, so the session
/// merges and never takes a read back. Video positions move, so the newest
/// load replaces them: one without the position is a clear that landed.
#[tokio::test]
async fn a_load_landing_out_of_order_never_takes_a_read_back() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let sharer = create_test_user(&test_db.db, "merge-sharer").await;
    let reader = create_test_user(&test_db.db, "merge-reader").await;
    let share = |url: &str| ArticleParams {
        user_id: sharer.id,
        url: url.to_string(),
        title: "Title".to_string(),
        summary: "Summary".to_string(),
        ascii_art: "...".to_string(),
        blurb: None,
    };
    let first = Article::create_by_user_id(&client, sharer.id, share("https://example.com/m1"))
        .await
        .expect("create first");
    let second = Article::create_by_user_id(&client, sharer.id, share("https://example.com/m2"))
        .await
        .expect("create second");
    let service = article_service(test_db.db.clone());
    let mut state = State::new(service.clone(), reader.id, false);
    wait_until(
        || {
            state.tick(Utc::now());
            std::future::ready(
                state.all_articles().len() == 2 && matches!(state.reads(), Reads::Loaded(_)),
            )
        },
        "the snapshot and the reads load",
    )
    .await;
    assert_eq!(state.unread_count(), 2);

    let halfway = WatchPosition {
        position_s: 1394,
        duration_s: Some(2910),
    };
    service.publish_event(ArticleEvent::ReadsLoaded {
        user_id: reader.id,
        reads: vec![
            read_row(first.id),
            ArticleReadRow {
                article_id: second.id,
                watch_position: Some(halfway),
            },
        ],
    });
    state.tick(Utc::now());
    assert_eq!(
        state.watch_positions(),
        &HashMap::from([(second.id, halfway)])
    );

    service.publish_event(ArticleEvent::ReadsLoaded {
        user_id: reader.id,
        reads: vec![read_row(first.id)],
    });
    state.tick(Utc::now());

    assert_eq!(state.unread_count(), 0);
    assert_eq!(
        state.watch_positions(),
        &HashMap::new(),
        "a load without the position is the clear that landed"
    );
    let second_item = state
        .all_articles()
        .iter()
        .find(|item| item.article.id == second.id)
        .expect("second article in the snapshot");
    assert!(!is_unread_at(second_item, state.reads()));
}

#[test]
fn a_full_unread_snapshot_reads_as_a_floor() {
    assert_eq!(news_unread_label(3), "3");
    assert_eq!(news_unread_label(NEWS_FEED_LIMIT - 1), "39");
    assert_eq!(news_unread_label(NEWS_FEED_LIMIT), "40+");
}

#[test]
fn a_new_unread_article_from_someone_else_is_announced() {
    let previous = [article(1, OTHER, 10)];
    let next = [article(2, OTHER, 20), article(1, OTHER, 10)];

    assert!(has_fresh_unread_from_others(
        &previous,
        &next,
        &read(&[1]),
        READER
    ));
}

#[test]
fn your_own_share_is_not_announced_to_you() {
    let previous = [article(1, OTHER, 10)];
    let next = [article(2, READER, 20), article(1, OTHER, 10)];

    assert!(!has_fresh_unread_from_others(
        &previous,
        &next,
        &read(&[1]),
        READER
    ));
}

#[test]
fn a_refresh_that_only_reorders_or_drops_is_not_announced() {
    let previous = [article(2, OTHER, 20), article(1, OTHER, 10)];
    let next = [article(2, OTHER, 20)];

    assert!(!has_fresh_unread_from_others(
        &previous,
        &next,
        &read(&[]),
        READER
    ));
}

/// The snapshot is capped, so deleting one of its articles pulls an older
/// one in. That article's id was never seen, but it is not news.
#[test]
fn an_older_article_backfilling_a_delete_is_not_announced() {
    let previous = [article(3, OTHER, 30), article(2, OTHER, 20)];
    let next = [article(3, OTHER, 30), article(1, OTHER, 10)];

    assert!(!has_fresh_unread_from_others(
        &previous,
        &next,
        &read(&[]),
        READER
    ));
}

#[test]
fn the_first_snapshot_a_session_sees_is_not_announced() {
    let next = [article(2, OTHER, 20), article(1, OTHER, 10)];

    assert!(!has_fresh_unread_from_others(
        &[],
        &next,
        &read(&[]),
        READER
    ));
}

/// The feed less what is on the shelf leads, oldest share first, then the
/// shelf under it, oldest save first, so the newest save is the last row: a
/// saved story appears once, and the feed's copy (the fresher body) is the
/// one shown. Mine-only filters both parts.
#[test]
fn the_display_puts_the_shelf_under_the_feed_once_each() {
    let feed = vec![
        article(3, OTHER, 3),
        article(2, READER, 2),
        article(1, OTHER, 1),
    ];
    let mut saved_two = article(2, READER, 2);
    saved_two.body = late_core::models::article_body::BodyStatus::Unavailable;
    let saved = vec![saved_two, article(9, OTHER, -100)];

    let (rows, saved_len) = display_order(&saved, &feed, None);
    let ids: Vec<u128> = rows.iter().map(|item| item.article.id.as_u128()).collect();
    assert_eq!(ids, vec![1, 3, 9, 2]);
    assert_eq!(saved_len, 2);
    assert_eq!(rows[3].body, feed[1].body, "the feed's copy is shown");

    let (rows, saved_len) = display_order(&saved, &feed, Some(READER));
    let ids: Vec<u128> = rows.iter().map(|item| item.article.id.as_u128()).collect();
    assert_eq!(ids, vec![2]);
    assert_eq!(saved_len, 1);

    let (rows, saved_len) = display_order(&[], &feed, None);
    assert_eq!(rows.len(), 3);
    assert_eq!(saved_len, 0);
}

/// The first fill lands on the newest share, just over the shelf, even
/// when the shelf loaded first; saving that story hands the cursor to
/// nothing on the shelf, so it follows the story down.
#[tokio::test]
async fn the_cursor_lands_on_the_newest_story_when_the_shelf_loads_first() {
    let test_db = new_test_db().await;
    let mut state = State::new(article_service(test_db.db.clone()), READER, false);
    let selected_id = |state: &State| state.selected_item().map(|item| item.article.id);
    let older = article(2, OTHER, 1);
    let newest = article(3, OTHER, 2);

    state.saved_articles = vec![article(1, OTHER, 0)];
    state.rebuild_display();
    state.source_articles = vec![newest.clone(), older.clone()];
    state.rebuild_display();
    assert_eq!(selected_id(&state), Some(newest.article.id));

    // Once the feed has drawn, a refresh leaves a moved cursor where it is.
    state.select_article_by_id(older.article.id);
    state.rebuild_display();
    assert_eq!(selected_id(&state), Some(older.article.id));

    // The newest share has nothing after it in the feed: saved, the cursor
    // goes with it to the bottom of the shelf.
    state.select_article_by_id(newest.article.id);
    assert_eq!(state.toggle_save_selected(), Some(NewsSaveOutcome::Saved));
    assert_eq!(selected_id(&state), Some(newest.article.id));
    assert_eq!(state.selected_index(), state.displayed_articles().len() - 1);
}

/// `s` on a feed story shelves it and hands the cursor to the story that
/// came after it; on a full shelf it refuses and the cursor stays put.
#[tokio::test]
async fn a_save_moves_the_cursor_on_and_a_refused_one_leaves_it() {
    let test_db = new_test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let sharer = create_test_user(&test_db.db, "shelf-cursor-sharer").await;
    let reader = create_test_user(&test_db.db, "shelf-cursor-reader").await;
    let mut stories = Vec::new();
    for n in 0..NEWS_SAVED_LIMIT + 2 {
        let params = ArticleParams {
            user_id: sharer.id,
            url: format!("https://example.com/shelf-cursor-{n}"),
            title: "Title".to_string(),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        };
        stories.push(
            Article::create_by_user_id(&client, sharer.id, params)
                .await
                .expect("create story"),
        );
    }
    // One short of full, so three stories sit in the feed over the shelf.
    let shelf_len = NEWS_SAVED_LIMIT as usize - 1;
    for story in stories.iter().take(shelf_len) {
        ArticleSave::save(&mut client, reader.id, story.id)
            .await
            .expect("save");
    }
    let service = article_service(test_db.db.clone());
    let mut state = State::new(service, reader.id, false);
    wait_until(
        || {
            state.tick(Utc::now());
            std::future::ready(
                state.all_articles().len() == stories.len() && state.saved_count() == shelf_len,
            )
        },
        "the feed and the shelf load",
    )
    .await;
    let feed_ids: Vec<Uuid> = state.displayed_articles()[..3]
        .iter()
        .map(|item| item.article.id)
        .collect();
    assert_eq!(feed_ids.len(), 3);
    let selected_id = |state: &State| state.selected_item().map(|item| item.article.id);
    assert_eq!(
        selected_id(&state),
        feed_ids.last().copied(),
        "the cursor lands on the newest share, just over the shelf"
    );
    state.select_article_by_id(feed_ids[0]);
    assert_eq!(state.selected_index(), 0);

    assert_eq!(state.toggle_save_selected(), Some(NewsSaveOutcome::Saved));
    assert_eq!(state.saved_count(), NEWS_SAVED_LIMIT as usize);
    assert_eq!(
        selected_id(&state),
        Some(feed_ids[1]),
        "the save hands the cursor on"
    );

    assert_eq!(state.toggle_save_selected(), Some(NewsSaveOutcome::Full));
    assert_eq!(state.saved_count(), NEWS_SAVED_LIMIT as usize);
    assert_eq!(
        selected_id(&state),
        Some(feed_ids[1]),
        "a refused save moves nothing"
    );
}

/// A saved story that has left the snapshot, open in the reader and
/// unsaved there, is still the reader's to act on: `s` again puts it back.
#[tokio::test]
async fn the_reader_can_save_again_a_story_it_unsaved_past_the_snapshot() {
    let test_db = new_test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let sharer = create_test_user(&test_db.db, "reader-undo-sharer").await;
    let reader = create_test_user(&test_db.db, "reader-undo-reader").await;
    let mut stories = Vec::new();
    for n in 0..=NEWS_FEED_LIMIT {
        let params = ArticleParams {
            user_id: sharer.id,
            url: format!("https://example.com/reader-undo-{n}"),
            title: "Title".to_string(),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        };
        stories.push(
            Article::create_by_user_id(&client, sharer.id, params)
                .await
                .expect("create story"),
        );
    }
    // The oldest story: on the shelf, out of the newest-first snapshot.
    let oldest = stories[0].id;
    ArticleSave::save(&mut client, reader.id, oldest)
        .await
        .expect("save");
    let service = article_service(test_db.db.clone());
    let mut state = State::new(service, reader.id, false);
    wait_until(
        || {
            state.tick(Utc::now());
            std::future::ready(
                state.all_articles().len() == NEWS_FEED_LIMIT as usize && state.saved_count() == 1,
            )
        },
        "the feed and the shelf load",
    )
    .await;
    assert!(
        !state
            .all_articles()
            .iter()
            .any(|item| item.article.id == oldest)
    );
    assert!(state.open_reader(oldest));

    assert_eq!(state.toggle_save(oldest), Some(NewsSaveOutcome::Unsaved));
    assert_eq!(state.saved_count(), 0);
    assert_eq!(
        state.toggle_save(oldest),
        Some(NewsSaveOutcome::Saved),
        "the story open in the reader can go back on the shelf"
    );
    assert_eq!(state.saved_count(), 1);
}

/// An unsave pressed while its save is still out lands after it. The save
/// is held up on the shelf's lock; the reader's last press, the unsave, is
/// what the shelf ends on, in the session and in the table.
#[tokio::test]
async fn an_unsave_pressed_while_its_save_is_out_lands_after_it() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let sharer = create_test_user(&test_db.db, "shelf-order-sharer").await;
    let reader = create_test_user(&test_db.db, "shelf-order-reader").await;
    let story = Article::create_by_user_id(
        &client,
        sharer.id,
        ArticleParams {
            user_id: sharer.id,
            url: "https://example.com/shelf-order".to_string(),
            title: "Title".to_string(),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("create story");
    let service = article_service(test_db.db.clone());
    // Subscribed ahead of the session, so the count holds its first load.
    let mut events = service.subscribe_events();
    let mut state = State::new(service, reader.id, false);
    wait_until(
        || {
            state.tick(Utc::now());
            std::future::ready(state.all_articles().len() == 1)
        },
        "the feed loads",
    )
    .await;

    // Hold the lock `ArticleSave::save` takes, so the save waits on it.
    let lock_key = "hashtextextended(concat_ws(':', 'news_save', ($1::uuid)::text), 0)";
    let locker = test_db.db.get().await.expect("locker client");
    locker
        .execute(
            &format!("SELECT pg_advisory_lock({lock_key})"),
            &[&reader.id],
        )
        .await
        .expect("take the shelf lock");
    let locker_pid: i32 = locker
        .query_one("SELECT pg_backend_pid()", &[])
        .await
        .expect("locker pid")
        .get(0);

    assert_eq!(state.toggle_save(story.id), Some(NewsSaveOutcome::Saved));
    assert_eq!(state.toggle_save(story.id), Some(NewsSaveOutcome::Unsaved));
    let locker_ref = &locker;
    wait_until(
        || async move {
            locker_ref
                .query_one(
                    "SELECT EXISTS (
                         SELECT 1 FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid))
                     )",
                    &[&locker_pid],
                )
                .await
                .expect("blocked sessions")
                .get::<_, bool>(0)
        },
        "the save waits on the shelf lock",
    )
    .await;
    locker
        .execute(
            &format!("SELECT pg_advisory_unlock({lock_key})"),
            &[&reader.id],
        )
        .await
        .expect("release the shelf lock");

    // Three shelves published: the session's first load, the save's, the
    // unsave's.
    let mut loads = 0;
    wait_until(
        || {
            while let Ok(event) = events.try_recv() {
                if matches!(event, ArticleEvent::SavesLoaded { user_id, .. } if user_id == reader.id)
                {
                    loads += 1;
                }
            }
            state.tick(Utc::now());
            std::future::ready(loads == 3)
        },
        "both writes land",
    )
    .await;

    assert_eq!(state.saved_count(), 0, "the session ends on the last press");
    let stored = ArticleSave::list_for_user(&client, reader.id)
        .await
        .expect("list saves");
    assert!(stored.is_empty(), "the table ends on the last press");
}

#[test]
fn clamp_index_handles_empty_list() {
    assert_eq!(clamp_index(4, 0), 0);
}

#[test]
fn clamp_index_caps_to_last_item() {
    assert_eq!(clamp_index(9, 3), 2);
}

#[test]
fn move_index_moves_within_bounds() {
    assert_eq!(move_index(2, -1, 5), 1);
    assert_eq!(move_index(2, 2, 5), 4);
}

#[test]
fn move_index_clamps_at_edges() {
    assert_eq!(move_index(0, -1, 5), 0);
    assert_eq!(move_index(4, 1, 5), 4);
}

#[test]
fn move_index_returns_zero_for_empty_list() {
    assert_eq!(move_index(0, 1, 0), 0);
    assert_eq!(move_index(3, -1, 0), 0);
}

#[test]
fn clamp_index_passes_through_when_within_bounds() {
    assert_eq!(clamp_index(1, 5), 1);
}

/// A body answer reaches only the session that asked. With the same user
/// on a second session (a phone beside the laptop), the phone opening the
/// same story leaves the laptop's reader where it was: its text, and how
/// far down it had scrolled.
#[tokio::test]
async fn a_body_answer_reaches_only_the_session_that_asked() {
    use crate::app::chat::news::reader::state::ReaderBody;
    use crate::app::common::scroll_view::ScrollViewport;
    use late_core::models::article_body::{ArticleBody, ReaderLine, ReaderSpan};
    use ratatui::layout::Rect;

    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let sharer = create_test_user(&test_db.db, "two-sessions-sharer").await;
    let reader = create_test_user(&test_db.db, "two-sessions-reader").await;
    let story = Article::create_by_user_id(
        &client,
        sharer.id,
        ArticleParams {
            user_id: sharer.id,
            url: "https://example.com/two-sessions".to_string(),
            title: "Title".to_string(),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("create story");
    let lines = vec![ReaderLine::Paragraph {
        spans: vec![ReaderSpan::Text("words".to_string())],
    }];
    ArticleBody::store_ready(&client, story.id, 1, &lines)
        .await
        .expect("store ready");
    let service = article_service(test_db.db.clone());
    let mut laptop = State::new(service.clone(), reader.id, false);
    let mut phone = State::new(service.clone(), reader.id, false);
    wait_until(
        || {
            laptop.tick(Utc::now());
            phone.tick(Utc::now());
            std::future::ready(laptop.all_articles().len() == 1 && phone.all_articles().len() == 1)
        },
        "both sessions load the snapshot",
    )
    .await;
    let is_ready = |state: &State| {
        matches!(
            state.reader().map(|modal| modal.body()),
            Some(ReaderBody::Ready { .. })
        )
    };

    assert!(laptop.open_reader(story.id));
    wait_until(
        || {
            laptop.tick(Utc::now());
            std::future::ready(is_ready(&laptop))
        },
        "the laptop's reader gets its text",
    )
    .await;
    let view = laptop.reader().expect("laptop reader").view();
    view.set_viewport(ScrollViewport {
        body: Rect::new(0, 0, 40, 10),
        content_height: 50,
        ..ScrollViewport::default()
    });
    view.scroll(7);

    assert!(phone.open_reader(story.id));
    wait_until(
        || {
            laptop.tick(Utc::now());
            phone.tick(Utc::now());
            std::future::ready(is_ready(&phone))
        },
        "the phone's reader gets its text",
    )
    .await;
    laptop.tick(Utc::now());

    let laptop_reader = laptop.reader().expect("laptop reader still open");
    assert!(matches!(laptop_reader.body(), ReaderBody::Ready { .. }));
    assert_eq!(
        laptop_reader.view().offset(),
        7,
        "the phone's answer must not reach the laptop"
    );
}

/// The service's thumbnails become this terminal's pictures, six rows of
/// 21 columns each: the newest shares first and a few a tick, so a feed
/// full of videos never stalls one. New terminal settings repaint them, and
/// a story that left the snapshot drops its picture.
#[tokio::test]
async fn thumbnails_are_painted_newest_first_a_few_a_tick() {
    use crate::app::audio::thumbnail::{THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH};
    use crate::app::files::inline_image::{InlineImageRenderSettings, InlineImageSymbolMode};

    let test_db = new_test_db().await;
    let service = article_service(test_db.db.clone());
    let mut state = State::new(service.clone(), READER, false);
    let thumbnail = || {
        std::sync::Arc::new(image::RgbaImage::from_pixel(
            THUMBNAIL_WIDTH,
            THUMBNAIL_HEIGHT,
            image::Rgba([200, 30, 30, 255]),
        ))
    };
    let stories: Vec<Uuid> = (1..=5).map(Uuid::from_u128).collect();
    let painted = |state: &State| {
        let mut ids: Vec<Uuid> = state.pictures().keys().copied().collect();
        ids.sort_unstable();
        ids
    };
    let settings = InlineImageRenderSettings::default();

    assert!(!state.refresh_pictures(settings), "nothing fetched yet");

    service.set_thumbnails(stories.iter().map(|id| (*id, thumbnail())).collect());
    assert!(state.refresh_pictures(settings));
    assert_eq!(painted(&state), stories[1..], "the four newest first");
    assert!(state.refresh_pictures(settings));
    assert_eq!(painted(&state), stories);
    assert!(!state.refresh_pictures(settings), "all painted");
    for picture in state.pictures().values() {
        assert_eq!(picture.len(), 6);
        assert!(picture.iter().all(|row| row.width() == 21), "{picture:?}");
    }

    let octants = InlineImageRenderSettings {
        symbol_mode: InlineImageSymbolMode::Octant,
        background_rgb: None,
    };
    assert!(state.refresh_pictures(octants));
    assert_eq!(painted(&state), stories[1..], "repainted from the start");
    assert!(state.refresh_pictures(octants));
    assert_eq!(painted(&state), stories);

    service.set_thumbnails(HashMap::from([(stories[0], thumbnail())]));
    assert!(state.refresh_pictures(octants));
    assert_eq!(painted(&state), stories[..1]);
}

/// A #lounge card folds on the clock, thirty minutes after its share, with no
/// snapshot behind it: the tick that crosses the line reports the cards
/// changed, once, so chat lays its rows out again.
#[tokio::test]
async fn a_card_folding_on_the_clock_reports_the_cards_changed_once() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    let sharer = create_test_user(&test_db.db, "fold-sharer").await;
    let shared = Article::create_by_user_id(
        &client,
        sharer.id,
        ArticleParams {
            user_id: sharer.id,
            url: "https://example.com/fold".to_string(),
            title: "Fold".to_string(),
            summary: "Summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("seed article");
    let service = article_service(test_db.db.clone());
    service.post_lounge_card(&shared).await;
    let mut state = State::new(service, READER, false);
    let minutes = |minutes: i64| shared.created + Duration::minutes(minutes);

    wait_until(
        || {
            state.tick(minutes(1));
            std::future::ready(!state.lounge_cards().is_empty())
        },
        "the card reaches the session",
    )
    .await;

    assert!(!state.tick(minutes(29)).cards_changed, "still fresh");
    assert!(state.tick(minutes(30)).cards_changed, "the fold");
    assert!(!state.tick(minutes(31)).cards_changed, "folded already");
}
