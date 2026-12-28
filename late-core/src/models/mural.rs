//! The Mural's pool of pictures: every read and write of `mural_pictures`.
//! A picture is the answer to a board the whole house is working out, so
//! only the service that plays the board reads one
//! (`late-ssh/src/app/field/svc.rs`), and no session is ever handed it.

use anyhow::Result;
use tokio_postgres::{GenericClient, Row, Transaction};
use uuid::Uuid;

use crate::mural::Picture;

/// One picture of the pool, played or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MuralPicture {
    pub id: Uuid,
    pub title: String,
    pub picture: Picture,
}

impl MuralPicture {
    /// The statement that adds a picture to the pool, for
    /// `bin/murals.rs` to hand to psql: the pool is filled from outside the
    /// app. A title already there is left as it is.
    pub fn insert_sql(title: &str, picture: &Picture) -> String {
        format!(
            "INSERT INTO mural_pictures (title, rows, cols, cells) \
             VALUES ('{}', {}, {}, '{}') ON CONFLICT (title) DO NOTHING;",
            title.replace('\'', "''"),
            picture.rows(),
            picture.cols(),
            picture.to_cells()
        )
    }

    /// The picture a board is played on.
    pub async fn get(client: &impl GenericClient, id: Uuid) -> Result<Self> {
        let row = client
            .query_one("SELECT * FROM mural_pictures WHERE id = $1", &[&id])
            .await?;
        Self::from_row(&row)
    }

    /// Any picture no board has been played on, or `None` when the pool is
    /// used up. Two draws cannot both land: the caller holds
    /// [`super::field::FieldBoard::lock_standing`], and a picture is unique
    /// among boards.
    pub async fn draw_unplayed_in_tx(tx: &Transaction<'_>) -> Result<Option<Self>> {
        let row = tx
            .query_opt(
                "SELECT p.* FROM mural_pictures p
                 WHERE NOT EXISTS (SELECT 1 FROM field_boards b WHERE b.picture_id = p.id)
                 ORDER BY random()
                 LIMIT 1",
                &[],
            )
            .await?;
        row.map(|row| Self::from_row(&row)).transpose()
    }

    /// How many pictures are still to be played.
    pub async fn count_unplayed(client: &impl GenericClient) -> Result<i64> {
        let row = client
            .query_one(
                "SELECT COUNT(*)::BIGINT AS left FROM mural_pictures p
                 WHERE NOT EXISTS (SELECT 1 FROM field_boards b WHERE b.picture_id = p.id)",
                &[],
            )
            .await?;
        Ok(row.get("left"))
    }

    fn from_row(row: &Row) -> Result<Self> {
        let (rows, cols): (i16, i16) = (row.get("rows"), row.get("cols"));
        Ok(Self {
            id: row.get("id"),
            title: row.get("title"),
            picture: Picture::parse(u16::try_from(rows)?, u16::try_from(cols)?, row.get("cells"))?,
        })
    }
}
