-- A News story in one sentence, written by the same AI call as its summary:
-- what its #lounge card says under the title once it has folded. NULL for a
-- story from before blurbs, an X post (no AI reads those), and a story the
-- model gave none for: the card shows the summary's first point then.
ALTER TABLE articles ADD COLUMN blurb TEXT;

-- One line on what a YouTube video posted in a public room is about, by
-- video id (`late-ssh/src/app/ai/video_blurb.rs`). A video is asked about
-- once, whoever posts it and wherever. A NULL blurb is an answer too: the
-- video is gone, not public or without a description, or its description
-- gave no usable line.
CREATE TABLE video_blurbs (
    video_id TEXT PRIMARY KEY,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    blurb TEXT
);
