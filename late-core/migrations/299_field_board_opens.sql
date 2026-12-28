-- A minefield board opens at a set hour, not the moment the last one falls
-- (`late-ssh/src/app/field/CONTEXT.md`): the open that clears a board
-- raises the next one in the same transaction, as before, with `opens_at`
-- on the following UTC day at the house hour. Until then it stands, and
-- every open and mark on it is refused.
--
-- The default is for a pod of the release before this column, which still
-- raises a board without one while it drains: that board opens at once,
-- as it always did.
ALTER TABLE field_boards ADD COLUMN opens_at TIMESTAMPTZ NOT NULL DEFAULT current_timestamp;
UPDATE field_boards SET opens_at = created;

-- When #lounge was told the board is open: claimed by the one replica
-- that posts it, so it is posted once. A board already cleared was never
-- going to be; the standing board stays NULL, so it is announced once
-- this release is up.
ALTER TABLE field_boards ADD COLUMN announced_at TIMESTAMPTZ;
UPDATE field_boards SET announced_at = opens_at WHERE status = 'cleared';
