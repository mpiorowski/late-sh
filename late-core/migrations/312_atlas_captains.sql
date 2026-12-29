-- The atlas as a game of captains (`late-ssh/src/app/atlas/GAMEPLAY.md`): a
-- ship flown by hand, fights, wrecks, sieges, the Old Signal, and worlds
-- that end. `atlas_ships` and `atlas_trips` of migration 311 are read once,
-- here, and no more.

-- The world that is being played stays 'open' until the next one opens. In
-- between, from the moment the heart falls, it is finished: read by
-- everybody and moved by nobody.
ALTER TABLE atlas_worlds
    -- The Old Signal, one value (`house::model::OldSignal`). NULL for a
    -- world raised before there was one: the settle step writes it.
    ADD COLUMN signal JSONB,
    ADD COLUMN finished_at TIMESTAMPTZ,
    ADD COLUMN next_at TIMESTAMPTZ,
    ADD CONSTRAINT atlas_worlds_finished_is_whole CHECK (
        (finished_at IS NULL) = (next_at IS NULL)
    ),
    ADD CONSTRAINT atlas_worlds_rests_forward CHECK (next_at >= finished_at);

-- `paid` is what went into standing up, this time: it starts again when an
-- outpost falls. `toward_next` is what went into the level after `level`.
ALTER TABLE atlas_outposts
    ADD COLUMN level TEXT NOT NULL DEFAULT 'post',
    ADD COLUMN toward_next INT NOT NULL DEFAULT 0 CHECK (toward_next >= 0),
    -- When a siege took it. NULL again once it stands again.
    ADD COLUMN fell_at TIMESTAMPTZ,
    ADD CONSTRAINT atlas_outposts_level_is_known CHECK (level IN ('post', 'yard', 'beacon')),
    ADD CONSTRAINT atlas_outposts_fallen_is_down CHECK (fell_at IS NULL OR stood_at IS NULL),
    ADD CONSTRAINT atlas_outposts_levels_stand CHECK (
        stood_at IS NOT NULL OR (level = 'post' AND toward_next = 0)
    );

-- A find made at the helm has no trip.
ALTER TABLE atlas_finds ALTER COLUMN trip_id DROP NOT NULL;

-- What the house knows of a sector. A row is a sector somebody met what is
-- in; it is lit once `lit_at` is set, and stays lit.
CREATE TABLE atlas_sectors (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    lit_at TIMESTAMPTZ,
    -- When the lock on it was opened, by whoever came with the key.
    lock_opened_at TIMESTAMPTZ,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (world_id, x, y),
    CONSTRAINT atlas_sectors_locks_open_in_the_light CHECK (
        lock_opened_at IS NULL OR lit_at IS NOT NULL
    )
);

-- The chart of a world already being played, from the trips that settled.
INSERT INTO atlas_sectors (world_id, x, y, lit_at)
SELECT world_id, x, y, min(lands_at) FILTER (WHERE outcome <> 'turned_back')
FROM atlas_trips
WHERE settled_at IS NOT NULL
GROUP BY world_id, x, y;

-- One captain in one world, whole. `state` is the `Captain` type, but for
-- its bank, which is the column here and nowhere else. `away` to `due_at`
-- say where the ship is in a way a query can ask: they are written from
-- `state` by the one statement that writes it, for the settle step (what is
-- due) and the shared map (who is out).
CREATE TABLE atlas_captains (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    bank INT NOT NULL CHECK (bank >= 0),
    state JSONB NOT NULL,
    away TEXT NOT NULL,
    -- Where the ship is, or is going when it flies on its own.
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    -- Where it left from and when; NULL at a dock.
    from_x SMALLINT CHECK (from_x >= 0),
    from_y SMALLINT CHECK (from_y >= 0),
    left_at TIMESTAMPTZ,
    -- When the clock alone brings it in: an expedition, the way home on
    -- autopilot, a tow.
    due_at TIMESTAMPTZ,
    -- The last order at the helm, for who counts as active.
    flown_at TIMESTAMPTZ,
    -- The session at the helm. Whoever holds `lease_id` flies the ship;
    -- past `lease_until` anybody of the same player may take it.
    lease_id UUID,
    lease_since TIMESTAMPTZ,
    lease_until TIMESTAMPTZ,
    -- The number of the last write made under the lease. A checkpoint that
    -- was sent before it and comes after it writes nothing.
    lease_seq BIGINT NOT NULL DEFAULT 0,
    -- And of the last order, which a checkpoint does not move: the end of a
    -- fight counts although a checkpoint sent after it was there first, and
    -- not once an order sent after it was.
    order_seq BIGINT NOT NULL DEFAULT 0,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (world_id, user_id),
    CONSTRAINT atlas_captains_away_is_known CHECK (
        away IN ('docked', 'voyage', 'expedition', 'homeward', 'adrift')
    ),
    CONSTRAINT atlas_captains_left_from_somewhere CHECK (
        (away = 'docked') = (from_x IS NULL)
        AND (away = 'docked') = (from_y IS NULL)
        AND (away = 'docked') = (left_at IS NULL)
    ),
    CONSTRAINT atlas_captains_due_is_on_the_clock CHECK (
        (away IN ('expedition', 'homeward', 'adrift')) = (due_at IS NOT NULL)
    ),
    CONSTRAINT atlas_captains_lease_is_whole CHECK (
        (lease_id IS NULL) = (lease_since IS NULL) AND (lease_id IS NULL) = (lease_until IS NULL)
    )
);

CREATE INDEX atlas_captains_due_idx ON atlas_captains (world_id, due_at) WHERE due_at IS NOT NULL;
CREATE INDEX atlas_captains_flown_idx ON atlas_captains (flown_at);
-- Who is out, for every command and every look at the map.
CREATE INDEX atlas_captains_out_idx ON atlas_captains (world_id, left_at, id)
    WHERE away <> 'docked';

-- What an expedition came home with, by the expedition's own id: one lands
-- once, whatever the service believed. Kept until its captain reads it, and
-- after.
CREATE TABLE atlas_reports (
    id UUID PRIMARY KEY,
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    report JSONB NOT NULL,
    landed_at TIMESTAMPTZ NOT NULL,
    read_at TIMESTAMPTZ,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp
);

CREATE INDEX atlas_reports_unread_idx ON atlas_reports (user_id, world_id) WHERE read_at IS NULL;

-- The cargo of a lost ship. SET NULL, like everything below that the house
-- keeps: the account is gone, and what it left on the map is still there.
CREATE TABLE atlas_wrecks (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    owner_id UUID REFERENCES users(id) ON DELETE SET NULL,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    cargo JSONB NOT NULL,
    fell_at TIMESTAMPTZ NOT NULL,
    -- Set once, by whoever got there.
    recovered_at TIMESTAMPTZ,
    recovered_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CONSTRAINT atlas_wrecks_recovered_when CHECK (recovered_by IS NULL OR recovered_at IS NOT NULL)
);

CREATE INDEX atlas_wrecks_lying_idx ON atlas_wrecks (world_id) WHERE recovered_at IS NULL;

CREATE TABLE atlas_sieges (
    id UUID PRIMARY KEY,
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    -- What a wave is (`content::foes::FoeId`).
    foe JSONB NOT NULL,
    needs SMALLINT NOT NULL CHECK (needs > 0),
    opened_at TIMESTAMPTZ NOT NULL,
    closes_at TIMESTAMPTZ NOT NULL,
    -- How it ended, once.
    ended_at TIMESTAMPTZ,
    held BOOLEAN,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CONSTRAINT atlas_sieges_last CHECK (closes_at > opened_at),
    CONSTRAINT atlas_sieges_end_is_whole CHECK ((ended_at IS NULL) = (held IS NULL))
);

-- Never two at once.
CREATE UNIQUE INDEX atlas_sieges_one_at_a_time ON atlas_sieges (world_id) WHERE ended_at IS NULL;
-- The ones that are over: who held what, and when the last one was.
CREATE INDEX atlas_sieges_world_idx ON atlas_sieges (world_id, opened_at);

-- A captain counts once a siege: the unique constraint is the claim. The
-- win of an account that is gone still counts.
CREATE TABLE atlas_siege_wins (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    siege_id UUID NOT NULL REFERENCES atlas_sieges(id) ON DELETE CASCADE,
    user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    won_at TIMESTAMPTZ NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    UNIQUE (siege_id, user_id)
);

-- The house's log, one row a deed (`house::model::Deed`, stored as it is).
-- `captain_id` is whose deed it was; NULL for the house's own, and for an
-- account that is gone.
CREATE TABLE atlas_deeds (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    captain_id UUID REFERENCES users(id) ON DELETE SET NULL,
    deed JSONB NOT NULL,
    happened_at TIMESTAMPTZ NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp
);

CREATE INDEX atlas_deeds_log_idx ON atlas_deeds (world_id, happened_at DESC, id DESC);
-- The marks the map keeps where somebody of a crew died.
CREATE INDEX atlas_deeds_crew_lost_idx ON atlas_deeds (world_id) WHERE deed ? 'crew_lost';

-- The shared map is re-read on these too (migration 311).
CREATE TRIGGER atlas_sectors_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_sectors
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_wrecks_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_wrecks
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_sieges_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_sieges
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_siege_wins_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_siege_wins
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_deeds_changed
    AFTER INSERT OR UPDATE OR DELETE ON atlas_deeds
    FOR EACH STATEMENT EXECUTE FUNCTION notify_atlas_changed();

-- A captain's row is written every few seconds of a fight and by everything
-- done at a dock. Only a ship that is out, or was, is the house's business.
CREATE TRIGGER atlas_captains_moved
    AFTER UPDATE ON atlas_captains
    FOR EACH ROW
    WHEN (
        (OLD.away <> 'docked' OR NEW.away <> 'docked')
        AND (OLD.away, OLD.x, OLD.y, OLD.left_at, OLD.due_at)
        IS DISTINCT FROM (NEW.away, NEW.x, NEW.y, NEW.left_at, NEW.due_at)
    )
    EXECUTE FUNCTION notify_atlas_changed();

CREATE TRIGGER atlas_captains_gone
    AFTER DELETE ON atlas_captains
    FOR EACH ROW
    WHEN (OLD.away <> 'docked')
    EXECUTE FUNCTION notify_atlas_changed();

-- A report that was read is on no map: who read it goes along, and only what
-- holds that captain reads them again.
CREATE FUNCTION notify_atlas_captain_changed() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('atlas_changed', NEW.user_id::text);
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER atlas_reports_read
    AFTER UPDATE ON atlas_reports
    FOR EACH ROW
    WHEN (OLD.read_at IS NULL AND NEW.read_at IS NOT NULL)
    EXECUTE FUNCTION notify_atlas_captain_changed();
