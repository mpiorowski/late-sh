-- A headline (the pot's winner, the monthly award roll, the week's project)
-- is pinned to its room for a while after it is posted: the room's title
-- shows its first line until `pinned_until`, with a key that goes to the
-- message. Written only by `ChatMessage::create_headline`; NULL on every
-- other message, the ones a pod of the release before this column writes
-- while it drains included.
ALTER TABLE chat_messages ADD COLUMN pinned_until TIMESTAMPTZ;

-- The pins a room still shows are read when it opens, and a pinned message
-- can be further back than the tail that load fetches. Only headlines are
-- in the index, a handful a day, so it stays small beside the table.
CREATE INDEX idx_chat_messages_room_pinned_until
    ON chat_messages (room_id, pinned_until)
    WHERE pinned_until IS NOT NULL;
