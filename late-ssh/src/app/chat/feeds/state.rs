use std::cell::Cell;

use chrono::{DateTime, Utc};
use late_core::models::{
    article::{ArticleEvent, ArticleFailure, ShareRefusal},
    rss_entry::RssEntryView,
    rss_feed::RssFeed,
};
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

use crate::app::chat::news::state::news_share_banner;
use crate::app::{chat::news::svc::ArticleService, common::primitives::Banner};

use super::svc::{FeedEvent, FeedService, FeedSnapshot};

/// Outcome of one tab tick: the banner to surface plus whether a drained
/// snapshot or event may have changed the rendered tab (badge counts, entry list).
pub struct FeedsTick {
    pub banner: Option<Banner>,
    pub changed: bool,
}

/// The share this inbox has out: the entry, its link, and the handle that
/// cancels it. One value, so a share is out whole or not at all.
struct PendingShare {
    entry_id: Uuid,
    url: String,
    task: tokio::task::AbortHandle,
}

pub struct State {
    service: FeedService,
    article_service: ArticleService,
    user_id: Uuid,
    feeds: Vec<RssFeed>,
    /// Oldest first, the newest entry at the bottom like the newest line
    /// of a room (the News list's order).
    entries: Vec<RssEntryView>,
    selected: usize,
    /// Entries have reached the list at least once: until then nothing
    /// counts as selected, so the first fill lands on the newest entry.
    entries_drawn: bool,
    /// The list's first drawn entry, kept between draws (`list_ui::scroll_offset`).
    list_scroll: Cell<usize>,
    snapshot_rx: watch::Receiver<FeedSnapshot>,
    event_rx: broadcast::Receiver<FeedEvent>,
    article_event_rx: broadcast::Receiver<ArticleEvent>,
    pending_share: Option<PendingShare>,
    unread_count: i64,
    last_read_at: Option<DateTime<Utc>>,
    marker_read_at: Option<DateTime<Utc>>,
    preserve_marker_read_at: bool,
}

impl State {
    pub fn new(service: FeedService, article_service: ArticleService, user_id: Uuid) -> Self {
        let snapshot_rx = service.subscribe_snapshot();
        let event_rx = service.subscribe_events();
        let article_event_rx = article_service.subscribe_events();
        service.list_task(user_id);
        service.refresh_unread_count_task(user_id);
        Self {
            service,
            article_service,
            user_id,
            feeds: Vec::new(),
            entries: Vec::new(),
            selected: 0,
            entries_drawn: false,
            list_scroll: Cell::new(0),
            snapshot_rx,
            event_rx,
            article_event_rx,
            pending_share: None,
            unread_count: 0,
            last_read_at: None,
            marker_read_at: None,
            preserve_marker_read_at: false,
        }
    }

    pub fn all_entries(&self) -> &[RssEntryView] {
        &self.entries
    }

    pub fn has_feeds(&self) -> bool {
        !self.feeds.is_empty()
    }

    pub fn selected_index(&self) -> usize {
        clamp_index(self.selected, self.entries.len())
    }

    pub fn list_scroll(&self) -> &Cell<usize> {
        &self.list_scroll
    }

    pub fn unread_count(&self) -> i64 {
        self.unread_count
    }

    pub fn processing(&self) -> bool {
        self.pending_share.is_some()
    }

    pub fn marker_read_at(&self) -> Option<DateTime<Utc>> {
        self.marker_read_at
    }

    pub fn list(&self) {
        self.service.list_task(self.user_id);
    }

    pub fn mark_read(&mut self) {
        self.marker_read_at = self.last_read_at;
        self.preserve_marker_read_at = true;
        self.unread_count = 0;
        self.service.mark_read_task(self.user_id);
    }

    pub fn poll_now(&self) {
        self.service.poll_once_task();
        self.service.list_task(self.user_id);
    }

    pub fn move_selection(&mut self, delta: isize) {
        self.selected = move_index(self.selected_index(), delta, self.entries.len());
    }

    pub fn selected_url(&self) -> Option<&str> {
        self.entries
            .get(self.selected_index())
            .map(|item| item.entry.url.as_str())
    }

    pub fn share_selected(&mut self) -> Option<Banner> {
        if self.processing() {
            return None;
        }
        let item = self.entries.get(self.selected_index())?;
        self.pending_share = Some(PendingShare {
            entry_id: item.entry.id,
            url: item.entry.url.clone(),
            task: self
                .article_service
                .process_url(self.user_id, item.entry.url.as_str()),
        });
        Some(Banner::success("Sharing RSS entry..."))
    }

    pub fn stop_processing(&mut self) {
        if let Some(pending) = self.pending_share.take() {
            pending.task.abort();
        }
    }

    pub fn dismiss_selected(&mut self) -> Option<Banner> {
        let item = self.entries.get(self.selected_index())?;
        self.service.dismiss_entry_task(self.user_id, item.entry.id);
        Some(Banner::success("RSS entry dismissed."))
    }

    pub fn tick(&mut self) -> FeedsTick {
        // Peek before draining: anything queued may change the rendered tab
        // (badge counts, entry list), so it counts as changed.
        let changed = self.snapshot_rx.has_changed().unwrap_or(false)
            || !self.event_rx.is_empty()
            || !self.article_event_rx.is_empty();
        self.drain_snapshot();
        let feed_banner = self.drain_events();
        let article_banner = self.drain_article_events();
        FeedsTick {
            banner: feed_banner.or(article_banner),
            changed,
        }
    }

    fn drain_snapshot(&mut self) {
        if let Ok(true) = self.snapshot_rx.has_changed() {
            let snapshot = self.snapshot_rx.borrow_and_update().clone();
            if snapshot.user_id == Some(self.user_id) {
                self.feeds = snapshot.feeds;
                self.set_entries(snapshot.entries);
            }
        }
    }

    /// Take a newest-first snapshot list in display order, oldest first.
    /// The cursor stays on the entry it was on; one that left (dismissed,
    /// pruned) keeps the index, and the first fill lands on the newest.
    fn set_entries(&mut self, mut entries: Vec<RssEntryView>) {
        let prev_id = match self.entries_drawn {
            true => self
                .entries
                .get(self.selected_index())
                .map(|item| item.entry.id),
            false => None,
        };
        entries.reverse();
        self.entries = entries;
        self.entries_drawn = self.entries_drawn || !self.entries.is_empty();
        self.selected = match prev_id {
            Some(id) => match self.entries.iter().position(|item| item.entry.id == id) {
                Some(index) => index,
                None => clamp_index(self.selected, self.entries.len()),
            },
            None => self.entries.len().saturating_sub(1),
        };
    }

    fn drain_events(&mut self) -> Option<Banner> {
        let mut banner = None;
        loop {
            match self.event_rx.try_recv() {
                // Every session hears every event; another user's is not
                // this session's.
                Ok(event) if event.user_id() != self.user_id => {}
                Ok(FeedEvent::FeedAdded { .. }) => {
                    banner = Some(Banner::success("RSS connected."));
                }
                Ok(FeedEvent::FeedDeleted { .. }) => {
                    banner = Some(Banner::success("RSS removed."));
                }
                Ok(FeedEvent::FeedFailed { error, .. }) => {
                    banner = Some(Banner::error(&format!("RSS failed: {error}")));
                }
                Ok(FeedEvent::UnreadCountUpdated {
                    unread_count,
                    last_read_at,
                    ..
                }) => {
                    self.unread_count = unread_count;
                    self.last_read_at = last_read_at;
                    if unread_count == 0 && !self.preserve_marker_read_at {
                        self.marker_read_at = last_read_at;
                    }
                }
                Ok(FeedEvent::NewEntriesAvailable { unread_count, .. }) => {
                    let increased = unread_count > self.unread_count;
                    self.unread_count = unread_count;
                    if increased {
                        banner = Some(Banner::success(&format!(
                            "{unread_count} RSS entries ready"
                        )));
                    }
                }
                Ok(FeedEvent::EntryDismissed { .. }) => {
                    banner = Some(Banner::success("RSS entry dismissed."));
                }
                Ok(FeedEvent::EntryShared {
                    reward: Some(reward),
                    ..
                }) => {
                    banner = Some(news_share_banner("RSS entry shared to news.", reward));
                }
                // The entry was marked shared because its link was already in
                // News; the "Already shared." banner has said so and no chips
                // moved, so there is nothing to add.
                Ok(FeedEvent::EntryShared { reward: None, .. }) => {}
                Err(broadcast::error::TryRecvError::Empty) => break,
                // Skipped events are gone; the receiver resumes at the oldest
                // one still buffered, so keep draining.
                Err(broadcast::error::TryRecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "feed event receiver lagged");
                }
                Err(broadcast::error::TryRecvError::Closed) => break,
            }
        }
        banner
    }

    fn drain_article_events(&mut self) -> Option<Banner> {
        let mut banner = None;
        loop {
            match self.article_event_rx.try_recv() {
                // Every session hears every event; another user's is not
                // this session's.
                Ok(event) if event.user_id() != self.user_id => {}
                Ok(ArticleEvent::Created { url, reward, .. }) => {
                    if let Some(pending) = self.pending_share.take_if(|pending| pending.url == url)
                    {
                        self.service
                            .mark_shared_task(self.user_id, pending.entry_id, Some(reward));
                    }
                }
                Ok(ArticleEvent::Failed {
                    error,
                    url: Some(url),
                    ..
                }) => {
                    if let Some(pending) = self.pending_share.take_if(|pending| pending.url == url)
                    {
                        match error {
                            // The link is in News already, so the entry is
                            // as shared as it can be.
                            ArticleFailure::Refused(ShareRefusal::Exists) => {
                                self.service
                                    .mark_shared_task(self.user_id, pending.entry_id, None);
                                banner = Some(Banner::success("Already shared."));
                            }
                            ArticleFailure::Refused(
                                ShareRefusal::AiBlocklisted
                                | ShareRefusal::Rejected
                                | ShareRefusal::XUnconfirmed
                                | ShareRefusal::XUnresolved
                                | ShareRefusal::YoutubeUnresolved
                                | ShareRefusal::Cooldown { .. },
                            )
                            | ArticleFailure::Errored(_) => {
                                banner = Some(Banner::error(&format!("Share failed: {error}")));
                            }
                        }
                    }
                }
                // Not about a share: a failed delete, and what News itself
                // takes (its deletes, reads and shelf).
                Ok(
                    ArticleEvent::Failed { url: None, .. }
                    | ArticleEvent::Deleted { .. }
                    | ArticleEvent::ReadsLoaded { .. }
                    | ArticleEvent::SavesLoaded { .. }
                    | ArticleEvent::SaveRefused { .. },
                ) => {}
                Err(broadcast::error::TryRecvError::Empty) => break,
                // Skipped events are gone; the receiver resumes at the oldest
                // one still buffered, so keep draining.
                Err(broadcast::error::TryRecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "article event receiver lagged in feeds state");
                }
                Err(broadcast::error::TryRecvError::Closed) => break,
            }
        }
        banner
    }
}

fn clamp_index(index: usize, len: usize) -> usize {
    if len == 0 { 0 } else { index.min(len - 1) }
}

fn move_index(current: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (current as isize + delta).clamp(0, len as isize - 1) as usize
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
