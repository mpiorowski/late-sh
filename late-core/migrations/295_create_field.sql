-- The house field: one Minesweeper board the whole house clears together,
-- a few opens per person per UTC day (`late-ssh/src/app/field/CONTEXT.md`).
--
-- Exactly one board stands at a time (the partial unique index below), and
-- the open that clears it raises the next one in the same transaction, the
-- pot's shape (migration 160). A board is its size, its seed and its first
-- open: the mine map is rebuilt from those on every open and is never
-- stored, so nothing here says where a mine is until somebody hits it.
CREATE TABLE field_boards (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    -- "board 7": counts the boards the house has raised, from 1.
    number BIGINT NOT NULL UNIQUE CHECK (number > 0),
    rows SMALLINT NOT NULL CHECK (rows > 0),
    cols SMALLINT NOT NULL CHECK (cols > 0),
    mines INT NOT NULL CHECK (mines > 0),
    seed BIGINT NOT NULL,
    -- The first cell opened, NULL until then. The mines are moved off it
    -- and its neighbours, so the map is a function of (seed, safe_cell).
    safe_cell INT CHECK (safe_cell >= 0),
    status TEXT NOT NULL DEFAULT 'standing',
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    cleared_at TIMESTAMPTZ,
    CONSTRAINT field_boards_status_is_known CHECK (status IN ('standing', 'cleared')),
    CONSTRAINT field_boards_has_safe_cells CHECK (mines < rows::INT * cols::INT),
    CONSTRAINT field_boards_cleared_is_stamped CHECK ((status = 'cleared') = (cleared_at IS NOT NULL))
);

-- At most one standing board, ever: the constant-expression trick of
-- `pots_single_open`.
CREATE UNIQUE INDEX field_boards_single_standing
    ON field_boards ((status = 'standing'))
    WHERE status = 'standing';

-- One row per open, never updated: the ration (rows per user per `day`),
-- the credit (who, which cell, what it did) and the board's log.
--
-- `user_id` is SET NULL, not CASCADE: an open is part of the board
-- everyone shares, so an account that is deleted leaves its cells open and
-- its name off them (the pot's `winner_user_id` shape).
CREATE TABLE field_moves (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    board_id UUID NOT NULL REFERENCES field_boards(id) ON DELETE CASCADE,
    user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    cell INT NOT NULL CHECK (cell >= 0),
    outcome TEXT NOT NULL,
    -- Cells this open uncovered: the flood's whole size, 0 for a crater.
    cells INT NOT NULL CHECK (cells >= 0),
    -- The UTC day the open is rationed against, handed in by the writer
    -- with the clock it decided under.
    day DATE NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CONSTRAINT field_moves_outcome_is_known CHECK (outcome IN ('opened', 'crater')),
    CONSTRAINT field_moves_crater_opens_nothing CHECK ((outcome = 'crater') = (cells = 0))
);

-- The ration read (one user's day) and the board reads (its hands and log).
CREATE INDEX field_moves_user_day_idx ON field_moves (user_id, day);
CREATE INDEX field_moves_board_created_idx ON field_moves (board_id, created);

-- One row per uncovered cell. The primary key is the board's own witness
-- that a cell opens once, whatever the service believed. `adjacent` is the
-- number the cell shows, written at the open, so drawing a board never
-- needs the mine map. A crater is the mine somebody hit.
CREATE TABLE field_cells (
    board_id UUID NOT NULL REFERENCES field_boards(id) ON DELETE CASCADE,
    cell INT NOT NULL CHECK (cell >= 0),
    move_id UUID NOT NULL REFERENCES field_moves(id) ON DELETE CASCADE,
    adjacent SMALLINT NOT NULL CHECK (adjacent BETWEEN 0 AND 8),
    crater BOOLEAN NOT NULL DEFAULT false,
    PRIMARY KEY (board_id, cell)
);

CREATE INDEX field_cells_move_idx ON field_cells (move_id);

-- A flag or a question mark on a hidden cell: one per cell, the last
-- person to set it holds it, anyone may clear it, and the open that
-- uncovers the cell deletes it.
CREATE TABLE field_marks (
    board_id UUID NOT NULL REFERENCES field_boards(id) ON DELETE CASCADE,
    cell INT NOT NULL CHECK (cell >= 0),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    -- The UTC day it was set, for the per-person daily cap.
    day DATE NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    PRIMARY KEY (board_id, cell),
    CONSTRAINT field_marks_kind_is_known CHECK (kind IN ('flag', 'question'))
);

CREATE INDEX field_marks_user_day_idx ON field_marks (board_id, user_id, day);

-- Cross-replica refresh (root CONTEXT.md, multi-replica rule): every
-- replica LISTENs on `field_changed` and re-reads the standing board. Empty
-- payload, because the listener re-reads and never trusts one. Statement
-- level: one open writes many cell rows and wants one notice, and an
-- identical notice in one transaction is delivered once anyway.
CREATE OR REPLACE FUNCTION notify_field_changed() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('field_changed', '');
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER field_boards_changed
    AFTER INSERT OR UPDATE OR DELETE ON field_boards
    FOR EACH STATEMENT EXECUTE FUNCTION notify_field_changed();

CREATE TRIGGER field_moves_changed
    AFTER INSERT OR UPDATE OR DELETE ON field_moves
    FOR EACH STATEMENT EXECUTE FUNCTION notify_field_changed();

CREATE TRIGGER field_marks_changed
    AFTER INSERT OR UPDATE OR DELETE ON field_marks
    FOR EACH STATEMENT EXECUTE FUNCTION notify_field_changed();
