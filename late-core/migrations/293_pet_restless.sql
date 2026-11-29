-- A pet nobody plays with grows restless. `played_day` is the count of days
-- together at its last play (five fetches of a toy, or a day's practice of a
-- trick); three days together past it with no play and the pet reads
-- restless, on its tile and on its owner's profile
-- (`late-ssh/src/app/pet/state.rs`, `Growth::unplayed_days`). Counted in
-- days together, not calendar days, so an owner who stays away finds a pet
-- that missed them and nothing else. Written only by `PetCompanion::store`,
-- like the rest of the growth.
ALTER TABLE pet_companions
    ADD COLUMN played_day INT NOT NULL DEFAULT 0 CHECK (played_day >= 0);

-- Every pet starts settled: the clock runs from today.
UPDATE pet_companions SET played_day = days_together;

ALTER TABLE pet_companions
    DROP CONSTRAINT pet_companions_mood_check,
    ADD CONSTRAINT pet_companions_mood_check
        CHECK (mood IN ('purring', 'proud', 'sulking', 'chatty', 'restless', 'vibing', 'asleep', 'idle'));
