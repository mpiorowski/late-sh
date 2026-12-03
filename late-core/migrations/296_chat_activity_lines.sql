-- The #lounge activity feed (a join, a solve, a door death) is a kind of
-- message, not an author: the `system` user also writes headlines (the
-- monthly award roll, a pot draw) that must read like any message. Until
-- now the two were told apart by a `· ` at the start of the body, and every
-- reader that wanted the feed out dropped everything `system` wrote.
ALTER TABLE chat_messages ADD COLUMN is_activity BOOLEAN NOT NULL DEFAULT false;

-- A pod of the release before this column keeps running while it drains, up
-- to six hours after a deploy, and its feed still writes activity lines
-- with no mark. For as long as such a pod can exist the database marks them
-- itself, by the rule that release went by: written by the `system` user,
-- body starting with `· `. A later migration drops the trigger and the
-- function; from then on only `ChatMessage::create_activity_line` marks.
CREATE FUNCTION mark_unmarked_activity_line() RETURNS trigger AS $fn$
BEGIN
    IF EXISTS (
        SELECT 1 FROM users u
        WHERE u.id = NEW.user_id AND u.settings->>'system' = 'true'
    ) THEN
        NEW.is_activity := true;
    END IF;
    RETURN NEW;
END;
$fn$ LANGUAGE plpgsql;

CREATE TRIGGER chat_messages_mark_unmarked_activity_line
    BEFORE INSERT ON chat_messages
    FOR EACH ROW
    WHEN (NOT NEW.is_activity AND NEW.body LIKE '· %')
    EXECUTE FUNCTION mark_unmarked_activity_line();
