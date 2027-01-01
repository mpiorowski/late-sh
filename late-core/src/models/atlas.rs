//! The atlas: the open world, what the players know of it and found in it,
//! their captains, the outposts the house builds and holds, and the log of
//! what happened.
//!
//! This module owns every read and write of `atlas_worlds`, `atlas_finds`,
//! `atlas_outposts`, `atlas_gifts`, `atlas_captains`, `atlas_sectors`,
//! `atlas_reports`, `atlas_wrecks`, `atlas_sieges`, `atlas_siege_wins` and
//! `atlas_deeds`. It stores what happened and holds the rules a query can
//! hold (one open world, one finder per site, one name per find). What is
//! out there, how a trip ends and what things cost are the domain's
//! (`late-ssh/src/app/atlas`), which rebuilds the world from its seed. What
//! is a value of the domain's (a captain, a cargo, a deed, the Old Signal)
//! goes through here as JSON and is parsed there. `atlas_ships` and
//! `atlas_trips` of migration 312 are neither read nor written.
//!
//! Every write that moves the map or a ship is made under
//! [`AtlasWorld::lock_open`], so they queue: a landing, a launch and a gift
//! never read each other half done. The helm of a captain and the
//! checkpoints of their fight are one conditional `UPDATE` of one row each
//! and take no lock.

use std::ops::Range;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use tokio_postgres::{GenericClient, Row, Transaction};
use uuid::Uuid;

/// Cross-process refresh channel, fired by triggers on every table the
/// shared map is read from (migration 312). Empty payload: every replica
/// re-reads the map.
pub const ATLAS_CHANGED_CHANNEL: &str = "atlas_changed";

/// A sector's column and row, as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasSpot {
    pub x: i16,
    pub y: i16,
}

/// A player as the shared map names them. An account that is gone leaves
/// none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasPlayer {
    pub user_id: Uuid,
    pub username: String,
}

/// The player a row joined to `users` names.
fn player(row: &Row) -> Option<AtlasPlayer> {
    row.get::<_, Option<Uuid>>("user_id")
        .map(|user_id| AtlasPlayer {
            user_id,
            username: row.get("username"),
        })
}

/// A world. Its seed is all there is to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasWorld {
    pub id: Uuid,
    pub seed: i64,
    pub opened_at: DateTime<Utc>,
}

impl From<Row> for AtlasWorld {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            seed: row.get("seed"),
            opened_at: row.get("opened_at"),
        }
    }
}

impl AtlasWorld {
    pub async fn find_open(client: &impl GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt("SELECT * FROM atlas_worlds WHERE status = 'open'", &[])
            .await?;
        Ok(row.map(Self::from))
    }

    /// Serialize every write to the atlas against every other one until the
    /// transaction ends, and hand back the open world. The lock is an
    /// advisory one because it also covers the moment no world is open, when
    /// there is no row to lock and two replicas would both raise one.
    pub async fn lock_open(tx: &Transaction<'_>) -> Result<Option<Self>> {
        tx.query_one(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            &[&ATLAS_CHANGED_CHANNEL],
        )
        .await?;
        Self::find_open(tx).await
    }

    /// Open a world. The caller holds [`Self::lock_open`] and found none. Its
    /// first night is the one the next day begins with.
    pub async fn raise_in_tx(tx: &Transaction<'_>, seed: i64, now: DateTime<Utc>) -> Result<Self> {
        let row = tx
            .query_one(
                "INSERT INTO atlas_worlds (seed, status, opened_at, night)
                 VALUES ($1, 'open', $2, $3)
                 RETURNING *",
                &[&seed, &now, &now.date_naive()],
            )
            .await?;
        Ok(Self::from(row))
    }
}

/// What the second rules keep on the world's row.
#[derive(Clone, Debug, PartialEq)]
pub struct AtlasWorldState {
    /// `None` until the settle step has begun the world by the second rules.
    pub signal: Option<Value>,
    /// Set while the world is over and the next one has not opened.
    pub rest: Option<AtlasRest>,
    /// The last day whose night was done.
    pub night: NaiveDate,
    pub bearings: AtlasBearings,
}

/// What a house has of its way to the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasBearings {
    pub taken: i16,
    /// The day of the last one; `None` exactly while there is none
    /// (`atlas_worlds_a_bearing_has_its_day`).
    pub last: Option<NaiveDate>,
    pub has_fix: bool,
}

/// The days between a world that is over and the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasRest {
    pub finished_at: DateTime<Utc>,
    pub next_at: DateTime<Utc>,
}

impl From<Row> for AtlasWorldState {
    fn from(row: Row) -> Self {
        let finished_at: Option<DateTime<Utc>> = row.get("finished_at");
        Self {
            signal: row.get("signal"),
            // Together or not at all: `atlas_worlds_finished_is_whole`.
            rest: finished_at.map(|finished_at| AtlasRest {
                finished_at,
                next_at: row.get("next_at"),
            }),
            night: row.get("night"),
            bearings: AtlasBearings {
                taken: row.get("bearings"),
                last: row.get("bearing_day"),
                has_fix: row.get("has_fix"),
            },
        }
    }
}

impl AtlasWorldState {
    pub async fn find(client: &impl GenericClient, world_id: Uuid) -> Result<Self> {
        let row = client
            .query_one(
                "SELECT signal, finished_at, next_at, night, bearings, bearing_day, has_fix
                 FROM atlas_worlds WHERE id = $1",
                &[&world_id],
            )
            .await?;
        Ok(Self::from(row))
    }

    /// Move the Old Signal from what it was read as. False when it is not
    /// that any more, so a win against it is never written over.
    pub async fn move_signal_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        from: Option<&Value>,
        to: &Value,
    ) -> Result<bool> {
        let moved = tx
            .execute(
                "UPDATE atlas_worlds SET signal = $3
                 WHERE id = $1 AND signal IS NOT DISTINCT FROM $2::JSONB",
                &[&world_id, &from, &to],
            )
            .await?;
        Ok(moved == 1)
    }

    /// Claim every night after the one of `from`, which was read as the last
    /// one done, up to the one of `to`. False when somebody did one since, the
    /// world is over or `to` is no later: then none of them is the caller's,
    /// and the last one done never moves back.
    pub async fn claim_nights_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<bool> {
        let claimed = tx
            .execute(
                "UPDATE atlas_worlds SET night = $3
                 WHERE id = $1 AND night = $2 AND night < $3
                   AND status = 'open' AND finished_at IS NULL",
                &[&world_id, &from, &to],
            )
            .await?;
        Ok(claimed == 1)
    }

    /// Take bearing number `nth`, the one of `day`. False when it is not the
    /// next one, `day` is no later than the last one's, or there is a fix.
    pub async fn take_bearing_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        nth: i16,
        day: NaiveDate,
    ) -> Result<bool> {
        let taken = tx
            .execute(
                "UPDATE atlas_worlds SET bearings = $2::SMALLINT, bearing_day = $3
                 WHERE id = $1 AND bearings + 1 = $2::SMALLINT
                   AND (bearing_day IS NULL OR bearing_day < $3) AND NOT has_fix",
                &[&world_id, &nth, &day],
            )
            .await?;
        Ok(taken == 1)
    }

    /// The house can find the source from here on. False when it could.
    pub async fn make_fix_in_tx(tx: &Transaction<'_>, world_id: Uuid) -> Result<bool> {
        let made = tx
            .execute(
                "UPDATE atlas_worlds SET has_fix = true WHERE id = $1 AND NOT has_fix",
                &[&world_id],
            )
            .await?;
        Ok(made == 1)
    }

    /// The heart fell. False when the world was over already.
    pub async fn finish_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        rest: AtlasRest,
    ) -> Result<bool> {
        let finished = tx
            .execute(
                "UPDATE atlas_worlds SET finished_at = $2, next_at = $3
                 WHERE id = $1 AND finished_at IS NULL",
                &[&world_id, &rest.finished_at, &rest.next_at],
            )
            .await?;
        Ok(finished == 1)
    }

    /// Put a world that is over away, once the next one may open. False
    /// when it is not over, not yet time, or done before.
    pub async fn retire_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let retired = tx
            .execute(
                "UPDATE atlas_worlds SET status = 'closed'
                 WHERE id = $1 AND status = 'open' AND next_at <= $2",
                &[&world_id, &now],
            )
            .await?;
        Ok(retired == 1)
    }
}

/// A site somebody found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasFind {
    pub at: AtlasSpot,
    pub slot: i16,
    pub finder: Option<AtlasPlayer>,
    pub found_at: DateTime<Utc>,
    pub name: Option<String>,
}

impl From<&Row> for AtlasFind {
    fn from(row: &Row) -> Self {
        Self {
            at: AtlasSpot {
                x: row.get("x"),
                y: row.get("y"),
            },
            slot: row.get("slot"),
            finder: player(row),
            found_at: row.get("found_at"),
            name: row.get("name"),
        }
    }
}

/// A site found with somebody at the helm, or by an expedition.
#[derive(Clone, Copy, Debug)]
pub struct AtlasFindParams {
    pub world_id: Uuid,
    pub finder_id: Uuid,
    pub at: AtlasSpot,
    pub slot: i16,
    pub found_at: DateTime<Utc>,
}

const FIND_COLUMNS: &str =
    "f.x, f.y, f.slot, f.finder_id AS user_id, f.found_at, f.name, u.username
     FROM atlas_finds f LEFT JOIN users u ON u.id = f.finder_id";

impl AtlasFind {
    /// Claim a site for a captain. False when it has a finder.
    pub async fn claim_in_tx(tx: &Transaction<'_>, params: AtlasFindParams) -> Result<bool> {
        let claimed = tx
            .execute(
                "INSERT INTO atlas_finds (world_id, finder_id, x, y, slot, found_at)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (world_id, x, y, slot) DO NOTHING",
                &[
                    &params.world_id,
                    &params.finder_id,
                    &params.at.x,
                    &params.at.y,
                    &params.slot,
                    &params.found_at,
                ],
            )
            .await?;
        Ok(claimed == 1)
    }

    /// Every find of a world, a sector's main site before its hidden ones.
    pub async fn list(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                &format!("SELECT {FIND_COLUMNS} WHERE f.world_id = $1 ORDER BY f.x, f.y, f.slot"),
                &[&world_id],
            )
            .await?;
        Ok(rows.iter().map(Self::from).collect())
    }

    pub async fn find_at(
        client: &impl GenericClient,
        world_id: Uuid,
        at: AtlasSpot,
        slot: i16,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                &format!(
                    "SELECT {FIND_COLUMNS}
                     WHERE f.world_id = $1 AND f.x = $2 AND f.y = $3 AND f.slot = $4"
                ),
                &[&world_id, &at.x, &at.y, &slot],
            )
            .await?;
        Ok(row.as_ref().map(Self::from))
    }

    /// Name a find, once and only by its finder. False when nothing was
    /// named: no such find, somebody else's, or it has a name.
    pub async fn name_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
        at: AtlasSpot,
        slot: i16,
        name: &str,
    ) -> Result<bool> {
        let named = client
            .execute(
                "UPDATE atlas_finds SET name = $6
                 WHERE world_id = $1 AND finder_id = $2 AND x = $3 AND y = $4 AND slot = $5
                   AND name IS NULL",
                &[&world_id, &user_id, &at.x, &at.y, &slot, &name],
            )
            .await?;
        Ok(named == 1)
    }
}

/// How far a standing outpost is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasOutpostLevel {
    Post,
    Yard,
    Beacon,
}

impl AtlasOutpostLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Post => "post",
            Self::Yard => "yard",
            Self::Beacon => "beacon",
        }
    }

    /// A level the database wrote. A value outside the CHECK constraint is
    /// impossible, so this crashes rather than inventing one.
    pub fn from_db(value: &str) -> Self {
        match value {
            "post" => Self::Post,
            "yard" => Self::Yard,
            "beacon" => Self::Beacon,
            other => panic!("unknown atlas outpost level in the database: {other}"),
        }
    }
}

crate::text_column_enum!(AtlasOutpostLevel);

/// An outpost: standing, being built, or lost to a siege.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasOutpost {
    pub id: Uuid,
    pub at: AtlasSpot,
    /// Towards standing up.
    pub paid: i32,
    pub stood_at: Option<DateTime<Utc>>,
    pub level: AtlasOutpostLevel,
    pub toward_next: i32,
    pub fell_at: Option<DateTime<Utc>>,
}

impl From<Row> for AtlasOutpost {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            at: AtlasSpot {
                x: row.get("x"),
                y: row.get("y"),
            },
            paid: row.get("paid"),
            stood_at: row.get("stood_at"),
            level: row.get("level"),
            toward_next: row.get("toward_next"),
            fell_at: row.get("fell_at"),
        }
    }
}

impl AtlasOutpost {
    /// Write everything about an outpost that changes.
    pub async fn store_in_tx(tx: &Transaction<'_>, outpost: &Self) -> Result<()> {
        tx.execute(
            "UPDATE atlas_outposts
             SET paid = $2, stood_at = $3, level = $4, toward_next = $5, fell_at = $6
             WHERE id = $1",
            &[
                &outpost.id,
                &outpost.paid,
                &outpost.stood_at,
                &outpost.level,
                &outpost.toward_next,
                &outpost.fell_at,
            ],
        )
        .await?;
        Ok(())
    }

    /// Every outpost of a world, the oldest first.
    pub async fn list(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT * FROM atlas_outposts WHERE world_id = $1 ORDER BY id",
                &[&world_id],
            )
            .await?;
        Ok(rows.into_iter().map(Self::from).collect())
    }

    /// Lay out an outpost with nothing in it yet; the first gift follows in
    /// the same transaction.
    pub async fn start_in_tx(tx: &Transaction<'_>, world_id: Uuid, at: AtlasSpot) -> Result<Self> {
        let row = tx
            .query_one(
                "INSERT INTO atlas_outposts (world_id, x, y, paid) VALUES ($1, $2, $3, 0)
                 RETURNING *",
                &[&world_id, &at.x, &at.y],
            )
            .await?;
        Ok(Self::from(row))
    }
}

/// What one player has given to one outpost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasGift {
    pub outpost_id: Uuid,
    pub giver: AtlasPlayer,
    pub salvage: i32,
}

impl AtlasGift {
    /// Put a player's name on an outpost's plate, or more beside it.
    pub async fn add_in_tx(
        tx: &Transaction<'_>,
        outpost_id: Uuid,
        user_id: Uuid,
        salvage: i32,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO atlas_gifts (outpost_id, user_id, salvage) VALUES ($1, $2, $3)
             ON CONFLICT (outpost_id, user_id)
             DO UPDATE SET salvage = atlas_gifts.salvage + EXCLUDED.salvage",
            &[&outpost_id, &user_id, &salvage],
        )
        .await?;
        Ok(())
    }

    /// Every gift in a world, the largest first.
    pub async fn list(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT g.outpost_id, g.user_id, g.salvage, u.username
                 FROM atlas_gifts g
                 JOIN atlas_outposts o ON o.id = g.outpost_id
                 JOIN users u ON u.id = g.user_id
                 WHERE o.world_id = $1
                 ORDER BY g.salvage DESC, g.id",
                &[&world_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                outpost_id: row.get("outpost_id"),
                giver: AtlasPlayer {
                    user_id: row.get("user_id"),
                    username: row.get("username"),
                },
                salvage: row.get("salvage"),
            })
            .collect())
    }
}

/// What the house knows of one sector. No row is a dark one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasSector {
    pub at: AtlasSpot,
    pub survey: AtlasSurvey,
    pub lock_opened: bool,
}

/// How a sector stands. `falls` is how often the dark took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasSurvey {
    Scouted,
    Lit {
        falls: i16,
    },
    /// Lit, with the dark on it.
    Dim {
        falls: i16,
    },
    /// The dark has it.
    Taken {
        falls: i16,
    },
}

impl From<&Row> for AtlasSurvey {
    fn from(row: &Row) -> Self {
        let lit_at: Option<DateTime<Utc>> = row.get("lit_at");
        let dark: Option<&str> = row.get("dark");
        let falls = row.get("falls");
        match (lit_at, dark) {
            // And nothing beside it: `atlas_sectors_dark_comes_for_light`.
            (None, _) => Self::Scouted,
            (Some(_), None) => Self::Lit { falls },
            (Some(_), Some("dim")) => Self::Dim { falls },
            (Some(_), Some("taken")) => Self::Taken { falls },
            (Some(_), Some(other)) => panic!("unknown dark on an atlas sector: {other}"),
        }
    }
}

impl AtlasSector {
    pub async fn list(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT x, y, lit_at, dark, falls, lock_opened_at IS NOT NULL AS lock_opened
                 FROM atlas_sectors WHERE world_id = $1 ORDER BY y, x",
                &[&world_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                at: AtlasSpot {
                    x: row.get("x"),
                    y: row.get("y"),
                },
                survey: AtlasSurvey::from(&row),
                lock_opened: row.get("lock_opened"),
            })
            .collect())
    }

    /// What is there is known. A sector that was already is left alone.
    pub async fn scout_in_tx(tx: &Transaction<'_>, world_id: Uuid, at: AtlasSpot) -> Result<()> {
        tx.execute(
            "INSERT INTO atlas_sectors (world_id, x, y) VALUES ($1, $2, $3)
             ON CONFLICT (world_id, x, y) DO NOTHING",
            &[&world_id, &at.x, &at.y],
        )
        .await?;
        Ok(())
    }

    /// Light a sector nobody has lit. False when somebody had, although the
    /// dark may have it since ([`Self::take_back_in_tx`]).
    pub async fn light_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        at: AtlasSpot,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let lit = tx
            .execute(
                "INSERT INTO atlas_sectors (world_id, x, y, lit_at) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (world_id, x, y) DO UPDATE SET lit_at = EXCLUDED.lit_at
                 WHERE atlas_sectors.lit_at IS NULL",
                &[&world_id, &at.x, &at.y, &now],
            )
            .await?;
        Ok(lit == 1)
    }

    /// The dark is on these, which are lit: with a row or not, for a find
    /// lights a sector too. On how many it was not before.
    pub async fn dim_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        sectors: &[AtlasSpot],
        now: DateTime<Utc>,
    ) -> Result<u64> {
        let (xs, ys) = columns(sectors);
        let dimmed = tx
            .execute(
                "INSERT INTO atlas_sectors (world_id, x, y, lit_at, dark)
                 SELECT $1::UUID, x, y, $4::TIMESTAMPTZ, 'dim'
                 FROM UNNEST($2::SMALLINT[], $3::SMALLINT[]) AS s (x, y)
                 ON CONFLICT (world_id, x, y)
                 DO UPDATE SET lit_at = COALESCE(atlas_sectors.lit_at, EXCLUDED.lit_at),
                               dark = 'dim'
                 WHERE atlas_sectors.dark IS NULL",
                &[&world_id, &xs, &ys, &now],
            )
            .await?;
        Ok(dimmed)
    }

    /// The dark takes these, which are lit, as in [`Self::dim_in_tx`]. How
    /// many it did not have before.
    pub async fn take_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        sectors: &[AtlasSpot],
        now: DateTime<Utc>,
    ) -> Result<u64> {
        let (xs, ys) = columns(sectors);
        let taken = tx
            .execute(
                "INSERT INTO atlas_sectors (world_id, x, y, lit_at, dark, falls)
                 SELECT $1::UUID, x, y, $4::TIMESTAMPTZ, 'taken', 1
                 FROM UNNEST($2::SMALLINT[], $3::SMALLINT[]) AS s (x, y)
                 ON CONFLICT (world_id, x, y)
                 DO UPDATE SET lit_at = COALESCE(atlas_sectors.lit_at, EXCLUDED.lit_at),
                               dark = 'taken',
                               falls = atlas_sectors.falls + 1
                 WHERE atlas_sectors.dark IS DISTINCT FROM 'taken'",
                &[&world_id, &xs, &ys, &now],
            )
            .await?;
        Ok(taken)
    }

    /// Hold a dim sector. False when it is not dim: somebody was first.
    pub async fn hold_in_tx(tx: &Transaction<'_>, world_id: Uuid, at: AtlasSpot) -> Result<bool> {
        let held = tx
            .execute(
                "UPDATE atlas_sectors SET dark = NULL
                 WHERE world_id = $1 AND x = $2 AND y = $3 AND dark = 'dim'",
                &[&world_id, &at.x, &at.y],
            )
            .await?;
        Ok(held == 1)
    }

    /// Take a sector back. False when the dark has not got it: somebody was
    /// first.
    pub async fn take_back_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        at: AtlasSpot,
    ) -> Result<bool> {
        let taken_back = tx
            .execute(
                "UPDATE atlas_sectors SET dark = NULL
                 WHERE world_id = $1 AND x = $2 AND y = $3 AND dark = 'taken'",
                &[&world_id, &at.x, &at.y],
            )
            .await?;
        Ok(taken_back == 1)
    }

    /// Open the lock on a sector, once. False when somebody had.
    pub async fn open_lock_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        at: AtlasSpot,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let opened = tx
            .execute(
                "INSERT INTO atlas_sectors (world_id, x, y, lit_at, lock_opened_at)
                 VALUES ($1, $2, $3, $4, $4)
                 ON CONFLICT (world_id, x, y)
                 DO UPDATE SET lit_at = COALESCE(atlas_sectors.lit_at, EXCLUDED.lit_at),
                               lock_opened_at = EXCLUDED.lock_opened_at
                 WHERE atlas_sectors.lock_opened_at IS NULL",
                &[&world_id, &at.x, &at.y, &now],
            )
            .await?;
        Ok(opened == 1)
    }
}

/// The columns and the rows of `sectors`, for `UNNEST`.
fn columns(sectors: &[AtlasSpot]) -> (Vec<i16>, Vec<i16>) {
    sectors.iter().map(|at| (at.x, at.y)).unzip()
}

/// Where a captain's ship is, as a query asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasAway {
    Docked,
    Voyage,
    Expedition,
    Homeward,
    Adrift,
}

impl AtlasAway {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Docked => "docked",
            Self::Voyage => "voyage",
            Self::Expedition => "expedition",
            Self::Homeward => "homeward",
            Self::Adrift => "adrift",
        }
    }
}

/// The columns of a captain that say where the ship is, written whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasPlace {
    Docked {
        at: AtlasSpot,
    },
    Voyage {
        from: AtlasSpot,
        at: AtlasSpot,
        left_at: DateTime<Utc>,
    },
    Expedition {
        from: AtlasSpot,
        target: AtlasSpot,
        left_at: DateTime<Utc>,
        lands_at: DateTime<Utc>,
    },
    Homeward {
        from: AtlasSpot,
        to: AtlasSpot,
        left_at: DateTime<Utc>,
        lands_at: DateTime<Utc>,
    },
    Adrift {
        from: AtlasSpot,
        at: AtlasSpot,
        since: DateTime<Utc>,
        tow_at: DateTime<Utc>,
    },
}

/// [`AtlasPlace`] a column each.
struct PlaceColumns {
    away: AtlasAway,
    at: AtlasSpot,
    from: Option<AtlasSpot>,
    left_at: Option<DateTime<Utc>>,
    due_at: Option<DateTime<Utc>>,
}

impl AtlasPlace {
    fn columns(self) -> PlaceColumns {
        match self {
            AtlasPlace::Docked { at } => PlaceColumns {
                away: AtlasAway::Docked,
                at,
                from: None,
                left_at: None,
                due_at: None,
            },
            AtlasPlace::Voyage { from, at, left_at } => PlaceColumns {
                away: AtlasAway::Voyage,
                at,
                from: Some(from),
                left_at: Some(left_at),
                due_at: None,
            },
            AtlasPlace::Expedition {
                from,
                target,
                left_at,
                lands_at,
            } => PlaceColumns {
                away: AtlasAway::Expedition,
                at: target,
                from: Some(from),
                left_at: Some(left_at),
                due_at: Some(lands_at),
            },
            AtlasPlace::Homeward {
                from,
                to,
                left_at,
                lands_at,
            } => PlaceColumns {
                away: AtlasAway::Homeward,
                at: to,
                from: Some(from),
                left_at: Some(left_at),
                due_at: Some(lands_at),
            },
            AtlasPlace::Adrift {
                from,
                at,
                since,
                tow_at,
            } => PlaceColumns {
                away: AtlasAway::Adrift,
                at,
                from: Some(from),
                left_at: Some(since),
                due_at: Some(tow_at),
            },
        }
    }
}

impl From<&Row> for AtlasPlace {
    /// The CHECK constraints of `atlas_captains` say which columns a place
    /// has, so one that is missing is impossible and crashes.
    fn from(row: &Row) -> Self {
        let at = AtlasSpot {
            x: row.get("x"),
            y: row.get("y"),
        };
        let from = || AtlasSpot {
            x: row.get("from_x"),
            y: row.get("from_y"),
        };
        match row.get("away") {
            "docked" => AtlasPlace::Docked { at },
            "voyage" => AtlasPlace::Voyage {
                from: from(),
                at,
                left_at: row.get("left_at"),
            },
            "expedition" => AtlasPlace::Expedition {
                from: from(),
                target: at,
                left_at: row.get("left_at"),
                lands_at: row.get("due_at"),
            },
            "homeward" => AtlasPlace::Homeward {
                from: from(),
                to: at,
                left_at: row.get("left_at"),
                lands_at: row.get("due_at"),
            },
            "adrift" => AtlasPlace::Adrift {
                from: from(),
                at,
                since: row.get("left_at"),
                tow_at: row.get("due_at"),
            },
            other => panic!("unknown atlas whereabouts in the database: {other}"),
        }
    }
}

/// The session at a helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasLease {
    pub id: Uuid,
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
}

/// A captain in one world.
#[derive(Clone, Debug, PartialEq)]
pub struct AtlasCaptain {
    pub user_id: Uuid,
    pub bank: i32,
    /// Everything but the bank.
    pub state: Value,
    pub lease: Option<AtlasLease>,
}

impl From<&Row> for AtlasCaptain {
    fn from(row: &Row) -> Self {
        Self {
            user_id: row.get("user_id"),
            bank: row.get("bank"),
            state: row.get("state"),
            // Together or not at all: `atlas_captains_lease_is_whole`.
            lease: row.get::<_, Option<Uuid>>("lease_id").map(|id| AtlasLease {
                id,
                since: row.get("lease_since"),
                until: row.get("lease_until"),
            }),
        }
    }
}

/// Everything there is to write of a captain but the lease.
#[derive(Clone, Debug)]
pub struct AtlasCaptainParams {
    pub world_id: Uuid,
    pub user_id: Uuid,
    pub bank: i32,
    pub state: Value,
    pub place: AtlasPlace,
}

/// A ship that is out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasOut {
    pub user_id: Uuid,
    pub place: AtlasPlace,
}

/// A write under a lease: the session's number for it, counted up from one
/// as it sends them, and how long the helm is theirs after it.
#[derive(Clone, Copy, Debug)]
pub struct AtlasLeaseWrite {
    pub world_id: Uuid,
    pub user_id: Uuid,
    pub lease_id: Uuid,
    pub seq: i64,
    pub until: DateTime<Utc>,
}

/// The write a session leaves the helm with, by the same number.
#[derive(Clone, Copy, Debug)]
pub struct AtlasLastWrite {
    pub world_id: Uuid,
    pub user_id: Uuid,
    pub lease_id: Uuid,
    pub seq: i64,
}

/// The helm being taken.
#[derive(Clone, Copy, Debug)]
pub struct AtlasLeaseClaim {
    pub world_id: Uuid,
    pub user_id: Uuid,
    pub lease_id: Uuid,
    /// Take it from whoever has it, their time run out or not.
    pub by_force: bool,
    pub now: DateTime<Utc>,
    pub until: DateTime<Utc>,
}

/// A helm that was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasLeaseTaken {
    /// The session that had it, gone or not.
    pub from: Option<Uuid>,
}

impl AtlasCaptain {
    /// `None` for a player who has not opened this world yet.
    pub async fn find_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT * FROM atlas_captains WHERE world_id = $1 AND user_id = $2",
                &[&world_id, &user_id],
            )
            .await?;
        Ok(row.as_ref().map(Self::from))
    }

    /// These players' captains, held until the transaction ends, always in
    /// the same order. One with no captain is left out.
    pub async fn lock_by_users(
        tx: &Transaction<'_>,
        world_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<Vec<Self>> {
        let rows = tx
            .query(
                "SELECT * FROM atlas_captains WHERE world_id = $1 AND user_id = ANY($2)
                 ORDER BY user_id FOR UPDATE",
                &[&world_id, &user_ids],
            )
            .await?;
        Ok(rows.iter().map(Self::from).collect())
    }

    /// The player's captain in the last world they played before this one.
    pub async fn find_previous_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT c.* FROM atlas_captains c
                 JOIN atlas_worlds w ON w.id = c.world_id
                 WHERE c.user_id = $2 AND c.world_id <> $1
                 ORDER BY w.opened_at DESC, w.id DESC LIMIT 1",
                &[&world_id, &user_id],
            )
            .await?;
        Ok(row.as_ref().map(Self::from))
    }

    /// Write a player's captain, new in this world. One they already have
    /// is left alone.
    pub async fn create_in_tx(tx: &Transaction<'_>, params: &AtlasCaptainParams) -> Result<()> {
        let place = params.place.columns();
        tx.execute(
            "INSERT INTO atlas_captains
                 (world_id, user_id, bank, state, away, x, y, from_x, from_y, left_at, due_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (world_id, user_id) DO NOTHING",
            &[
                &params.world_id,
                &params.user_id,
                &params.bank,
                &params.state,
                &place.away.as_str(),
                &place.at.x,
                &place.at.y,
                &place.from.map(|from| from.x),
                &place.from.map(|from| from.y),
                &place.left_at,
                &place.due_at,
            ],
        )
        .await?;
        Ok(())
    }

    /// Write a captain back. The caller holds [`Self::lock_by_users`].
    pub async fn store_in_tx(tx: &Transaction<'_>, params: &AtlasCaptainParams) -> Result<()> {
        let place = params.place.columns();
        tx.execute(
            "UPDATE atlas_captains
             SET bank = $3, state = $4, away = $5, x = $6, y = $7, from_x = $8, from_y = $9,
                 left_at = $10, due_at = $11
             WHERE world_id = $1 AND user_id = $2",
            &[
                &params.world_id,
                &params.user_id,
                &params.bank,
                &params.state,
                &place.away.as_str(),
                &place.at.x,
                &place.at.y,
                &place.from.map(|from| from.x),
                &place.from.map(|from| from.y),
                &place.left_at,
                &place.due_at,
            ],
        )
        .await?;
        Ok(())
    }

    /// They played just now: gave the ship an order, passed fuel on, ended a
    /// fight or gave salvage to an outpost.
    pub async fn note_flown_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<()> {
        tx.execute(
            "UPDATE atlas_captains SET flown_at = $3 WHERE world_id = $1 AND user_id = $2",
            &[&world_id, &user_id, &now],
        )
        .await?;
        Ok(())
    }

    /// How many captains have played since `since`, in whichever world.
    pub async fn count_flown_since(
        client: &impl GenericClient,
        since: DateTime<Utc>,
    ) -> Result<i64> {
        let row = client
            .query_one(
                "SELECT count(DISTINCT user_id) AS flown FROM atlas_captains WHERE flown_at >= $1",
                &[&since],
            )
            .await?;
        Ok(row.get("flown"))
    }

    /// How many captains of this world last played in it within `window`.
    pub async fn count_flown_in_world(
        client: &impl GenericClient,
        world_id: Uuid,
        window: Range<DateTime<Utc>>,
    ) -> Result<i64> {
        let row = client
            .query_one(
                "SELECT count(*) AS flown FROM atlas_captains
                 WHERE world_id = $1 AND flown_at >= $2 AND flown_at < $3",
                &[&world_id, &window.start, &window.end],
            )
            .await?;
        Ok(row.get("flown"))
    }

    /// The ships the clock brings in by now, in the order it does.
    pub async fn list_due(
        client: &impl GenericClient,
        world_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Vec<Uuid>> {
        let rows = client
            .query(
                "SELECT user_id FROM atlas_captains
                 WHERE world_id = $1 AND due_at <= $2 ORDER BY due_at, id",
                &[&world_id, &now],
            )
            .await?;
        Ok(rows.into_iter().map(|row| row.get("user_id")).collect())
    }

    /// Whose ships are at a base, docked or out by hand.
    pub async fn list_ships_at(
        client: &impl GenericClient,
        world_id: Uuid,
        at: AtlasSpot,
    ) -> Result<Vec<Uuid>> {
        let rows = client
            .query(
                "SELECT user_id FROM atlas_captains
                 WHERE world_id = $1 AND away IN ('docked', 'voyage') AND x = $2 AND y = $3
                 ORDER BY user_id",
                &[&world_id, &at.x, &at.y],
            )
            .await?;
        Ok(rows.into_iter().map(|row| row.get("user_id")).collect())
    }

    /// Every ship that is out, the longest first.
    pub async fn list_out(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<AtlasOut>> {
        let rows = client
            .query(
                "SELECT user_id, away, x, y, from_x, from_y, left_at, due_at
                 FROM atlas_captains
                 WHERE world_id = $1 AND away <> 'docked' ORDER BY left_at, id",
                &[&world_id],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|row| AtlasOut {
                user_id: row.get("user_id"),
                place: AtlasPlace::from(row),
            })
            .collect())
    }

    /// Take the helm. `None`, and nothing changed, when another session has
    /// it and its time has not run out.
    pub async fn take_lease(
        client: &impl GenericClient,
        claim: AtlasLeaseClaim,
    ) -> Result<Option<AtlasLeaseTaken>> {
        let row = client
            .query_opt(
                "UPDATE atlas_captains
                 SET lease_id = $3, lease_since = $5, lease_until = $6,
                     lease_seq = 0, order_seq = 0
                 WHERE world_id = $1 AND user_id = $2
                   AND ($4 OR lease_id IS NULL OR lease_until <= $5)
                 RETURNING OLD.lease_id AS lease_from",
                &[
                    &claim.world_id,
                    &claim.user_id,
                    &claim.lease_id,
                    &claim.by_force,
                    &claim.now,
                    &claim.until,
                ],
            )
            .await?;
        Ok(row.map(|row| AtlasLeaseTaken {
            from: row.get("lease_from"),
        }))
    }

    /// Keep the helm a while longer. False when it is somebody else's now.
    pub async fn keep_lease(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
        lease_id: Uuid,
        until: DateTime<Utc>,
    ) -> Result<bool> {
        let kept = client
            .execute(
                "UPDATE atlas_captains SET lease_until = GREATEST(lease_until, $4)
                 WHERE world_id = $1 AND user_id = $2 AND lease_id = $3",
                &[&world_id, &user_id, &lease_id, &until],
            )
            .await?;
        Ok(kept == 1)
    }

    /// Leave the helm. Nothing when it is somebody else's.
    pub async fn leave_lease(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
        lease_id: Uuid,
    ) -> Result<()> {
        client
            .execute(
                "UPDATE atlas_captains
                 SET lease_id = NULL, lease_since = NULL, lease_until = NULL
                 WHERE world_id = $1 AND user_id = $2 AND lease_id = $3",
                &[&world_id, &user_id, &lease_id],
            )
            .await?;
        Ok(())
    }

    /// Leave the helm with a last `value` at `path` of the captain's state,
    /// in one write. The value is left out as [`Self::checkpoint`] leaves it
    /// out; the helm is free either way.
    pub async fn leave_lease_with(
        client: &impl GenericClient,
        write: AtlasLastWrite,
        path: &[&str],
        value: &Value,
    ) -> Result<()> {
        client
            .execute(
                "UPDATE atlas_captains
                 SET state = CASE
                         WHEN lease_seq < $4 AND state #> $5 IS NOT NULL
                         THEN jsonb_set(state, $5, $6, false)
                         ELSE state
                     END,
                     lease_id = NULL, lease_since = NULL, lease_until = NULL
                 WHERE world_id = $1 AND user_id = $2 AND lease_id = $3",
                &[
                    &write.world_id,
                    &write.user_id,
                    &write.lease_id,
                    &write.seq,
                    &path,
                    &value,
                ],
            )
            .await?;
        Ok(())
    }

    /// Hold the captain for a command from the session at the helm, and
    /// keep the helm. The number of the last command before it; `None` when
    /// the helm is somebody else's.
    pub async fn write_under_lease_in_tx(
        tx: &Transaction<'_>,
        write: AtlasLeaseWrite,
    ) -> Result<Option<i64>> {
        let row = tx
            .query_opt(
                "UPDATE atlas_captains
                 SET lease_until = GREATEST(lease_until, $4),
                     lease_seq = GREATEST(lease_seq, $5),
                     order_seq = GREATEST(order_seq, $5)
                 WHERE world_id = $1 AND user_id = $2 AND lease_id = $3
                 RETURNING OLD.order_seq AS seq_before",
                &[
                    &write.world_id,
                    &write.user_id,
                    &write.lease_id,
                    &write.until,
                    &write.seq,
                ],
            )
            .await?;
        Ok(row.map(|row| row.get("seq_before")))
    }

    /// Put `value` at `path` of the captain's state and keep the helm.
    /// False, and nothing changed, when the helm is somebody else's, a
    /// later write came first, or there is nothing at `path` to replace.
    pub async fn checkpoint(
        client: &impl GenericClient,
        write: AtlasLeaseWrite,
        path: &[&str],
        value: &Value,
    ) -> Result<bool> {
        let stored = client
            .execute(
                "UPDATE atlas_captains
                 SET state = jsonb_set(state, $6, $7, false),
                     lease_until = GREATEST(lease_until, $4), lease_seq = $5
                 WHERE world_id = $1 AND user_id = $2 AND lease_id = $3
                   AND lease_seq < $5 AND state #> $6 IS NOT NULL",
                &[
                    &write.world_id,
                    &write.user_id,
                    &write.lease_id,
                    &write.until,
                    &write.seq,
                    &path,
                    &value,
                ],
            )
            .await?;
        Ok(stored == 1)
    }
}

/// What an expedition came home with.
#[derive(Clone, Debug)]
pub struct AtlasReportParams {
    /// The expedition's.
    pub id: Uuid,
    pub world_id: Uuid,
    pub user_id: Uuid,
    pub report: Value,
    pub landed_at: DateTime<Utc>,
}

/// A report its captain has not read.
#[derive(Clone, Debug)]
pub struct AtlasUnreadReport {
    /// The expedition's.
    pub id: Uuid,
    pub report: Value,
}

/// The reports of `atlas_reports`, each the JSON of one.
pub struct AtlasReport;

impl AtlasReport {
    /// Keep a report until it is read. False when that expedition has
    /// landed before.
    pub async fn write_in_tx(tx: &Transaction<'_>, params: &AtlasReportParams) -> Result<bool> {
        let written = tx
            .execute(
                "INSERT INTO atlas_reports (id, world_id, user_id, report, landed_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (id) DO NOTHING",
                &[
                    &params.id,
                    &params.world_id,
                    &params.user_id,
                    &params.report,
                    &params.landed_at,
                ],
            )
            .await?;
        Ok(written == 1)
    }

    /// The player's reports they have not read, the oldest first.
    pub async fn list_unread_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<AtlasUnreadReport>> {
        let rows = client
            .query(
                "SELECT id, report FROM atlas_reports
                 WHERE world_id = $1 AND user_id = $2 AND read_at IS NULL
                 ORDER BY landed_at, id",
                &[&world_id, &user_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| AtlasUnreadReport {
                id: row.get("id"),
                report: row.get("report"),
            })
            .collect())
    }

    /// Mark the player's own report as read, once. `None` when it is not
    /// theirs or was read before.
    pub async fn read_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Value>> {
        let row = client
            .query_opt(
                "UPDATE atlas_reports SET read_at = $4
                 WHERE id = $3 AND world_id = $1 AND user_id = $2 AND read_at IS NULL
                 RETURNING report",
                &[&world_id, &user_id, &id, &now],
            )
            .await?;
        Ok(row.map(|row| row.get("report")))
    }
}

/// The cargo of a lost ship, still lying there.
#[derive(Clone, Debug, PartialEq)]
pub struct AtlasWreck {
    pub id: Uuid,
    pub owner_id: Option<Uuid>,
    pub at: AtlasSpot,
    pub cargo: Value,
    pub fell_at: DateTime<Utc>,
}

/// A ship lost with something in its hold.
#[derive(Clone, Debug)]
pub struct AtlasWreckParams {
    pub world_id: Uuid,
    pub owner_id: Uuid,
    pub at: AtlasSpot,
    pub cargo: Value,
    pub fell_at: DateTime<Utc>,
}

impl AtlasWreck {
    pub async fn create_in_tx(tx: &Transaction<'_>, params: &AtlasWreckParams) -> Result<()> {
        tx.execute(
            "INSERT INTO atlas_wrecks (world_id, owner_id, x, y, cargo, fell_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
            &[
                &params.world_id,
                &params.owner_id,
                &params.at.x,
                &params.at.y,
                &params.cargo,
                &params.fell_at,
            ],
        )
        .await?;
        Ok(())
    }

    /// Every wreck nobody has been to, the oldest first.
    pub async fn list_lying(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT id, owner_id, x, y, cargo, fell_at FROM atlas_wrecks
                 WHERE world_id = $1 AND recovered_at IS NULL ORDER BY fell_at, id",
                &[&world_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                id: row.get("id"),
                owner_id: row.get("owner_id"),
                at: AtlasSpot {
                    x: row.get("x"),
                    y: row.get("y"),
                },
                cargo: row.get("cargo"),
                fell_at: row.get("fell_at"),
            })
            .collect())
    }

    /// Claim a wreck for whoever got there. False when somebody had.
    pub async fn recover_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        wreck_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let recovered = tx
            .execute(
                "UPDATE atlas_wrecks SET recovered_at = $4, recovered_by = $3
                 WHERE id = $2 AND world_id = $1 AND recovered_at IS NULL",
                &[&world_id, &wreck_id, &user_id, &now],
            )
            .await?;
        Ok(recovered == 1)
    }
}

/// A siege that goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct AtlasSiege {
    pub id: Uuid,
    pub at: AtlasSpot,
    pub foe: Value,
    /// How many wins it takes from captains there are: one that is gone has
    /// left theirs behind.
    pub needs: i16,
    /// Who has won against it, the first first.
    pub won_by: Vec<Uuid>,
    pub opened_at: DateTime<Utc>,
    pub closes_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct AtlasSiegeParams {
    pub id: Uuid,
    pub world_id: Uuid,
    pub at: AtlasSpot,
    pub foe: Value,
    pub needs: i16,
    pub opened_at: DateTime<Utc>,
    pub closes_at: DateTime<Utc>,
}

/// Somebody who won against a siege that was held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasDefender {
    pub at: AtlasSpot,
    pub user_id: Uuid,
}

impl AtlasSiege {
    /// Open a siege. False when one is going on
    /// (`atlas_sieges_one_at_a_time` is what says so), or when one opened
    /// after `quiet_since` and is over again already.
    pub async fn open_in_tx(
        tx: &Transaction<'_>,
        params: &AtlasSiegeParams,
        quiet_since: DateTime<Utc>,
    ) -> Result<bool> {
        let opened = tx
            .execute(
                "INSERT INTO atlas_sieges (id, world_id, x, y, foe, needs, opened_at, closes_at)
                 SELECT $1, $2, $3, $4, $5, $6, $7, $8
                 WHERE NOT EXISTS (
                     SELECT 1 FROM atlas_sieges WHERE world_id = $2 AND opened_at > $9
                 )
                 ON CONFLICT (world_id) WHERE ended_at IS NULL DO NOTHING",
                &[
                    &params.id,
                    &params.world_id,
                    &params.at.x,
                    &params.at.y,
                    &params.foe,
                    &params.needs,
                    &params.opened_at,
                    &params.closes_at,
                    &quiet_since,
                ],
            )
            .await?;
        Ok(opened == 1)
    }

    pub async fn list_open(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT s.id, s.x, s.y, s.foe, s.opened_at, s.closes_at,
                        (s.needs - (SELECT count(*) FROM atlas_siege_wins w
                                    WHERE w.siege_id = s.id AND w.user_id IS NULL)
                        )::SMALLINT AS needs,
                        ARRAY(SELECT w.user_id FROM atlas_siege_wins w
                              WHERE w.siege_id = s.id AND w.user_id IS NOT NULL
                              ORDER BY w.won_at, w.id) AS won_by
                 FROM atlas_sieges s
                 WHERE s.world_id = $1 AND s.ended_at IS NULL ORDER BY s.opened_at, s.id",
                &[&world_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| Self {
                id: row.get("id"),
                at: AtlasSpot {
                    x: row.get("x"),
                    y: row.get("y"),
                },
                foe: row.get("foe"),
                needs: row.get("needs"),
                won_by: row.get("won_by"),
                opened_at: row.get("opened_at"),
                closes_at: row.get("closes_at"),
            })
            .collect())
    }

    /// Count a captain's win against a siege that goes on. False when they
    /// have one, or it is over.
    pub async fn win_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        siege_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let counted = tx
            .execute(
                "INSERT INTO atlas_siege_wins (siege_id, user_id, won_at)
                 SELECT s.id, $3, $4 FROM atlas_sieges s
                 WHERE s.id = $2 AND s.world_id = $1 AND s.ended_at IS NULL
                 ON CONFLICT (siege_id, user_id) DO NOTHING",
                &[&world_id, &siege_id, &user_id, &now],
            )
            .await?;
        Ok(counted == 1)
    }

    /// Write how a siege ended, once. False when it had.
    pub async fn end_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        siege_id: Uuid,
        held: bool,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let ended = tx
            .execute(
                "UPDATE atlas_sieges SET ended_at = $4, held = $3
                 WHERE id = $2 AND world_id = $1 AND ended_at IS NULL",
                &[&world_id, &siege_id, &held, &now],
            )
            .await?;
        Ok(ended == 1)
    }

    /// Everybody who held an outpost against a siege, once an outpost. An
    /// account that is gone is left out.
    pub async fn list_defenders(
        client: &impl GenericClient,
        world_id: Uuid,
    ) -> Result<Vec<AtlasDefender>> {
        let rows = client
            .query(
                "SELECT s.x, s.y, w.user_id
                 FROM atlas_siege_wins w
                 JOIN atlas_sieges s ON s.id = w.siege_id
                 WHERE s.world_id = $1 AND s.held AND w.user_id IS NOT NULL
                 GROUP BY s.x, s.y, w.user_id
                 ORDER BY min(w.won_at), w.user_id",
                &[&world_id],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| AtlasDefender {
                at: AtlasSpot {
                    x: row.get("x"),
                    y: row.get("y"),
                },
                user_id: row.get("user_id"),
            })
            .collect())
    }
}

/// A line of the house's log.
#[derive(Clone, Debug, PartialEq)]
pub struct AtlasDeed {
    pub id: Uuid,
    /// `None` for the house's own, and once the account is gone.
    pub captain_id: Option<Uuid>,
    pub deed: Value,
    pub happened_at: DateTime<Utc>,
}

impl From<&Row> for AtlasDeed {
    fn from(row: &Row) -> Self {
        Self {
            id: row.get("id"),
            captain_id: row.get("captain_id"),
            deed: row.get("deed"),
            happened_at: row.get("happened_at"),
        }
    }
}

impl AtlasDeed {
    /// `captain_id` is `None` for the house's own.
    pub async fn write_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        captain_id: Option<Uuid>,
        deed: &Value,
        happened_at: DateTime<Utc>,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO atlas_deeds (world_id, captain_id, deed, happened_at)
             VALUES ($1, $2, $3, $4)",
            &[&world_id, &captain_id, &deed, &happened_at],
        )
        .await?;
        Ok(())
    }

    /// The last `limit` lines, the newest first.
    pub async fn list_last(
        client: &impl GenericClient,
        world_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT id, captain_id, deed, happened_at FROM atlas_deeds WHERE world_id = $1
                 ORDER BY happened_at DESC, id DESC LIMIT $2",
                &[&world_id, &limit],
            )
            .await?;
        Ok(rows.iter().map(Self::from).collect())
    }

    /// The whole log of a world, the oldest first.
    pub async fn list(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT id, captain_id, deed, happened_at FROM atlas_deeds WHERE world_id = $1
                 ORDER BY happened_at, id",
                &[&world_id],
            )
            .await?;
        Ok(rows.iter().map(Self::from).collect())
    }

    /// Every time somebody of a crew died, the oldest first.
    pub async fn list_crew_lost(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT id, captain_id, deed, happened_at FROM atlas_deeds
                 WHERE world_id = $1 AND deed ? 'crew_lost' ORDER BY happened_at, id",
                &[&world_id],
            )
            .await?;
        Ok(rows.iter().map(Self::from).collect())
    }

    /// Every time somebody won a sector from the dark, the oldest first.
    pub async fn list_kept(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT id, captain_id, deed, happened_at FROM atlas_deeds
                 WHERE world_id = $1 AND deed ?| ARRAY['held', 'taken_back']
                 ORDER BY happened_at, id",
                &[&world_id],
            )
            .await?;
        Ok(rows.iter().map(Self::from).collect())
    }
}
