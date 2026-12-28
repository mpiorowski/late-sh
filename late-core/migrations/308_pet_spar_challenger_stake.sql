-- A shot at the holder's rug is a stake on the challenger's own pet: chips
-- taken as the bout is posted, paid back double when it takes the rug, and
-- otherwise gone, the holder paid a cut for the defense.
--
-- `challenger_stake` is what the shot cost. The default is every bout
-- before this one, and a bout posted by a replica still running the build
-- before this one, whose shots cost nothing and so pay nothing.
ALTER TABLE pet_spars
    ADD COLUMN challenger_stake BIGINT NOT NULL DEFAULT 0 CHECK (challenger_stake >= 0);

-- `challenger_paid` says that stake is settled, apart from `paid`: a
-- replica of the build before this one marks a bout `paid` knowing nothing
-- of the challenger's stake, and the bout still waits for this one.
ALTER TABLE pet_spars ADD COLUMN challenger_paid BOOLEAN NOT NULL DEFAULT FALSE;

-- The bouts waiting to be paid, by what waits now.
DROP INDEX pet_spars_unpaid_idx;
CREATE INDEX pet_spars_unpaid_idx ON pet_spars (settles_at)
    WHERE rolled AND (NOT paid OR (challenger_stake > 0 AND NOT challenger_paid));
