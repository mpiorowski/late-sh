-- The Mural, the second game of the house's shared board: one giant
-- nonogram the house fills in to uncover a hidden picture
-- (`late-ssh/src/app/field/CONTEXT.md`). It takes turns with the
-- minefield: both are `field_boards` rows, so `field_boards_single_standing`
-- still means one board stands at a time, whichever game it is, and the
-- ration, the hands, the marks and the opening are the same rows.

-- The pool of pictures, filled by `scripts/murals.sh`. The answer lives
-- here and nowhere in the repository. The checks are what lets the open
-- that clears a board raise any row of this table without looking at it: a
-- whole number of 15 by 15 panels, no more than there are letters to name
-- them by, one character a cell, something to fill.
CREATE TABLE mural_pictures (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    title TEXT NOT NULL UNIQUE CHECK (length(title) BETWEEN 1 AND 40),
    rows SMALLINT NOT NULL CHECK (rows > 0 AND rows % 15 = 0),
    cols SMALLINT NOT NULL CHECK (cols > 0 AND cols % 15 = 0),
    -- `1` filled, `0` empty, row by row from the top left.
    cells TEXT NOT NULL,
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    CONSTRAINT mural_pictures_has_a_cell_each CHECK (length(cells) = rows::INT * cols::INT),
    CONSTRAINT mural_pictures_is_ones_and_zeros CHECK (cells ~ '^[01]*1[01]*$'),
    CONSTRAINT mural_pictures_has_letters_enough CHECK ((rows / 15) * (cols / 15) <= 26)
);

-- The default is for a pod of the release before this one, which raises
-- only minefields and names no game while it drains.
ALTER TABLE field_boards ADD COLUMN game TEXT NOT NULL DEFAULT 'minefield'
    CONSTRAINT field_boards_game_is_known CHECK (game IN ('minefield', 'mural'));

-- A picture is played once, ever. No ON DELETE: a picture on a board is
-- what the board is, so it cannot be deleted from under it.
ALTER TABLE field_boards ADD COLUMN picture_id UUID UNIQUE REFERENCES mural_pictures(id);

-- A board is a minefield's mines and seed, or a mural's picture, never a
-- mix.
ALTER TABLE field_boards ALTER COLUMN mines DROP NOT NULL;
ALTER TABLE field_boards ALTER COLUMN seed DROP NOT NULL;
ALTER TABLE field_boards ADD CONSTRAINT field_boards_is_one_game CHECK (
    CASE game
        WHEN 'minefield' THEN mines IS NOT NULL AND seed IS NOT NULL AND picture_id IS NULL
        ELSE mines IS NULL AND seed IS NULL AND safe_cell IS NULL AND picture_id IS NOT NULL
    END
);
