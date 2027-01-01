-- The bulletin: the house's news in one place (the operator's
-- `#announcements` posts and the headlines the house lists), shown to each
-- account once a day. See `late-ssh/src/app/bulletin/CONTEXT.md`.
--
-- `ALTER TABLE` takes `chat_messages` exclusively until this file commits,
-- so everything here is short: the accounts' marks, a write to every
-- `users` row, are the next migration's, in a transaction of their own.

-- A headline (the monthly award roll, a new realm) is marked as one on its
-- own row, beside `is_activity` and `is_news_card`. Written only by
-- `ChatMessage::create_headline`. It takes over from `pinned_until`, whose
-- pin is gone: that column and its index stay for now, since a pod of the
-- release before this one reads both while it drains.
ALTER TABLE chat_messages ADD COLUMN is_headline BOOLEAN NOT NULL DEFAULT false;

UPDATE chat_messages SET is_headline = true WHERE pinned_until IS NOT NULL;

-- One row per message the bulletin lists. No copy of the text: the row
-- points at the message, so an edit shows and a hard delete takes the item
-- with it. `created` is the message's own.
CREATE TABLE bulletin_items (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    updated TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    message_id UUID NOT NULL UNIQUE REFERENCES chat_messages(id) ON DELETE CASCADE,
    kind TEXT NOT NULL
);

CREATE INDEX bulletin_items_created_idx ON bulletin_items (created);

-- Everything the operator already said, so the web page has its history and
-- the links the herald posted before this have a page to lead to. Admins'
-- posts only: until this release a bot answering a mention in the room was
-- not held to its admin-only rule, and its replies are nobody's news.
INSERT INTO bulletin_items (message_id, kind, created)
SELECT msg.id, 'announcement', msg.created
FROM chat_messages msg
JOIN chat_rooms room ON room.id = msg.room_id
JOIN users author ON author.id = msg.user_id
WHERE room.slug = 'announcements'
  AND room.kind <> 'dm'
  AND room.visibility = 'public'
  AND author.is_admin
ON CONFLICT (message_id) DO NOTHING;

-- Cross-session refresh goes through LISTEN/NOTIFY (root CONTEXT.md,
-- multi-replica rule). Statement level with an empty payload: the listener
-- re-reads. Created after the backfill, which has nobody to tell.
CREATE OR REPLACE FUNCTION notify_bulletin_changed() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('bulletin_changed', '');
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER bulletin_changed
    AFTER INSERT OR DELETE ON bulletin_items
    FOR EACH STATEMENT EXECUTE FUNCTION notify_bulletin_changed();
