use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_postgres::Row;
use uuid::Uuid;

/// Carries the spar's id as its payload: subscribers re-read the recent
/// cards rather than trusting serialized state in the notify payload.
pub const PET_SPARS_CHANGED_CHANNEL: &str = "pet_spars_changed";

/// A rolled bout with a stake not settled yet: its backers' picks, or its
/// challenger's own. The predicate of `pet_spars_unpaid_idx`.
const UNPAID: &str = "rolled AND (NOT paid OR (challenger_stake > 0 AND NOT challenger_paid))";

/// What a spar is fought for. Closed: the database checks `pet_spars.stake`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparStake {
    /// Nothing: the rug's holder is not in the bout.
    Friendly,
    /// A rug nobody holds: the winner takes it.
    Claim,
    /// The holder's rug: the challenger takes it by winning, and anything
    /// else is a defense.
    Title,
}

impl SparStake {
    pub const ALL: [SparStake; 3] = [SparStake::Friendly, SparStake::Claim, SparStake::Title];

    pub fn as_str(self) -> &'static str {
        match self {
            SparStake::Friendly => "friendly",
            SparStake::Claim => "claim",
            SparStake::Title => "title",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        SparStake::ALL
            .into_iter()
            .find(|stake| stake.as_str() == value)
    }
}

/// A side of a spar. Closed: the database checks `pet_spar_corners.corner`,
/// and a stored replay names its corners with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SparCorner {
    Challenger,
    Defender,
}

impl SparCorner {
    pub const ALL: [SparCorner; 2] = [SparCorner::Challenger, SparCorner::Defender];

    pub fn other(self) -> Self {
        match self {
            SparCorner::Challenger => SparCorner::Defender,
            SparCorner::Defender => SparCorner::Challenger,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SparCorner::Challenger => "challenger",
            SparCorner::Defender => "defender",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        SparCorner::ALL
            .into_iter()
            .find(|corner| corner.as_str() == value)
    }
}

/// Stored row for one pet spar posted as a chat card.
#[derive(Debug, Clone, PartialEq)]
pub struct PetSpar {
    pub id: Uuid,
    pub room_id: Uuid,
    /// The chat line its card hangs on, until that line is deleted.
    pub message_id: Option<Uuid>,
    pub challenger_id: Uuid,
    pub defender_id: Uuid,
    pub winner_id: Option<Uuid>,
    /// Until the bell, who meets whom; from then, the bout beat by beat.
    pub replay: Value,
    pub stake: SparStake,
    /// Who held the rug when it was posted, whatever it was fought for.
    pub holder_id: Option<Uuid>,
    /// The holder's defenses going into a `Title` spar; zero for the rest.
    pub holder_defenses: i32,
    pub created: DateTime<Utc>,
    /// Whether its bell has rolled it. Until then it has no winner, `replay`
    /// is its bill, and nothing reads a result off it.
    pub rolled: bool,
    /// Whether its backers' stakes are settled: paid once, after
    /// `settles_at`.
    pub paid: bool,
    /// What a shot at the holder's rug cost its challenger: nothing for
    /// every other bout.
    pub challenger_stake: i64,
    /// Whether the challenger's stake is settled, apart from `paid`: a
    /// replica of the build before it marks a bout `paid` without it.
    pub challenger_paid: bool,
    /// When its card shows how it ended: nothing read from this row says the
    /// result before then. Until the roll, the latest that can be.
    pub settles_at: DateTime<Utc>,
}

/// What `PetSpar::create` stores: a bout posted and not rolled yet.
#[derive(Debug, Clone)]
pub struct PetSparParams<'a> {
    /// Made by the caller, so the stake taken for it names it before it
    /// is stored.
    pub id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub challenger_id: Uuid,
    pub defender_id: Uuid,
    /// Whose owner started it: either corner's, since the rug's holder
    /// stands in the defender's corner of a bout they start.
    pub started_by: Uuid,
    /// Who meets whom, as the weigh-in shows them.
    pub bill: &'a Value,
    pub stake: SparStake,
    pub holder_id: Option<Uuid>,
    pub holder_defenses: i32,
    /// What the challenger put on their own pet, for the caller to take
    /// with it.
    pub challenger_stake: i64,
    /// When the card was posted: the start of its weigh-in, and the clock
    /// every replica plays its beats from.
    pub created: DateTime<Utc>,
    /// The latest the card can show how the bout ended. The roll stores
    /// when it does.
    pub settles_by: DateTime<Utc>,
}

/// What `PetSpar::roll` stores: how a bout came out at its bell.
#[derive(Debug, Clone)]
pub struct PetSparRoll<'a> {
    pub winner_id: Option<Uuid>,
    pub replay: &'a Value,
    /// When the card shows how the bout ended.
    pub settles_at: DateTime<Utc>,
}

/// Lifetime spar record for one user's pet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SparRecord {
    pub wins: i64,
    pub losses: i64,
    pub draws: i64,
}

/// One viewer standing in a corner of a spar, by the name the card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CornerPick {
    pub spar_id: Uuid,
    pub user_id: Uuid,
    pub username: String,
    pub corner: SparCorner,
    /// The chips the pick cost: nothing for one made before picks were
    /// stakes.
    pub stake: i64,
}

/// Outcome of a viewer picking a corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerOutcome {
    /// The pick was stored.
    Picked,
    /// The viewer already stands in a corner of this spar; a pick is final.
    AlreadyPicked(SparCorner),
    /// The weigh-in is over.
    Closed,
    /// The viewer's own pet is in the spar.
    OwnSpar,
    /// The spar row no longer exists.
    NotFound,
}

impl From<Row> for PetSpar {
    fn from(row: Row) -> Self {
        let stake: String = row.get("stake");
        Self {
            id: row.get("id"),
            room_id: row.get("room_id"),
            message_id: row.get("message_id"),
            challenger_id: row.get("challenger_id"),
            defender_id: row.get("defender_id"),
            winner_id: row.get("winner_id"),
            replay: row.get("replay"),
            stake: SparStake::parse(&stake).expect("pet spar stake is checked by the database"),
            holder_id: row.get("holder_id"),
            holder_defenses: row.get("holder_defenses"),
            created: row.get("created"),
            rolled: row.get("rolled"),
            paid: row.get("paid"),
            challenger_stake: row.get("challenger_stake"),
            challenger_paid: row.get("challenger_paid"),
            settles_at: row.get("settles_at"),
        }
    }
}

impl PetSpar {
    /// Wait for every other bout being started, until this transaction
    /// ends. Taken first by the one that starts a bout, so what it then
    /// reads (the latest bout, the starter's rest, the rug) is what
    /// stands when it writes: two bouts never start on one reading.
    pub async fn lock_starts(client: &impl GenericClient) -> Result<()> {
        client
            .execute(
                "SELECT pg_advisory_xact_lock(hashtextextended('pet_spar_start', 0))",
                &[],
            )
            .await
            .context("locking pet spar starts")?;
        Ok(())
    }

    /// Insert a new pet spar linked to its house-card chat message. It is
    /// not rolled: it has no winner and no beats until its bell.
    pub async fn create(client: &impl GenericClient, params: PetSparParams<'_>) -> Result<Self> {
        let row = client
            .query_one(
                "INSERT INTO pet_spars
                     (room_id, message_id, challenger_id, defender_id, replay,
                      stake, holder_id, holder_defenses, created, settles_at, rolled,
                      started_by, id, challenger_stake)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, FALSE, $11, $12, $13)
                 RETURNING *",
                &[
                    &params.room_id,
                    &params.message_id,
                    &params.challenger_id,
                    &params.defender_id,
                    params.bill,
                    &params.stake.as_str(),
                    &params.holder_id,
                    &params.holder_defenses,
                    &params.created,
                    &params.settles_by,
                    &params.started_by,
                    &params.id,
                    &params.challenger_stake,
                ],
            )
            .await
            .context("inserting pet spar")?;
        Ok(Self::from(row))
    }

    /// `spar_id`'s row while it is not rolled, held until this transaction
    /// ends: no pick of a side lands behind the one that rolls it, and
    /// nobody else rolls it. `None` once it is rolled, or gone.
    pub async fn lock_unrolled(client: &impl GenericClient, spar_id: Uuid) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT * FROM pet_spars WHERE id = $1 AND NOT rolled FOR UPDATE",
                &[&spar_id],
            )
            .await
            .context("locking a pet spar for its roll")?;
        Ok(row.map(Self::from))
    }

    /// Store how `spar_id` came out. For the holder of `lock_unrolled`.
    pub async fn roll(
        client: &impl GenericClient,
        spar_id: Uuid,
        roll: PetSparRoll<'_>,
    ) -> Result<Self> {
        let row = client
            .query_one(
                "UPDATE pet_spars
                 SET winner_id = $2, replay = $3, settles_at = $4, rolled = TRUE
                 WHERE id = $1 AND NOT rolled
                 RETURNING *",
                &[&spar_id, &roll.winner_id, roll.replay, &roll.settles_at],
            )
            .await
            .context("storing a pet spar's roll")?;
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

    /// The latest spar posted, anybody's: one bout plays at a time.
    pub async fn latest(client: &impl GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt("SELECT * FROM pet_spars ORDER BY created DESC LIMIT 1", &[])
            .await
            .context("reading the latest pet spar")?;
        Ok(row.map(Self::from))
    }

    /// When `user_id` last started a spar: their pet rests from then. A
    /// bout that names no starter was started by its challenger.
    pub async fn last_started_by(
        client: &impl GenericClient,
        user_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>> {
        let row = client
            .query_opt(
                "SELECT created FROM pet_spars
                 WHERE COALESCE(started_by, challenger_id) = $1
                 ORDER BY created DESC LIMIT 1",
                &[&user_id],
            )
            .await
            .context("reading the latest pet spar a user started")?;
        Ok(row.map(|r| r.get("created")))
    }

    /// `spar_id`'s row once its card has shown how it ended (`now`) while
    /// a stake on it is not settled (`paid` and `challenger_paid` say
    /// which), held until this transaction ends: one caller pays them.
    /// `None` before then, once they are paid, or gone.
    pub async fn lock_unpaid(
        client: &impl GenericClient,
        spar_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                &format!(
                    "SELECT * FROM pet_spars
                     WHERE id = $1 AND {UNPAID} AND settles_at <= $2
                     FOR UPDATE"
                ),
                &[&spar_id, &now],
            )
            .await
            .context("locking a pet spar whose stakes are not settled")?;
        Ok(row.map(Self::from))
    }

    /// The bout whose stakes have waited longest to be settled: rolled
    /// with a stake not paid, however many bouts have been posted since.
    pub async fn oldest_unpaid(client: &impl GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                &format!("SELECT * FROM pet_spars WHERE {UNPAID} ORDER BY settles_at LIMIT 1"),
                &[],
            )
            .await
            .context("reading the oldest pet spar whose stakes are not settled")?;
        Ok(row.map(Self::from))
    }

    /// `spar_id`'s stakes are settled: its backers' and its challenger's.
    pub async fn mark_paid(client: &impl GenericClient, spar_id: Uuid) -> Result<()> {
        client
            .execute(
                "UPDATE pet_spars SET paid = TRUE, challenger_paid = TRUE WHERE id = $1",
                &[&spar_id],
            )
            .await
            .context("marking a pet spar's stakes settled")?;
        Ok(())
    }

    /// Stand `user_id` in `corner` of `spar_id`, while its weigh-in is open:
    /// the first `weigh_in_secs` after it was posted, and not once it is
    /// rolled. The row is held for the insert, so a pick either lands before
    /// the roll reads the corners or is refused. One pick per viewer and
    /// spar, final. The pets' own owners stand nowhere. `stake` is what
    /// the pick cost its viewer, for the caller to take with it.
    pub async fn pick_corner(
        client: &impl GenericClient,
        spar_id: Uuid,
        user_id: Uuid,
        corner: SparCorner,
        weigh_in_secs: i64,
        stake: i64,
    ) -> Result<CornerOutcome> {
        let inserted = client
            .execute(
                "INSERT INTO pet_spar_corners (spar_id, user_id, corner, stake)
                 SELECT s.id, $2::uuid, $3::text, $5::bigint FROM pet_spars s
                 WHERE s.id = $1
                   AND s.challenger_id <> $2 AND s.defender_id <> $2
                   AND NOT s.rolled
                   AND current_timestamp < s.created + make_interval(secs => $4::float8)
                 FOR SHARE OF s
                 ON CONFLICT DO NOTHING",
                &[
                    &spar_id,
                    &user_id,
                    &corner.as_str(),
                    &(weigh_in_secs as f64),
                    &stake,
                ],
            )
            .await
            .context("inserting pet spar corner pick")?;
        if inserted == 1 {
            return Ok(CornerOutcome::Picked);
        }
        // Nothing stored: name why.
        let row = client
            .query_opt(
                "SELECT s.challenger_id, s.defender_id,
                        (SELECT c.corner FROM pet_spar_corners c
                         WHERE c.spar_id = s.id AND c.user_id = $2) AS picked
                 FROM pet_spars s WHERE s.id = $1",
                &[&spar_id, &user_id],
            )
            .await
            .context("reading why a pet spar corner pick was refused")?;
        let Some(row) = row else {
            return Ok(CornerOutcome::NotFound);
        };
        let challenger_id: Uuid = row.get("challenger_id");
        let defender_id: Uuid = row.get("defender_id");
        let picked: Option<String> = row.get("picked");
        if challenger_id == user_id || defender_id == user_id {
            return Ok(CornerOutcome::OwnSpar);
        }
        match picked {
            Some(corner) => Ok(CornerOutcome::AlreadyPicked(
                SparCorner::parse(&corner).expect("pet spar corner is checked by the database"),
            )),
            None => Ok(CornerOutcome::Closed),
        }
    }

    /// Everyone standing in a corner of any of `spar_ids`, first pick first.
    pub async fn corners(
        client: &impl GenericClient,
        spar_ids: &[Uuid],
    ) -> Result<Vec<CornerPick>> {
        let rows = client
            .query(
                "SELECT c.spar_id, c.user_id, u.username, c.corner, c.stake
                 FROM pet_spar_corners c
                 JOIN users u ON u.id = c.user_id
                 WHERE c.spar_id = ANY($1)
                 ORDER BY c.created, c.user_id",
                &[&spar_ids],
            )
            .await
            .context("listing pet spar corners")?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let corner: String = row.get("corner");
                CornerPick {
                    spar_id: row.get("spar_id"),
                    user_id: row.get("user_id"),
                    username: row.get("username"),
                    corner: SparCorner::parse(&corner)
                        .expect("pet spar corner is checked by the database"),
                    stake: row.get("stake"),
                }
            })
            .collect())
    }

    /// Lifetime spar win/loss/draw totals for `user_id`, as the house has
    /// been shown them at `now`: a bout not rolled yet, or whose card is
    /// still playing, is not counted.
    pub async fn record_for_user(
        client: &impl GenericClient,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<SparRecord> {
        let row = client
            .query_one(
                "SELECT
                    COUNT(*) FILTER (WHERE winner_id = $1) AS wins,
                    COUNT(*) FILTER (WHERE winner_id IS NOT NULL AND winner_id <> $1) AS losses,
                    COUNT(*) FILTER (WHERE winner_id IS NULL) AS draws
                 FROM pet_spars
                 WHERE (challenger_id = $1 OR defender_id = $1)
                   AND rolled AND settles_at <= $2",
                &[&user_id, &now],
            )
            .await
            .context("reading pet spar record")?;
        Ok(SparRecord {
            wins: row.get("wins"),
            losses: row.get("losses"),
            draws: row.get("draws"),
        })
    }
}

/// Who holds the rug and the challenges they have seen off since taking it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RugStanding {
    pub holder_id: Uuid,
    pub defenses: i32,
}

/// The house's one rug. Its row is written when a bout is rolled, at its
/// bell, so it also keeps how the rug stood before that bout, until the
/// bout's card has shown how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetRug {
    pub holder_id: Uuid,
    pub defenses: i32,
    /// Who held it before the bout that last moved it, if anybody.
    pub held_before: Option<Uuid>,
    pub defenses_before: i32,
    /// When that bout's card shows its result.
    pub moved_at: DateTime<Utc>,
}

impl From<Row> for PetRug {
    fn from(row: Row) -> Self {
        Self {
            holder_id: row.get("holder_id"),
            defenses: row.get("defenses"),
            held_before: row.get("held_before"),
            defenses_before: row.get("defenses_before"),
            moved_at: row.get("moved_at"),
        }
    }
}

impl PetRug {
    /// The rug as the house has been shown it at `now`: how it stood before
    /// a bout still playing, how it stands after one that has ended.
    pub fn standing_at(&self, now: DateTime<Utc>) -> Option<RugStanding> {
        match now < self.moved_at {
            true => self.held_before.map(|holder_id| RugStanding {
                holder_id,
                defenses: self.defenses_before,
            }),
            false => Some(RugStanding {
                holder_id: self.holder_id,
                defenses: self.defenses,
            }),
        }
    }

    /// The rug, once anybody has taken it.
    pub async fn find(client: &impl tokio_postgres::GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt("SELECT * FROM pet_rug", &[])
            .await
            .context("reading the pet rug")?;
        Ok(row.map(Self::from))
    }

    /// `holder_id` takes the rug, with no defenses yet, in a bout whose card
    /// shows it at `moved_at`.
    pub async fn crown(
        client: &impl GenericClient,
        holder_id: Uuid,
        moved_at: DateTime<Utc>,
    ) -> Result<()> {
        client
            .execute(
                "INSERT INTO pet_rug (holder_id, moved_at) VALUES ($1, $2)
                 ON CONFLICT (the_one) DO UPDATE
                 SET held_before = pet_rug.holder_id,
                     defenses_before = pet_rug.defenses,
                     holder_id = EXCLUDED.holder_id,
                     defenses = 0,
                     moved_at = EXCLUDED.moved_at",
                &[&holder_id, &moved_at],
            )
            .await
            .context("crowning the pet rug's holder")?;
        Ok(())
    }

    /// `holder_id` saw off a challenge, in a bout whose card shows it at
    /// `moved_at`. Nothing is counted for a rug somebody else holds.
    pub async fn defended(
        client: &impl GenericClient,
        holder_id: Uuid,
        moved_at: DateTime<Utc>,
    ) -> Result<()> {
        client
            .execute(
                "UPDATE pet_rug
                 SET held_before = holder_id,
                     defenses_before = defenses,
                     defenses = defenses + 1,
                     moved_at = $2
                 WHERE holder_id = $1",
                &[&holder_id, &moved_at],
            )
            .await
            .context("counting a pet rug defense")?;
        Ok(())
    }
}
