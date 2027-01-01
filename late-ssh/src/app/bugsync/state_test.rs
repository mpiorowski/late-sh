use chrono::{TimeZone, Utc};
use late_core::models::bug_issue::IssueStatus;
use uuid::Uuid;

use super::github::verify_signature;
use super::state::{
    BugSyncCommand, issue_body, issue_marker, issue_title, parse_bugsync_command, safe_fence,
};

#[test]
fn issue_title_takes_first_line_and_cuts_with_ellipsis() {
    assert_eq!(issue_title("short bug\nsecond line"), "short bug");
    assert_eq!(issue_title("\n  trimmed  title  \nmore"), "trimmed title");
    let long = "a".repeat(120);
    let title = issue_title(&long);
    assert_eq!(title.chars().count(), 80);
    assert!(title.ends_with('…'));
}

#[test]
fn safe_fence_escapes_backtick_runs_in_body() {
    assert_eq!(safe_fence("no backticks"), "```");
    assert_eq!(safe_fence("has ``` fence"), "````");
    let created = Utc.with_ymd_and_hms(2026, 6, 14, 11, 2, 0).unwrap();
    let msg_id = Uuid::nil();
    let body = issue_body("mat", created, "boom ``` @alice #12", msg_id);
    assert!(body.contains("~mat"));
    assert!(body.contains("2026-06-14 11:02 UTC"));
    assert!(body.contains("````text\nboom ``` @alice #12\n````"));
    assert!(body.contains(&issue_marker(msg_id)));
}

#[test]
fn issue_status_maps_github_states() {
    let cases = [
        ("open", None, IssueStatus::Open),
        ("closed", Some("completed"), IssueStatus::Fixed),
        ("closed", Some("not_planned"), IssueStatus::NotPlanned),
        ("closed", Some("duplicate"), IssueStatus::Duplicate),
        ("closed", None, IssueStatus::Closed),
        ("deleted", None, IssueStatus::Deleted),
    ];
    for (state, reason, expected) in cases {
        assert_eq!(IssueStatus::from_github(state, reason), expected);
    }
}

#[test]
fn parse_bugsync_command_variants() {
    assert_eq!(parse_bugsync_command("hello"), None);
    assert_eq!(parse_bugsync_command("/bugsync"), Some(Err(())));
    assert_eq!(parse_bugsync_command("/bugsync nope"), Some(Err(())));
    assert_eq!(
        parse_bugsync_command("/bugsync status"),
        Some(Ok(BugSyncCommand::Status))
    );
    assert_eq!(
        parse_bugsync_command("/bugsync retry"),
        Some(Ok(BugSyncCommand::Retry))
    );
    assert_eq!(
        parse_bugsync_command("/bugsync resync"),
        Some(Ok(BugSyncCommand::Resync))
    );
}

#[test]
fn verify_signature_accepts_valid_hmac_and_rejects_bad() {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let secret = "topsecret";
    let body = br#"{"action":"closed"}"#;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    let sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
    assert!(verify_signature(secret, body, Some(&sig)));
    assert!(!verify_signature(secret, body, Some("sha256=deadbeef")));
    assert!(!verify_signature(secret, body, None));
    assert!(!verify_signature("other", body, Some(&sig)));
}
