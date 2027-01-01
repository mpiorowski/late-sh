-- The atlas: a dark map the whole house lights up together, one expedition
-- a player at a time (`late-ssh/src/app/atlas/CONTEXT.md`).
--
-- Exactly one world is open at a time (the partial unique index below). A
-- world is its seed: every sector, its danger and its sites are rebuilt from
-- it, so nothing here says what is out there until a ship has been. What the
-- players know of the map is not stored either: it is rebuilt from the trips
-- that settled and the finds they claimed.
CREATE TABLE atlas_worlds (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    seed BIGINT NOT NULL,
    status TEXT NOT NULL,
    opened_at TIMESTAMPTZ NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CONSTRAINT atlas_worlds_status_is_known CHECK (status IN ('open', 'closed'))
);

-- At most one open world, ever: the constant-expression trick of
-- `field_boards_single_standing`.
CREATE UNIQUE INDEX atlas_worlds_single_open
    ON atlas_worlds ((status = 'open'))
    WHERE status = 'open';

-- A player's ship in a world, written at their first launch. Until then
-- they have the ship everybody starts with.
CREATE TABLE atlas_ships (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    points SMALLINT NOT NULL CHECK (points > 0),
    salvage INT NOT NULL CHECK (salvage >= 0),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (world_id, user_id)
);

-- One row per trip, written whole at launch, `roll_seed` (its luck)
-- included, and settled once after `lands_at` passes.
--
-- `user_id` is SET NULL, not CASCADE: what a ship lit is part of the map
-- everyone shares, so an account that is deleted leaves its sectors lit and
-- its name off them (`field_moves`, migration 295).
CREATE TABLE atlas_trips (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    -- The base it launched from, and how far that was.
    base_x SMALLINT NOT NULL CHECK (base_x >= 0),
    base_y SMALLINT NOT NULL CHECK (base_y >= 0),
    distance SMALLINT NOT NULL CHECK (distance > 0),
    fuel SMALLINT NOT NULL CHECK (fuel >= 0),
    scanner SMALLINT NOT NULL CHECK (scanner >= 0),
    hold SMALLINT NOT NULL CHECK (hold >= 0),
    roll_seed BIGINT NOT NULL,
    launched_at TIMESTAMPTZ NOT NULL,
    lands_at TIMESTAMPTZ NOT NULL,
    -- NULL while the ship is in the air. When the landing was worked out,
    -- which is a little after `lands_at`.
    settled_at TIMESTAMPTZ,
    outcome TEXT,
    salvage INT CHECK (salvage >= 0),
    -- When its owner looked at what came back.
    opened_at TIMESTAMPTZ,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CONSTRAINT atlas_trips_outcome_is_known CHECK (
        outcome IN ('turned_back', 'found', 'uncovered', 'salvage_only', 'nothing')
    ),
    CONSTRAINT atlas_trips_flies_forward CHECK (lands_at > launched_at),
    CONSTRAINT atlas_trips_settled_is_whole CHECK (
        (settled_at IS NULL) = (outcome IS NULL) AND (settled_at IS NULL) = (salvage IS NULL)
    ),
    CONSTRAINT atlas_trips_opened_has_settled CHECK (opened_at IS NULL OR settled_at IS NOT NULL)
);

-- One trip in the air per ship, whatever the service believed. A ship is
-- one player in one world, so this is per ship.
CREATE UNIQUE INDEX atlas_trips_one_in_the_air
    ON atlas_trips (world_id, user_id)
    WHERE settled_at IS NULL;

-- The settle step's read (what is due, in landing order), and a player's
-- landings they have not looked at.
CREATE INDEX atlas_trips_due_idx ON atlas_trips (world_id, lands_at) WHERE settled_at IS NULL;
CREATE INDEX atlas_trips_unopened_idx
    ON atlas_trips (user_id, world_id)
    WHERE settled_at IS NOT NULL AND opened_at IS NULL;

-- One row per site found. The unique constraint is the finder's claim: a
-- site has one finder. `slot` is 0 for a sector's main site, 1 and 2 for its
-- hidden ones; what the site is comes from the world's seed.
CREATE TABLE atlas_finds (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    trip_id UUID NOT NULL REFERENCES atlas_trips(id) ON DELETE CASCADE,
    -- SET NULL for the reason `atlas_trips.user_id` is.
    finder_id UUID REFERENCES users(id) ON DELETE SET NULL,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    slot SMALLINT NOT NULL CHECK (slot BETWEEN 0 AND 2),
    -- When the ship that found it landed.
    found_at TIMESTAMPTZ NOT NULL,
    -- NULL until its finder names it, once.
    name TEXT CHECK (name <> ''),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (world_id, x, y, slot)
);

CREATE INDEX atlas_finds_trip_idx ON atlas_finds (trip_id);

-- An outpost, from its first drop of salvage. `paid` is what has gone into
-- it, which outlives the accounts it came from.
CREATE TABLE atlas_outposts (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    paid INT NOT NULL CHECK (paid >= 0),
    -- NULL while it is being built.
    stood_at TIMESTAMPTZ,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (world_id, x, y)
);

-- Who gave how much to an outpost: the names on its plate.
CREATE TABLE atlas_gifts (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    outpost_id UUID NOT NULL REFERENCES atlas_outposts(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    salvage INT NOT NULL CHECK (salvage > 0),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (outpost_id, user_id)
);

-- Cross-replica refresh (root CONTEXT.md, multi-replica rule): every
-- replica LISTENs on `atlas_changed` and re-reads the shared map. Empty
-- payload, because the listener re-reads and never trusts one. A ship and an
-- opened landing are one player's business and say nothing here.
CREATE OR REPLACE FUNCTION notify_atlas_changed() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('atlas_changed', '');
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER atlas_worlds_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_worlds
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_trips_changed
    AFTER INSERT OR UPDATE OF settled_at, user_id OR DELETE ON atlas_trips
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_finds_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_finds
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_outposts_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_outposts
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_gifts_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_gifts
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();
