//! The atlas: the open world, a player's ship in it, their trips, what the
//! trips found, and the outposts the house builds.
//!
//! This module owns every read and write of `atlas_worlds`, `atlas_ships`,
//! `atlas_trips`, `atlas_finds`, `atlas_outposts` and `atlas_gifts`. It
//! stores what happened and holds the rules a query can hold (one open
//! world, one trip in the air per ship, one finder per site, one name per
//! find, no ship spending salvage it has not got). What is out there, how a
//! trip ends and what things cost are the domain's
//! (`late-ssh/src/app/atlas`), which rebuilds the world from its seed.
//!
//! Every write that moves the map or a ship is made under
//! [`AtlasWorld::lock_open`], so they queue: a landing, a launch and a gift
//! never read each other half done.

use anyhow::Result;
use chrono::{DateTime, Utc};
use tokio_postgres::{GenericClient, Row, Transaction};
use uuid::Uuid;

/// Cross-process refresh channel, fired by triggers on every table the
/// shared map is read from (migration 311). Empty payload: every replica
/// re-reads the map.
pub const ATLAS_CHANGED_CHANNEL: &str = "atlas_changed";

/// How a trip ended. The sites it found are its `atlas_finds` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasTripEnd {
    /// The danger was worse than the tank; the sector stays dark.
    TurnedBack,
    /// The first ship to a dark sector, and there was a site in it.
    Found,
    /// A hidden site in a lit sector.
    Uncovered,
    /// No new site, and something in the hold.
    SalvageOnly,
    /// No new site and an empty hold.
    Nothing,
}

impl AtlasTripEnd {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TurnedBack => "turned_back",
            Self::Found => "found",
            Self::Uncovered => "uncovered",
            Self::SalvageOnly => "salvage_only",
            Self::Nothing => "nothing",
        }
    }

    /// An end the database wrote. A value outside the CHECK constraint is
    /// impossible, so this crashes rather than inventing one.
    pub fn from_db(value: &str) -> Self {
        match value {
            "turned_back" => Self::TurnedBack,
            "found" => Self::Found,
            "uncovered" => Self::Uncovered,
            "salvage_only" => Self::SalvageOnly,
            "nothing" => Self::Nothing,
            other => panic!("unknown atlas trip outcome in the database: {other}"),
        }
    }
}

crate::text_column_enum!(AtlasTripEnd);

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

    /// Open a world. The caller holds [`Self::lock_open`] and found none.
    pub async fn raise_in_tx(tx: &Transaction<'_>, seed: i64, now: DateTime<Utc>) -> Result<Self> {
        let row = tx
            .query_one(
                "INSERT INTO atlas_worlds (seed, status, opened_at)
                 VALUES ($1, 'open', $2)
                 RETURNING *",
                &[&seed, &now],
            )
            .await?;
        Ok(Self::from(row))
    }
}

/// A player's ship in one world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasShip {
    pub points: i16,
    pub salvage: i32,
}

impl From<Row> for AtlasShip {
    fn from(row: Row) -> Self {
        Self {
            points: row.get("points"),
            salvage: row.get("salvage"),
        }
    }
}

impl AtlasShip {
    /// `None` for a player who has not launched yet.
    pub async fn find_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT points, salvage FROM atlas_ships
                 WHERE world_id = $1 AND user_id = $2",
                &[&world_id, &user_id],
            )
            .await?;
        Ok(row.map(Self::from))
    }

    /// Write the player's first ship. One they already have is left alone.
    pub async fn ensure_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        user_id: Uuid,
        points: i16,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO atlas_ships (world_id, user_id, points, salvage)
             VALUES ($1, $2, $3, 0)
             ON CONFLICT (world_id, user_id) DO NOTHING",
            &[&world_id, &user_id, &points],
        )
        .await?;
        Ok(())
    }

    /// Add what a landing brought home.
    pub async fn credit_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        user_id: Uuid,
        salvage: i32,
    ) -> Result<()> {
        tx.execute(
            "UPDATE atlas_ships SET salvage = salvage + $3
             WHERE world_id = $1 AND user_id = $2",
            &[&world_id, &user_id, &salvage],
        )
        .await?;
        Ok(())
    }

    /// Take `salvage` off the ship. False, and nothing taken, when it has
    /// not got that much.
    pub async fn spend_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        user_id: Uuid,
        salvage: i32,
    ) -> Result<bool> {
        let spent = tx
            .execute(
                "UPDATE atlas_ships SET salvage = salvage - $3
                 WHERE world_id = $1 AND user_id = $2 AND salvage >= $3",
                &[&world_id, &user_id, &salvage],
            )
            .await?;
        Ok(spent == 1)
    }

    /// Make the ship `to` points for `cost`. False, and nothing changed,
    /// when it has not got the salvage or is not one point short of `to`.
    pub async fn upgrade_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        user_id: Uuid,
        to: i16,
        cost: i32,
    ) -> Result<bool> {
        let upgraded = tx
            .execute(
                "UPDATE atlas_ships SET points = $3, salvage = salvage - $4
                 WHERE world_id = $1 AND user_id = $2
                   AND points = $3 - 1::SMALLINT AND salvage >= $4",
                &[&world_id, &user_id, &to, &cost],
            )
            .await?;
        Ok(upgraded == 1)
    }
}

/// Everything a launch writes.
#[derive(Clone, Copy, Debug)]
pub struct AtlasTripParams {
    pub world_id: Uuid,
    pub user_id: Uuid,
    pub target: AtlasSpot,
    pub base: AtlasSpot,
    pub distance: i16,
    pub fuel: i16,
    pub scanner: i16,
    pub hold: i16,
    pub roll_seed: i64,
    pub launched_at: DateTime<Utc>,
    pub lands_at: DateTime<Utc>,
}

/// A trip as it was launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasTrip {
    pub id: Uuid,
    /// `None` once the account is gone; the ship still lands.
    pub user_id: Option<Uuid>,
    pub target: AtlasSpot,
    pub base: AtlasSpot,
    pub distance: i16,
    pub fuel: i16,
    pub scanner: i16,
    pub hold: i16,
    pub roll_seed: i64,
    pub launched_at: DateTime<Utc>,
    pub lands_at: DateTime<Utc>,
}

impl From<&Row> for AtlasTrip {
    fn from(row: &Row) -> Self {
        Self {
            id: row.get("id"),
            user_id: row.get("user_id"),
            target: AtlasSpot {
                x: row.get("x"),
                y: row.get("y"),
            },
            base: AtlasSpot {
                x: row.get("base_x"),
                y: row.get("base_y"),
            },
            distance: row.get("distance"),
            fuel: row.get("fuel"),
            scanner: row.get("scanner"),
            hold: row.get("hold"),
            roll_seed: row.get("roll_seed"),
            launched_at: row.get("launched_at"),
            lands_at: row.get("lands_at"),
        }
    }
}

/// A trip in the air and who is flying it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasAloft {
    pub trip: AtlasTrip,
    pub captain: Option<AtlasPlayer>,
}

impl From<&Row> for AtlasAloft {
    fn from(row: &Row) -> Self {
        Self {
            trip: AtlasTrip::from(row),
            captain: player(row),
        }
    }
}

/// A trip that settled, with the slots of the sites it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasLanded {
    pub trip: AtlasTrip,
    pub end: AtlasTripEnd,
    pub salvage: i32,
    /// In order.
    pub slots: Vec<i16>,
}

impl From<&Row> for AtlasLanded {
    fn from(row: &Row) -> Self {
        Self {
            trip: AtlasTrip::from(row),
            end: row.get("outcome"),
            salvage: row.get("salvage"),
            slots: row.get("slots"),
        }
    }
}

/// What the settled trips to one sector say of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasSurvey {
    pub at: AtlasSpot,
    /// Some ship got there; false when every one turned back.
    pub lit: bool,
}

/// The slots a trip found, for a query over `atlas_trips t`.
const TRIP_SLOTS: &str =
    "ARRAY(SELECT f.slot FROM atlas_finds f WHERE f.trip_id = t.id ORDER BY f.slot) AS slots";

impl AtlasTrip {
    /// Send a ship. `None`, and nothing written, when that player already
    /// has one in the air: `atlas_trips_one_in_the_air` is what says so.
    pub async fn launch_in_tx(
        tx: &Transaction<'_>,
        params: AtlasTripParams,
    ) -> Result<Option<Self>> {
        let row = tx
            .query_opt(
                "INSERT INTO atlas_trips
                     (world_id, user_id, x, y, base_x, base_y, distance, fuel, scanner,
                      hold, roll_seed, launched_at, lands_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
                 ON CONFLICT (world_id, user_id) WHERE settled_at IS NULL DO NOTHING
                 RETURNING *",
                &[
                    &params.world_id,
                    &params.user_id,
                    &params.target.x,
                    &params.target.y,
                    &params.base.x,
                    &params.base.y,
                    &params.distance,
                    &params.fuel,
                    &params.scanner,
                    &params.hold,
                    &params.roll_seed,
                    &params.launched_at,
                    &params.lands_at,
                ],
            )
            .await?;
        Ok(row.as_ref().map(Self::from))
    }

    /// The trips whose landing time has come and that have not settled, in
    /// the order they landed.
    pub async fn list_due(
        client: &impl GenericClient,
        world_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Vec<AtlasAloft>> {
        let rows = client
            .query(
                "SELECT t.*, u.username FROM atlas_trips t
                 LEFT JOIN users u ON u.id = t.user_id
                 WHERE t.world_id = $1 AND t.settled_at IS NULL AND t.lands_at <= $2
                 ORDER BY t.lands_at, t.id",
                &[&world_id, &now],
            )
            .await?;
        Ok(rows.iter().map(AtlasAloft::from).collect())
    }

    /// Write how a trip ended. False when it had already settled.
    pub async fn settle_in_tx(
        tx: &Transaction<'_>,
        trip_id: Uuid,
        end: AtlasTripEnd,
        salvage: i32,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let settled = tx
            .execute(
                "UPDATE atlas_trips SET settled_at = $2, outcome = $3, salvage = $4
                 WHERE id = $1 AND settled_at IS NULL",
                &[&trip_id, &now, &end, &salvage],
            )
            .await?;
        Ok(settled == 1)
    }

    /// Every ship in the air, the next to land first.
    pub async fn list_aloft(
        client: &impl GenericClient,
        world_id: Uuid,
    ) -> Result<Vec<AtlasAloft>> {
        let rows = client
            .query(
                "SELECT t.*, u.username FROM atlas_trips t
                 LEFT JOIN users u ON u.id = t.user_id
                 WHERE t.world_id = $1 AND t.settled_at IS NULL
                 ORDER BY t.lands_at, t.id",
                &[&world_id],
            )
            .await?;
        Ok(rows.iter().map(AtlasAloft::from).collect())
    }

    /// The player's own trip in the air.
    pub async fn find_aloft_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT * FROM atlas_trips
                 WHERE world_id = $1 AND user_id = $2 AND settled_at IS NULL",
                &[&world_id, &user_id],
            )
            .await?;
        Ok(row.as_ref().map(Self::from))
    }

    /// The player's landings they have not looked at, the oldest first.
    pub async fn list_unopened_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<AtlasLanded>> {
        let rows = client
            .query(
                &format!(
                    "SELECT t.*, {TRIP_SLOTS} FROM atlas_trips t
                     WHERE t.world_id = $1 AND t.user_id = $2
                       AND t.settled_at IS NOT NULL AND t.opened_at IS NULL
                     ORDER BY t.lands_at, t.id"
                ),
                &[&world_id, &user_id],
            )
            .await?;
        Ok(rows.iter().map(AtlasLanded::from).collect())
    }

    /// Mark the player's own landing as looked at, once. `None` when it is
    /// not theirs, has not settled, or was opened before.
    pub async fn open_by_user(
        client: &impl GenericClient,
        world_id: Uuid,
        user_id: Uuid,
        trip_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<AtlasLanded>> {
        let row = client
            .query_opt(
                &format!(
                    "UPDATE atlas_trips t SET opened_at = $4
                     WHERE t.id = $3 AND t.world_id = $1 AND t.user_id = $2
                       AND t.settled_at IS NOT NULL AND t.opened_at IS NULL
                     RETURNING t.*, {TRIP_SLOTS}"
                ),
                &[&world_id, &user_id, &trip_id, &now],
            )
            .await?;
        Ok(row.as_ref().map(AtlasLanded::from))
    }

    /// Every sector a ship has settled from, once each.
    pub async fn surveys(client: &impl GenericClient, world_id: Uuid) -> Result<Vec<AtlasSurvey>> {
        let rows = client
            .query(
                "SELECT x, y, bool_or(outcome <> $2) AS lit FROM atlas_trips
                 WHERE world_id = $1 AND settled_at IS NOT NULL
                 GROUP BY x, y",
                &[&world_id, &AtlasTripEnd::TurnedBack],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| AtlasSurvey {
                at: AtlasSpot {
                    x: row.get("x"),
                    y: row.get("y"),
                },
                lit: row.get("lit"),
            })
            .collect())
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

const FIND_COLUMNS: &str =
    "f.x, f.y, f.slot, f.finder_id AS user_id, f.found_at, f.name, u.username
     FROM atlas_finds f LEFT JOIN users u ON u.id = f.finder_id";

impl AtlasFind {
    /// Claim a site for the trip that found it. False when it has a finder.
    pub async fn claim_in_tx(
        tx: &Transaction<'_>,
        world_id: Uuid,
        trip: &AtlasTrip,
        slot: i16,
    ) -> Result<bool> {
        let claimed = tx
            .execute(
                "INSERT INTO atlas_finds (world_id, trip_id, finder_id, x, y, slot, found_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (world_id, x, y, slot) DO NOTHING",
                &[
                    &world_id,
                    &trip.id,
                    &trip.user_id,
                    &trip.target.x,
                    &trip.target.y,
                    &slot,
                    &trip.lands_at,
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

/// An outpost, standing or being built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasOutpost {
    pub id: Uuid,
    pub at: AtlasSpot,
    pub paid: i32,
    pub stood_at: Option<DateTime<Utc>>,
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
        }
    }
}

impl AtlasOutpost {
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

    /// Put a player's `salvage` into an outpost and their name on its
    /// plate. `stood_at` is set by the gift that finishes it.
    pub async fn give_in_tx(
        tx: &Transaction<'_>,
        outpost_id: Uuid,
        user_id: Uuid,
        salvage: i32,
        stood_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        tx.execute(
            "UPDATE atlas_outposts SET paid = paid + $2, stood_at = $3 WHERE id = $1",
            &[&outpost_id, &salvage, &stood_at],
        )
        .await?;
        tx.execute(
            "INSERT INTO atlas_gifts (outpost_id, user_id, salvage) VALUES ($1, $2, $3)
             ON CONFLICT (outpost_id, user_id)
             DO UPDATE SET salvage = atlas_gifts.salvage + EXCLUDED.salvage",
            &[&outpost_id, &user_id, &salvage],
        )
        .await?;
        Ok(())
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
