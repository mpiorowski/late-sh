-- Who started a bout. The rug's holder who challenges another pet stands in
-- the defender's corner, so the corners no longer say who started it, and
-- a pet rests after a spar its owner started.
--
-- NULL is the challenger: every bout before this one, and a bout posted by
-- a replica still running the build before this one, which names no
-- starter. This build always names it.
ALTER TABLE pet_spars ADD COLUMN started_by UUID REFERENCES users(id) ON DELETE CASCADE;
