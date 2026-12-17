-- The Quilt, the third game of the house's shared board: sudokus joined at
-- the corners (`late-ssh/src/app/field/CONTEXT.md`). And the vote: with
-- three games the house picks which one is next.

ALTER TABLE field_boards DROP CONSTRAINT field_boards_game_is_known;
ALTER TABLE field_boards ADD CONSTRAINT field_boards_game_is_known
    CHECK (game IN ('minefield', 'mural', 'quilt'));

-- A quilt's every cell, row by row: `1` to `9` a digit to place, `a` to `i`
-- the same nine given from the start, `.` a hole between the sudokus.
-- Written once, when the board is raised: making one takes a second or two,
-- too long to do again for every move.
ALTER TABLE field_boards ADD COLUMN quilt TEXT
    CONSTRAINT field_boards_quilt_is_digits CHECK (quilt ~ '^[1-9a-i.]*[1-9][1-9a-i.]*$')
    CONSTRAINT field_boards_quilt_has_a_cell_each
        CHECK (length(quilt) = rows::INT * cols::INT);

ALTER TABLE field_boards DROP CONSTRAINT field_boards_is_one_game;
ALTER TABLE field_boards ADD CONSTRAINT field_boards_is_one_game CHECK (
    CASE game
        WHEN 'minefield' THEN
            mines IS NOT NULL AND seed IS NOT NULL AND picture_id IS NULL AND quilt IS NULL
        WHEN 'mural' THEN
            mines IS NULL AND seed IS NULL AND safe_cell IS NULL
            AND picture_id IS NOT NULL AND quilt IS NULL
        ELSE
            mines IS NULL AND seed IS NULL AND safe_cell IS NULL
            AND picture_id IS NULL AND quilt IS NOT NULL
    END
);

-- A quilt's cell shows its digit.
ALTER TABLE field_cells DROP CONSTRAINT field_cells_adjacent_check;
ALTER TABLE field_cells ADD CONSTRAINT field_cells_adjacent_check
    CHECK (adjacent BETWEEN 0 AND 9);

-- The digit a move on a quilt tried, NULL on the other games. A wrong one
-- leaves its cell open, so this is where the board reads what is ruled out.
ALTER TABLE field_moves ADD COLUMN digit SMALLINT
    CONSTRAINT field_moves_digit_is_one CHECK (digit BETWEEN 1 AND 9);

-- What each person wants after a cleared board. While no board stands the
-- vote that follows the last cleared one is open; the board it raises ends
-- it.
CREATE TABLE field_votes (
    board_id UUID NOT NULL REFERENCES field_boards(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    game TEXT NOT NULL
        CONSTRAINT field_votes_game_is_known CHECK (game IN ('minefield', 'mural', 'quilt')),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    PRIMARY KEY (board_id, user_id)
);

CREATE TRIGGER field_votes_changed
    AFTER INSERT OR UPDATE OR DELETE ON field_votes
    FOR EACH STATEMENT EXECUTE FUNCTION notify_field_changed();
