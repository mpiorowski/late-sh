//! The house field: one board the whole house clears together, a minefield,
//! a mural or a quilt, and the vote on which is next.
//!
//! This module owns every read and write of `field_boards`, `field_moves`,
//! `field_cells`, `field_marks` and `field_votes`. It stores what happened
//! and holds the rules a query can hold (one standing board, the daily
//! ration, the mark cap, a cell opening once); what an open uncovers is the
//! service's (`late-ssh/src/app/field`), which rebuilds a minefield's mine
//! map from its seed and never writes it down, and reads a mural's picture
//! from the pool (`models/mural.rs`) and a quilt's digits from its row.

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use tokio_postgres::{GenericClient, Row, Transaction};
use uuid::Uuid;

/// Cross-process refresh channel, fired by triggers on every table here
/// (migrations 295 and 310). Empty payload: every replica re-reads the board.
pub const FIELD_CHANGED_CHANNEL: &str = "field_changed";

/// Which game a board is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldGame {
    /// Minesweeper: open every cell that is not a mine.
    Minefield,
    /// A nonogram in panels: fill every cell of a hidden picture.
    Mural,
    /// Sudokus joined at the corners: place every digit.
    Quilt,
}

impl FieldGame {
    pub const ALL: [Self; 3] = [Self::Minefield, Self::Mural, Self::Quilt];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Minefield => "minefield",
            Self::Mural => "mural",
            Self::Quilt => "quilt",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "minefield" => Self::Minefield,
            "mural" => Self::Mural,
            "quilt" => Self::Quilt,
            other => panic!("unknown field game in the database: {other}"),
        }
    }

    /// Its name on screen.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Minefield => "Minefield",
            Self::Mural => "Mural",
            Self::Quilt => "Quilt",
        }
    }
}

crate::text_column_enum!(FieldGame);

/// Where a board is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldStatus {
    /// Being cleared. At most one board is in this state at a time: none is
    /// while the house votes on the next.
    Standing,
    /// Every cell there was to open is open. Its rows stay as the record of who did what.
    Cleared,
}

impl FieldStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standing => "standing",
            Self::Cleared => "cleared",
        }
    }

    /// A status the database wrote. A value outside the CHECK constraint is
    /// impossible, so this crashes rather than inventing a state.
    pub fn from_db(value: &str) -> Self {
        match value {
            "standing" => Self::Standing,
            "cleared" => Self::Cleared,
            other => panic!("unknown field board status in the database: {other}"),
        }
    }
}

crate::text_column_enum!(FieldStatus);

/// What one open did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOutcome {
    /// It uncovered one good cell or a flood of them.
    Opened,
    /// It was a slip, a mine, a blank of the picture or a wrong digit: it
    /// keeps the opener's name and their day is over.
    Crater,
}

impl FieldOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::Crater => "crater",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "opened" => Self::Opened,
            "crater" => Self::Crater,
            other => panic!("unknown field move outcome in the database: {other}"),
        }
    }
}

crate::text_column_enum!(FieldOutcome);

/// A mark on a hidden cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldMarkKind {
    /// "Do not open this": a mine is here, or the picture is blank here.
    Flag,
    /// "Stuck here: somebody has to guess."
    Question,
}

impl FieldMarkKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flag => "flag",
            Self::Question => "question",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "flag" => Self::Flag,
            "question" => Self::Question,
            other => panic!("unknown field mark kind in the database: {other}"),
        }
    }
}

crate::text_column_enum!(FieldMarkKind);

/// What a board is made of, per game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldSetup {
    /// The mine map is `(seed, safe_cell)` through the kernel, and is
    /// nowhere in the database.
    Minefield {
        mines: i32,
        seed: i64,
        /// The first cell opened; `None` on a board nobody has touched.
        safe_cell: Option<i32>,
    },
    /// The picture in the pool it uncovers.
    Mural { picture_id: Uuid },
    /// Its every cell, given or to place, as migration 310 writes them.
    Quilt { cells: String },
}

/// One board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldBoard {
    pub id: Uuid,
    pub number: i64,
    pub rows: i16,
    pub cols: i16,
    pub setup: FieldSetup,
    pub status: FieldStatus,
    pub created: DateTime<Utc>,
    /// When the board takes its first open. A vote's winner is raised with
    /// the hour the vote closed, the first board with the moment it rose.
    pub opens_at: DateTime<Utc>,
    /// When #lounge was told it is open; `None` until a replica claims it.
    pub announced_at: Option<DateTime<Utc>>,
    pub cleared_at: Option<DateTime<Utc>>,
}

impl From<Row> for FieldBoard {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            number: row.get("number"),
            rows: row.get("rows"),
            cols: row.get("cols"),
            setup: match row.get("game") {
                FieldGame::Minefield => FieldSetup::Minefield {
                    mines: row.get("mines"),
                    seed: row.get("seed"),
                    safe_cell: row.get("safe_cell"),
                },
                FieldGame::Mural => FieldSetup::Mural {
                    picture_id: row.get("picture_id"),
                },
                FieldGame::Quilt => FieldSetup::Quilt {
                    cells: row.get("quilt"),
                },
            },
            status: row.get("status"),
            created: row.get("created"),
            opens_at: row.get("opens_at"),
            announced_at: row.get("announced_at"),
            cleared_at: row.get("cleared_at"),
        }
    }
}

/// The size and the game of a board about to be raised. The caller decides
/// all of it: a default here would silently pick how long a board lasts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldBoardParams {
    pub rows: i16,
    pub cols: i16,
    pub game: FieldGameParams,
}

/// What a board about to be raised is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldGameParams {
    Minefield { mines: i32, seed: i64 },
    Mural { picture_id: Uuid },
    Quilt { cells: String },
}

impl FieldBoard {
    pub const fn game(&self) -> FieldGame {
        match self.setup {
            FieldSetup::Minefield { .. } => FieldGame::Minefield,
            FieldSetup::Mural { .. } => FieldGame::Mural,
            FieldSetup::Quilt { .. } => FieldGame::Quilt,
        }
    }

    /// The board being cleared right now, if one stands.
    pub async fn find_standing(client: &impl GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt("SELECT * FROM field_boards WHERE status = 'standing'", &[])
            .await?;
        Ok(row.map(Self::from))
    }

    /// The last board the house cleared: the one a vote follows.
    pub async fn find_last_cleared(client: &impl GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT * FROM field_boards WHERE status = 'cleared'
                 ORDER BY number DESC LIMIT 1",
                &[],
            )
            .await?;
        Ok(row.map(Self::from))
    }

    /// The number of the last board of each game there has been one of.
    pub async fn last_numbers(client: &impl GenericClient) -> Result<Vec<(FieldGame, i64)>> {
        let rows = client
            .query(
                "SELECT game, MAX(number) AS number FROM field_boards GROUP BY game",
                &[],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.get("game"), row.get("number")))
            .collect())
    }

    /// One board by its number, standing or cleared.
    pub async fn find_by_number(client: &impl GenericClient, number: i64) -> Result<Option<Self>> {
        let row = client
            .query_opt("SELECT * FROM field_boards WHERE number = $1", &[&number])
            .await?;
        Ok(row.map(Self::from))
    }

    /// Serialize every write to the field against every other one, and
    /// hand back the standing board under its row lock.
    ///
    /// The row lock is what makes the ration and the mark cap exact (two
    /// opens by one person at the same instant queue here instead of both
    /// reading the same count) and what makes a cell open once. The
    /// advisory lock covers the moment no board stands, when there is no
    /// row to lock and two replicas would both raise one.
    pub async fn lock_standing(tx: &Transaction<'_>) -> Result<Option<Self>> {
        tx.query_one(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            &[&FIELD_CHANGED_CHANNEL],
        )
        .await?;
        let row = tx
            .query_opt(
                "SELECT * FROM field_boards WHERE status = 'standing' FOR UPDATE",
                &[],
            )
            .await?;
        Ok(row.map(Self::from))
    }

    /// Raise the next board, to open at `opens_at`. Numbered one past the
    /// last, which is exact because the caller holds
    /// [`Self::lock_standing`].
    pub async fn raise_in_tx(
        tx: &Transaction<'_>,
        params: FieldBoardParams,
        opens_at: DateTime<Utc>,
    ) -> Result<Self> {
        let (game, mines, seed, picture_id, quilt) = match params.game {
            FieldGameParams::Minefield { mines, seed } => {
                (FieldGame::Minefield, Some(mines), Some(seed), None, None)
            }
            FieldGameParams::Mural { picture_id } => {
                (FieldGame::Mural, None, None, Some(picture_id), None)
            }
            FieldGameParams::Quilt { cells } => (FieldGame::Quilt, None, None, None, Some(cells)),
        };
        let row = tx
            .query_one(
                "INSERT INTO field_boards
                     (number, rows, cols, game, mines, seed, picture_id, quilt, opens_at)
                 SELECT COALESCE(MAX(number), 0) + 1, $1, $2, $3, $4, $5, $6, $7, $8
                 FROM field_boards
                 RETURNING *",
                &[
                    &params.rows,
                    &params.cols,
                    &game,
                    &mines,
                    &seed,
                    &picture_id,
                    &quilt,
                    &opens_at,
                ],
            )
            .await?;
        Ok(Self::from(row))
    }

    /// Claim the telling of a board's opening in #lounge. Guarded on a
    /// standing board that is open by `now` and was never told, so one
    /// replica, once, gets `true`. Only called once a read says the claim
    /// is due: the statement-level trigger notifies even an update that
    /// touched no row.
    pub async fn claim_announcement(
        client: &impl GenericClient,
        board_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let updated = client
            .execute(
                "UPDATE field_boards SET announced_at = $2
                 WHERE id = $1 AND status = 'standing'
                   AND announced_at IS NULL AND opens_at <= $2",
                &[&board_id, &now],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Record a minefield's first open: the cell the mines are moved off.
    /// Guarded on a board nobody has opened, so it can only be set once.
    pub async fn set_safe_cell_in_tx(
        tx: &Transaction<'_>,
        board_id: Uuid,
        cell: i32,
    ) -> Result<bool> {
        let updated = tx
            .execute(
                "UPDATE field_boards SET safe_cell = $2 WHERE id = $1 AND safe_cell IS NULL",
                &[&board_id, &cell],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Mark a standing board cleared. Guarded on `status = 'standing'`, so
    /// a board is cleared once: `None` means somebody else got there.
    pub async fn clear_in_tx(
        tx: &Transaction<'_>,
        board_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Self>> {
        let row = tx
            .query_opt(
                "UPDATE field_boards
                 SET status = 'cleared', cleared_at = $2
                 WHERE id = $1 AND status = 'standing'
                 RETURNING *",
                &[&board_id, &now],
            )
            .await?;
        Ok(row.map(Self::from))
    }
}

/// One open about to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldMoveParams {
    pub board_id: Uuid,
    pub user_id: Uuid,
    pub cell: i32,
    /// The digit it tried on a quilt; `None` on the other games.
    pub digit: Option<i16>,
    pub outcome: FieldOutcome,
    /// Cells the open uncovered; 0 for a crater.
    pub cells: i32,
    /// The UTC day it is rationed against.
    pub day: NaiveDate,
}

/// What one account did on the field on one UTC day: the two numbers the
/// ration is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldDayUse {
    pub opens: i64,
    pub crater: bool,
}

/// One account's day on the field, for the board's snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldUserDay {
    pub user_id: Uuid,
    pub day: NaiveDate,
    pub used: FieldDayUse,
}

/// One person's part in one board, in the order they joined it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldHand {
    /// `None` for the opens of accounts that have since been deleted,
    /// which read as one nameless hand.
    pub user_id: Option<Uuid>,
    pub username: Option<String>,
    pub opens: i64,
    /// Opens that were not a crater: a flood is one, however many cells it
    /// uncovered, so the house ranks hands by the moves that took, not by
    /// the luck of a blank.
    pub good: i64,
    pub craters: i64,
}

/// One line of a board's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldLogRow {
    pub user_id: Option<Uuid>,
    pub username: Option<String>,
    pub cell: i32,
    pub outcome: FieldOutcome,
    pub cells: i32,
    pub created: DateTime<Utc>,
}

/// What one account has done on the field, ever: the profile's three
/// numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldTotals {
    /// Cleared boards of any game this account opened a good cell on.
    pub boards_cleared: i64,
    /// Opens that were not a crater, a flood counting as one.
    pub good: i64,
    pub craters: i64,
}

/// The opens themselves.
pub struct FieldMove;

impl FieldMove {
    /// Write one open, refusing in the query when the opener has spent
    /// today's ration or already slipped today. `None` means the ration
    /// said no and nothing was written; `Some` is the move's id.
    ///
    /// The ration is per account per UTC day across every board, held by
    /// the `WHERE` on the insert and made exact by the caller holding
    /// [`FieldBoard::lock_standing`].
    pub async fn claim_in_tx(
        tx: &Transaction<'_>,
        params: FieldMoveParams,
        daily_opens: i64,
    ) -> Result<Option<Uuid>> {
        let row = tx
            .query_opt(
                "INSERT INTO field_moves (board_id, user_id, cell, outcome, cells, day, digit)
                 SELECT $1, $2, $3, $4, $5, $6, $8
                 WHERE (SELECT COUNT(*) FROM field_moves
                        WHERE user_id = $2 AND day = $6) < $7
                   AND NOT EXISTS (SELECT 1 FROM field_moves
                                   WHERE user_id = $2 AND day = $6 AND outcome = 'crater')
                 RETURNING id",
                &[
                    &params.board_id,
                    &params.user_id,
                    &params.cell,
                    &params.outcome,
                    &params.cells,
                    &params.day,
                    &daily_opens,
                    &params.digit,
                ],
            )
            .await?;
        Ok(row.map(|row| row.get("id")))
    }

    /// What one account did on `day`. Scoped to the user in the query.
    pub async fn day_use_by_user(
        client: &impl GenericClient,
        user_id: Uuid,
        day: NaiveDate,
    ) -> Result<FieldDayUse> {
        let row = client
            .query_one(
                "SELECT COUNT(*)::BIGINT AS opens,
                        COALESCE(BOOL_OR(outcome = 'crater'), false) AS crater
                 FROM field_moves
                 WHERE user_id = $1 AND day = $2",
                &[&user_id, &day],
            )
            .await?;
        Ok(FieldDayUse {
            opens: row.get("opens"),
            crater: row.get("crater"),
        })
    }

    /// Every account's use of the field on each day from `since`, for the
    /// snapshot every session reads its own ration out of. Public numbers:
    /// the board's log already names every open.
    pub async fn days_since(
        client: &impl GenericClient,
        since: NaiveDate,
    ) -> Result<Vec<FieldUserDay>> {
        let rows = client
            .query(
                "SELECT user_id, day,
                        COUNT(*)::BIGINT AS opens,
                        BOOL_OR(outcome = 'crater') AS crater
                 FROM field_moves
                 WHERE day >= $1 AND user_id IS NOT NULL
                 GROUP BY user_id, day
                 ORDER BY user_id, day",
                &[&since],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| FieldUserDay {
                user_id: row.get("user_id"),
                day: row.get("day"),
                used: FieldDayUse {
                    opens: row.get("opens"),
                    crater: row.get("crater"),
                },
            })
            .collect())
    }

    /// Everyone who opened a cell on a board, in the order they first did:
    /// that order is each hand's colour, so it is the same on every replica.
    pub async fn hands(client: &impl GenericClient, board_id: Uuid) -> Result<Vec<FieldHand>> {
        let rows = client
            .query(
                "SELECT m.user_id, u.username,
                        COUNT(*)::BIGINT AS opens,
                        COUNT(*) FILTER (WHERE m.outcome = 'opened')::BIGINT AS good,
                        COUNT(*) FILTER (WHERE m.outcome = 'crater')::BIGINT AS craters
                 FROM field_moves m
                 LEFT JOIN users u ON u.id = m.user_id
                 WHERE m.board_id = $1
                 GROUP BY m.user_id, u.username
                 ORDER BY MIN(m.created), MIN(m.id::TEXT)",
                &[&board_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| FieldHand {
                user_id: row.get("user_id"),
                username: row.get("username"),
                opens: row.get("opens"),
                good: row.get("good"),
                craters: row.get("craters"),
            })
            .collect())
    }

    /// A board's last `limit` opens, newest first.
    pub async fn recent(
        client: &impl GenericClient,
        board_id: Uuid,
        limit: i64,
    ) -> Result<Vec<FieldLogRow>> {
        let rows = client
            .query(
                "SELECT m.user_id, u.username, m.cell, m.outcome, m.cells, m.created
                 FROM field_moves m
                 LEFT JOIN users u ON u.id = m.user_id
                 WHERE m.board_id = $1
                 ORDER BY m.created DESC, m.id DESC
                 LIMIT $2",
                &[&board_id, &limit],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| FieldLogRow {
                user_id: row.get("user_id"),
                username: row.get("username"),
                cell: row.get("cell"),
                outcome: row.get("outcome"),
                cells: row.get("cells"),
                created: row.get("created"),
            })
            .collect())
    }

    /// One account's standing on the field, ever. Scoped to the user in
    /// the query.
    pub async fn totals_by_user(client: &impl GenericClient, user_id: Uuid) -> Result<FieldTotals> {
        let row = client
            .query_one(
                "SELECT COUNT(DISTINCT m.board_id) FILTER (
                            WHERE b.status = 'cleared' AND m.outcome = 'opened'
                        )::BIGINT AS boards_cleared,
                        COUNT(*) FILTER (WHERE m.outcome = 'opened')::BIGINT AS good,
                        COUNT(*) FILTER (WHERE m.outcome = 'crater')::BIGINT AS craters
                 FROM field_moves m
                 JOIN field_boards b ON b.id = m.board_id
                 WHERE m.user_id = $1",
                &[&user_id],
            )
            .await?;
        Ok(FieldTotals {
            boards_cleared: row.get("boards_cleared"),
            good: row.get("good"),
            craters: row.get("craters"),
        })
    }
}

/// A wrong digit somebody tried on a quilt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldMiss {
    pub cell: i32,
    pub digit: i16,
    /// `None` when the account is gone.
    pub user_id: Option<Uuid>,
}

impl FieldMiss {
    /// Every wrong digit tried on a board, oldest first. None on a board
    /// that is not a quilt.
    pub async fn list(client: &impl GenericClient, board_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT cell, digit, user_id FROM field_moves
                 WHERE board_id = $1 AND outcome = 'crater' AND digit IS NOT NULL
                 ORDER BY created, id",
                &[&board_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                cell: row.get("cell"),
                digit: row.get("digit"),
                user_id: row.get("user_id"),
            })
            .collect())
    }
}

/// One person's pick for the board after a cleared one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldVote {
    pub user_id: Uuid,
    pub game: FieldGame,
}

impl FieldVote {
    /// Every vote on what follows `board_id`.
    pub async fn list(client: &impl GenericClient, board_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT user_id, game FROM field_votes WHERE board_id = $1 ORDER BY user_id",
                &[&board_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                user_id: row.get("user_id"),
                game: row.get("game"),
            })
            .collect())
    }

    /// Cast a vote, or change the one already cast. The caller holds
    /// [`FieldBoard::lock_standing`] and has seen that the vote is open.
    pub async fn cast_in_tx(
        tx: &Transaction<'_>,
        board_id: Uuid,
        user_id: Uuid,
        game: FieldGame,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO field_votes (board_id, user_id, game) VALUES ($1, $2, $3)
             ON CONFLICT (board_id, user_id) DO UPDATE
             SET game = EXCLUDED.game, created = current_timestamp",
            &[&board_id, &user_id, &game],
        )
        .await?;
        Ok(())
    }
}

/// One uncovered cell, with whoever uncovered it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldCell {
    pub cell: i32,
    /// The number the cell shows: a minefield's count of mines around it, a
    /// quilt's digit. 0 on a crater and on a mural.
    pub adjacent: i16,
    pub crater: bool,
    /// `None` when the opener's account is gone.
    pub user_id: Option<Uuid>,
}

impl FieldCell {
    /// Every uncovered cell of a board.
    pub async fn list(client: &impl GenericClient, board_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT c.cell, c.adjacent, c.crater, m.user_id
                 FROM field_cells c
                 JOIN field_moves m ON m.id = c.move_id
                 WHERE c.board_id = $1
                 ORDER BY c.cell",
                &[&board_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                cell: row.get("cell"),
                adjacent: row.get("adjacent"),
                crater: row.get("crater"),
                user_id: row.get("user_id"),
            })
            .collect())
    }

    /// Write the cells one open uncovered, each with the number it shows.
    /// `cells` and `adjacent` run in step. A cell already uncovered fails
    /// the primary key and the transaction with it: the caller reads the
    /// board under [`FieldBoard::lock_standing`], so that is a bug, not a
    /// race.
    pub async fn insert_in_tx(
        tx: &Transaction<'_>,
        board_id: Uuid,
        move_id: Uuid,
        cells: &[i32],
        adjacent: &[i16],
        crater: bool,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO field_cells (board_id, move_id, cell, adjacent, crater)
             SELECT $1, $2, opened.cell, opened.adjacent, $5
             FROM UNNEST($3::INT[], $4::SMALLINT[]) AS opened(cell, adjacent)",
            &[&board_id, &move_id, &cells, &adjacent, &crater],
        )
        .await?;
        Ok(())
    }
}

/// One mark on a hidden cell, with whoever holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldMark {
    pub cell: i32,
    pub kind: FieldMarkKind,
    pub user_id: Uuid,
    pub username: String,
    pub day: NaiveDate,
}

impl FieldMark {
    /// Every mark standing on a board.
    pub async fn list(client: &impl GenericClient, board_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT k.cell, k.kind, k.user_id, u.username, k.day
                 FROM field_marks k
                 JOIN users u ON u.id = k.user_id
                 WHERE k.board_id = $1
                 ORDER BY k.cell",
                &[&board_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                cell: row.get("cell"),
                kind: row.get("kind"),
                user_id: row.get("user_id"),
                username: row.get("username"),
                day: row.get("day"),
            })
            .collect())
    }

    /// Set a mark on a cell, taking it over from whoever held it, refusing
    /// in the query when the setter already holds `daily_marks` marks set
    /// today on this board (the cell itself aside, so changing your own
    /// mark is never refused). `false` means the cap said no. Made exact by
    /// the caller holding [`FieldBoard::lock_standing`].
    pub async fn set_in_tx(
        tx: &Transaction<'_>,
        board_id: Uuid,
        cell: i32,
        user_id: Uuid,
        kind: FieldMarkKind,
        day: NaiveDate,
        daily_marks: i64,
    ) -> Result<bool> {
        let row = tx
            .query_opt(
                "INSERT INTO field_marks (board_id, cell, user_id, kind, day)
                 SELECT $1, $2, $3, $4, $5
                 WHERE (SELECT COUNT(*) FROM field_marks
                        WHERE board_id = $1 AND user_id = $3 AND day = $5 AND cell <> $2) < $6
                 ON CONFLICT (board_id, cell) DO UPDATE
                 SET user_id = EXCLUDED.user_id,
                     kind = EXCLUDED.kind,
                     day = EXCLUDED.day,
                     created = current_timestamp
                 RETURNING cell",
                &[&board_id, &cell, &user_id, &kind, &day, &daily_marks],
            )
            .await?;
        Ok(row.is_some())
    }

    /// The mark on one cell, if it has one.
    pub async fn find_in_tx(
        tx: &Transaction<'_>,
        board_id: Uuid,
        cell: i32,
    ) -> Result<Option<FieldMarkKind>> {
        let row = tx
            .query_opt(
                "SELECT kind FROM field_marks WHERE board_id = $1 AND cell = $2",
                &[&board_id, &cell],
            )
            .await?;
        Ok(row.map(|row| row.get("kind")))
    }

    /// Take the marks off `cells`: one cell when somebody clears a mark,
    /// a flood's worth when an open uncovers them. Returns how many went.
    pub async fn clear_in_tx(tx: &Transaction<'_>, board_id: Uuid, cells: &[i32]) -> Result<u64> {
        let cleared = tx
            .execute(
                "DELETE FROM field_marks WHERE board_id = $1 AND cell = ANY($2)",
                &[&board_id, &cells],
            )
            .await?;
        Ok(cleared)
    }
}
