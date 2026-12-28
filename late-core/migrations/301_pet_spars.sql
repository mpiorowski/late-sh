-- Pet spars in chat, multiple friend visits a day, and house pets for the
-- tavern's own regulars so newcomers always have a pet to pat or spar with.

-- Lift the one-call-per-day-globally cap: a pet can now visit several friends
-- in a UTC day. The primary key `(owner_id, visitor_id, day, kind)` still
-- keeps one stored visit row per host, visitor, kind and day.
DROP INDEX IF EXISTS pet_visits_one_call_a_day_idx;

-- House pets for the ghost bots (no-op in databases without those users).
INSERT INTO pet_companions (
    user_id, name, species, mood, enabled,
    days_together, stage, looks, bond_days, tricks, treats_eaten, played_day
)
SELECT id, 'Stout', 'dog', 'vibing', true,
       42, 'young', ARRAY['one'], 14, ARRAY['hop', 'bow'], 12, 42
FROM users WHERE username = 'bartender'
ON CONFLICT (user_id) DO NOTHING;

INSERT INTO pet_companions (
    user_id, name, species, mood, enabled,
    days_together, stage, looks, bond_days, tricks, treats_eaten, played_day
)
SELECT id, 'Byte', 'bird', 'idle', true,
       30, 'young', ARRAY['two'], 10, ARRAY['spin', 'dance'], 9, 30
FROM users WHERE username = 'bot'
ON CONFLICT (user_id) DO NOTHING;

INSERT INTO pet_companions (
    user_id, name, species, mood, enabled,
    days_together, stage, looks, bond_days, tricks, treats_eaten, played_day
)
SELECT id, 'Ink', 'cat', 'idle', true,
       90, 'adult', ARRAY['one', 'two'], 30, ARRAY['spin', 'bow', 'hop', 'dance'], 25, 90
FROM users WHERE username = 'graybeard'
ON CONFLICT (user_id) DO NOTHING;

-- One cozy pet spar posted as a LoungeCard in chat. `replay` holds the
-- deterministic snapshot of both pets and every beat so every replica renders
-- the exact same animated spar from wall clock with no per-beat writes.
CREATE TABLE pet_spars (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    room_id UUID NOT NULL REFERENCES chat_rooms(id) ON DELETE CASCADE,
    message_id UUID NOT NULL UNIQUE REFERENCES chat_messages(id) ON DELETE CASCADE,
    challenger_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    defender_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    winner_id UUID REFERENCES users(id) ON DELETE SET NULL,
    replay JSONB NOT NULL,
    cheers INT NOT NULL DEFAULT 0 CHECK (cheers >= 0),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CHECK (challenger_id <> defender_id)
);

CREATE INDEX pet_spars_room_created_idx ON pet_spars (room_id, created DESC);
CREATE INDEX pet_spars_created_idx ON pet_spars (created DESC);
CREATE INDEX pet_spars_challenger_idx ON pet_spars (challenger_id);
CREATE INDEX pet_spars_defender_idx ON pet_spars (defender_id);

CREATE TABLE pet_spar_cheers (
    spar_id UUID NOT NULL REFERENCES pet_spars(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    PRIMARY KEY (spar_id, user_id)
);

CREATE OR REPLACE FUNCTION notify_pet_spars_changed() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('pet_spars_changed', COALESCE(NEW.id, OLD.id)::text);
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER pet_spars_changed
    AFTER INSERT OR UPDATE OF cheers OR DELETE ON pet_spars
    FOR EACH ROW
    EXECUTE FUNCTION notify_pet_spars_changed();
