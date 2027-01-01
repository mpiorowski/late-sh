//! Links between `#bugs` report messages and GitHub issues (`bug_issues`,
//! migration 311): every read and write of the table.
//!
//! A row is inserted as `pending` when staff reacts 👍 to a `#bugs` report.
//! Any replica's `BugSyncService` claims it (`claim_next`), creates the issue
//! on GitHub, and settles it to `synced` (with the link and initial state) or
//! `failed` (retried up to `BUG_ISSUE_MAX_ATTEMPTS`). A stale `creating` row
//! is reclaimed after `BUG_ISSUE_STALE_CLAIM` so a dead replica never strands
//! a report. The GitHub webhook updates `issue_state` / `issue_state_reason`
//! via `apply_issue_event`, guarded by `issue_updated_at` so out-of-order
//! deliveries lose.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use tokio_postgres::{Client, Row};
use uuid::Uuid;

/// Cross-process repaint channel. Carries `<message_id>:<room_id>`, never
/// state; listeners re-read the summary for the message.
pub const BUG_ISSUE_CHANGED_CHANNEL: &str = "bug_issue_changed";

/// How long a `creating` claim may sit unsettled before another replica may
/// take it over (and check GitHub for an already-created issue first).
pub const BUG_ISSUE_STALE_CLAIM: Duration = Duration::from_secs(5 * 60);

/// Maximum create attempts before a `failed` row rests for an admin `/bugsync retry`.
pub const BUG_ISSUE_MAX_ATTEMPTS: i32 = 5;

/// Parse a [`BUG_ISSUE_CHANGED_CHANNEL`] notification payload.
pub fn parse_bug_issue_payload(payload: &str) -> Option<(Uuid, Uuid)> {
    let (message_id, room_id) = payload.split_once(':')?;
    Some((message_id.parse().ok()?, room_id.parse().ok()?))
}

fn format_notify_payload(message_id: Uuid, room_id: Uuid) -> String {
    format!("{message_id}:{room_id}")
}

/// Sync lifecycle of a `bug_issues` row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BugIssueSyncState {
    Pending,
    Creating,
    Synced,
    Failed,
}

impl BugIssueSyncState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Creating => "creating",
            Self::Synced => "synced",
            Self::Failed => "failed",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "pending" => Ok(Self::Pending),
            "creating" => Ok(Self::Creating),
            "synced" => Ok(Self::Synced),
            "failed" => Ok(Self::Failed),
            other => bail!("unknown bug_issue sync_state {other:?}"),
        }
    }
}

/// Status shown on a `#bugs` report card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueStatus {
    Pending,
    Failed,
    Open,
    Fixed,
    NotPlanned,
    Duplicate,
    Closed,
    Deleted,
}

impl IssueStatus {
    /// Derive the display status from GitHub's `state` and `state_reason`.
    pub fn from_github(state: &str, state_reason: Option<&str>) -> Self {
        match state {
            "open" => Self::Open,
            "deleted" => Self::Deleted,
            "closed" => match state_reason {
                Some("completed") => Self::Fixed,
                Some("not_planned") => Self::NotPlanned,
                Some("duplicate") => Self::Duplicate,
                _ => Self::Closed,
            },
            _ => Self::Closed,
        }
    }
}

/// What a `#bugs` report card draws: no secrets, no internal errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BugIssueSummary {
    pub status: IssueStatus,
    pub number: Option<i32>,
    pub url: Option<String>,
}

/// Counts by `sync_state`, for `/bugsync status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BugIssueCounts {
    pub pending: i64,
    pub creating: i64,
    pub synced: i64,
    pub failed: i64,
}

/// One row from `bug_issues`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BugIssue {
    pub id: Uuid,
    pub created: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    pub message_id: Uuid,
    pub room_id: Uuid,
    pub promoted_by: Uuid,
    pub repo: String,
    pub sync_state: BugIssueSyncState,
    pub attempts: i32,
    pub claimed_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub issue_number: Option<i32>,
    pub issue_url: Option<String>,
    pub issue_state: Option<String>,
    pub issue_state_reason: Option<String>,
    pub issue_updated_at: Option<DateTime<Utc>>,
}

impl BugIssue {
    fn from_row(row: &Row) -> Result<Self> {
        let sync_state: String = row.get("sync_state");
        Ok(Self {
            id: row.get("id"),
            created: row.get("created"),
            updated: row.get("updated"),
            message_id: row.get("message_id"),
            room_id: row.get("room_id"),
            promoted_by: row.get("promoted_by"),
            repo: row.get("repo"),
            sync_state: BugIssueSyncState::parse(&sync_state)?,
            attempts: row.get("attempts"),
            claimed_at: row.get("claimed_at"),
            last_error: row.get("last_error"),
            issue_number: row.get("issue_number"),
            issue_url: row.get("issue_url"),
            issue_state: row.get("issue_state"),
            issue_state_reason: row.get("issue_state_reason"),
            issue_updated_at: row.get("issue_updated_at"),
        })
    }

    pub fn summary(&self) -> BugIssueSummary {
        let status = match self.sync_state {
            BugIssueSyncState::Pending | BugIssueSyncState::Creating => IssueStatus::Pending,
            BugIssueSyncState::Failed => IssueStatus::Failed,
            BugIssueSyncState::Synced => IssueStatus::from_github(
                self.issue_state.as_deref().unwrap_or("open"),
                self.issue_state_reason.as_deref(),
            ),
        };
        BugIssueSummary {
            status,
            number: self.issue_number,
            url: self.issue_url.clone(),
        }
    }

    /// Enqueue a `#bugs` report for GitHub sync. Returns `Some(row)` only on
    /// the first promotion; a duplicate promotion for the same `message_id`
    /// returns `None` and notifies nothing.
    pub async fn enqueue(
        client: &Client,
        message_id: Uuid,
        room_id: Uuid,
        promoted_by: Uuid,
        repo: &str,
    ) -> Result<Option<Self>> {
        let payload = format_notify_payload(message_id, room_id);
        let row = client
            .query_opt(
                "WITH inserted AS (
                     INSERT INTO bug_issues (message_id, room_id, promoted_by, repo)
                     VALUES ($1, $2, $3, $4)
                     ON CONFLICT (message_id) DO NOTHING
                     RETURNING *
                 ), notified AS (
                     SELECT pg_notify($5, $6) FROM inserted
                 )
                 SELECT inserted.* FROM inserted LEFT JOIN notified ON true",
                &[
                    &message_id,
                    &room_id,
                    &promoted_by,
                    &repo,
                    &BUG_ISSUE_CHANGED_CHANNEL,
                    &payload,
                ],
            )
            .await?;
        row.map(|r| Self::from_row(&r)).transpose()
    }

    /// Claim the next row eligible for a create call: `pending`, `failed`
    /// under `BUG_ISSUE_MAX_ATTEMPTS`, or `creating` whose claim is older
    /// than `BUG_ISSUE_STALE_CLAIM`. Returns the claimed row with
    /// `sync_state = 'creating'`, `claimed_at = now()`, and incremented
    /// `attempts`.
    pub async fn claim_next(client: &Client) -> Result<Option<Self>> {
        let stale_secs = BUG_ISSUE_STALE_CLAIM.as_secs_f64();
        let row = client
            .query_opt(
                "UPDATE bug_issues
                 SET sync_state = 'creating',
                     claimed_at = current_timestamp,
                     attempts = attempts + 1,
                     updated = current_timestamp
                 WHERE id = (
                     SELECT id
                     FROM bug_issues
                     WHERE sync_state = 'pending'
                        OR (sync_state = 'failed' AND attempts < $1)
                        OR (
                            sync_state = 'creating'
                            AND attempts < $1
                            AND claimed_at < current_timestamp - make_interval(secs => $2)
                        )
                     ORDER BY created ASC
                     FOR UPDATE SKIP LOCKED
                     LIMIT 1
                 )
                 RETURNING *",
                &[&BUG_ISSUE_MAX_ATTEMPTS, &stale_secs],
            )
            .await?;
        row.map(|r| Self::from_row(&r)).transpose()
    }

    /// Record a created (or adopted) GitHub issue and notify listeners in the
    /// same statement. Returns `false` if the row was deleted (e.g. its chat
    /// message was hard-deleted mid-flight).
    pub async fn mark_synced(
        client: &Client,
        id: Uuid,
        number: i32,
        url: &str,
        state: &str,
        state_reason: Option<&str>,
        updated_at: DateTime<Utc>,
    ) -> Result<bool> {
        let row = client
            .query_opt(
                "WITH updated AS (
                     UPDATE bug_issues
                     SET sync_state = 'synced',
                         issue_number = $2,
                         issue_url = $3,
                         issue_state = $4,
                         issue_state_reason = $5,
                         issue_updated_at = $6,
                         last_error = NULL,
                         updated = current_timestamp
                     WHERE id = $1
                     RETURNING message_id, room_id
                 ), notified AS (
                     SELECT pg_notify($7, message_id::text || ':' || room_id::text)
                     FROM updated
                 )
                 SELECT updated.message_id FROM updated LEFT JOIN notified ON true",
                &[
                    &id,
                    &number,
                    &url,
                    &state,
                    &state_reason,
                    &updated_at,
                    &BUG_ISSUE_CHANGED_CHANNEL,
                ],
            )
            .await?;
        Ok(row.is_some())
    }

    /// Record a failed create attempt and notify listeners. Returns `false`
    /// if the row vanished mid-flight.
    pub async fn mark_failed(client: &Client, id: Uuid, error: &str) -> Result<bool> {
        let short_error: String = error.chars().take(500).collect();
        let row = client
            .query_opt(
                "WITH updated AS (
                     UPDATE bug_issues
                     SET sync_state = 'failed',
                         last_error = $2,
                         updated = current_timestamp
                     WHERE id = $1
                     RETURNING message_id, room_id
                 ), notified AS (
                     SELECT pg_notify($3, message_id::text || ':' || room_id::text)
                     FROM updated
                 )
                 SELECT updated.message_id FROM updated LEFT JOIN notified ON true",
                &[&id, &short_error, &BUG_ISSUE_CHANGED_CHANNEL],
            )
            .await?;
        Ok(row.is_some())
    }

    /// Apply a GitHub issue state update (from the webhook or `/bugsync resync`).
    /// No-op if the issue is unknown or if `updated_at` is older than what is
    /// already stored. Notifies listeners when the row changes.
    pub async fn apply_issue_event(
        client: &Client,
        repo: &str,
        number: i32,
        state: &str,
        state_reason: Option<&str>,
        updated_at: DateTime<Utc>,
    ) -> Result<Option<(Uuid, Uuid)>> {
        let row = client
            .query_opt(
                "WITH updated AS (
                     UPDATE bug_issues
                     SET issue_state = $3,
                         issue_state_reason = $4,
                         issue_updated_at = $5,
                         updated = current_timestamp
                     WHERE repo = $1
                       AND issue_number = $2
                       AND sync_state = 'synced'
                       AND (issue_updated_at IS NULL OR issue_updated_at <= $5)
                     RETURNING message_id, room_id
                 ), notified AS (
                     SELECT pg_notify($6, message_id::text || ':' || room_id::text)
                     FROM updated
                 )
                 SELECT updated.message_id, updated.room_id
                 FROM updated LEFT JOIN notified ON true",
                &[
                    &repo,
                    &number,
                    &state,
                    &state_reason,
                    &updated_at,
                    &BUG_ISSUE_CHANGED_CHANNEL,
                ],
            )
            .await?;
        Ok(row.map(|r| (r.get("message_id"), r.get("room_id"))))
    }

    /// Load the summary for a single message (used when handling a NOTIFY).
    pub async fn summary_for_message(
        client: &Client,
        message_id: Uuid,
    ) -> Result<Option<BugIssueSummary>> {
        let row = client
            .query_opt(
                "SELECT * FROM bug_issues WHERE message_id = $1",
                &[&message_id],
            )
            .await?;
        row.map(|r| Ok(Self::from_row(&r)?.summary())).transpose()
    }

    /// Load summaries for a batch of messages (used when loading `#bugs`).
    pub async fn summaries_for_messages(
        client: &Client,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, BugIssueSummary>> {
        if message_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = client
            .query(
                "SELECT * FROM bug_issues WHERE message_id = ANY($1)",
                &[&message_ids],
            )
            .await?;
        let mut out = HashMap::with_capacity(rows.len());
        for row in rows {
            let issue = Self::from_row(&row)?;
            out.insert(issue.message_id, issue.summary());
        }
        Ok(out)
    }

    /// All synced rows for a repository, oldest first (for `/bugsync resync`).
    pub async fn list_synced(client: &Client, repo: &str) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT * FROM bug_issues
                 WHERE repo = $1 AND sync_state = 'synced'
                 ORDER BY created ASC",
                &[&repo],
            )
            .await?;
        rows.iter().map(Self::from_row).collect()
    }

    /// Aggregate counts by `sync_state` (for `/bugsync status`).
    pub async fn counts(client: &Client) -> Result<BugIssueCounts> {
        let rows = client
            .query(
                "SELECT sync_state, COUNT(*)::bigint AS count
                 FROM bug_issues
                 GROUP BY sync_state",
                &[],
            )
            .await?;
        let mut counts = BugIssueCounts::default();
        for row in rows {
            let state: String = row.get("sync_state");
            let count: i64 = row.get("count");
            match state.as_str() {
                "pending" => counts.pending = count,
                "creating" => counts.creating = count,
                "synced" => counts.synced = count,
                "failed" => counts.failed = count,
                _ => {}
            }
        }
        Ok(counts)
    }

    /// Move every `failed` row back to `pending` with attempts reset to 0
    /// (for `/bugsync retry`). Returns the number of requeued rows.
    pub async fn requeue_failed(client: &Client) -> Result<u64> {
        let row = client
            .query_one(
                "WITH updated AS (
                     UPDATE bug_issues
                     SET sync_state = 'pending',
                         attempts = 0,
                         claimed_at = NULL,
                         last_error = NULL,
                         updated = current_timestamp
                     WHERE sync_state = 'failed'
                     RETURNING message_id, room_id
                 ), notified AS (
                     SELECT pg_notify($1, message_id::text || ':' || room_id::text)
                     FROM updated
                 )
                 SELECT COUNT(*)::bigint AS count FROM notified",
                &[&BUG_ISSUE_CHANGED_CHANNEL],
            )
            .await?;
        let count: i64 = row.get("count");
        Ok(count.max(0) as u64)
    }
}
