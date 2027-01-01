//! GitHub bug sync service: claims promoted `#bugs` rows, creates issues on
//! GitHub, adopts already-created issues after stale claims, applies GitHub
//! webhooks, and serves admin `/bugsync` commands.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use late_core::db::Db;
use late_core::models::bug_issue::BugIssue;
use late_core::models::chat_message::ChatMessage;
use late_core::models::user::User;
use serde::Deserialize;
use tokio::sync::{Notify, broadcast};
use tracing::{Instrument, info_span};
use uuid::Uuid;

use super::github;
use super::state::{BugSyncCommand, BugSyncEvent, issue_body, issue_title};
use crate::app::chat::ui_text::parse_report_payload;
use crate::app::common::primitives::Banner;
use crate::app::state::App;
use crate::config::GithubBugsConfig;
use crate::metrics::{self, BugIssueResult, BugWebhookResult};

/// How often every replica sweeps for claimable rows (pending, failed, stale).
pub const BUG_SYNC_SWEEP_INTERVAL: Duration = Duration::from_secs(60);

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq, Eq)]
pub enum WebhookOutcome {
    Applied,
    Ignored,
}

#[derive(Debug)]
pub enum WebhookError {
    BadPayload,
    Db(anyhow::Error),
}

#[derive(Deserialize)]
struct WebhookPayload {
    action: Option<String>,
    repository: Option<WebhookRepo>,
    issue: Option<WebhookIssue>,
}

#[derive(Deserialize)]
struct WebhookRepo {
    full_name: String,
}

#[derive(Deserialize)]
struct WebhookIssue {
    number: i32,
    state: String,
    #[serde(default)]
    state_reason: Option<String>,
    updated_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct BugSyncService {
    db: Db,
    cfg: Arc<GithubBugsConfig>,
    http: reqwest::Client,
    wake: Arc<Notify>,
    evt_tx: broadcast::Sender<BugSyncEvent>,
}

impl BugSyncService {
    pub fn new(db: Db, cfg: GithubBugsConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .expect("bugsync reqwest client");
        let (evt_tx, _) = broadcast::channel(64);
        Self {
            db,
            cfg: Arc::new(cfg),
            http,
            wake: Arc::new(Notify::new()),
            evt_tx,
        }
    }

    pub fn repo(&self) -> &str {
        &self.cfg.repo
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BugSyncEvent> {
        self.evt_tx.subscribe()
    }

    /// Wake the local worker immediately after enqueuing a promotion.
    pub fn kick(&self) {
        self.wake.notify_one();
    }

    /// Verify a webhook's `X-Hub-Signature-256` header over the raw body bytes.
    pub fn verify(&self, header: Option<&str>, body: &[u8]) -> bool {
        let ok = github::verify_signature(&self.cfg.webhook_secret, body, header);
        if !ok {
            metrics::record_bug_webhook(BugWebhookResult::BadSignature);
        }
        ok
    }

    /// Background sweep loop: wakes on `kick()` or every `BUG_SYNC_SWEEP_INTERVAL`
    /// and drains claimable rows.
    pub fn start_task(&self) -> tokio::task::JoinHandle<()> {
        let svc = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = svc.wake.notified() => {}
                    () = tokio::time::sleep(BUG_SYNC_SWEEP_INTERVAL) => {}
                }
                loop {
                    match svc
                        .work_one()
                        .instrument(info_span!("bugsync.work_one"))
                        .await
                    {
                        Ok(true) => continue,
                        Ok(false) => break,
                        Err(error) => {
                            late_core::error_span!(
                                "bug_issue_create_failed",
                                error = ?error,
                                "bugsync sweep failed"
                            );
                            break;
                        }
                    }
                }
            }
        })
    }

    /// Claim and process at most one row. Returns `true` if a row was claimed.
    pub async fn work_one(&self) -> anyhow::Result<bool> {
        let client = self.db.get().await?;
        let Some(row) = BugIssue::claim_next(&client).await? else {
            return Ok(false);
        };
        drop(client);

        // A retry of a stale `creating` claim (attempts > 1) checks whether
        // the previous holder already created the issue before posting again.
        if row.attempts > 1 {
            let since = row.created - chrono::Duration::minutes(1);
            match github::find_by_marker(&self.http, &self.cfg, row.message_id, since).await {
                Ok(Some(existing)) => {
                    let client = self.db.get().await?;
                    let updated = BugIssue::mark_synced(
                        &client,
                        row.id,
                        existing.number,
                        &existing.html_url,
                        &existing.state,
                        existing.state_reason.as_deref(),
                        existing.updated_at,
                    )
                    .await?;
                    metrics::record_bug_issue(BugIssueResult::Adopted);
                    if !updated {
                        tracing::info!(
                            bug_issue_id = %row.id,
                            issue_number = existing.number,
                            "bug_issues row vanished before adopting issue"
                        );
                    }
                    return Ok(true);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        bug_issue_id = %row.id,
                        "find_by_marker failed; failing attempt"
                    );
                    let client = self.db.get().await?;
                    let _ = BugIssue::mark_failed(&client, row.id, &error.to_string()).await?;
                    metrics::record_bug_issue(BugIssueResult::Failed);
                    return Ok(true);
                }
            }
        }

        let client = self.db.get().await?;
        let Some(message) = ChatMessage::get(&client, row.message_id).await? else {
            // Hard-deleted mid-flight; row is normally cascaded away already.
            tracing::info!(
                bug_issue_id = %row.id,
                message_id = %row.message_id,
                "bug report message deleted before issue creation"
            );
            return Ok(true);
        };
        let username = User::get(&client, message.user_id)
            .await?
            .map(|u| u.username)
            .unwrap_or_else(|| "unknown".to_string());
        drop(client);

        let report_text = parse_report_payload(&message.body)
            .map(|(_, text)| text)
            .unwrap_or(&message.body);
        let title = issue_title(report_text);
        let body = issue_body(&username, message.created, report_text, message.id);

        match github::create_issue(&self.http, &self.cfg, &title, &body).await {
            Ok(created) => {
                let client = self.db.get().await?;
                let updated = BugIssue::mark_synced(
                    &client,
                    row.id,
                    created.number,
                    &created.html_url,
                    &created.state,
                    created.state_reason.as_deref(),
                    created.updated_at,
                )
                .await?;
                metrics::record_bug_issue(BugIssueResult::Created);
                if updated {
                    tracing::info!(
                        bug_issue_id = %row.id,
                        message_id = %row.message_id,
                        issue_number = created.number,
                        "created github issue for #bugs report"
                    );
                } else {
                    tracing::info!(
                        bug_issue_id = %row.id,
                        issue_number = created.number,
                        "bug_issues row vanished before marking synced"
                    );
                }
            }
            Err(error) => {
                late_core::error_span!(
                    "bug_issue_create_failed",
                    error = ?error,
                    bug_issue_id = %row.id,
                    message_id = %row.message_id,
                    attempts = row.attempts,
                    "failed to create github issue for #bugs report"
                );
                let client = self.db.get().await?;
                let _ = BugIssue::mark_failed(&client, row.id, &error.to_string()).await?;
                metrics::record_bug_issue(BugIssueResult::Failed);
            }
        }
        Ok(true)
    }

    /// Handle a verified GitHub webhook delivery.
    pub async fn apply_webhook(
        &self,
        event: &str,
        body: &[u8],
    ) -> Result<WebhookOutcome, WebhookError> {
        if event == "ping" {
            metrics::record_bug_webhook(BugWebhookResult::Ignored);
            return Ok(WebhookOutcome::Ignored);
        }
        if event != "issues" {
            metrics::record_bug_webhook(BugWebhookResult::Ignored);
            return Ok(WebhookOutcome::Ignored);
        }
        let payload: WebhookPayload = match serde_json::from_slice(body) {
            Ok(p) => p,
            Err(_) => {
                metrics::record_bug_webhook(BugWebhookResult::BadPayload);
                return Err(WebhookError::BadPayload);
            }
        };
        let Some(repo) = payload.repository.as_ref() else {
            metrics::record_bug_webhook(BugWebhookResult::BadPayload);
            return Err(WebhookError::BadPayload);
        };
        if repo.full_name != self.cfg.repo {
            metrics::record_bug_webhook(BugWebhookResult::Ignored);
            return Ok(WebhookOutcome::Ignored);
        }
        let action = payload.action.as_deref().unwrap_or("");
        let Some(issue) = payload.issue else {
            metrics::record_bug_webhook(BugWebhookResult::BadPayload);
            return Err(WebhookError::BadPayload);
        };
        let (state, reason) = match action {
            "closed" | "reopened" | "edited" => {
                (issue.state.as_str(), issue.state_reason.as_deref())
            }
            "deleted" | "transferred" => ("deleted", None),
            _ => {
                metrics::record_bug_webhook(BugWebhookResult::Ignored);
                return Ok(WebhookOutcome::Ignored);
            }
        };

        let client = self.db.get().await.map_err(|e| {
            late_core::error_span!("bug_webhook_failed", error = ?e, "webhook db connect failed");
            WebhookError::Db(e.into())
        })?;
        let applied = BugIssue::apply_issue_event(
            &client,
            &self.cfg.repo,
            issue.number,
            state,
            reason,
            issue.updated_at,
        )
        .await
        .map_err(|e| {
            late_core::error_span!("bug_webhook_failed", error = ?e, "webhook apply failed");
            WebhookError::Db(e)
        })?;

        if applied.is_some() {
            metrics::record_bug_webhook(BugWebhookResult::Applied);
            Ok(WebhookOutcome::Applied)
        } else {
            metrics::record_bug_webhook(BugWebhookResult::Ignored);
            Ok(WebhookOutcome::Ignored)
        }
    }

    /// Run an admin `/bugsync` command off the session loop and broadcast the
    /// resulting banner back to `user_id`.
    pub fn request(&self, user_id: Uuid, command: BugSyncCommand) {
        let svc = self.clone();
        tokio::spawn(
            async move {
                let banner = match svc.run_command(command).await {
                    Ok(msg) => Banner::info(&msg),
                    Err(err) => Banner::error(&format!("bugsync failed: {err}")),
                };
                let _ = svc.evt_tx.send(BugSyncEvent { user_id, banner });
            }
            .instrument(info_span!("bugsync.command", user_id = %user_id)),
        );
    }

    async fn run_command(&self, command: BugSyncCommand) -> anyhow::Result<String> {
        match command {
            BugSyncCommand::Status => {
                let client = self.db.get().await?;
                let c = BugIssue::counts(&client).await?;
                Ok(format!(
                    "bugsync ({}): {} synced, {} pending, {} creating, {} failed",
                    self.cfg.repo, c.synced, c.pending, c.creating, c.failed
                ))
            }
            BugSyncCommand::Retry => {
                let client = self.db.get().await?;
                let n = BugIssue::requeue_failed(&client).await?;
                if n > 0 {
                    self.kick();
                }
                Ok(format!("bugsync: requeued {n} failed issue(s)"))
            }
            BugSyncCommand::Resync => {
                let client = self.db.get().await?;
                let rows = BugIssue::list_synced(&client, &self.cfg.repo).await?;
                drop(client);
                let mut updated = 0usize;
                let mut failed = 0usize;
                for row in rows {
                    let Some(number) = row.issue_number else {
                        continue;
                    };
                    match github::get_issue(&self.http, &self.cfg, number).await {
                        Ok(issue) => {
                            let client = self.db.get().await?;
                            if BugIssue::apply_issue_event(
                                &client,
                                &self.cfg.repo,
                                issue.number,
                                &issue.state,
                                issue.state_reason.as_deref(),
                                issue.updated_at,
                            )
                            .await?
                            .is_some()
                            {
                                updated += 1;
                            }
                        }
                        Err(error) => {
                            tracing::warn!(error = ?error, issue_number = number, "bugsync resync get_issue failed");
                            failed += 1;
                        }
                    }
                }
                Ok(format!(
                    "bugsync resync: {updated} updated, {failed} error(s)"
                ))
            }
        }
    }
}

/// Drain `/bugsync` requests from chat and banner answers back into the session.
pub(crate) fn tick(app: &mut App) -> bool {
    let mut changed = false;
    if let Some(command) = app.chat.take_requested_bugsync() {
        if let Some(service) = &app.bugsync.service {
            service.request(app.user_id, command);
        } else {
            app.banner = Some(Banner::error("GitHub bug sync is not configured"));
            changed = true;
        }
    }
    if let Some(rx) = &mut app.bugsync.rx {
        while let Ok(event) = rx.try_recv() {
            if event.user_id == app.user_id {
                app.banner = Some(event.banner);
                changed = true;
            }
        }
    }
    changed
}
