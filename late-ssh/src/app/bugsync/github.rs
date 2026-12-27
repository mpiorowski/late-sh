//! GitHub REST API client and webhook signature verifier for `app/bugsync`.
//! Returns typed data and logs nothing.

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

use super::state::issue_marker;
use crate::config::GithubBugsConfig;

type HmacSha256 = Hmac<Sha256>;

const GITHUB_API_VERSION: &str = "2022-11-28";
const USER_AGENT: &str = "late.sh";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct GithubIssue {
    pub number: i32,
    pub html_url: String,
    pub state: String,
    #[serde(default)]
    pub state_reason: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct CreateIssueRequest<'a> {
    title: &'a str,
    body: &'a str,
    labels: &'a [String],
}

fn api_base(cfg: &GithubBugsConfig) -> &str {
    cfg.api_base.trim_end_matches('/')
}

fn apply_headers(req: reqwest::RequestBuilder, cfg: &GithubBugsConfig) -> reqwest::RequestBuilder {
    req.header("Authorization", format!("Bearer {}", cfg.token))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", GITHUB_API_VERSION)
        .header("User-Agent", USER_AGENT)
}

/// Create a new GitHub issue on `cfg.repo`.
pub async fn create_issue(
    http: &Client,
    cfg: &GithubBugsConfig,
    title: &str,
    body: &str,
) -> Result<GithubIssue> {
    let url = format!("{}/repos/{}/issues", api_base(cfg), cfg.repo);
    let resp = apply_headers(http.post(&url), cfg)
        .json(&CreateIssueRequest {
            title,
            body,
            labels: &cfg.labels,
        })
        .send()
        .await
        .context("github create_issue request failed")?;
    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        let short: String = err_body.chars().take(200).collect();
        bail!("github create_issue returned {status}: {short}");
    }
    resp.json::<GithubIssue>()
        .await
        .context("github create_issue invalid json")
}

/// Look up an already-created issue by its hidden marker comment, using the
/// list endpoint (no search index lag). Scans issues carrying the recovery
/// label (`from-late.sh`, or the last configured label).
pub async fn find_by_marker(
    http: &Client,
    cfg: &GithubBugsConfig,
    message_id: Uuid,
    since: DateTime<Utc>,
) -> Result<Option<GithubIssue>> {
    let marker = issue_marker(message_id);
    let label = cfg
        .labels
        .iter()
        .find(|l| l.as_str() == crate::config::GITHUB_BUGS_RECOVERY_LABEL)
        .or_else(|| cfg.labels.last());
    let mut url = format!(
        "{}/repos/{}/issues?state=all&per_page=100&since={}",
        api_base(cfg),
        cfg.repo,
        since.to_rfc3339()
    );
    if let Some(label) = label {
        url.push_str("&labels=");
        url.push_str(label);
    }
    let resp = apply_headers(http.get(&url), cfg)
        .send()
        .await
        .context("github find_by_marker request failed")?;
    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        let short: String = err_body.chars().take(200).collect();
        bail!("github find_by_marker returned {status}: {short}");
    }
    let issues: Vec<GithubIssue> = resp
        .json()
        .await
        .context("github find_by_marker invalid json")?;
    Ok(issues
        .into_iter()
        .find(|issue| issue.body.as_deref().is_some_and(|b| b.contains(&marker))))
}

/// Fetch a single issue by number (used by `/bugsync resync`).
pub async fn get_issue(http: &Client, cfg: &GithubBugsConfig, number: i32) -> Result<GithubIssue> {
    let url = format!("{}/repos/{}/issues/{number}", api_base(cfg), cfg.repo);
    let resp = apply_headers(http.get(&url), cfg)
        .send()
        .await
        .context("github get_issue request failed")?;
    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        let short: String = err_body.chars().take(200).collect();
        bail!("github get_issue returned {status}: {short}");
    }
    resp.json::<GithubIssue>()
        .await
        .context("github get_issue invalid json")
}

/// Constant-time verification of GitHub's `X-Hub-Signature-256` header over
/// the raw request bytes.
pub fn verify_signature(secret: &str, body: &[u8], header: Option<&str>) -> bool {
    let Some(header) = header else {
        return false;
    };
    let Some(hex_sig) = header.strip_prefix("sha256=") else {
        return false;
    };
    let Ok(sig_bytes) = hex::decode(hex_sig) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&sig_bytes).is_ok()
}
