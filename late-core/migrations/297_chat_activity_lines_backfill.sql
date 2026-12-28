-- The activity lines written before migration 296, told by the rule the
-- feed went by then. A migration of its own: each runs in one transaction,
-- so the exclusive lock 296 takes on the table to add the column is gone
-- before these rows are rewritten, and chat keeps reading and writing
-- meanwhile. The trigger of 296 marks whatever an older pod writes from
-- here on.
UPDATE chat_messages m SET is_activity = true
FROM users u
WHERE u.id = m.user_id
  AND u.settings->>'system' = 'true'
  AND m.body LIKE '· %'
  AND NOT m.is_activity;
