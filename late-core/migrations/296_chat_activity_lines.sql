-- The #lounge activity feed (a join, a solve, a door death) is a kind of
-- message, not an author: the `system` user also writes headlines (the
-- monthly award roll, a pot draw) that must read like any message. Until
-- now the two were told apart by a `· ` at the start of the body, and every
-- reader that wanted the feed out dropped everything `system` wrote.
ALTER TABLE chat_messages ADD COLUMN is_activity BOOLEAN NOT NULL DEFAULT false;

UPDATE chat_messages m SET is_activity = true
FROM users u
WHERE u.id = m.user_id
  AND u.settings->>'system' = 'true'
  AND m.body LIKE '· %';
