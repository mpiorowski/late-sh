-- What the house has taken past the wall before it can find the source
-- (`late-ssh/src/app/atlas/house/bearing.rs`): how many bearings, the day
-- (UTC) of the last one, and whether it has its fix. Each is claimed by moving
-- these on from what they were, so the count is the one the log tells of.
-- Worlds opened before this start at none.
ALTER TABLE atlas_worlds
    ADD COLUMN bearings SMALLINT NOT NULL DEFAULT 0
        CONSTRAINT atlas_worlds_bearings_are_of_fifty CHECK (bearings BETWEEN 0 AND 50),
    ADD COLUMN bearing_day DATE,
    -- Apart from the count: a house with no dark ground left past the wall has
    -- its fix with fewer.
    ADD COLUMN has_fix BOOLEAN NOT NULL DEFAULT false,
    ADD CONSTRAINT atlas_worlds_a_bearing_has_its_day CHECK (
        (bearings = 0) = (bearing_day IS NULL)
    );
