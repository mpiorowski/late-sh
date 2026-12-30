-- The dark takes ground back (`late-ssh/src/app/atlas/GAMEPLAY.md`): every
-- night lit sectors at the edge go dim, and the ones still dim at the next
-- are dark again until somebody wins them back.

-- `lit_at` says the house has had a sector and stays set when the dark takes
-- it, as do its lock and its finds: a sector is lit while `lit_at` is set and
-- `dark` is not 'taken'.
ALTER TABLE atlas_sectors
    -- NULL for one the dark is not on.
    ADD COLUMN dark TEXT,
    -- How often the dark took it.
    ADD COLUMN falls SMALLINT NOT NULL DEFAULT 0 CHECK (falls >= 0),
    ADD CONSTRAINT atlas_sectors_dark_is_known CHECK (dark IN ('dim', 'taken')),
    ADD CONSTRAINT atlas_sectors_dark_comes_for_light CHECK (
        lit_at IS NOT NULL OR (dark IS NULL AND falls = 0)
    ),
    ADD CONSTRAINT atlas_sectors_taken_has_fallen CHECK (dark <> 'taken' OR falls > 0);

-- The last day (UTC) whose night was done, which is its claim: replicas move
-- it on from what they read. The nights before this migration never were.
ALTER TABLE atlas_worlds
    ADD COLUMN night DATE NOT NULL DEFAULT (current_timestamp AT TIME ZONE 'UTC')::DATE;
-- From here on it is the day a world opens, and whoever raises one says so.
ALTER TABLE atlas_worlds ALTER COLUMN night DROP DEFAULT;

-- Who held a sector or took it back is on its card for as long as the map
-- is, and is stored in the log alone.
CREATE INDEX atlas_deeds_kept_idx ON atlas_deeds (world_id)
    WHERE deed ?| ARRAY['held', 'taken_back'];
