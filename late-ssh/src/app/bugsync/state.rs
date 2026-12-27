//! Pure rules for GitHub bug sync (`app/bugsync`). No I/O, no clock reads.

use chrono::{DateTime, Utc};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::svc::BugSyncService;
use crate::app::common::primitives::Banner;

/// The reaction icon that promotes a `#bugs` report when placed by staff.
/// Matches reaction slot `1` (`👍`) in `chat/ui_text.rs`.
pub const PROMOTE_REACTION: &str = "👍";

/// Max characters in the generated GitHub issue title.
pub const ISSUE_TITLE_MAX_CHARS: usize = 80;

/// Hidden HTML comment embedded in every created issue body so stale-claim
/// recovery can recognize an already-created issue without relying on search.
pub fn issue_marker(message_id: Uuid) -> String {
    format!("<!-- late.sh:bug:{message_id} -->")
}

/// First non-empty line of `text`, collapsed to single spaces and cut at
/// [`ISSUE_TITLE_MAX_CHARS`] with an ellipsis.
pub fn issue_title(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Bug report from late.sh");
    let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let head: String = chars.by_ref().take(ISSUE_TITLE_MAX_CHARS).collect();
    if chars.next().is_some() {
        let trimmed: String = head
            .chars()
            .take(ISSUE_TITLE_MAX_CHARS.saturating_sub(1))
            .collect();
        format!("{trimmed}…")
    } else {
        head
    }
}

/// Return a backtick fence strictly longer than any run of backticks inside
/// `text`, with a minimum length of 3, so untrusted report text cannot break
/// out of its fenced code block.
pub fn safe_fence(text: &str) -> String {
    let mut max_run = 0usize;
    let mut current = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            current += 1;
            max_run = max_run.max(current);
        } else {
            current = 0;
        }
    }
    "`".repeat(max_run.max(2) + 1)
}

/// Markdown body for the created GitHub issue. Credits the reporter as
/// `~username` (no `@`, like the herald) and puts the report text verbatim
/// inside an escaped fenced block so `@mentions` and `#123` do not ping or
/// cross-reference on GitHub.
pub fn issue_body(username: &str, created: DateTime<Utc>, text: &str, message_id: Uuid) -> String {
    let stamp = created.format("%Y-%m-%d %H:%M UTC");
    let fence = safe_fence(text);
    let marker = issue_marker(message_id);
    format!(
        "Reported in late.sh `#bugs` by ~{username} on {stamp}.\n\n{fence}text\n{text}\n{fence}\n\n{marker}"
    )
}

/// Admin `/bugsync` subcommands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BugSyncCommand {
    Status,
    Retry,
    Resync,
}

/// Parse `/bugsync ...`. Returns `None` when the message is not a `/bugsync`
/// command, `Some(Ok(cmd))` on a valid subcommand, and `Some(Err(()))` on
/// bad usage.
pub fn parse_bugsync_command(body: &str) -> Option<Result<BugSyncCommand, ()>> {
    let trimmed = body.trim();
    if trimmed == "/bugsync" {
        return Some(Err(()));
    }
    let rest = trimmed.strip_prefix("/bugsync ")?;
    Some(match rest.trim() {
        "status" => Ok(BugSyncCommand::Status),
        "retry" => Ok(BugSyncCommand::Retry),
        "resync" => Ok(BugSyncCommand::Resync),
        _ => Err(()),
    })
}

/// Events broadcast from `BugSyncService` back to sessions that ran `/bugsync`.
#[derive(Clone, Debug)]
pub struct BugSyncEvent {
    pub user_id: Uuid,
    pub banner: Banner,
}

/// Session-local handle for `/bugsync` commands and their banner replies.
pub(crate) struct BugSyncState {
    pub(super) service: Option<BugSyncService>,
    pub(super) rx: Option<broadcast::Receiver<BugSyncEvent>>,
}

impl BugSyncState {
    pub(crate) fn new(service: Option<BugSyncService>) -> Self {
        let rx = service.as_ref().map(BugSyncService::subscribe);
        Self { service, rx }
    }
}
