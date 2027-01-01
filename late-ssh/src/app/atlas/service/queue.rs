//! The order in which one player's page is served. Everything it sends runs
//! in a task of its own, and a task that is spawned first is not the first
//! at the database: a page closed as soon as it opened would leave the helm
//! before it had it, and then have it. So what takes the helm, needs it or
//! gives it up stands in a queue, and each waits for the one before it.
//!
//! Nobody waits longer than [`PATIENCE`]: one that hangs is overtaken, and
//! the lease and its tickets (`lease.rs`) sort out the rest.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::{Instant, timeout_at};

/// How long something that was sent may take before nobody counts on it.
pub const PATIENCE: Duration = Duration::from_secs(20);

/// One session's, for as long as the session lasts: a page that is opened
/// again stands behind what the one before it sent.
#[derive(Clone, Default)]
pub struct Queue(Arc<Mutex<Option<Last>>>);

/// The one at the end of the queue.
struct Last {
    is_over: oneshot::Receiver<()>,
    until: Instant,
}

/// A place in the queue, given up when it is dropped.
pub(in crate::app::atlas) struct Turn {
    before: Option<Last>,
    /// When nobody counts on it any more, and the one behind it goes ahead.
    pub until: Instant,
    _is_over: oneshot::Sender<()>,
}

impl Queue {
    /// Stand at the end of it. Called before the task is spawned, so it is
    /// the order things were sent in.
    pub(in crate::app::atlas) fn join(&self) -> Turn {
        let (sender, is_over) = oneshot::channel();
        let until = Instant::now() + PATIENCE;
        let me = Last { is_over, until };
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Turn {
            before: last.replace(me),
            until,
            _is_over: sender,
        }
    }
}

impl Turn {
    /// Wait for the one before. It says nothing when it is through: it is
    /// gone, and so is one that panicked.
    pub(in crate::app::atlas) async fn come(&mut self) {
        if let Some(Last { is_over, until }) = self.before.take() {
            let _ = timeout_at(until, is_over).await;
        }
    }
}
