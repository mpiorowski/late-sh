//! The atlas as the public web shows it: the contract between `late-ssh`,
//! which words and draws it (`late-ssh/src/app/atlas/service/public.rs`),
//! and `late-web`, which lays it out (`late-web/src/pages/atlas`). Whatever
//! is in here is public. There is no id of a user in it, nothing of what a
//! sector that is not lit holds but the names given before the dark took it,
//! and nothing of where one captain is or what they carry.
//!
//! This module owns every read and write of `atlas_public` and
//! `atlas_public_pictures`. The game's own tables are `models/atlas.rs`'s.
//!
//! The two crates are deployed apart, and an old `late-ssh` pod goes on
//! writing while it drains: a new field needs `#[serde(default)]` for as long
//! as that lasts.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio_postgres::GenericClient;
use uuid::Uuid;

/// Everything `/atlas` shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicSnapshot {
    pub opened_at: DateTime<Utc>,
    pub phase: AtlasPublicPhase,
    /// The map, row by row from the top, every row as long as the first.
    pub rows: Vec<Vec<AtlasPublicCell>>,
    #[serde(default)]
    pub front: AtlasPublicFront,
    /// How near the house is to finding the source. `None` in a row written
    /// before there were bearings.
    #[serde(default)]
    pub bearings: Option<AtlasPublicBearings>,
    /// The named finds, the newest first.
    pub finds: Vec<AtlasPublicFind>,
    /// How many more were found and have no name yet.
    pub unnamed: u32,
    pub outposts: Vec<AtlasPublicOutpost>,
    /// The ones going on.
    pub sieges: Vec<AtlasPublicSiege>,
    pub signal: AtlasPublicSignal,
    pub ships: AtlasPublicShips,
    /// The house's news, the newest first.
    pub log: Vec<AtlasPublicLine>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicPhase {
    Open,
    /// The Old Signal fell. Another map opens at `next_at`.
    Finished {
        at: DateTime<Utc>,
        next_at: DateTime<Utc>,
    },
}

/// Where the dark pushes back, each list by column and row from the top left.
/// Beside the cells and not in them, so a page that does not know of it yet
/// still reads the map.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicFront {
    /// Lit, with the dark on them: lost the next night unless somebody holds
    /// them or a base shelters them. Their cells are [`AtlasPublicCell::Lit`].
    pub dim: Vec<AtlasPublicPlace>,
    /// The house had them and the dark took them back. Their cells are dark
    /// like any other, and what was named there keeps its name.
    pub taken: Vec<AtlasPublicPlace>,
}

/// What the house has to take past the wall, one a day at most, before the
/// source can be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicBearings {
    /// `taken` so far, of the `of` it takes.
    Taking { taken: u8, of: u8 },
    /// The source can be found: it has all of them, or it has lit all the
    /// ground there is to take one on.
    Fix,
}

/// A sector. One that is not lit says that and no more, not even whether
/// somebody has been there: only of the ones the dark took it is known
/// ([`AtlasPublicFront::taken`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicCell {
    Dark,
    /// Dark, and past the wall.
    Deep,
    Lit {
        /// The colour of the loudest reading there; `None` where nothing was
        /// found.
        glow: Option<AtlasInk>,
        stands: Option<AtlasPublicMark>,
    },
}

/// What stands in a lit sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicMark {
    Home,
    Outpost,
    /// A standing outpost with the dark at it.
    Besieged,
    /// Not paid for in full yet.
    Rising,
    Fallen,
    /// Where the Old Signal is, known here once its sector is lit.
    Source,
}

/// Red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasInk(pub u8, pub u8, pub u8);

/// A sector's column and row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AtlasPublicPlace {
    pub x: u8,
    pub y: u8,
}

/// Where a find is: a sector, and which of its sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AtlasPublicSite {
    pub at: AtlasPublicPlace,
    pub slot: u8,
}

impl AtlasPublicSite {
    /// The path of a find's page, `/atlas/1/41-12-0`: the number of its atlas
    /// ([`AtlasPublic::number`]), then column, row and site. The one place it
    /// is spelled, for the page's own links and for what the game shows.
    pub fn path(self, number: i64) -> String {
        format!("/atlas/{number}/{}-{}-{}", self.at.x, self.at.y, self.slot)
    }

    /// The last part of [`Self::path`] read back.
    pub fn parse(part: &str) -> Option<Self> {
        let mut numbers = part.split('-').map(|number| number.parse::<u8>().ok());
        let site = Self {
            at: AtlasPublicPlace {
                x: numbers.next()??,
                y: numbers.next()??,
            },
            slot: numbers.next()??,
        };
        numbers.next().is_none().then_some(site)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicFind {
    pub site: AtlasPublicSite,
    pub name: String,
    /// `ice world`.
    pub kind: String,
    /// `uncommon`.
    pub rarity: String,
    /// How loud the source is from there, out of 100.
    pub reading: u8,
    /// `None` once the account is gone.
    pub finder: Option<String>,
    pub found_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicOutpost {
    pub at: AtlasPublicPlace,
    pub state: AtlasPublicOutpostState,
    /// Whoever gave the most first.
    pub built_by: Vec<String>,
    /// Those who held it against a siege.
    pub held_by: Vec<String>,
}

/// Amounts are salvage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicOutpostState {
    Standing {
        /// `yard`.
        level: String,
    },
    Rising {
        paid: u32,
        to_go: u32,
    },
    /// Lost to a siege, and being paid for again.
    Fallen {
        paid: u32,
        to_go: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicSiege {
    pub at: AtlasPublicPlace,
    pub won: u32,
    pub needs: u32,
    pub closes_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicSignal {
    /// Nobody has been to the source. Once somebody has, the fight there is
    /// told, and where it is only by [`AtlasPublicMark::Source`].
    Unfound,
    Singing {
        voices: Vec<AtlasPublicVoice>,
    },
    /// Every voice is silent, until then.
    Open {
        until: DateTime<Utc>,
        won: u32,
        needs: u32,
    },
    Fallen {
        at: DateTime<Utc>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicVoice {
    /// `the hum`.
    pub name: String,
    pub state: AtlasPublicVoiceState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasPublicVoiceState {
    Sings { won: u32, needs: u32 },
    Silent { until: DateTime<Utc> },
}

/// How many ships are out. Whose they are and where is nobody's business
/// outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicShips {
    /// With a captain at the helm.
    pub by_hand: u32,
    /// On their own, out or on the way home.
    pub alone: u32,
    /// Out of fuel.
    pub adrift: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicLine {
    pub at: DateTime<Utc>,
    /// A sentence.
    pub words: String,
}

/// The picture of a find: its lines from the top, each in stretches of one
/// colour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicPicture {
    pub lines: Vec<Vec<AtlasPublicStroke>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPublicStroke {
    pub ink: AtlasInk,
    pub text: String,
}

/// The snapshot of the open world, as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasPublic {
    pub world_id: Uuid,
    /// Which atlas this is, the first one 1: part of every find's address,
    /// so a link never comes to mean a find of a later map.
    pub number: i64,
    pub snapshot: AtlasPublicSnapshot,
    pub written_at: DateTime<Utc>,
}

/// Which atlas the world `w` is.
const NUMBER: &str =
    "(SELECT count(*) FROM atlas_worlds o WHERE o.opened_at <= w.opened_at) AS number";

impl AtlasPublic {
    /// The [`Self::number`] of a world, written down or not.
    pub async fn number_of(client: &impl GenericClient, world_id: Uuid) -> Result<i64> {
        let row = client
            .query_one(
                &format!("SELECT {NUMBER} FROM atlas_worlds w WHERE w.id = $1"),
                &[&world_id],
            )
            .await?;
        Ok(row.get("number"))
    }

    /// Store what a world looks like now. False when it was stored already.
    pub async fn store_if_changed(
        client: &impl GenericClient,
        world_id: Uuid,
        snapshot: &AtlasPublicSnapshot,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let snapshot = serde_json::to_value(snapshot).context("storing the public atlas")?;
        let written = client
            .execute(
                "INSERT INTO atlas_public (world_id, snapshot, written_at)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (world_id) DO UPDATE
                     SET snapshot = EXCLUDED.snapshot, written_at = EXCLUDED.written_at
                     WHERE atlas_public.snapshot IS DISTINCT FROM EXCLUDED.snapshot",
                &[&world_id, &snapshot, &now],
            )
            .await?;
        Ok(written == 1)
    }

    /// `None` while there is no world, or nobody has written it down.
    pub async fn find_open(client: &impl GenericClient) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                &format!(
                    "SELECT p.world_id, p.snapshot, p.written_at, {NUMBER}
                     FROM atlas_public p
                     JOIN atlas_worlds w ON w.id = p.world_id
                     WHERE w.status = 'open'"
                ),
                &[],
            )
            .await?;
        row.map(|row| {
            Ok(Self {
                world_id: row.get("world_id"),
                number: row.get("number"),
                snapshot: serde_json::from_value(row.get("snapshot"))
                    .context("reading the public atlas")?,
                written_at: row.get("written_at"),
            })
        })
        .transpose()
    }
}

impl AtlasPublicPicture {
    /// The sites of a world that have theirs.
    pub async fn list_sites(
        client: &impl GenericClient,
        world_id: Uuid,
    ) -> Result<Vec<AtlasPublicSite>> {
        let rows = client
            .query(
                "SELECT x, y, slot FROM atlas_public_pictures WHERE world_id = $1",
                &[&world_id],
            )
            .await?;
        rows.iter()
            .map(|row| {
                let number = |column: &str| {
                    u8::try_from(row.get::<_, i16>(column))
                        .context("reading where an atlas picture belongs")
                };
                Ok(AtlasPublicSite {
                    at: AtlasPublicPlace {
                        x: number("x")?,
                        y: number("y")?,
                    },
                    slot: number("slot")?,
                })
            })
            .collect()
    }

    /// Hang a picture. A site's never changes, so the first one stays.
    pub async fn store(
        &self,
        client: &impl GenericClient,
        world_id: Uuid,
        site: AtlasPublicSite,
    ) -> Result<()> {
        let picture = serde_json::to_value(self).context("storing an atlas picture")?;
        client
            .execute(
                "INSERT INTO atlas_public_pictures (world_id, x, y, slot, picture)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (world_id, x, y, slot) DO NOTHING",
                &[
                    &world_id,
                    &i16::from(site.at.x),
                    &i16::from(site.at.y),
                    &i16::from(site.slot),
                    &picture,
                ],
            )
            .await?;
        Ok(())
    }

    /// A named find of a snapshot has one: it is stored first.
    pub async fn find(
        client: &impl GenericClient,
        world_id: Uuid,
        site: AtlasPublicSite,
    ) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT picture FROM atlas_public_pictures
                 WHERE world_id = $1 AND x = $2 AND y = $3 AND slot = $4",
                &[
                    &world_id,
                    &i16::from(site.at.x),
                    &i16::from(site.at.y),
                    &i16::from(site.slot),
                ],
            )
            .await?;
        row.map(|row| {
            serde_json::from_value(row.get("picture")).context("reading an atlas picture")
        })
        .transpose()
    }
}
