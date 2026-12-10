use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, Utc};
use deadpool_postgres::GenericClient;
use serde_json::Value;
use tokio_postgres::Row;
use uuid::Uuid;

/// Carries the spar's id as its payload: subscribers re-read the recent
/// cards rather than trusting serialized state in the notify payload.
pub const PET_SPARS_CHANGED_CHANNEL: &str = "pet_spars_changed";

/// Stored row for one pet spar posted as a chat card.
#[derive(Debug, Clone, PartialEq)]
pub struct PetSpar {
    pub id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub challenger_id: Uuid,
    pub defender_id: Uuid,
    pub winner_id: Option<Uuid>,
    pub replay: Value,
    pub cheers: i32,
    pub created: DateTime<Utc>,
}

/// Lifetime spar record for one user's pet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SparRecord {
    pub wins: i64,
    pub losses: i64,
    pub draws: i64,
}

/// Current King of the Rug in one room today: who won the latest spar and
/// how many consecutive wins they have strung together since UTC midnight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RugStreak {
    pub winner_id: Uuid,
    pub wins: usize,
}

/// Outcome of a viewer cheering a spar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheerOutcome {
    /// Added the viewer's cheer; returns the updated total.
    Cheered(i32),
    /// Viewer already cheered this spar.
    AlreadyCheered(i32),
    /// The spar row no longer exists.
    NotFound,
}

impl From<Row> for PetSpar {
    fn from(row: Row) -> Self {
        Self {
            id: row.get("id"),
            room_id: row.get("room_id"),
            message_id: row.get("message_id"),
            challenger_id: row.get("challenger_id"),
            defender_id: row.get("defender_id"),
            winner_id: row.get("winner_id"),
            replay: row.get("replay"),
            cheers: row.get("cheers"),
            created: row.get("created"),
        }
    }
}

impl PetSpar {
    /// Insert a new pet spar linked to its house-card chat message.
    pub async fn create(
        client: &impl GenericClient,
        room_id: Uuid,
        message_id: Uuid,
        challenger_id: Uuid,
        defender_id: Uuid,
        winner_id: Option<Uuid>,
        replay: &Value,
    ) -> Result<Self> {
        let row = client
            .query_one(
                "INSERT INTO pet_spars
                     (room_id, message_id, challenger_id, defender_id, winner_id, replay)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 RETURNING *",
                &[
                    &room_id,
                    &message_id,
                    &challenger_id,
                    &defender_id,
                    &winner_id,
                    replay,
                ],
            )
            .await
            .context("inserting pet spar")?;
        Ok(Self::from(row))
    }

    /// Most recent spar cards across rooms for the replica's `watch` mirror.
    pub async fn recent(client: &impl GenericClient, limit: i64) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT * FROM pet_spars ORDER BY created DESC LIMIT $1",
                &[&limit],
            )
            .await
            .context("listing recent pet spars")?;
        Ok(rows.into_iter().map(Self::from).collect())
    }

    /// Look up one spar by id.
    pub async fn find_by_id(client: &impl GenericClient, id: Uuid) -> Result<Option<Self>> {
        let row = client
            .query_opt("SELECT * FROM pet_spars WHERE id = $1", &[&id])
            .await
            .context("finding pet spar by id")?;
        Ok(row.map(Self::from))
    }

    /// Timestamp of the latest spar in `room_id`, for the room cooldown check.
    pub async fn last_in_room(
        client: &impl GenericClient,
        room_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>> {
        let row = client
            .query_opt(
                "SELECT created FROM pet_spars WHERE room_id = $1 ORDER BY created DESC LIMIT 1",
                &[&room_id],
            )
            .await
            .context("reading latest pet spar in room")?;
        Ok(row.map(|r| r.get("created")))
    }

    /// Whether `user_id` has already started or fought a spar on `today` (UTC).
    pub async fn fought_on_day(
        client: &impl GenericClient,
        user_id: Uuid,
        today: NaiveDate,
    ) -> Result<bool> {
        let day_start = today.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
        let next_day = day_start + chrono::Duration::days(1);
        let row = client
            .query_one(
                "SELECT EXISTS(
                    SELECT 1 FROM pet_spars
                    WHERE challenger_id = $1
                      AND created >= $2 AND created < $3
                 ) AS fought",
                &[&user_id, &day_start, &next_day],
            )
            .await
            .context("checking daily pet spar claim")?;
        Ok(row.get("fought"))
    }

    /// Add one cheer from `user_id` to `spar_id`. Idempotent per viewer.
    pub async fn cheer(
        client: &impl GenericClient,
        spar_id: Uuid,
        user_id: Uuid,
    ) -> Result<CheerOutcome> {
        let Some(existing) = Self::find_by_id(client, spar_id).await? else {
            return Ok(CheerOutcome::NotFound);
        };
        let inserted = client
            .execute(
                "INSERT INTO pet_spar_cheers (spar_id, user_id)
                 VALUES ($1, $2)
                 ON CONFLICT DO NOTHING",
                &[&spar_id, &user_id],
            )
            .await
            .context("inserting pet spar cheer")?;
        if inserted == 0 {
            return Ok(CheerOutcome::AlreadyCheered(existing.cheers));
        }
        let row = client
            .query_one(
                "UPDATE pet_spars SET cheers = cheers + 1 WHERE id = $1 RETURNING cheers",
                &[&spar_id],
            )
            .await
            .context("incrementing pet spar cheers")?;
        Ok(CheerOutcome::Cheered(row.get("cheers")))
    }

    /// Whether `user_id` has cheered `spar_id`.
    pub async fn has_cheered(
        client: &impl GenericClient,
        spar_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool> {
        let row = client
            .query_one(
                "SELECT EXISTS(
                    SELECT 1 FROM pet_spar_cheers WHERE spar_id = $1 AND user_id = $2
                 ) AS cheered",
                &[&spar_id, &user_id],
            )
            .await
            .context("checking pet spar cheer")?;
        Ok(row.get("cheered"))
    }

    /// Lifetime spar win/loss/draw totals for `user_id`.
    pub async fn record_for_user(client: &impl GenericClient, user_id: Uuid) -> Result<SparRecord> {
        let row = client
            .query_one(
                "SELECT
                    COUNT(*) FILTER (WHERE winner_id = $1) AS wins,
                    COUNT(*) FILTER (WHERE winner_id IS NOT NULL AND winner_id <> $1) AS losses,
                    COUNT(*) FILTER (WHERE winner_id IS NULL) AS draws
                 FROM pet_spars
                 WHERE challenger_id = $1 OR defender_id = $1",
                &[&user_id],
            )
            .await
            .context("reading pet spar record")?;
        Ok(SparRecord {
            wins: row.get("wins"),
            losses: row.get("losses"),
            draws: row.get("draws"),
        })
    }

    /// Current consecutive win streak in `room_id` on `today` (UTC).
    pub async fn room_rug_streak(
        client: &impl GenericClient,
        room_id: Uuid,
        today: NaiveDate,
    ) -> Result<Option<RugStreak>> {
        let day_start = today.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
        let rows = client
            .query(
                "SELECT winner_id FROM pet_spars
                 WHERE room_id = $1 AND created >= $2
                 ORDER BY created DESC
                 LIMIT 20",
                &[&room_id, &day_start],
            )
            .await
            .context("reading room rug streak")?;
        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let Some(champ): Option<Uuid> = first.get("winner_id") else {
            return Ok(None);
        };
        let wins = rows
            .iter()
            .take_while(|row| row.get::<_, Option<Uuid>>("winner_id") == Some(champ))
            .count();
        Ok(Some(RugStreak {
            winner_id: champ,
            wins,
        }))
    }
}
