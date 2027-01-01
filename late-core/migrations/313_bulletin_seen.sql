-- Every account that exists when the bulletin arrives (312) has read the
-- operator's notes in the paper: it starts caught up, so the first
-- bulletin it is shown holds only what is posted from here on. An account
-- made later has no mark and is caught up to the day it was made.
--
-- Its own file so this write to every `users` row runs after 312 has let
-- go of `chat_messages`.
UPDATE users
SET settings = settings || jsonb_build_object('bulletin_seen', to_jsonb(now()))
WHERE NOT (settings ? 'bulletin_seen');
