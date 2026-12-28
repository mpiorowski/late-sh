-- One rug for the whole house instead of one per chat room: a title a small
-- crowd can all see. Every bout's card is posted in the lounge. No released
-- build wrote a room's rug, so the rooms' rugs go.
DROP TABLE pet_rugs;

-- The rug's row is written when a bout is posted, before its card has shown
-- how it ends. It keeps how it stood before that bout (`held_before`,
-- `defenses_before`) until `moved_at`, the moment the card shows the result,
-- so nothing drawn from this row is ahead of the card.
CREATE TABLE pet_rug (
    the_one BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (the_one),
    holder_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    defenses INT NOT NULL DEFAULT 0 CHECK (defenses >= 0),
    held_before UUID REFERENCES users(id) ON DELETE SET NULL,
    defenses_before INT NOT NULL DEFAULT 0 CHECK (defenses_before >= 0),
    moved_at TIMESTAMPTZ NOT NULL
);

-- Who held the rug when a spar was posted, whatever it was fought for, so
-- its card can crown that pet.
ALTER TABLE pet_spars
    ADD COLUMN holder_id UUID REFERENCES users(id) ON DELETE SET NULL;

-- A day's one shot at a room's rug gives way to a rest after any spar its
-- owner starts.
DROP INDEX pet_spars_title_shots_idx;
CREATE INDEX pet_spars_challenger_created_idx ON pet_spars (challenger_id, created DESC);
