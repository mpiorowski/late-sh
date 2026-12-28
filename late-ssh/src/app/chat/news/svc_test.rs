use crate::app::ai::svc::AiService;
use crate::app::chat::news::svc::{ArticleService, ThumbnailSource};
use crate::app::chat::notifications::svc::NotificationService;
use crate::app::chat::svc::{ChatService, Wording};
use late_core::models::{
    article::{Article, ArticleEvent, ArticleFailure, ArticleParams, ShareRefusal},
    chat_message::ChatMessage,
    chat_room::ChatRoom,
    moderation_audit_log::ModerationAuditLog,
    notification::Notification,
};
use tokio::time::{Duration, timeout};

use crate::test_helpers::{new_test_db, wait_until};
use late_core::test_utils::create_test_user;
use uuid::Uuid;

fn make_article_service(db: late_core::db::Db) -> ArticleService {
    let chat = ChatService::new(db.clone(), NotificationService::new(db.clone()));
    ArticleService::new(db, AiService::new(false, None), chat, ThumbnailSource::Off)
}

fn article_params(user_id: Uuid, url: &str, title: &str) -> ArticleParams {
    ArticleParams {
        user_id,
        url: url.to_string(),
        title: title.to_string(),
        summary: "Summary".to_string(),
        ascii_art: "...".to_string(),
        blurb: None,
    }
}

async fn recv_article_event(
    events: &mut tokio::sync::broadcast::Receiver<ArticleEvent>,
) -> ArticleEvent {
    timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await.expect("article event") {
                ArticleEvent::ReadsLoaded { .. } => continue,
                event => return event,
            }
        }
    })
    .await
    .expect("article event timeout")
}

#[tokio::test]
async fn list_articles_publishes_snapshot_with_seeded_articles() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let user = create_test_user(&test_db.db, "article-author").await;

    Article::create_by_user_id(
        &client,
        user.id,
        ArticleParams {
            user_id: user.id,
            url: "https://example.com/one".to_string(),
            title: "First Post".to_string(),
            summary: "Summary one".to_string(),
            ascii_art: ".:-\n+*#".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("create article");

    let service = make_article_service(test_db.db.clone());
    let mut snapshot_rx = service.subscribe_snapshot();

    service.list_articles_task();

    timeout(Duration::from_secs(2), snapshot_rx.changed())
        .await
        .expect("snapshot timeout")
        .expect("watch changed");
    let snapshot = snapshot_rx.borrow_and_update().clone();

    assert_eq!(snapshot.articles.len(), 1);
    assert_eq!(snapshot.articles[0].article.title, "First Post");
    assert_eq!(snapshot.articles[0].author_username, "article-author");
}

#[tokio::test]
async fn list_articles_publishes_empty_snapshot_when_no_articles_exist() {
    let test_db = new_test_db().await;
    let service = make_article_service(test_db.db.clone());
    let mut snapshot_rx = service.subscribe_snapshot();

    service.list_articles_task();

    timeout(Duration::from_secs(2), snapshot_rx.changed())
        .await
        .expect("snapshot timeout")
        .expect("watch changed");
    let snapshot = snapshot_rx.borrow_and_update().clone();

    assert!(snapshot.articles.is_empty());
}

#[tokio::test]
async fn list_articles_resolves_multiple_authors() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let alice = create_test_user(&test_db.db, "alice-art").await;
    let bob = create_test_user(&test_db.db, "bob-art").await;

    Article::create_by_user_id(
        &client,
        alice.id,
        ArticleParams {
            user_id: alice.id,
            url: "https://example.com/alice".to_string(),
            title: "Alice Article".to_string(),
            summary: "By alice".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("alice article");

    Article::create_by_user_id(
        &client,
        bob.id,
        ArticleParams {
            user_id: bob.id,
            url: "https://example.com/bob".to_string(),
            title: "Bob Article".to_string(),
            summary: "By bob".to_string(),
            ascii_art: "###".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("bob article");

    let service = make_article_service(test_db.db.clone());
    let mut snapshot_rx = service.subscribe_snapshot();

    service.list_articles_task();

    timeout(Duration::from_secs(2), snapshot_rx.changed())
        .await
        .expect("snapshot timeout")
        .expect("watch changed");
    let snapshot = snapshot_rx.borrow_and_update().clone();

    assert_eq!(snapshot.articles.len(), 2);
    let usernames: Vec<&str> = snapshot
        .articles
        .iter()
        .map(|item| item.author_username.as_str())
        .collect();
    assert!(usernames.contains(&"alice-art"));
    assert!(usernames.contains(&"bob-art"));
}

#[tokio::test]
async fn process_url_emits_failed_event_for_duplicate_url() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let user = create_test_user(&test_db.db, "dup-article-user").await;

    Article::create_by_user_id(
        &client,
        user.id,
        ArticleParams {
            user_id: user.id,
            url: "https://example.com/duplicate".to_string(),
            title: "Already Exists".to_string(),
            summary: "Old summary".to_string(),
            ascii_art: "...".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("seed article");

    let service = make_article_service(test_db.db.clone());
    let mut events = service.subscribe_events();

    service.process_url(user.id, "https://example.com/duplicate");

    let event = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("event timeout")
        .expect("event");
    match event {
        ArticleEvent::Failed { user_id, error, .. } => {
            assert_eq!(user_id, user.id);
            assert!(
                matches!(error, ArticleFailure::Refused(ShareRefusal::Exists)),
                "the refusal should name the duplicate: {error}"
            );
        }
        other => panic!("expected Failed event, got {other:?}"),
    }
}

/// A sharer inside their cooldown is refused by name before any AI work:
/// this service's AI is off, so a share that got that far would come back
/// as an error, not a refusal.
#[tokio::test]
async fn process_url_refuses_a_share_inside_the_sharers_cooldown() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let user = create_test_user(&test_db.db, "cooldown-article-user").await;

    Article::create_by_user_id(
        &client,
        user.id,
        article_params(user.id, "https://example.com/just-shared", "Just Shared"),
    )
    .await
    .expect("seed article");

    let service = make_article_service(test_db.db.clone());
    let mut events = service.subscribe_events();

    service.process_url(user.id, "https://example.com/too-soon");

    match recv_article_event(&mut events).await {
        ArticleEvent::Failed {
            user_id,
            error,
            url,
        } => {
            assert_eq!(user_id, user.id);
            assert_eq!(url.as_deref(), Some("https://example.com/too-soon"));
            assert!(
                matches!(
                    error,
                    ArticleFailure::Refused(ShareRefusal::Cooldown { .. })
                ),
                "the refusal should name the cooldown: {error}"
            );
            assert_eq!(
                error.to_string(),
                "One share every 10 minutes, next in 10 min"
            );
        }
        other => panic!("expected Failed event, got {other:?}"),
    }
}

/// A share's card goes into #lounge as the sharer's own line, `📰 Title
/// url`, and the story points at it. Deleting the story, here by an admin,
/// takes the card out of #lounge with it.
#[tokio::test]
async fn a_share_posts_its_lounge_card_and_a_delete_takes_it_out() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    let sharer = create_test_user(&test_db.db, "card-sharer").await;
    let admin = create_test_user(&test_db.db, "card-admin").await;
    let article = Article::create_by_user_id(
        &client,
        sharer.id,
        article_params(sharer.id, "https://example.com/card", "Card  story\n"),
    )
    .await
    .expect("seed article");
    let service = make_article_service(test_db.db.clone());

    service.post_lounge_card(&article).await;

    let lounge_lines = ChatMessage::list_recent(&client, lounge.id, 10)
        .await
        .expect("list lounge");
    assert_eq!(
        lounge_lines
            .iter()
            .map(|message| (message.user_id, message.body.as_str()))
            .collect::<Vec<_>>(),
        vec![(sharer.id, "📰 Card story https://example.com/card")]
    );
    let linked = Article::get(&client, article.id)
        .await
        .expect("reload article")
        .expect("article");
    assert_eq!(linked.lounge_message_id, Some(lounge_lines[0].id));
    let data = late_core::models::leaderboard::fetch_leaderboard_data(&client)
        .await
        .unwrap();
    assert_eq!(
        data.top_chat
            .news_posts
            .iter()
            .find(|r| r.user_id == sharer.id)
            .unwrap()
            .value,
        1
    );
    assert!(
        data.top_chat
            .all_rooms
            .iter()
            .all(|r| r.user_id != sharer.id)
    );
    assert!(
        data.top_chat
            .daily_streak
            .iter()
            .all(|r| r.user_id != sharer.id)
    );

    service.delete_article(admin.id, article.id, true);
    wait_until(
        || async {
            ChatMessage::list_recent(&client, lounge.id, 10)
                .await
                .expect("list lounge")
                .is_empty()
        },
        "the card leaves #lounge with its story",
    )
    .await;
}

/// A story deleted while its card went up links nothing, so its delete
/// never took the card: the card step takes it back out itself.
#[tokio::test]
async fn a_card_whose_story_is_gone_is_taken_back_out() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    let sharer = create_test_user(&test_db.db, "gone-sharer").await;
    let article = Article::create_by_user_id(
        &client,
        sharer.id,
        article_params(sharer.id, "https://example.com/gone", "Gone story"),
    )
    .await
    .expect("seed article");
    let service = make_article_service(test_db.db.clone());
    service.delete_article(sharer.id, article.id, false);
    wait_until(
        || async {
            Article::get(&client, article.id)
                .await
                .expect("reload article")
                .is_none()
        },
        "the story is deleted",
    )
    .await;

    service.post_lounge_card(&article).await;

    let lounge_lines = ChatMessage::list_recent(&client, lounge.id, 10)
        .await
        .expect("list lounge");
    assert_eq!(
        lounge_lines
            .iter()
            .map(|message| message.body.as_str())
            .collect::<Vec<_>>(),
        Vec::<&str>::new()
    );
}

/// A card's title is the page's words, not the sharer's: an `@name` in it
/// notifies nobody. The sharer's own line after it still does, and is the
/// one mention that lands.
#[tokio::test]
async fn a_cards_title_mentions_nobody() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    let sharer = create_test_user(&test_db.db, "title-sharer").await;
    let named = create_test_user(&test_db.db, "title-named").await;
    let article = Article::create_by_user_id(
        &client,
        sharer.id,
        article_params(
            sharer.id,
            "https://example.com/named",
            &format!("someone on X: @{} look at this", named.username),
        ),
    )
    .await
    .expect("seed article");
    let service = make_article_service(test_db.db.clone());
    let chat = ChatService::new(
        test_db.db.clone(),
        NotificationService::new(test_db.db.clone()),
    );

    service.post_lounge_card(&article).await;
    let typed = chat
        .send_lounge_message_returning(
            sharer.id,
            format!("@{} read this", named.username),
            true,
            Wording::Typed,
        )
        .await
        .expect("typed line")
        .expect("typed row");

    wait_until(
        || async {
            Notification::unread_count(&client, named.id)
                .await
                .expect("unread count")
                > 0
        },
        "the typed mention lands",
    )
    .await;
    let mentions = Notification::list_for_user(&client, named.id, 10)
        .await
        .expect("list mentions");
    assert_eq!(
        mentions
            .iter()
            .map(|mention| mention.message_id)
            .collect::<Vec<_>>(),
        vec![typed.id]
    );
}

#[tokio::test]
async fn admin_delete_of_other_users_article_is_audited() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let owner = create_test_user(&test_db.db, "article-delete-owner").await;
    let admin = create_test_user(&test_db.db, "article-delete-admin").await;
    let article = Article::create_by_user_id(
        &client,
        owner.id,
        article_params(owner.id, "https://example.com/admin-delete", "Delete Me"),
    )
    .await
    .expect("seed article");

    let service = make_article_service(test_db.db.clone());
    let mut events = service.subscribe_events();

    service.delete_article(admin.id, article.id, true);

    match recv_article_event(&mut events).await {
        ArticleEvent::Deleted { user_id } => assert_eq!(user_id, admin.id),
        other => panic!("expected Deleted event, got {other:?}"),
    }

    let deleted = Article::get(&client, article.id)
        .await
        .expect("reload deleted article");
    assert!(deleted.is_none());

    let audit = ModerationAuditLog::all(&client).await.expect("audit log");
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].actor_user_id, admin.id);
    assert_eq!(audit[0].action, "article_delete");
    assert_eq!(audit[0].target_kind, "article");
    assert_eq!(audit[0].target_id, Some(article.id));
    let owner_id = owner.id.to_string();
    assert_eq!(
        audit[0].metadata["target_user_id"].as_str(),
        Some(owner_id.as_str())
    );
    assert_eq!(
        audit[0].metadata["url"].as_str(),
        Some("https://example.com/admin-delete")
    );
}

/// News reaches every session through the `articles_changed` notify, so a
/// replica that never ran the write itself (only listens) must end up with
/// the new article in its shared snapshot, and lose it again on delete.
#[tokio::test]
async fn a_listening_replica_picks_up_shares_and_deletes_from_the_notify() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let author = create_test_user(&test_db.db, "article-notify-author").await;
    let other_replica = make_article_service(test_db.db.clone());
    let mut pg_listener = crate::pg_listener::PgListener::new();
    let _worker = other_replica.start_notify_worker(
        pg_listener.subscribe(crate::app::chat::news::svc::ArticleService::CHANNELS),
    );
    let _listener = pg_listener.start(test_db.db.config().clone());
    let mut snapshot_rx = other_replica.subscribe_snapshot();

    let article = Article::create_by_user_id(
        &client,
        author.id,
        article_params(author.id, "https://example.com/notified", "Notified"),
    )
    .await
    .expect("create article");

    // Whether the LISTEN is live before or after this insert, the listener's
    // seed read or the notify lands the article.
    timeout(Duration::from_secs(10), async {
        loop {
            let has_article = snapshot_rx
                .borrow_and_update()
                .articles
                .iter()
                .any(|item| item.article.id == article.id);
            if has_article {
                return;
            }
            snapshot_rx.changed().await.expect("snapshot watch open");
        }
    })
    .await
    .expect("the listening replica sees the share");

    Article::delete(&client, article.id)
        .await
        .expect("delete article");

    timeout(Duration::from_secs(10), async {
        loop {
            snapshot_rx.changed().await.expect("snapshot watch open");
            let has_article = snapshot_rx
                .borrow_and_update()
                .articles
                .iter()
                .any(|item| item.article.id == article.id);
            if !has_article {
                return;
            }
        }
    })
    .await
    .expect("the listening replica drops the deleted article");
}

async fn recv_reads(events: &mut tokio::sync::broadcast::Receiver<ArticleEvent>) -> Vec<Uuid> {
    timeout(Duration::from_secs(2), async {
        loop {
            if let ArticleEvent::ReadsLoaded { reads, .. } =
                events.recv().await.expect("article event")
            {
                return reads.into_iter().map(|row| row.article_id).collect();
            }
        }
    })
    .await
    .expect("reads timeout")
}

/// Opening one article publishes it among the reader's reads and no other;
/// a visit to the News room publishes every snapshot article read.
#[tokio::test]
async fn an_open_reads_one_article_and_a_room_visit_reads_the_feed() {
    let test_db = new_test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let sharer = create_test_user(&test_db.db, "reads-sharer").await;
    let reader = create_test_user(&test_db.db, "reads-reader").await;
    let older = Article::create_by_user_id(
        &client,
        sharer.id,
        article_params(sharer.id, "https://example.com/reads-1", "Older"),
    )
    .await
    .expect("create older article");
    let newer = Article::create_by_user_id(
        &client,
        sharer.id,
        article_params(sharer.id, "https://example.com/reads-2", "Newer"),
    )
    .await
    .expect("create newer article");
    let service = make_article_service(test_db.db.clone());
    let mut events = service.subscribe_events();

    service.mark_article_read_task(reader.id, newer.id);
    assert_eq!(recv_reads(&mut events).await, vec![newer.id]);

    service.mark_read_task(reader.id);
    let mut read_article_ids = recv_reads(&mut events).await;
    read_article_ids.sort();
    let mut both = vec![older.id, newer.id];
    both.sort();
    assert_eq!(read_article_ids, both);
}

/// Serves `html` as `text/html` to every request on a loopback port and
/// counts the requests. Returns the page's URL, by the name `localhost`, so
/// the production client's refusal comes from its resolver.
async fn serve_page(
    html: &'static str,
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind page server");
    let addr = listener.local_addr().expect("page server addr");
    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let served = std::sync::Arc::clone(&hits);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            served.fetch_add(1, Ordering::SeqCst);
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                match socket.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => request.extend_from_slice(&chunk[..n]),
                }
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    (
        format!("http://localhost:{}/posts/listen-notify", addr.port()),
        hits,
    )
}

const PAGE: &str = "<html><head><title>Listen</title></head><body><article>\
    <p>Every replica holds one connection that listens on every channel the domains \
    subscribe to, and a worker per domain re-reads its snapshot whenever a notify lands.</p>\
    <p>A burst of writes collapses into a single read, which is the whole trick, and \
    <a href=\"/docs\">the docs</a> say as much.</p></article></body></html>";

fn budget() -> tokio::time::Instant {
    tokio::time::Instant::now() + Duration::from_secs(30)
}

/// A shared page that reads stores a `ready` body with its lines, and the
/// snapshot's card flips from pending to its reading time.
#[tokio::test]
async fn a_readable_share_stores_a_ready_body() {
    use late_core::models::article_body::{ArticleBody, BodyContent, BodyStatus};

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "news-body-ready").await;
    let (url, hits) = serve_page(PAGE).await;
    let client = test_db.db.get().await.expect("db client");
    let article =
        Article::create_by_user_id(&client, user.id, article_params(user.id, &url, "Listen"))
            .await
            .expect("share");
    // The real client refuses loopback; this test is about the store.
    let service = make_article_service(test_db.db.clone()).with_body_client(
        reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client"),
    );

    service.store_body(article.id, &url, budget()).await;

    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    let body = ArticleBody::find(&client, article.id)
        .await
        .expect("find body")
        .expect("a body row");
    let BodyContent::Ready { word_count, lines } = body.content else {
        panic!("expected a ready body, got {:?}", body.content);
    };
    assert_eq!(lines.len(), 2);
    assert!(word_count > 30);
    let feed = Article::list_feed(&client, 20).await.expect("feed");
    assert_eq!(feed[0].body, BodyStatus::Ready { reading_minutes: 1 });
}

/// A fetch that cannot read the page still lands a row, `unavailable`, so
/// the card reads `link` instead of waiting. Here it is the production
/// client's resolver refusing a name that points at loopback, so the page
/// is never connected to.
#[tokio::test]
async fn an_unreadable_share_stores_an_unavailable_body() {
    use late_core::models::article_body::{ArticleBody, BodyContent};

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "news-body-blocked").await;
    let (url, hits) = serve_page(PAGE).await;
    let client = test_db.db.get().await.expect("db client");
    let article =
        Article::create_by_user_id(&client, user.id, article_params(user.id, &url, "Listen"))
            .await
            .expect("share");
    let service = make_article_service(test_db.db.clone());

    service.store_body(article.id, &url, budget()).await;

    assert_eq!(
        hits.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "a private address is never connected to"
    );
    let body = ArticleBody::find(&client, article.id)
        .await
        .expect("find body")
        .expect("a body row");
    assert_eq!(body.content, BodyContent::Unavailable);
}

/// A video gets its `unavailable` row straight away: there is no page to
/// read, so its card never sits pending.
#[tokio::test]
async fn a_youtube_share_is_unavailable_without_a_fetch() {
    use late_core::models::article_body::{ArticleBody, BodyContent};

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "news-body-video").await;
    let url = "https://www.youtube.com/watch?v=KnUFH5GX_fI";
    let client = test_db.db.get().await.expect("db client");
    let article =
        Article::create_by_user_id(&client, user.id, article_params(user.id, url, "Video"))
            .await
            .expect("share");
    let service = make_article_service(test_db.db.clone());

    service.store_body(article.id, url, budget()).await;

    let body = ArticleBody::find(&client, article.id)
        .await
        .expect("find body")
        .expect("a body row");
    assert_eq!(body.content, BodyContent::Unavailable);
}
