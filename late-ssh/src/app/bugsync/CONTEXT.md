# GitHub bug sync (`app/bugsync`) Context

## Metadata
- Domain: Syncs staff-promoted `#bugs` reports to GitHub issues on `late-sh/late-sh` and mirrors their open/closed state back onto the chat card.
- Status: Active when `Config::github_bugs` is set.

## What it does

- A staff member (admin or moderator) reacts 👍 (`state::PROMOTE_REACTION`) to a `---BUG---` report card in the public `#bugs` room. `ChatService::toggle_message_reaction` enqueues a `bug_issues` row (`pending`) and wakes the local `BugSyncService` with `kick()`.
- `BugSyncService` claims one row at a time via `BugIssue::claim_next` (`FOR UPDATE SKIP LOCKED`), posts the issue to GitHub with `~username`, timestamp, escaped fenced body, and a hidden `<!-- late.sh:bug:{message_id} -->` marker, then marks the row `synced` and notifies `bug_issue_changed`. On a retry after a stale `creating` claim, it calls `find_by_marker` (using the list endpoint with the `from-late.sh` label) to adopt any issue already created.
- `POST /api/github/webhook` verifies `X-Hub-Signature-256` with HMAC-SHA256 in constant time and updates `issue_state` / `issue_state_reason` guarded by `issue_updated_at`.
- Every replica listens on `Channel::BugIssueChanged` inside `ChatService::start_notify_worker`, re-reads `BugIssue::summary_for_message`, and emits `ChatEvent::MessageBugIssueUpdated` to repaint the card.
- Admins run `/bugsync status|retry|resync` in chat.
- Reporter text leaves late.sh only after a staff reaction (a deliberate exception to the herald's "never chat going out" rule). Hard-deleting the chat message cascades the `bug_issues` row and leaves the GitHub issue untouched.
