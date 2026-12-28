-- A pick of a side is a stake: chips taken as the pick lands, paid back
-- double when its pet wins and as they were on a draw, once the card has
-- shown how the bout ended.
--
-- `stake` is what a pick cost. The default is for a replica still running
-- the build before this one, whose picks cost nothing and so pay nothing.
ALTER TABLE pet_spar_corners
    ADD COLUMN stake BIGINT NOT NULL DEFAULT 0 CHECK (stake >= 0);

-- `paid` says a bout's stakes are settled. A bout that names none, posted
-- by a replica of the build before this one, waits to be paid like any
-- other. A bout already rolled has its picks closed and nothing staked,
-- so it is settled; one still in its weigh-in can take a stake yet, and
-- waits.
ALTER TABLE pet_spars ADD COLUMN paid BOOLEAN NOT NULL DEFAULT FALSE;
UPDATE pet_spars SET paid = TRUE WHERE rolled;

-- The bouts waiting to be paid are few, and read on every refresh.
CREATE INDEX pet_spars_unpaid_idx ON pet_spars (settles_at) WHERE rolled AND NOT paid;
