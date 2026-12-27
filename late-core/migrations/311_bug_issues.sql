-- A #bugs report promoted to a GitHub issue by a staff 👍. One row per
-- report message; the row is the claim for the create call and the
-- mirror of the issue's state that the webhook keeps current.
CREATE TABLE bug_issues (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    updated TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    message_id UUID NOT NULL UNIQUE REFERENCES chat_messages(id) ON DELETE CASCADE,
    room_id UUID NOT NULL REFERENCES chat_rooms(id) ON DELETE CASCADE,
    promoted_by UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    repo TEXT NOT NULL,
    sync_state TEXT NOT NULL DEFAULT 'pending'
        CHECK (sync_state IN ('pending', 'creating', 'synced', 'failed')),
    attempts INT NOT NULL DEFAULT 0,
    claimed_at TIMESTAMPTZ,
    last_error TEXT,
    issue_number INT,
    issue_url TEXT,
    issue_state TEXT CHECK (issue_state IN ('open', 'closed', 'deleted')),
    issue_state_reason TEXT
        CHECK (issue_state_reason IN ('completed', 'not_planned', 'duplicate', 'reopened')),
    issue_updated_at TIMESTAMPTZ,
    CHECK ((sync_state = 'synced') = (issue_number IS NOT NULL AND issue_url IS NOT NULL)),
    UNIQUE (repo, issue_number)
);

CREATE INDEX idx_bug_issues_claimable ON bug_issues (sync_state, claimed_at)
    WHERE sync_state IN ('pending', 'creating', 'failed');
