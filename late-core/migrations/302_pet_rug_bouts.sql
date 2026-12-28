-- Pet spars become rug bouts: a pushing match on a rug with a holder per
-- room, a style the owner picks, and corners the room picks during a
-- weigh-in. The first spars' replays (spirit and moves) cannot be read by the
-- new card, so they go, with their chat lines; no released build wrote any.
DELETE FROM chat_messages WHERE id IN (SELECT message_id FROM pet_spars);

-- Cheers were a count after the result. Corners replace them: one pick per
-- viewer, made before the first beat.
DROP TRIGGER pet_spars_changed ON pet_spars;
DROP TABLE pet_spar_cheers;
ALTER TABLE pet_spars DROP COLUMN cheers;

-- What a spar is fought for: nothing (`friendly`), a rug nobody holds
-- (`claim`), or the holder's rug (`title`). `holder_defenses` is the holder's
-- count going in, so a card can say what was at stake after the rug moved on.
ALTER TABLE pet_spars
    ADD COLUMN stake TEXT NOT NULL CHECK (stake IN ('friendly', 'claim', 'title')),
    ADD COLUMN holder_defenses INT NOT NULL DEFAULT 0 CHECK (holder_defenses >= 0);

CREATE INDEX pet_spars_title_shots_idx
    ON pet_spars (room_id, challenger_id, created)
    WHERE stake = 'title';

CREATE TABLE pet_spar_corners (
    spar_id UUID NOT NULL REFERENCES pet_spars(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    corner TEXT NOT NULL CHECK (corner IN ('challenger', 'defender')),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    PRIMARY KEY (spar_id, user_id)
);

-- One rug per chat room: who holds it and how many challenges they have
-- seen off since taking it.
CREATE TABLE pet_rugs (
    room_id UUID PRIMARY KEY REFERENCES chat_rooms(id) ON DELETE CASCADE,
    holder_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    defenses INT NOT NULL DEFAULT 0 CHECK (defenses >= 0),
    since TIMESTAMPTZ NOT NULL DEFAULT current_timestamp
);

-- The stance a pet favors in a bout. NULL: its owner never picked, and it
-- fights by its animal's nature.
ALTER TABLE pet_companions
    ADD COLUMN spar_style TEXT CHECK (spar_style IN ('scrappy', 'stubborn', 'sly'));

CREATE OR REPLACE FUNCTION notify_pet_spars_changed() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('pet_spars_changed', COALESCE(NEW.id, OLD.id)::text);
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER pet_spars_changed
    AFTER INSERT OR DELETE ON pet_spars
    FOR EACH ROW
    EXECUTE FUNCTION notify_pet_spars_changed();

CREATE OR REPLACE FUNCTION notify_pet_spar_corner_picked() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('pet_spars_changed', NEW.spar_id::text);
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER pet_spar_corner_picked
    AFTER INSERT ON pet_spar_corners
    FOR EACH ROW
    EXECUTE FUNCTION notify_pet_spar_corner_picked();
