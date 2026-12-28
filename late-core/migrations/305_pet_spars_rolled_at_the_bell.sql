-- A bout is rolled at its bell, when the weigh-in ends, so the backers in
-- each corner can count for their pet. Until then its row has no winner,
-- `replay` holds only who meets whom, and `settles_at` is the latest its
-- card can settle.
--
-- The default is for a replica still running the build before this one,
-- which rolls a bout as it posts it and names no `rolled`: its bouts are
-- rolled. This build always names it.
ALTER TABLE pet_spars ADD COLUMN rolled BOOLEAN NOT NULL DEFAULT TRUE;
ALTER TABLE pet_spars
    ADD CONSTRAINT pet_spars_no_winner_before_the_roll
    CHECK (rolled OR winner_id IS NULL);

-- The roll is an update, and every replica redraws the card from it.
DROP TRIGGER pet_spars_changed ON pet_spars;
CREATE TRIGGER pet_spars_changed
    AFTER INSERT OR UPDATE OF rolled OR DELETE ON pet_spars
    FOR EACH ROW
    EXECUTE FUNCTION notify_pet_spars_changed();
