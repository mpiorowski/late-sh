use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::{
    db::Db,
    models::{
        article::NewsShareReward,
        rss_entry::{RssEntry, RssEntryParams, RssEntryView},
        rss_feed::RssFeed,
        rss_feed_read::RssFeedRead,
    },
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::{broadcast, watch};
use tracing::{Instrument, info_span};
use uuid::Uuid;

const ENTRY_LIMIT: i64 = 100;
// Keep at least this many recent entries visible per feed so one
// high-volume feed cannot evict weekly/monthly feeds from the inbox.
const PER_FEED_ENTRY_LIMIT: i64 = 20;
const POLL_LIMIT: i64 = 64;
/// Owners gone this long stop costing a fetch. Their first login puts their
/// feeds at the front of the next poll, so at worst they wait one interval.
const OWNER_ABSENT_AFTER_DAYS: i64 = 14;
/// Well past the 20 per feed the list shows. An item a feed keeps listing past
/// this many newer ones is pruned, and `upsert_for_feed` keeps it out after
/// that.
const KEEP_ENTRIES_PER_FEED: i64 = 100;
/// Rows to delete per poll, so the backlog drains over days instead of a
/// single burst of WAL against the throttled backup plugin.
const PRUNE_BATCH: i64 = 5_000;
const POLL_INTERVAL: Duration = Duration::from_secs(30 * 60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const FEED_MAX_BYTES: usize = 1_000_000;
const FEED_MAX_REDIRECTS: usize = 5;
const MAX_ENTRIES_PER_FETCH: usize = 20;

#[derive(Clone, Default)]
pub struct FeedSnapshot {
    pub user_id: Option<Uuid>,
    /// Which list produced this snapshot, in the order the lists started.
    pub seq: u64,
    pub feeds: Vec<RssFeed>,
    pub entries: Vec<RssEntryView>,
}

#[derive(Clone, Debug)]
pub enum FeedEvent {
    FeedAdded {
        user_id: Uuid,
    },
    FeedDeleted {
        user_id: Uuid,
    },
    FeedFailed {
        user_id: Uuid,
        error: String,
    },
    UnreadCountUpdated {
        user_id: Uuid,
        unread_count: i64,
        last_read_at: Option<DateTime<Utc>>,
    },
    NewEntriesAvailable {
        user_id: Uuid,
        unread_count: i64,
    },
    EntryDismissed {
        user_id: Uuid,
    },
    EntryShared {
        user_id: Uuid,
        /// What the share minted, or `None` when the entry was marked shared
        /// because its link was already in News and nothing was published.
        reward: Option<NewsShareReward>,
    },
}

impl FeedEvent {
    /// The user the event is about. Every session hears every event and
    /// takes its own.
    pub fn user_id(&self) -> Uuid {
        match self {
            FeedEvent::FeedAdded { user_id }
            | FeedEvent::FeedDeleted { user_id }
            | FeedEvent::FeedFailed { user_id, .. }
            | FeedEvent::UnreadCountUpdated { user_id, .. }
            | FeedEvent::NewEntriesAvailable { user_id, .. }
            | FeedEvent::EntryDismissed { user_id }
            | FeedEvent::EntryShared { user_id, .. } => *user_id,
        }
    }
}

#[derive(Clone)]
pub struct FeedService {
    db: Db,
    snapshot_tx: watch::Sender<FeedSnapshot>,
    snapshot_rx: watch::Receiver<FeedSnapshot>,
    list_seq: Arc<AtomicU64>,
    evt_tx: broadcast::Sender<FeedEvent>,
}

impl FeedService {
    pub fn new(db: Db) -> Self {
        let (snapshot_tx, snapshot_rx) = watch::channel(FeedSnapshot::default());
        let (evt_tx, _) = broadcast::channel(256);
        Self {
            db,
            snapshot_tx,
            snapshot_rx,
            list_seq: Arc::new(AtomicU64::new(0)),
            evt_tx,
        }
    }

    pub fn subscribe_snapshot(&self) -> watch::Receiver<FeedSnapshot> {
        self.snapshot_rx.clone()
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<FeedEvent> {
        self.evt_tx.subscribe()
    }

    fn publish_event(&self, event: FeedEvent) {
        if let Err(e) = self.evt_tx.send(event) {
            tracing::debug!(%e, "no feed event subscribers");
        }
    }

    pub fn list_task(&self, user_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                if let Err(e) = service.do_list(user_id).await {
                    late_core::error_span!(
                        "feed_list_failed",
                        error = ?e,
                        user_id = %user_id,
                        "failed to list feeds"
                    );
                }
            }
            .instrument(info_span!("feed.list", user_id = %user_id)),
        );
    }

    async fn do_list(&self, user_id: Uuid) -> Result<()> {
        let seq = self.list_seq.fetch_add(1, Ordering::Relaxed);
        let client = self.db.get().await?;
        let feeds = RssFeed::list_for_user(&client, user_id).await?;
        let entries =
            RssEntry::list_visible_for_user(&client, user_id, ENTRY_LIMIT, PER_FEED_ENTRY_LIMIT)
                .await?;
        publish_list(
            &self.snapshot_tx,
            FeedSnapshot {
                user_id: Some(user_id),
                seq,
                feeds,
                entries,
            },
        );
        Ok(())
    }

    pub fn refresh_unread_count_task(&self, user_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.publish_unread_count(user_id).await {
                late_core::error_span!(
                    "feed_unread_refresh_failed",
                    error = ?e,
                    user_id = %user_id,
                    "failed to refresh feed unread count"
                );
            }
        });
    }

    pub fn mark_read_task(&self, user_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.mark_read_and_publish(user_id).await {
                late_core::error_span!(
                    "feed_mark_read_failed",
                    error = ?e,
                    user_id = %user_id,
                    "failed to mark feed read"
                );
            }
        });
    }

    pub fn add_feed_task(&self, user_id: Uuid, url: String) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result = async {
                    let url = normalize_feed_url(&url)?;
                    let client = service.db.get().await?;
                    let feed = RssFeed::create_for_user(&client, user_id, &url).await?;
                    drop(client);
                    service.fetch_feed(feed).await?;
                    service.do_list(user_id).await?;
                    service.publish_unread_count(user_id).await?;
                    Ok::<_, anyhow::Error>(())
                }
                .await;

                match result {
                    Ok(()) => service.publish_event(FeedEvent::FeedAdded { user_id }),
                    Err(e) => {
                        late_core::error_span!(
                            "feed_add_failed",
                            error = ?e,
                            user_id = %user_id,
                            "failed to add feed"
                        );
                        service.publish_event(FeedEvent::FeedFailed {
                            user_id,
                            error: e.to_string(),
                        });
                    }
                }
            }
            .instrument(info_span!("feed.add", user_id = %user_id)),
        );
    }

    pub fn delete_feed_task(&self, user_id: Uuid, feed_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result = async {
                    let client = service.db.get().await?;
                    RssFeed::delete_for_user(&client, user_id, feed_id).await?;
                    drop(client);
                    service.do_list(user_id).await?;
                    service.publish_unread_count(user_id).await?;
                    Ok::<_, anyhow::Error>(())
                }
                .await;

                match result {
                    Ok(()) => service.publish_event(FeedEvent::FeedDeleted { user_id }),
                    Err(e) => service.publish_event(FeedEvent::FeedFailed {
                        user_id,
                        error: e.to_string(),
                    }),
                }
            }
            .instrument(info_span!(
                "feed.delete",
                user_id = %user_id,
                feed_id = %feed_id
            )),
        );
    }

    pub fn dismiss_entry_task(&self, user_id: Uuid, entry_id: Uuid) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.do_dismiss_entry(user_id, entry_id).await {
                late_core::error_span!(
                    "feed_entry_dismiss_failed",
                    error = ?e,
                    user_id = %user_id,
                    entry_id = %entry_id,
                    "failed to dismiss feed entry"
                );
            }
        });
    }

    async fn do_dismiss_entry(&self, user_id: Uuid, entry_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        RssEntry::dismiss(&client, user_id, entry_id).await?;
        drop(client);
        self.do_list(user_id).await?;
        self.publish_unread_count(user_id).await?;
        self.publish_event(FeedEvent::EntryDismissed { user_id });
        Ok(())
    }

    pub fn mark_shared_task(&self, user_id: Uuid, entry_id: Uuid, reward: Option<NewsShareReward>) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.do_mark_shared(user_id, entry_id, reward).await {
                late_core::error_span!(
                    "feed_entry_shared_failed",
                    error = ?e,
                    user_id = %user_id,
                    entry_id = %entry_id,
                    "failed to mark feed entry shared"
                );
            }
        });
    }

    async fn do_mark_shared(
        &self,
        user_id: Uuid,
        entry_id: Uuid,
        reward: Option<NewsShareReward>,
    ) -> Result<()> {
        let client = self.db.get().await?;
        RssEntry::mark_shared(&client, user_id, entry_id).await?;
        drop(client);
        self.do_list(user_id).await?;
        self.publish_unread_count(user_id).await?;
        self.publish_event(FeedEvent::EntryShared { user_id, reward });
        Ok(())
    }

    pub fn poll_once_task(&self) {
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.poll_once().await {
                late_core::error_span!("feed_poll_failed", error = ?e, "failed to poll feeds");
            }
        });
    }

    pub fn start_poll_task(&self) {
        let service = self.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(POLL_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                if let Err(e) = service.poll_once().await {
                    late_core::error_span!("feed_poll_failed", error = ?e, "failed to poll feeds");
                }
                match service.prune_entries().await {
                    Ok(0) => {}
                    Ok(deleted) => tracing::info!(deleted, "pruned old rss entries"),
                    Err(e) => late_core::error_span!(
                        "feed_prune_failed",
                        error = ?e,
                        "failed to prune rss entries"
                    ),
                }
            }
        });
    }

    async fn prune_entries(&self) -> Result<u64> {
        let client = self.db.get().await?;
        RssEntry::prune_past_keep(&client, KEEP_ENTRIES_PER_FEED, PRUNE_BATCH).await
    }

    async fn poll_once(&self) -> Result<()> {
        let feeds = {
            let client = self.db.get().await?;
            let owner_seen_since = Utc::now() - chrono::Duration::days(OWNER_ABSENT_AFTER_DAYS);
            RssFeed::list_for_poll(&client, owner_seen_since, POLL_LIMIT).await?
        };
        for feed in feeds {
            let user_id = feed.user_id;
            match self.fetch_feed(feed.clone()).await {
                Ok(new_count) if new_count > 0 => {
                    self.do_list(user_id).await?;
                    self.publish_new_entries_available(user_id).await?;
                }
                Ok(_) => {}
                Err(e) => {
                    let client = self.db.get().await?;
                    RssFeed::record_failure(&client, feed.id, &e.to_string()).await?;
                    self.publish_event(FeedEvent::FeedFailed {
                        user_id,
                        error: e.to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    async fn publish_unread_count(&self, user_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        let unread_count = RssFeedRead::unread_count_for_user(&client, user_id).await?;
        let last_read_at = RssFeedRead::last_read_at(&client, user_id).await?;
        self.publish_event(FeedEvent::UnreadCountUpdated {
            user_id,
            unread_count,
            last_read_at,
        });
        Ok(())
    }

    async fn mark_read_and_publish(&self, user_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        RssFeedRead::mark_read_now(&client, user_id).await?;
        let last_read_at = RssFeedRead::last_read_at(&client, user_id).await?;
        self.publish_event(FeedEvent::UnreadCountUpdated {
            user_id,
            unread_count: 0,
            last_read_at,
        });
        Ok(())
    }

    async fn publish_new_entries_available(&self, user_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        let unread_count = RssFeedRead::unread_count_for_user(&client, user_id).await?;
        let last_read_at = RssFeedRead::last_read_at(&client, user_id).await?;
        self.publish_event(FeedEvent::UnreadCountUpdated {
            user_id,
            unread_count,
            last_read_at,
        });
        if unread_count > 0 {
            self.publish_event(FeedEvent::NewEntriesAvailable {
                user_id,
                unread_count,
            });
        }
        Ok(())
    }

    async fn fetch_feed(&self, feed: RssFeed) -> Result<usize> {
        let xml = self.fetch_feed_body(&feed.url).await?;
        let parsed = parse_feed(&feed.url, &xml)?;
        let title = if parsed.title.trim().is_empty() {
            feed.url.clone()
        } else {
            parsed.title
        };

        let client = self.db.get().await?;
        let mut inserted = 0;
        for entry in parsed.entries.into_iter().take(MAX_ENTRIES_PER_FETCH) {
            if RssEntry::upsert_for_feed(
                &client,
                RssEntryParams {
                    feed_id: feed.id,
                    user_id: feed.user_id,
                    guid: truncate(entry.guid.trim(), 2000),
                    url: truncate(entry.url.trim(), 2000),
                    title: truncate(non_empty(&entry.title, "Untitled"), 500),
                    summary: truncate(entry.summary.trim(), 2000),
                    published_at: entry.published_at,
                    shared_at: None,
                    dismissed_at: None,
                },
                KEEP_ENTRIES_PER_FEED,
            )
            .await?
            .is_some()
            {
                inserted += 1;
            }
        }
        RssFeed::record_success(&client, feed.id, &truncate(title.trim(), 500)).await?;
        Ok(inserted)
    }

    // Feed URLs are user-supplied, so fetches go through the SSRF-guarded
    // downloader (private/link-local IPs rejected, DNS pinned, every redirect
    // hop re-validated) instead of a plain reqwest client.
    async fn fetch_feed_body(&self, url: &str) -> Result<String> {
        let bytes = tokio::time::timeout(
            FETCH_TIMEOUT,
            crate::app::files::image_upload::download_url_bytes_following_redirects(
                url,
                FETCH_TIMEOUT,
                FEED_MAX_BYTES,
                FEED_MAX_REDIRECTS,
            ),
        )
        .await
        .context("RSS fetch timed out")??;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }
}

/// Each list runs in its own task, so they can finish out of order. A list
/// that started earlier and finished later must not replace a newer list for
/// the same user: nothing would list again to correct it.
fn publish_list(tx: &watch::Sender<FeedSnapshot>, snapshot: FeedSnapshot) {
    tx.send_if_modified(|current| {
        if current.user_id == snapshot.user_id && current.seq > snapshot.seq {
            return false;
        }
        *current = snapshot;
        true
    });
}

#[derive(Debug)]
struct ParsedFeed {
    title: String,
    entries: Vec<ParsedEntry>,
}

#[derive(Debug)]
struct ParsedEntry {
    guid: String,
    url: String,
    title: String,
    summary: String,
    published_at: Option<DateTime<Utc>>,
}

fn normalize_feed_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let parsed =
        reqwest::Url::parse(trimmed).context("RSS URL must include http:// or https://")?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed.to_string()),
        _ => anyhow::bail!("RSS URL must use http:// or https://"),
    }
}

fn parse_feed(base_url: &str, xml: &str) -> Result<ParsedFeed> {
    let title = extract_first_tag(xml, "title").unwrap_or_default();
    let mut entries = Vec::new();

    for item in split_elements(xml, "item") {
        if let Some(entry) = parse_rss_item(base_url, item) {
            entries.push(entry);
        }
    }
    for item in split_elements(xml, "entry") {
        if let Some(entry) = parse_atom_entry(base_url, item) {
            entries.push(entry);
        }
    }

    if entries.is_empty() {
        anyhow::bail!("no RSS/Atom entries found");
    }

    Ok(ParsedFeed { title, entries })
}

fn parse_rss_item(base_url: &str, item: &str) -> Option<ParsedEntry> {
    let url = extract_first_tag(item, "link")
        .and_then(|link| resolve_url(base_url, &link))
        .or_else(|| {
            extract_first_tag(item, "guid").and_then(|guid| resolve_url(base_url, &guid))
        })?;
    let guid = extract_first_tag(item, "guid").unwrap_or_else(|| url.clone());
    let title = extract_first_tag(item, "title").unwrap_or_else(|| url.clone());
    let summary = extract_first_tag(item, "description")
        .or_else(|| extract_first_tag(item, "content:encoded"))
        .unwrap_or_default();
    let published_at = extract_first_tag(item, "pubDate")
        .or_else(|| extract_first_tag(item, "dc:date"))
        .and_then(|value| parse_feed_date(&value));
    Some(ParsedEntry {
        guid,
        url,
        title,
        summary,
        published_at,
    })
}

fn parse_atom_entry(base_url: &str, item: &str) -> Option<ParsedEntry> {
    let url = extract_atom_link(item)
        .and_then(|link| resolve_url(base_url, &link))
        .or_else(|| extract_first_tag(item, "id").and_then(|id| resolve_url(base_url, &id)))?;
    let guid = extract_first_tag(item, "id").unwrap_or_else(|| url.clone());
    let title = extract_first_tag(item, "title").unwrap_or_else(|| url.clone());
    let summary = extract_first_tag(item, "summary")
        .or_else(|| extract_first_tag(item, "content"))
        .unwrap_or_default();
    let published_at = extract_first_tag(item, "published")
        .or_else(|| extract_first_tag(item, "updated"))
        .and_then(|value| parse_feed_date(&value));
    Some(ParsedEntry {
        guid,
        url,
        title,
        summary,
        published_at,
    })
}

fn split_elements<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = xml;
    let close = format!("</{tag}>");
    while let Some(start) = find_open_tag(rest, tag) {
        let after_start = &rest[start..];
        let Some(open_end) = after_start.find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let Some(close_start_rel) = rest[content_start..].find(&close) else {
            break;
        };
        let close_start = content_start + close_start_rel;
        out.push(&rest[content_start..close_start]);
        rest = &rest[close_start + close.len()..];
    }
    out
}

fn extract_first_tag(xml: &str, tag: &str) -> Option<String> {
    let start = find_open_tag(xml, tag)?;
    let after_start = &xml[start..];
    let open_end = after_start.find('>')?;
    let content_start = start + open_end + 1;
    let close = format!("</{tag}>");
    let close_start = xml[content_start..].find(&close)? + content_start;
    Some(clean_text(&xml[content_start..close_start]))
}

fn find_open_tag(xml: &str, tag: &str) -> Option<usize> {
    let open_plain = format!("<{tag}>");
    let open_attrs = format!("<{tag} ");
    let plain = xml.find(&open_plain);
    let attrs = xml.find(&open_attrs);
    match (plain, attrs) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn extract_atom_link(item: &str) -> Option<String> {
    let mut rest = item;
    while let Some(idx) = rest.find("<link") {
        rest = &rest[idx..];
        let end = rest.find('>')?;
        let tag = &rest[..=end];
        let rel = attr_value(tag, "rel").unwrap_or_else(|| "alternate".to_string());
        if (rel == "alternate" || rel.is_empty())
            && let Some(href) = attr_value(tag, "href")
        {
            return Some(clean_text(&href));
        }
        rest = &rest[end + 1..];
    }
    None
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pattern = format!("{name}={quote}");
        if let Some(start) = tag.find(&pattern) {
            let value_start = start + pattern.len();
            let value_end = tag[value_start..].find(quote)? + value_start;
            return Some(tag[value_start..value_end].to_string());
        }
    }
    None
}

fn clean_text(input: &str) -> String {
    let no_cdata = input
        .trim()
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(input)
        .trim();
    // Two passes: pass 1 strips real tags then decodes entities, which
    // turns entity-encoded HTML (common in newsletter feeds where the
    // description is `&lt;table&gt;...`) into real tags. Pass 2 strips
    // those, plus a final decode for rare double-encoded entities.
    let pass1 = decode_entities(&strip_tags(no_cdata));
    let pass2 = decode_entities(&strip_tags(&pass1));
    pass2.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn resolve_url(base_url: &str, value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(url) = reqwest::Url::parse(value) {
        return matches!(url.scheme(), "http" | "https").then(|| url.to_string());
    }
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|base| base.join(value).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .map(|url| url.to_string())
}

fn parse_feed_date(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc2822(value)
        .or_else(|_| DateTime::parse_from_rfc3339(value))
        .map(|dt| dt.with_timezone(&Utc))
        .ok()
}

fn truncate(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    input.chars().take(max_chars).collect()
}

fn non_empty<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    }
}

#[cfg(test)]
#[path = "svc_test.rs"]
mod svc_test;
