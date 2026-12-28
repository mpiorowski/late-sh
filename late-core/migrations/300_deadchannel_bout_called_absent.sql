-- A call nobody takes in its time still becomes a bout: the caller fights
-- the deck of the runner called, played by the ring's own hand
-- (`ring/policy.rs`). `called_absent` says so on the row. It is set with
-- `accepted_at`, the moment the call became a bout, and never after: a
-- runner who was not there to take the call does not step in late. Such a
-- bout is fought, bet on and settled like any other, and stays off both
-- runners' records.
ALTER TABLE deadchannel_bouts
    ADD COLUMN called_absent BOOLEAN NOT NULL DEFAULT false,
    ADD CONSTRAINT deadchannel_bouts_absent_is_a_bout
        CHECK (NOT called_absent OR accepted_at IS NOT NULL);
