use super::body::{self, BodyFetchError, BodyFetchFailure, ReadableBody};
use crate::app::ai::svc::AiService;
use crate::app::ai::video_blurb::one_line;
use crate::app::audio::thumbnail::Thumbnail;
use crate::app::audio::youtube::YoutubeClient;
use crate::app::chat::svc::{ChatService, SendError, Wording};
use crate::app::video::state::youtube_video_id;
use crate::metrics;
use crate::pg_listener::{Channel, Refresh, Signal, read_until_ok};
use anyhow::{Context, Result};
use late_core::models::article::{
    ArticleDeleter, ArticleEvent, ArticleFailure, ArticleFeedItem, ArticleSnapshot, FeedArticle,
    NEWS_FEED_LIMIT, NEWS_LOUNGE_CARD_LIMIT, ShareRefusal,
};
use late_core::{
    MutexRecover,
    db::Db,
    models::{
        article::{Article, ArticleParams},
        article_body::{ArticleBody, BodyStatus},
        article_read::{ArticleRead, WatchPosition},
        article_save::{ArticleSave, SaveOutcome},
        moderation_audit_log::ModerationAuditLog,
        user::User,
    },
    telemetry::TracedExt,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tracing::{Instrument, info_span};
use uuid::Uuid;

const ASCII_WIDTH: u32 = 12;
const ASCII_HEIGHT: u32 = 6;
const PROCESS_URL_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const ARTICLE_IMAGE_FETCH_TIMEOUT: Duration = Duration::from_secs(10);
const ARTICLE_IMAGE_MAX_BYTES: u64 = 1_500_000;
const ARTICLE_IMAGE_MAX_PIXELS: u64 = 4_000_000;
const TWEET_OEMBED_ENDPOINT: &str = "https://publish.x.com/oembed";
const TWEET_MEDIA_ENDPOINT: &str = "https://api.fxtwitter.com/i/status/";
const TWEET_MEDIA_TIMEOUT: Duration = Duration::from_secs(5);
/// fxtwitter answers `401` to a request that sends no `User-Agent`, and
/// `reqwest` sends none by default.
const TWEET_MEDIA_USER_AGENT: &str = "late.sh (https://late.sh)";
const TWEET_TITLE_MAX_CHARS: usize = 100;
/// The post's own text gets two of the card's three bullets; the third is
/// always the attribution line.
const TWEET_TEXT_BULLETS: usize = 2;
/// Ready bodies older than this lose their text.
const ARTICLE_BODY_RETENTION: chrono::TimeDelta = chrono::TimeDelta::days(30);
/// A story this old with no body row had its fetch cut short: the body step
/// ends inside [`PROCESS_URL_TIMEOUT`], and a minute covers the store.
const ARTICLE_BODY_PENDING_GRACE: chrono::TimeDelta = chrono::TimeDelta::minutes(6);
/// Both sweeps are one idempotent statement each, so running them hourly
/// costs nothing and a cut-short fetch stops reading as pending within the
/// hour.
const ARTICLE_BODY_SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
pub struct ArticleService {
    db: Db,
    ai_service: AiService,
    /// Posts a share's card into #lounge and takes it out with the story.
    chat_service: ChatService,
    http_client: reqwest::Client,
    /// The reader's page fetch, public addresses only (`body.rs`).
    body_client: reqwest::Client,
    snapshot_tx: watch::Sender<ArticleSnapshot>,
    snapshot_rx: watch::Receiver<ArticleSnapshot>,
    evt_tx: broadcast::Sender<ArticleEvent>,
    thumbnail_source: ThumbnailSource,
    /// Fetches a video story's thumbnail (`ThumbnailSource::Youtube`). The
    /// image host is public, so it carries no API key.
    youtube: YoutubeClient,
    /// Where each of the snapshot's video stories stands, by article id:
    /// fetched once per replica as a story first shows up in a snapshot.
    thumbnail_slots: Arc<std::sync::Mutex<HashMap<Uuid, ThumbnailSlot>>>,
    thumbnails_tx: watch::Sender<StoryThumbnails>,
    thumbnails_rx: watch::Receiver<StoryThumbnails>,
}

/// The fetched thumbnails of the snapshot's video stories, by article id:
/// what each session paints for its own terminal
/// (`news::State::refresh_pictures`).
pub(crate) type StoryThumbnails = Arc<HashMap<Uuid, Thumbnail>>;

/// Where a video story's thumbnail comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailSource {
    /// YouTube's image host.
    Youtube,
    /// Nowhere: every story keeps its ascii art. A test's service takes
    /// this, so it never calls out.
    Off,
}

enum ThumbnailSlot {
    Fetching,
    Ready(Thumbnail),
    /// The fetch failed; the story keeps its ascii art and is not retried
    /// while it sits in the snapshot.
    Failed,
}

/// How one thumbnail fetch ended, for `metrics::record_news_thumbnail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsThumbnailFetch {
    Fetched,
    Failed,
}

impl ArticleService {
    pub fn new(
        db: Db,
        ai_service: AiService,
        chat_service: ChatService,
        thumbnail_source: ThumbnailSource,
    ) -> Self {
        let (snapshot_tx, snapshot_rx) = watch::channel(ArticleSnapshot::default());
        let (evt_tx, _) = broadcast::channel(512);
        let (thumbnails_tx, thumbnails_rx) = watch::channel(StoryThumbnails::default());

        Self {
            db,
            ai_service,
            chat_service,
            http_client: reqwest::Client::new(),
            body_client: body::http_client(),
            snapshot_tx,
            snapshot_rx,
            evt_tx,
            thumbnail_source,
            youtube: YoutubeClient::new(None),
            thumbnail_slots: Arc::new(std::sync::Mutex::new(HashMap::new())),
            thumbnails_tx,
            thumbnails_rx,
        }
    }
    /// Swap the body fetch's client, for a test that serves its page from
    /// a loopback port the real client refuses to reach.
    #[cfg(test)]
    pub(crate) fn with_body_client(mut self, client: reqwest::Client) -> Self {
        self.body_client = client;
        self
    }

    pub fn subscribe_snapshot(&self) -> watch::Receiver<ArticleSnapshot> {
        self.snapshot_rx.clone()
    }
    pub fn subscribe_events(&self) -> broadcast::Receiver<ArticleEvent> {
        self.evt_tx.subscribe()
    }
    pub(crate) fn subscribe_thumbnails(&self) -> watch::Receiver<StoryThumbnails> {
        self.thumbnails_rx.clone()
    }
    /// Put thumbnails on the watch as if they had been fetched, for a test
    /// of what a session paints.
    #[cfg(test)]
    pub(crate) fn set_thumbnails(&self, thumbnails: HashMap<Uuid, Thumbnail>) {
        self.thumbnails_tx.send_replace(Arc::new(thumbnails));
    }

    fn publish_snapshot(&self, snapshot: ArticleSnapshot) -> Result<()> {
        self.snapshot_tx.send(snapshot)?;
        Ok(())
    }
    pub(crate) fn publish_event(&self, event: ArticleEvent) {
        if let Err(e) = self.evt_tx.send(event) {
            tracing::error!(%e, "failed to send article event");
        }
    }

    pub fn load_reads_task(&self, user_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.load_and_publish_reads(user_id).await {
                late_core::error_span!(
                    "article_reads_load_failed",
                    error = ?e,
                    user_id = %user_id,
                    "failed to load article reads"
                );
            }
        });
    }

    pub fn mark_read_task(&self, user_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.mark_read_and_publish(user_id).await {
                late_core::error_span!(
                    "article_mark_read_failed",
                    error = ?e,
                    user_id = %user_id,
                    "failed to mark article feed read"
                );
            }
        });
    }

    /// Mark the one article a modal opened on as read for this reader, then
    /// republish their reads so every session of theirs drops its mark.
    pub fn mark_article_read_task(&self, user_id: Uuid, article_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service
                .mark_article_read_and_publish(user_id, article_id)
                .await
            {
                late_core::error_span!(
                    "article_mark_article_read_failed",
                    error = ?e,
                    user_id = %user_id,
                    article_id = %article_id,
                    "failed to mark article read"
                );
            }
        });
    }

    /// Remember where the reader left a video, then republish their reads
    /// so every session of theirs shows the card's progress.
    pub fn save_watch_position_task(
        &self,
        user_id: Uuid,
        article_id: Uuid,
        position: WatchPosition,
    ) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service
                .save_watch_position_and_publish(user_id, article_id, position)
                .await
            {
                late_core::error_span!(
                    "article_watch_position_save_failed",
                    error = ?e,
                    user_id = %user_id,
                    article_id = %article_id,
                    position_s = position.position_s,
                    "failed to save the video position"
                );
            }
        });
    }

    /// The video was watched to the end: the next watch starts over.
    pub fn clear_watch_position_task(&self, user_id: Uuid, article_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service
                .clear_watch_position_and_publish(user_id, article_id)
                .await
            {
                late_core::error_span!(
                    "article_watch_position_clear_failed",
                    error = ?e,
                    user_id = %user_id,
                    article_id = %article_id,
                    "failed to clear the video position"
                );
            }
        });
    }

    /// Run one step on the reader's shelf once `after`, the session's
    /// previous step, is done. Chained this way a session's steps land in
    /// the order it asked for them: an unsave pressed while its save is
    /// still out never reaches the table first, and a load never publishes
    /// over a write asked for before it. Every step ends by republishing
    /// the shelf, so every session of the reader's shows it.
    pub fn shelf_task(
        &self,
        user_id: Uuid,
        step: ShelfStep,
        after: Option<JoinHandle<()>>,
    ) -> JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            if let Some(previous) = after {
                // A step that panicked has nothing left to wait for.
                let _ = previous.await;
            }
            service.run_shelf_step(user_id, step).await;
        })
    }

    /// A save the session refused itself, its shelf already full, before
    /// any write: counted here so `full` holds every refusal, not only the
    /// ones the table made.
    pub fn record_refused_save(&self) {
        metrics::record_news_save(NewsSaveOutcome::Full);
    }

    pub fn list_articles_task(&self) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.do_list_articles().await {
                late_core::error_span!(
                    "article_list_failed",
                    error = ?e,
                    "failed to list articles"
                );
            }
        });
    }

    /// What the notify worker subscribes to.
    pub const CHANNELS: &'static [Channel] = &[Channel::ArticlesChanged];

    /// Keep this replica's shared news snapshot in step with `articles`.
    /// Every write fires `articles_changed` (migration 198), routed here by
    /// the process listener (`crate::pg_listener`), so a share or a delete
    /// on any replica reaches every session. A resync and a notify are the
    /// same re-read, a burst of writes collapses into one, and a failed
    /// read retries until it lands: the resync read is what seeds this
    /// replica, so it may not be dropped.
    pub fn start_notify_worker(
        &self,
        mut signals: mpsc::UnboundedReceiver<Signal>,
    ) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            while signals.recv().await.is_some() {
                while signals.try_recv().is_ok() {}
                read_until_ok(Refresh::Articles, || service.do_list_articles()).await;
            }
        })
    }

    #[tracing::instrument(skip(self))]
    async fn do_list_articles(&self) -> Result<()> {
        let db_client = self.db.get().await?;
        let articles = Article::list_feed(&db_client, NEWS_FEED_LIMIT).await?;
        let articles = self.attach_sharers(&db_client, articles).await?;
        let cards = Article::list_lounge_cards(&db_client, NEWS_LOUNGE_CARD_LIMIT).await?;
        let lounge_cards = self
            .attach_sharers(&db_client, cards)
            .await?
            .into_iter()
            .filter_map(|item| {
                item.article
                    .lounge_message_id
                    .map(|message_id| (message_id, item))
            })
            .collect::<HashMap<_, _>>();
        let videos = video_stories(articles.iter().chain(lounge_cards.values()));

        let snapshot = ArticleSnapshot {
            articles,
            lounge_cards: Arc::new(lounge_cards),
        };
        // The slots stay locked from the publish to the plan. Reads run
        // together (a session starting, a News visit, the notify worker),
        // and this way they plan in the order they published: the slots are
        // always those of the snapshot on the watch, never an older read's.
        let to_fetch = {
            let mut slots = self.thumbnail_slots.lock_recover();
            self.publish_snapshot(snapshot)?;
            match self.thumbnail_source {
                ThumbnailSource::Youtube => {
                    let to_fetch = plan_thumbnails(&mut slots, &videos);
                    self.publish_thumbnails(&slots);
                    to_fetch
                }
                ThumbnailSource::Off => Vec::new(),
            }
        };
        self.fetch_thumbnails(to_fetch);

        Ok(())
    }

    /// Fetch the thumbnails of the stories `plan_thumbnails` saw for the
    /// first time, in its order and one at a time. Nobody waits on a fetch,
    /// so its failure is logged and counted here.
    fn fetch_thumbnails(&self, to_fetch: Vec<(Uuid, String)>) {
        if to_fetch.is_empty() {
            return;
        }
        let service = self.clone();
        let span = info_span!("article.fetch_thumbnails", stories = to_fetch.len());
        tokio::spawn(
            async move {
                for (article_id, video_id) in to_fetch {
                    // The story left the snapshot since it was planned, or
                    // another batch has answered for it.
                    let waiting = awaits_fetch(&service.thumbnail_slots.lock_recover(), article_id);
                    if !waiting {
                        continue;
                    }
                    let landed = match service.youtube.fetch_thumbnail(&video_id).await {
                        Ok(image) => {
                            metrics::record_news_thumbnail(NewsThumbnailFetch::Fetched);
                            ThumbnailSlot::Ready(Arc::new(image))
                        }
                        Err(error) => {
                            metrics::record_news_thumbnail(NewsThumbnailFetch::Failed);
                            tracing::warn!(error = ?error, %article_id, %video_id, "failed to fetch news thumbnail");
                            ThumbnailSlot::Failed
                        }
                    };
                    let mut slots = service.thumbnail_slots.lock_recover();
                    land_thumbnail(&mut slots, article_id, landed);
                    service.publish_thumbnails(&slots);
                }
            }
            .instrument(span),
        );
    }

    /// Publish the ready thumbnails when a story joined or left them. A
    /// story's thumbnail never changes while its slot lives, so the ids are
    /// the whole comparison. Called with the slots locked, so two publishes
    /// land in the order their slots changed.
    fn publish_thumbnails(&self, slots: &HashMap<Uuid, ThumbnailSlot>) {
        let ready = ready_thumbnails(slots);
        self.thumbnails_tx.send_if_modified(|published| {
            let same =
                published.len() == ready.len() && ready.keys().all(|id| published.contains_key(id));
            if same {
                return false;
            }
            *published = Arc::new(ready);
            true
        });
    }

    /// Feed rows into cards: the sharer's username joins each one.
    async fn attach_sharers(
        &self,
        db_client: &tokio_postgres::Client,
        rows: Vec<FeedArticle>,
    ) -> Result<Vec<ArticleFeedItem>> {
        let user_ids = rows
            .iter()
            .map(|row| row.article.user_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let usernames = User::list_usernames_by_ids(db_client, &user_ids).await?;
        Ok(rows
            .into_iter()
            .map(|row| ArticleFeedItem {
                author_username: display_author(&usernames, row.article.user_id),
                article: row.article,
                body: row.body,
            })
            .collect())
    }

    async fn load_and_publish_reads(&self, user_id: Uuid) -> Result<()> {
        let db_client = self.db.get().await?;
        self.publish_reads(&db_client, user_id).await
    }

    /// A shelf already full by the time a save lands (another session
    /// filled it) republishes the shelf, which takes the story back off,
    /// then raises `SaveRefused` for the banner. A write that fails
    /// re-reads the shelf, which takes back the session's own move, made
    /// ahead of the write.
    async fn run_shelf_step(&self, user_id: Uuid, step: ShelfStep) {
        match step {
            ShelfStep::Load => self.reload_saves(user_id).await,
            ShelfStep::Save(article_id) => match self.save_and_publish(user_id, article_id).await {
                Ok(SaveOutcome::Saved) => metrics::record_news_save(NewsSaveOutcome::Saved),
                Ok(SaveOutcome::AlreadySaved) => {}
                Ok(SaveOutcome::Full) => {
                    metrics::record_news_save(NewsSaveOutcome::Full);
                    self.publish_event(ArticleEvent::SaveRefused { user_id });
                }
                Err(e) => {
                    late_core::error_span!(
                        "article_save_failed",
                        error = ?e,
                        user_id = %user_id,
                        article_id = %article_id,
                        "failed to save the article"
                    );
                    self.reload_saves(user_id).await;
                }
            },
            ShelfStep::Unsave(article_id) => {
                match self.unsave_and_publish(user_id, article_id).await {
                    Ok(()) => metrics::record_news_save(NewsSaveOutcome::Unsaved),
                    Err(e) => {
                        late_core::error_span!(
                            "article_unsave_failed",
                            error = ?e,
                            user_id = %user_id,
                            article_id = %article_id,
                            "failed to unsave the article"
                        );
                        self.reload_saves(user_id).await;
                    }
                }
            }
        }
    }

    /// Re-read the reader's shelf and publish it. Nobody waits on it, so a
    /// failure is logged here.
    async fn reload_saves(&self, user_id: Uuid) {
        if let Err(e) = self.load_and_publish_saves(user_id).await {
            late_core::error_span!(
                "article_saves_load_failed",
                error = ?e,
                user_id = %user_id,
                "failed to load saved articles"
            );
        }
    }

    async fn load_and_publish_saves(&self, user_id: Uuid) -> Result<()> {
        let db_client = self.db.get().await?;
        self.publish_saves(&db_client, user_id).await
    }

    async fn save_and_publish(&self, user_id: Uuid, article_id: Uuid) -> Result<SaveOutcome> {
        let mut db_client = self.db.get().await?;
        let outcome = ArticleSave::save(&mut db_client, user_id, article_id)
            .await
            .context("saving the article")?;
        self.publish_saves(&db_client, user_id).await?;
        Ok(outcome)
    }

    async fn unsave_and_publish(&self, user_id: Uuid, article_id: Uuid) -> Result<()> {
        let db_client = self.db.get().await?;
        ArticleSave::unsave(&db_client, user_id, article_id)
            .await
            .context("unsaving the article")?;
        self.publish_saves(&db_client, user_id).await
    }

    async fn publish_saves(&self, db_client: &tokio_postgres::Client, user_id: Uuid) -> Result<()> {
        let rows = ArticleSave::list_for_user(db_client, user_id)
            .await
            .context("loading saved articles")?;
        let saved = self
            .attach_sharers(db_client, rows)
            .await
            .context("naming the saved articles' sharers")?;
        self.publish_event(ArticleEvent::SavesLoaded { user_id, saved });
        Ok(())
    }

    /// A visit to the News room: every article in the snapshot is read.
    async fn mark_read_and_publish(&self, user_id: Uuid) -> Result<()> {
        let db_client = self.db.get().await?;
        ArticleRead::mark_feed_read(&db_client, user_id)
            .await
            .context("marking article feed read")?;
        self.publish_reads(&db_client, user_id).await
    }

    async fn mark_article_read_and_publish(&self, user_id: Uuid, article_id: Uuid) -> Result<()> {
        let db_client = self.db.get().await?;
        ArticleRead::mark_read(&db_client, user_id, article_id)
            .await
            .context("marking article read")?;
        self.publish_reads(&db_client, user_id).await
    }

    async fn save_watch_position_and_publish(
        &self,
        user_id: Uuid,
        article_id: Uuid,
        position: WatchPosition,
    ) -> Result<()> {
        let db_client = self.db.get().await?;
        ArticleRead::save_watch_position(&db_client, user_id, article_id, position)
            .await
            .context("saving the video position")?;
        self.publish_reads(&db_client, user_id).await
    }

    async fn clear_watch_position_and_publish(
        &self,
        user_id: Uuid,
        article_id: Uuid,
    ) -> Result<()> {
        let db_client = self.db.get().await?;
        ArticleRead::clear_watch_position(&db_client, user_id, article_id)
            .await
            .context("clearing the video position")?;
        self.publish_reads(&db_client, user_id).await
    }

    async fn publish_reads(&self, db_client: &tokio_postgres::Client, user_id: Uuid) -> Result<()> {
        let reads = ArticleRead::rows_for_user(db_client, user_id)
            .await
            .context("loading article reads")?;
        self.publish_event(ArticleEvent::ReadsLoaded { user_id, reads });
        Ok(())
    }

    pub fn delete_article(&self, user_id: Uuid, article_id: Uuid, is_admin: bool) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result = async {
                    let client = service.db.get().await?;

                    // The statement names who may delete: a sharer only
                    // their own share, staff anyone's.
                    let deleter = match is_admin {
                        true => ArticleDeleter::Staff,
                        false => ArticleDeleter::Sharer(user_id),
                    };
                    let Some(deleted) =
                        Article::delete_returning(&client, article_id, deleter).await?
                    else {
                        anyhow::bail!("Article not found, or not yours to delete");
                    };
                    ModerationAuditLog::record_if(
                        &client,
                        is_admin && deleted.user_id != user_id,
                        user_id,
                        "article_delete",
                        "article",
                        Some(article_id),
                        json!({ "target_user_id": deleted.user_id, "url": deleted.url }),
                    )
                    .await?;
                    Ok::<_, anyhow::Error>(deleted.lounge_message_id)
                }
                .await;

                match result {
                    Ok(card) => {
                        service.publish_event(ArticleEvent::Deleted { user_id });
                        // The story is gone whatever happens to its card: a
                        // card left behind reads as its plain line.
                        if let Some(message_id) = card
                            && let Err(e) = service
                                .chat_service
                                .delete_house_card(user_id, message_id)
                                .await
                        {
                            late_core::error_span!(
                                "news_card_delete_failed",
                                error = ?e,
                                message_id = %message_id,
                                "failed to delete the story's lounge card"
                            );
                        }
                    }
                    Err(e) => {
                        late_core::error_span!(
                            "article_delete_failed",
                            error = ?e,
                            "failed to delete article"
                        );
                        service.publish_event(ArticleEvent::Failed {
                            user_id,
                            error: ArticleFailure::Errored(e.to_string()),
                            url: None,
                        });
                    }
                }
            }
            .instrument(info_span!(
                "article.delete",
                user_id = %user_id,
                article_id = %article_id
            )),
        );
    }

    /// Spawns a background task to process the URL asynchronously
    pub fn process_url(&self, user_id: Uuid, url: &str) -> tokio::task::AbortHandle {
        let service = self.clone();
        let target_url = url.to_string();
        let span_url = target_url.clone();

        let handle = tokio::spawn(
            async move {
                // One budget for the whole task: the share, then the body.
                let deadline = tokio::time::Instant::now() + PROCESS_URL_TIMEOUT;
                let processing =
                    tokio::time::timeout_at(deadline, service.do_process_url(user_id, &target_url))
                        .await;

                match processing {
                    // The share is up and its `Created` is out, so nothing
                    // past here can fail it: the card and the body steps log
                    // their own. They run as their own task, out of reach of
                    // the abort handle this task hands the session, so
                    // cancelling the composer never cuts either short.
                    Ok(Ok(article)) => {
                        let after_service = service.clone();
                        let article_id = article.id;
                        tokio::spawn(
                            async move {
                                after_service.post_lounge_card(&article).await;
                                after_service
                                    .store_body(article.id, &article.url, deadline)
                                    .await;
                            }
                            .instrument(info_span!(
                                "article.after_share_task",
                                article_id = %article_id
                            )),
                        );
                    }
                    Ok(Err(e)) => service.share_failed(user_id, &target_url, e),
                    Err(_) => service.share_failed(
                        user_id,
                        &target_url,
                        anyhow::anyhow!(
                            "article processing timed out after {} seconds",
                            PROCESS_URL_TIMEOUT.as_secs()
                        ),
                    ),
                }
            }
            .instrument(info_span!(
                "article.process_url_task",
                user_id = %user_id,
                url = %span_url
            )),
        );

        handle.abort_handle()
    }

    /// Every share that did not land ends here, once. A refusal
    /// (`ShareRefusal`) is the sharer's to see and logs at WARN; anything
    /// else is ours and logs at ERROR. Either way the sharer gets the text.
    fn share_failed(&self, user_id: Uuid, url: &str, e: anyhow::Error) {
        let error = match e.downcast::<ShareRefusal>() {
            Ok(refusal) => {
                tracing::warn!(?refusal, url = %url, "share refused");
                ArticleFailure::Refused(refusal)
            }
            Err(e) => {
                late_core::error_span!(
                    "article_process_failed",
                    error = ?e,
                    url = %url,
                    "failed to process article url"
                );
                ArticleFailure::Errored(e.to_string())
            }
        };
        self.publish_event(ArticleEvent::Failed {
            user_id,
            error,
            url: Some(url.to_string()),
        });
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id, url = %url))]
    async fn do_process_url(&self, user_id: Uuid, url: &str) -> Result<Article> {
        // cyberspace.online's API terms ban feeding their content to AI
        // systems, and this pipeline summarizes the page with AI. Hard stop
        // here so no share path (chat link, RSS share) can route their
        // content into the summarizer.
        if is_ai_blocklisted_url(url) {
            return Err(ShareRefusal::AiBlocklisted.into());
        }

        // 1. Quick checks, acquired and released before the slow AI work:
        //    the link is not in News already (first, so an RSS entry whose
        //    link is there is still marked shared), and the sharer is not
        //    inside their cooldown, so a share refused here never pays for the AI.
        tracing::info!(%url, "checking article url");
        {
            let client = self.db.get().await?;
            if Article::find_by_url(&client, url).await?.is_some() {
                return Err(ShareRefusal::Exists.into());
            }
            if let Some(remaining) = Article::share_cooldown_remaining(&**client, user_id).await? {
                return Err(ShareRefusal::Cooldown { remaining }.into());
            }
        }

        // YouTube gets its own path: oEmbed pins identity, AI writes the
        // summary. An X post gets a path with no AI in it at all, since the
        // post's own words are the content. Everything else goes through the
        // legacy AI-first flow.
        let extraction = if is_youtube_url(url) {
            self.extract_youtube(url).await?
        } else if let Some(status_id) = tweet_status_id(url) {
            self.extract_tweet(url, &status_id).await?
        } else {
            self.extract_via_ai(url).await?
        };

        let ascii_art = self
            .article_ascii_art(url, extraction.image_url.as_deref())
            .await?;

        // 4. Save to database and pay the sharer, scoped so the client is
        //    dropped before helper calls. Both share paths (the News composer
        //    and an RSS entry shared with `s`) land here, so this is the one
        //    place a share is rewarded.
        tracing::info!(%url, "saving article to database");
        let (article, reward) = {
            let mut db_client = self.db.get().await?;
            let (article, reward) = Article::create_shared(
                &mut db_client,
                user_id,
                ArticleParams {
                    user_id,
                    url: url.to_string(),
                    title: extraction.title.trim().to_string(),
                    summary: extraction.summary.trim().to_string(),
                    ascii_art,
                    blurb: extraction.blurb.as_deref().and_then(one_line),
                },
            )
            .await?;
            metrics::record_news_shared(reward);
            (article, reward)
        };

        // The insert fired `articles_changed`; every replica's listener,
        // this one included, refreshes the shared snapshot from it. The
        // card in #lounge is the next step (`post_lounge_card`).

        // 5. Publish Event
        tracing::info!(%url, "publishing ArticleEvent::Created");
        self.publish_event(ArticleEvent::Created {
            user_id,
            url: url.to_string(),
            reward,
        });

        Ok(article)
    }

    /// The share's card in #lounge: the sharer's line, `📰 Title url`, which
    /// is what IRC, search and the bartender read, then the story pointed at
    /// it, which is what chat draws it as. Runs after the share is up, so
    /// nothing here can fail it: every outcome is counted and logged here.
    #[tracing::instrument(skip(self, article), fields(article_id = %article.id))]
    pub(crate) async fn post_lounge_card(&self, article: &Article) {
        let title = article
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let body = format!("📰 {title} {}", article.url);
        let posted = self
            .chat_service
            .send_lounge_message_returning(article.user_id, body, true, Wording::HouseCard)
            .await;
        let message = match posted {
            Ok(Some(message)) => message,
            Ok(None) => unreachable!("a card's line always has its link"),
            Err(SendError::Refused(refusal)) => {
                metrics::record_news_card(NewsCardOutcome::Refused);
                tracing::info!(refusal = ?refusal, "news card refused by room rules");
                return;
            }
            Err(SendError::Failed(e)) => {
                metrics::record_news_card(NewsCardOutcome::PostFailed);
                late_core::error_span!(
                    "news_card_post_failed",
                    error = ?e,
                    "failed to post the news card"
                );
                return;
            }
        };
        let linked = async {
            let client = self.db.get().await?;
            Article::link_lounge_message(&client, article.user_id, article.id, message.id).await
        }
        .await;
        match linked {
            // The story was deleted while its card went up, so its delete
            // found no card to take: the card goes here instead.
            Ok(0) => {
                metrics::record_news_card(NewsCardOutcome::ShareGone);
                match self
                    .chat_service
                    .delete_house_card(article.user_id, message.id)
                    .await
                {
                    Ok(()) => {
                        tracing::info!(message_id = %message.id, "news card withdrawn, its story is gone");
                    }
                    Err(e) => {
                        late_core::error_span!(
                            "news_card_withdraw_failed",
                            error = ?e,
                            message_id = %message.id,
                            "failed to withdraw the card of a deleted story"
                        );
                    }
                }
            }
            Ok(_) => {
                metrics::record_news_card(NewsCardOutcome::Posted);
                tracing::info!(message_id = %message.id, "news card posted");
            }
            Err(e) => {
                metrics::record_news_card(NewsCardOutcome::LinkFailed);
                late_core::error_span!(
                    "news_card_link_failed",
                    error = ?e,
                    message_id = %message.id,
                    "failed to point the story at its card"
                );
            }
        }
    }

    /// The reader's body for a story that is already shared: fetched and
    /// stored as `ready`, or stored as `unavailable` (a video or an X post
    /// without a fetch, any page the fetch could not read). Runs inside the
    /// share's own budget, `deadline`. This is the body step's orchestration:
    /// its every outcome is logged and counted here, and none of them reaches
    /// the sharer, whose share already succeeded.
    #[tracing::instrument(skip(self, deadline), fields(article_id = %article_id, url = %url))]
    pub(crate) async fn store_body(
        &self,
        article_id: Uuid,
        url: &str,
        deadline: tokio::time::Instant,
    ) {
        let read = self.read_body(url, deadline).await;
        let stored = self.store_read_body(article_id, &read).await;
        match (read, stored) {
            (_, Err(e)) => {
                metrics::record_news_body_fetch(BodyFetchOutcome::StoreFailed);
                late_core::error_span!(
                    "article_body_store_failed",
                    error = ?e,
                    article_id = %article_id,
                    "failed to store article body"
                );
            }
            (BodyRead::Ready(body), Ok(())) => {
                metrics::record_news_body_fetch(BodyFetchOutcome::Ready);
                tracing::info!(
                    words = body.word_count,
                    lines = body.lines.len(),
                    "article body stored"
                );
            }
            (BodyRead::Skipped, Ok(())) => {
                metrics::record_news_body_fetch(BodyFetchOutcome::Skipped);
                tracing::info!("article body skipped for a video or x post");
            }
            (BodyRead::Failed(error), Ok(())) => {
                metrics::record_news_body_fetch(BodyFetchOutcome::Failed(error.failure));
                tracing::warn!(
                    failure = ?error.failure,
                    error = ?error.source,
                    "article body unavailable"
                );
            }
        }
    }

    async fn read_body(&self, url: &str, deadline: tokio::time::Instant) -> BodyRead {
        if is_youtube_url(url) || tweet_status_id(url).is_some() {
            return BodyRead::Skipped;
        }
        match tokio::time::timeout_at(deadline, self.fetch_readable_body(url)).await {
            Ok(Ok(body)) => BodyRead::Ready(body),
            Ok(Err(error)) => BodyRead::Failed(error),
            Err(_) => BodyRead::Failed(BodyFetchError::new(
                BodyFetchFailure::Timeout,
                anyhow::anyhow!("the share's processing budget ran out"),
            )),
        }
    }

    async fn fetch_readable_body(&self, url: &str) -> Result<ReadableBody, BodyFetchError> {
        let page = body::fetch_page(&self.body_client, url).await?;
        let extracted =
            tokio::task::spawn_blocking(move || body::readable_body(&page.html, &page.final_url))
                .await;
        match extracted {
            Ok(Ok(body)) => Ok(body),
            Ok(Err(error)) => Err(error),
            Err(join) => Err(BodyFetchError::new(BodyFetchFailure::Extract, join)),
        }
    }

    async fn store_read_body(&self, article_id: Uuid, read: &BodyRead) -> Result<()> {
        let client = self.db.get().await?;
        match read {
            BodyRead::Ready(body) => {
                ArticleBody::store_ready(&client, article_id, body.word_count, &body.lines).await
            }
            BodyRead::Skipped | BodyRead::Failed(_) => {
                ArticleBody::store_unavailable(&client, article_id).await
            }
        }
    }

    /// Load the one body a reader is showing. The answer goes back to the
    /// asking session alone, on the returned channel: no other session, of
    /// this user or anyone, ever sees it. A load that fails is logged here
    /// and answered `Failed`, which the reader turns into a banner.
    pub fn load_body_task(
        &self,
        user_id: Uuid,
        article_id: Uuid,
        load: BodyLoad,
    ) -> oneshot::Receiver<BodyReply> {
        let (tx, rx) = oneshot::channel();
        let service = self.clone();
        tokio::spawn(
            async move {
                let loaded = async {
                    let client = service.db.get().await?;
                    ArticleBody::find(&client, article_id).await
                }
                .await;
                let reply = match loaded {
                    Ok(body) => {
                        match load {
                            BodyLoad::Open => metrics::record_news_reader_opened(match &body {
                                Some(body) => body.status(),
                                None => BodyStatus::Pending,
                            }),
                            BodyLoad::Landed => {}
                        }
                        BodyReply::Loaded(body)
                    }
                    Err(e) => {
                        late_core::error_span!(
                            "article_body_load_failed",
                            error = ?e,
                            user_id = %user_id,
                            article_id = %article_id,
                            "failed to load article body"
                        );
                        BodyReply::Failed
                    }
                };
                // A reader closed or reopened since asking has dropped its
                // receiver; the answer is then nobody's.
                let _ = tx.send(reply);
            }
            .instrument(info_span!(
                "article.load_body",
                user_id = %user_id,
                article_id = %article_id
            )),
        );
        rx
    }

    /// The body sweep, hourly on every replica: settle the stories whose
    /// fetch was cut short, retire the text of old bodies. Each is one
    /// idempotent statement, so replicas racing it is harmless.
    pub fn start_body_sweep_task(&self) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            loop {
                service
                    .sweep_bodies()
                    .instrument(info_span!("article.body_sweep"))
                    .await;
                tokio::time::sleep(ARTICLE_BODY_SWEEP_INTERVAL).await;
            }
        })
    }

    async fn sweep_bodies(&self) {
        let swept = async {
            let client = self.db.get().await?;
            let now = chrono::Utc::now();
            let settled =
                ArticleBody::settle_pending_before(&client, now - ARTICLE_BODY_PENDING_GRACE)
                    .await
                    .context("settling pending bodies")?;
            let retired = ArticleBody::retire_fetched_before(&client, now - ARTICLE_BODY_RETENTION)
                .await
                .context("retiring stale bodies")?;
            Ok::<_, anyhow::Error>((settled, retired))
        }
        .await;
        match swept {
            Ok((settled, retired)) => {
                tracing::info!(settled, retired, "swept article bodies");
            }
            Err(e) => late_core::error_span!(
                "article_body_sweep_failed",
                error = ?e,
                "failed to sweep article bodies"
            ),
        }
    }

    async fn article_ascii_art(&self, url: &str, image_url: Option<&str>) -> Result<String> {
        let Some(img_url) = image_url.filter(|s| !s.trim().is_empty() && *s != "null") else {
            return Ok(procedural_ascii_art(url));
        };

        // Safely resolve relative URLs against the base URL.
        let parsed_base = reqwest::Url::parse(url)?;
        let parsed_img = parsed_base.join(img_url)?;

        tracing::info!(%url, image_url = %parsed_img, "fetching article image for ASCII art");
        match tokio::time::timeout(
            ARTICLE_IMAGE_FETCH_TIMEOUT,
            self.fetch_article_image_ascii(parsed_img),
        )
        .await
        {
            Ok(Ok(ascii_art)) => Ok(ascii_art),
            Ok(Err(e)) => {
                tracing::warn!(%url, error = ?e, "article image ASCII blocked; using procedural placeholder");
                Ok(procedural_ascii_art(url))
            }
            Err(_) => {
                tracing::warn!(
                    %url,
                    timeout_secs = ARTICLE_IMAGE_FETCH_TIMEOUT.as_secs(),
                    "article image ASCII timed out; using procedural placeholder"
                );
                Ok(procedural_ascii_art(url))
            }
        }
    }

    async fn fetch_article_image_ascii(&self, url: reqwest::Url) -> Result<String> {
        let mut res = self.http_client.get(url).send_traced().await?;
        if !res.status().is_success() {
            anyhow::bail!("image fetch returned HTTP {}", res.status());
        }

        if let Some(content_length) = res.content_length()
            && content_length > ARTICLE_IMAGE_MAX_BYTES
        {
            anyhow::bail!(
                "image content-length {} exceeds {} byte limit",
                content_length,
                ARTICLE_IMAGE_MAX_BYTES
            );
        }

        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await? {
            let next_len = bytes.len() + chunk.len();
            if next_len as u64 > ARTICLE_IMAGE_MAX_BYTES {
                anyhow::bail!(
                    "image body exceeded {} byte limit while streaming",
                    ARTICLE_IMAGE_MAX_BYTES
                );
            }
            bytes.extend_from_slice(&chunk);
        }

        let (width, height) = image::ImageReader::new(std::io::Cursor::new(bytes.as_slice()))
            .with_guessed_format()?
            .into_dimensions()?;
        let pixels = u64::from(width) * u64::from(height);
        if pixels > ARTICLE_IMAGE_MAX_PIXELS {
            anyhow::bail!(
                "image dimensions {}x{} exceed {} pixel limit",
                width,
                height,
                ARTICLE_IMAGE_MAX_PIXELS
            );
        }

        Ok(
            late_core::ascii::bytes_to_ascii(&bytes, ASCII_WIDTH, ASCII_HEIGHT)
                .unwrap_or_else(|_| "Image Convert Error".to_string()),
        )
    }

    /// AI-first extraction for everything without a dedicated path.
    #[tracing::instrument(skip(self), fields(url = %url))]
    async fn extract_via_ai(&self, url: &str) -> Result<ArticleExtraction> {
        tracing::info!(%url, "researching article via AI search");
        let system_prompt = "You are a helpful assistant. Research the provided URL using Google Search. First, check if this is a valid article, news site, blog, or youtube video. If the link is explicitly NSFW (like PornHub), malicious, spam, or otherwise invalid, you MUST return strictly: {\"title\": \"INVALID_OR_NSFW\", \"image_url\": null, \"summary\": \"Rejected\"}. Otherwise, extract its actual title, the main image/thumbnail URL (often from og:image), a 3 short bullet point summary of its content, and a blurb: one plain sentence of at most 100 characters saying what the whole page is about, without repeating its title. Return the result strictly as a JSON object with keys: 'title', 'image_url' (null if none found), 'summary', and 'blurb'.";

        let json_str = self
            .ai_service
            .generate_json_with_search(system_prompt, url)
            .await?
            .context("AI failed to return extraction")?;

        let extraction: ArticleExtraction =
            serde_json::from_str(&json_str).context("failed to parse AI json extraction")?;

        if extraction.title == "INVALID_OR_NSFW" {
            return Err(ShareRefusal::Rejected.into());
        }

        Ok(extraction)
    }

    /// YouTube fast path. oEmbed gives us authoritative title/author/thumbnail
    /// pinned to the exact URL; the AI is then asked only for the words, a
    /// summary and a blurb, with that identity injected as context. Worst case on AI failure is the
    /// generic `youtube_fallback_summary`.
    #[tracing::instrument(skip(self), fields(url = %url))]
    async fn extract_youtube(&self, url: &str) -> Result<ArticleExtraction> {
        let identity = self
            .fetch_youtube_identity(url)
            .await?
            .ok_or(ShareRefusal::YoutubeUnresolved)?;

        let written = match self
            .fetch_youtube_ai_summary(&identity.title, &identity.author, url)
            .await
        {
            Ok(Some(written)) if !written.summary.trim().is_empty() => Some(written),
            Ok(_) => None,
            Err(e) => {
                tracing::warn!(error = ?e, "YouTube AI summary failed, using fallback");
                None
            }
        };

        let (summary, blurb) = match written {
            Some(written) => (written.summary, written.blurb),
            None => (youtube_fallback_summary(&identity.author), None),
        };

        Ok(ArticleExtraction {
            title: identity.title,
            image_url: identity.thumbnail_url,
            summary,
            blurb,
        })
    }

    /// Hit YouTube's oEmbed endpoint and return the video's canonical
    /// identity. `None` on any non-success or empty-title response.
    #[tracing::instrument(skip(self), fields(url = %url))]
    async fn fetch_youtube_identity(&self, url: &str) -> Result<Option<YoutubeIdentity>> {
        if !is_youtube_url(url) {
            return Ok(None);
        }

        let endpoint = reqwest::Url::parse_with_params(
            "https://www.youtube.com/oembed",
            &[("url", url), ("format", "json")],
        )?;

        let res = self.http_client.get(endpoint).send_traced().await?;
        if !res.status().is_success() {
            return Ok(None);
        }

        let payload: YoutubeOEmbedResponse = res.json().await?;
        let title = payload.title.trim().to_string();
        if title.is_empty() {
            return Ok(None);
        }
        let author = payload.author_name.trim().to_string();
        let thumbnail_url = if payload.thumbnail_url.trim().is_empty() {
            None
        } else {
            Some(payload.thumbnail_url)
        };

        Ok(Some(YoutubeIdentity {
            title,
            author,
            thumbnail_url,
        }))
    }

    /// Ask the AI for a summary of a known video. The user message must be
    /// just the raw URL: Gemini only invokes its Search tool when the
    /// prompt looks like a research task, not a formatting task. Verified
    /// title and channel go in the system prompt as context.
    #[tracing::instrument(skip(self), fields(url = %url, title = %title, author = %author))]
    async fn fetch_youtube_ai_summary(
        &self,
        title: &str,
        author: &str,
        url: &str,
    ) -> Result<Option<YoutubeSummary>> {
        let system_prompt = format!(
            "You are a helpful assistant. Research the provided YouTube URL using Google Search and describe the video's content. For context, the video's verified title is \"{title}\" and the channel is \"{author}\" — use this to make sure Search results refer to the correct video. Write a concise 3 bullet point summary of what the video is about. If Search results are thin, use the title and channel to infer what the video covers. Also write a blurb: one plain sentence of at most 100 characters saying what the whole video is about, without repeating its title. Return the result strictly as a JSON object with two keys: 'summary', containing either an array of 3 short bullet point strings or a single string with the bullets separated by newlines, and 'blurb', a string. Do not wrap the JSON in markdown."
        );

        let Some(json_str) = self
            .ai_service
            .generate_json_with_search(&system_prompt, url)
            .await?
        else {
            return Ok(None);
        };

        tracing::debug!(%url, raw_response = %json_str, "YouTube AI summary response");

        match serde_json::from_str::<YoutubeSummary>(&json_str) {
            Ok(parsed) => Ok(Some(parsed)),
            Err(e) => {
                tracing::warn!(error = ?e, json = %json_str, "failed to parse YouTube AI summary JSON");
                Ok(None)
            }
        }
    }

    /// X post path, with no AI anywhere in it. A post's own words *are* the
    /// content, so there is nothing to research and nothing to summarize:
    /// oEmbed hands us the author, the text, and the date, and the card is
    /// built from those. The AI path invented titles for these links because
    /// x.com serves no `og:` tags even to crawlers and Search has almost
    /// nothing indexed against a bare status URL.
    #[tracing::instrument(skip(self), fields(url = %url, status_id = %status_id))]
    async fn extract_tweet(&self, url: &str, status_id: &str) -> Result<ArticleExtraction> {
        let identity = self
            .fetch_tweet_identity(url)
            .await?
            .ok_or(ShareRefusal::XUnresolved)?;

        // oEmbed carries neither an image nor a sensitivity flag, so this is
        // the only source for either, and the sensitivity flag is the only
        // NSFW gate on this path. A lookup that cannot answer therefore
        // rejects the share rather than waving it through unscreened; the
        // counter makes an fxtwitter outage visible as a run of
        // `unavailable` verdicts.
        let media = match self.fetch_tweet_media(status_id).await {
            Ok(media) => media,
            Err(e) => {
                metrics::record_news_x_media_lookup(XMediaLookup::Unavailable);
                tracing::warn!(%url, error = ?e, "tweet media lookup failed; rejecting the share unscreened");
                return Err(ShareRefusal::XUnconfirmed.into());
            }
        };

        if media.possibly_sensitive {
            metrics::record_news_x_media_lookup(XMediaLookup::Sensitive);
            return Err(ShareRefusal::Rejected.into());
        }
        metrics::record_news_x_media_lookup(XMediaLookup::Clean);

        Ok(ArticleExtraction {
            title: tweet_title(&identity.author_name, &identity.lines[0]),
            image_url: media.thumbnail_url,
            summary: tweet_summary(&identity),
            blurb: None,
        })
    }

    /// Hit X's oEmbed endpoint and return the post's public identity. `None`
    /// on any non-success response (a deleted, protected, or never-existed
    /// post answers `404`) or on a body with no post text in it.
    #[tracing::instrument(skip(self), fields(url = %url))]
    async fn fetch_tweet_identity(&self, url: &str) -> Result<Option<TweetIdentity>> {
        let endpoint = reqwest::Url::parse_with_params(
            TWEET_OEMBED_ENDPOINT,
            &[("url", url), ("omit_script", "1"), ("dnt", "true")],
        )?;

        let res = self.http_client.get(endpoint).send_traced().await?;
        if !res.status().is_success() {
            tracing::warn!(%url, status = %res.status(), "X oEmbed did not return a post");
            return Ok(None);
        }

        let payload: TweetOEmbedResponse = res.json().await?;
        let lines = tweet_text_from_oembed_html(&payload.html);
        if lines.is_empty() {
            tracing::warn!(%url, "X oEmbed body carried no post text");
            return Ok(None);
        }

        Ok(Some(TweetIdentity {
            author_name: payload.author_name.trim().to_string(),
            handle: handle_from_author_url(&payload.author_url),
            date: tweet_date_from_oembed_html(&payload.html),
            lines,
        }))
    }

    /// The post's thumbnail and sensitivity flag, which oEmbed does not
    /// carry. Any response that is not a post is an error, because without
    /// the flag the caller has no verdict on the post at all.
    #[tracing::instrument(skip(self), fields(status_id = %status_id))]
    async fn fetch_tweet_media(&self, status_id: &str) -> Result<TweetMedia> {
        let endpoint = reqwest::Url::parse(&format!("{TWEET_MEDIA_ENDPOINT}{status_id}"))?;
        let res = self
            .http_client
            .get(endpoint)
            .header(reqwest::header::USER_AGENT, TWEET_MEDIA_USER_AGENT)
            .timeout(TWEET_MEDIA_TIMEOUT)
            .send_traced()
            .await?;
        if !res.status().is_success() {
            anyhow::bail!("tweet media lookup answered {}", res.status());
        }

        let payload: TweetMediaResponse = res.json().await?;
        let Some(tweet) = payload.tweet else {
            anyhow::bail!("tweet media lookup answered without a post");
        };

        Ok(TweetMedia {
            thumbnail_url: tweet
                .media
                .and_then(|media| media.all.into_iter().find_map(tweet_media_image)),
            possibly_sensitive: tweet.possibly_sensitive,
        })
    }
}

/// What the body step read for one story, before it is stored.
enum BodyRead {
    Ready(ReadableBody),
    /// A video or an X post: no page to read, by design.
    Skipped,
    Failed(BodyFetchError),
}

/// Why a reader asks for its body. Only an open counts toward
/// `late_ssh_news_reader_opens_total`; asking again once a pending body has
/// landed is the same open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyLoad {
    Open,
    Landed,
}

/// The answer to one reader's body request.
#[derive(Debug)]
pub enum BodyReply {
    /// The stored body; `None` is a story whose fetch has not landed.
    Loaded(Option<ArticleBody>),
    /// The row could not be read; the service has logged it.
    Failed,
}

/// How one story's body step ended, for `late_ssh_news_body_fetches_total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyFetchOutcome {
    Ready,
    Skipped,
    Failed(BodyFetchFailure),
    /// The read finished but the row did not land; the card stays pending.
    StoreFailed,
}

#[derive(Deserialize)]
struct ArticleExtraction {
    title: String,
    image_url: Option<String>,
    #[serde(with = "summary_parser")]
    summary: String,
    /// The page in one sentence. The shape is held by the prompt alone, so
    /// an answer without it, or with something else in its place, still
    /// makes a story.
    #[serde(default, with = "blurb_parser")]
    blurb: Option<String>,
}

#[derive(Deserialize)]
struct YoutubeOEmbedResponse {
    title: String,
    #[serde(default)]
    author_name: String,
    #[serde(default)]
    thumbnail_url: String,
}

#[derive(Deserialize)]
struct TweetOEmbedResponse {
    #[serde(default)]
    author_name: String,
    /// `https://x.com/<handle>`, the structured source for the handle,
    /// which the rendered blockquote only spells out in prose.
    #[serde(default)]
    author_url: String,
    /// The rendered `<blockquote>`. This is where the post's own text is:
    /// oEmbed has no plain-text field for it.
    #[serde(default)]
    html: String,
}

/// An X post's public identity, parsed out of the oEmbed blockquote.
struct TweetIdentity {
    author_name: String,
    handle: String,
    /// The post's own text, one entry per line the author broke it into.
    /// Never empty: a body with no text never becomes an identity.
    lines: Vec<String>,
    date: Option<String>,
}

/// The two things oEmbed does not carry.
struct TweetMedia {
    thumbnail_url: Option<String>,
    possibly_sensitive: bool,
}

/// How the fxtwitter lookup behind an X share resolved. That lookup is the
/// only NSFW gate on the X path, so `Unavailable` counts the shares the gate
/// turned away without a verdict, which is what an fxtwitter outage looks
/// like from the outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XMediaLookup {
    Clean,
    Sensitive,
    Unavailable,
}

/// What a press of `s` did to the shelf: what `news::State::toggle_save`
/// returns (and `news::state::save_banner` words), and what
/// `metrics::record_news_save` counts: a write's outcome, or the session's
/// own refusal (`ArticleService::record_refused_save`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewsSaveOutcome {
    Saved,
    Unsaved,
    Full,
}

/// The video stories among `items` (the feed and the cards, a story in both
/// named twice), newest share first, each with its video's id. A channel
/// or a playlist page is no video (`video::state::youtube_video_id`).
fn video_stories<'a>(items: impl Iterator<Item = &'a ArticleFeedItem>) -> Vec<(Uuid, String)> {
    let mut videos: Vec<(&Article, String)> = items
        .filter_map(|item| {
            youtube_video_id(&item.article.url).map(|video_id| (&item.article, video_id))
        })
        .collect();
    videos.sort_by_key(|(article, _)| std::cmp::Reverse(article.created));
    videos
        .into_iter()
        .map(|(article, video_id)| (article.id, video_id))
        .collect()
}

/// Bring `slots` in step with the snapshot's video stories: forget the ones
/// that left, and mark each story seen for the first time as fetching.
/// Returns the stories to fetch, in `videos`' order.
fn plan_thumbnails(
    slots: &mut HashMap<Uuid, ThumbnailSlot>,
    videos: &[(Uuid, String)],
) -> Vec<(Uuid, String)> {
    let in_snapshot: HashSet<Uuid> = videos.iter().map(|(article_id, _)| *article_id).collect();
    slots.retain(|article_id, _| in_snapshot.contains(article_id));
    let mut to_fetch = Vec::new();
    for (article_id, video_id) in videos {
        match slots.get(article_id) {
            Some(ThumbnailSlot::Fetching | ThumbnailSlot::Ready(_) | ThumbnailSlot::Failed) => {}
            None => {
                slots.insert(*article_id, ThumbnailSlot::Fetching);
                to_fetch.push((*article_id, video_id.clone()));
            }
        }
    }
    to_fetch
}

/// Whether a story's thumbnail is still to fetch: not once the story left
/// the snapshot, and not once a fetch has answered for it.
fn awaits_fetch(slots: &HashMap<Uuid, ThumbnailSlot>, article_id: Uuid) -> bool {
    match slots.get(&article_id) {
        Some(ThumbnailSlot::Fetching) => true,
        Some(ThumbnailSlot::Ready(_) | ThumbnailSlot::Failed) | None => false,
    }
}

/// Put a finished fetch in its story's slot, when the slot still waits for
/// one. A story that left the snapshot while its fetch ran was forgotten by
/// `plan_thumbnails` and stays forgotten. One that left and came back can
/// have two fetches out: the first answer stands, so a late failure never
/// takes a landed thumbnail away.
fn land_thumbnail(
    slots: &mut HashMap<Uuid, ThumbnailSlot>,
    article_id: Uuid,
    landed: ThumbnailSlot,
) {
    match slots.get_mut(&article_id) {
        Some(slot @ ThumbnailSlot::Fetching) => *slot = landed,
        Some(ThumbnailSlot::Ready(_) | ThumbnailSlot::Failed) | None => {}
    }
}

/// The thumbnails that have landed.
fn ready_thumbnails(slots: &HashMap<Uuid, ThumbnailSlot>) -> HashMap<Uuid, Thumbnail> {
    slots
        .iter()
        .filter_map(|(article_id, slot)| match slot {
            ThumbnailSlot::Ready(thumbnail) => Some((*article_id, thumbnail.clone())),
            ThumbnailSlot::Fetching | ThumbnailSlot::Failed => None,
        })
        .collect()
}

/// How a share's card in #lounge went (`ArticleService::post_lounge_card`),
/// what `metrics::record_news_card` counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewsCardOutcome {
    /// Posted and pointed at: chat draws it as the card.
    Posted,
    /// The room's rules turned the line away (slow mode, a young account's
    /// link cooldown, a ban): the story is in News only.
    Refused,
    PostFailed,
    /// Posted, but the story does not point at it: it reads as its plain
    /// line.
    LinkFailed,
    /// Posted, but the story was deleted before it could point at it: the
    /// card is taken back out.
    ShareGone,
}

/// One step on a reader's shelf, run in its session's order by
/// `ArticleService::shelf_task`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShelfStep {
    /// Re-read the shelf.
    Load,
    /// Put the story on it.
    Save(Uuid),
    /// Take the story off it.
    Unsave(Uuid),
}

#[derive(Deserialize)]
struct TweetMediaResponse {
    #[serde(default)]
    tweet: Option<TweetMediaTweet>,
}

#[derive(Deserialize)]
struct TweetMediaTweet {
    #[serde(default)]
    possibly_sensitive: bool,
    #[serde(default)]
    media: Option<TweetMediaList>,
}

#[derive(Deserialize)]
struct TweetMediaList {
    #[serde(default)]
    all: Vec<TweetMediaItem>,
}

#[derive(Deserialize)]
struct TweetMediaItem {
    #[serde(default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(rename = "type", default)]
    kind: String,
}

/// Verified YouTube video identity pulled from oEmbed.
struct YoutubeIdentity {
    title: String,
    author: String,
    thumbnail_url: Option<String>,
}

/// What the AI writes in the YouTube path: the words, never the identity.
#[derive(Deserialize)]
struct YoutubeSummary {
    #[serde(with = "summary_parser")]
    summary: String,
    /// The video in one sentence, optional for the same reason as
    /// `ArticleExtraction::blurb`.
    #[serde(default, with = "blurb_parser")]
    blurb: Option<String>,
}

mod summary_parser {
    use serde::{Deserialize, Deserializer};
    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<String, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Summary {
            String(String),
            Array(Vec<String>),
        }
        match Summary::deserialize(deserializer)? {
            Summary::String(s) => Ok(s),
            Summary::Array(arr) => {
                let bulleted = arr
                    .into_iter()
                    .map(|s| format!("• {}", s))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(bulleted)
            }
        }
    }
}

/// A blurb is a garnish on the reply: a string is taken, and anything else
/// the model put in its place is no blurb, never a reply that fails to
/// parse.
mod blurb_parser {
    use serde::{Deserialize, Deserializer};
    use serde_json::Value;
    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(match Value::deserialize(deserializer)? {
            Value::String(text) => Some(text),
            Value::Null
            | Value::Bool(_)
            | Value::Number(_)
            | Value::Array(_)
            | Value::Object(_) => None,
        })
    }
}

/// Placeholder summary for when the AI summary call returns nothing:
/// usually because the API key is unset or Gemini came back empty.
fn youtube_fallback_summary(author: &str) -> String {
    let who = author.trim();
    let who = if who.is_empty() {
        "unknown channel"
    } else {
        who
    };
    format!("• YouTube video by {who}.\n• Open the link to watch on YouTube.")
}

fn display_author(usernames: &HashMap<Uuid, String>, user_id: Uuid) -> String {
    usernames
        .get(&user_id)
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| user_id.to_string()[..8].to_string())
}

/// Domains whose content must never reach the AI summarizer. Currently just
/// cyberspace.online: their API terms ban feeding their content to AI systems.
fn is_ai_blocklisted_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    host == "cyberspace.online" || host.ends_with(".cyberspace.online")
}

pub(crate) fn is_youtube_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    host == "youtu.be"
        || host.ends_with(".youtu.be")
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
}

fn is_twitter_host(host: &str) -> bool {
    host == "twitter.com"
        || host.ends_with(".twitter.com")
        || host == "x.com"
        || host.ends_with(".x.com")
}

/// The `/status/<id>` id inside an X post URL, which is the only X shape
/// oEmbed resolves. Profile, search, and list URLs return `None` and stay on
/// the generic AI path. Trailing segments (`/photo/1`, `/video/1`) and query
/// strings (`?s=20`) are ignored.
fn tweet_status_id(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if !is_twitter_host(parsed.host_str()?) {
        return None;
    }

    let mut segments = parsed.path_segments()?;
    while let Some(segment) = segments.next() {
        if segment != "status" && segment != "statuses" {
            continue;
        }
        let id = segments.next()?;
        return (!id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then(|| id.to_string());
    }
    None
}

/// Headline for a post card: the author and the post's opening line, which
/// is what makes one post distinguishable from another in the feed.
fn tweet_title(author_name: &str, headline: &str) -> String {
    match author_name.trim() {
        "" => truncate_for_chat(headline, TWEET_TITLE_MAX_CHARS),
        author => truncate_for_chat(&format!("{author} on X: {headline}"), TWEET_TITLE_MAX_CHARS),
    }
}

/// The post's own lines as bullets, closed by the attribution. A post that
/// breaks its own text into lines keeps that shape, which is usually how the
/// author meant it to read.
fn tweet_summary(identity: &TweetIdentity) -> String {
    let mut bullets: Vec<String> = identity
        .lines
        .iter()
        .take(TWEET_TEXT_BULLETS)
        .map(|line| format!("• {line}"))
        .collect();
    bullets.push(format!("• {}", tweet_attribution(identity)));
    bullets.join("\n")
}

fn tweet_attribution(identity: &TweetIdentity) -> String {
    let who = match (identity.author_name.trim(), identity.handle.trim()) {
        ("", "") => "an X account".to_string(),
        ("", handle) => format!("@{handle}"),
        (name, "") => name.to_string(),
        (name, handle) => format!("{name} (@{handle})"),
    };

    match identity
        .date
        .as_deref()
        .map(str::trim)
        .filter(|date| !date.is_empty())
    {
        Some(date) => format!("Posted by {who} on X, {date}."),
        None => format!("Posted by {who} on X."),
    }
}

/// The still image for one media item: a video's thumbnail, or the photo
/// itself. A video's own URL is an mp4 and would only waste an image fetch.
fn tweet_media_image(item: TweetMediaItem) -> Option<String> {
    match item.kind.as_str() {
        "photo" => item.thumbnail_url.or(item.url),
        _ => item.thumbnail_url,
    }
}

/// The handle out of oEmbed's `author_url` (`https://x.com/OpenAI`).
fn handle_from_author_url(author_url: &str) -> String {
    let Ok(parsed) = reqwest::Url::parse(author_url) else {
        return String::new();
    };
    parsed
        .path_segments()
        .and_then(|mut segments| segments.next())
        .unwrap_or_default()
        .trim()
        .trim_start_matches('@')
        .to_string()
}

/// The post's own words out of the `<blockquote>` oEmbed returns, one entry
/// per non-empty line. The text lives in the first `<p>`, `<br>` is the
/// author's line break, and the trailing `pic.twitter.com/...` anchor is X's
/// own media shortlink rather than anything the author typed.
fn tweet_text_from_oembed_html(html: &str) -> Vec<String> {
    let Some(body) = inner_html(html, "p") else {
        return Vec::new();
    };

    let with_breaks = body
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n");
    let text = decode_html_entities(&strip_tags(&unwrap_anchors(&with_breaks)));

    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// The post's date out of the attribution that follows the text, where
/// oEmbed renders it as the last link in the blockquote.
fn tweet_date_from_oembed_html(html: &str) -> Option<String> {
    let attribution = &html[html.find("</p>")? + "</p>".len()..];
    let anchor = &attribution[attribution.rfind("<a")?..];
    let start = anchor.find('>')? + 1;
    let end = anchor.find("</a>")?;
    if end <= start {
        return None;
    }

    let date = decode_html_entities(anchor[start..end].trim());
    (!date.is_empty()).then_some(date)
}

/// Replace each `<a>` with its own text, dropping X's media shortlinks
/// (`pic.twitter.com/xxxx`) entirely: they render as noise in a card and
/// point back at the post we already link.
fn unwrap_anchors(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(start) = rest.find("<a") {
        out.push_str(&rest[..start]);
        let anchor = &rest[start..];
        let Some(close) = anchor.find("</a>") else {
            out.push_str(anchor);
            return out;
        };

        let text = anchor[..close]
            .find('>')
            .map(|open_end| &anchor[open_end + 1..close])
            .unwrap_or_default();
        if !is_media_shortlink(text) {
            out.push_str(text);
        }
        rest = &anchor[close + "</a>".len()..];
    }

    out.push_str(rest);
    out
}

fn is_media_shortlink(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("pic.twitter.com/") || text.starts_with("pic.x.com/")
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match (ch, in_tag) {
            ('<', _) => in_tag = true,
            ('>', _) => in_tag = false,
            (_, false) => out.push(ch),
            (_, true) => {}
        }
    }
    out
}

/// `&amp;` is decoded last so a double-encoded `&amp;lt;` stays literal text
/// instead of turning into a `<`.
fn decode_html_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "\u{2014}")
        .replace("&amp;", "&")
}

/// The contents of the first `<tag ...>...</tag>` pair.
fn inner_html(html: &str, tag: &str) -> Option<String> {
    let start = html.find(&format!("<{tag}"))?;
    let content_start = start + html[start..].find('>')? + 1;
    let end = content_start + html[content_start..].find(&format!("</{tag}>"))?;
    Some(html[content_start..end].to_string())
}

fn procedural_ascii_art(url: &str) -> String {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    let mut seed = hasher.finish();

    let chars = b" .:-=+*#%@";
    let width = ASCII_WIDTH as usize;
    let height = ASCII_HEIGHT as usize;
    let mut art = String::with_capacity(width * height + height);
    for y in 0..height {
        for _x in 0..width {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let idx = (seed >> 59) as usize % chars.len();
            art.push(chars[idx] as char);
        }
        if y < height - 1 {
            art.push('\n');
        }
    }
    art
}

fn truncate_for_chat(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }

    let mut out = String::new();
    for ch in input.chars().take(max_chars.saturating_sub(3)) {
        out.push(ch);
    }
    out.push_str("...");
    out
}

#[cfg(test)]
#[path = "svc_internal_test.rs"]
mod svc_internal_test;
