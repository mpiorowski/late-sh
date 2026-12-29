-- The atlas on the public web (`late-web/src/pages/atlas`). `late-ssh`
-- writes it and nothing in the game reads it: both tables can be emptied
-- together at any time, and the next change of the map fills them again.

-- The house's map as anybody may see it, worded and drawn
-- (`late_core::models::atlas_public::AtlasPublicSnapshot`). One row a world.
CREATE TABLE atlas_public (
    world_id UUID PRIMARY KEY REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    snapshot JSONB NOT NULL,
    -- When what it says last changed.
    written_at TIMESTAMPTZ NOT NULL
);

-- The picture of a named find, by where it is. Apart from the snapshot
-- because it never changes and is most of the weight: it is drawn and
-- written once, not with every change of the map.
CREATE TABLE atlas_public_pictures (
    world_id UUID NOT NULL REFERENCES atlas_worlds(id) ON DELETE CASCADE,
    x SMALLINT NOT NULL CHECK (x >= 0),
    y SMALLINT NOT NULL CHECK (y >= 0),
    slot SMALLINT NOT NULL CHECK (slot >= 0),
    picture JSONB NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    PRIMARY KEY (world_id, x, y, slot)
);
