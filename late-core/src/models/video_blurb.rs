//! One line on what a YouTube video is about, kept by video id.
//!
//! The cache is what holds the cost of the feature: a video costs one model
//! call, however many people post it and however many read it.

use anyhow::Result;
use deadpool_postgres::GenericClient;

/// What the model made of a video's own description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoBlurb {
    About(String),
    /// The video is gone, not public or without a description, or its
    /// description gave no usable line. An answer like the other, so nobody
    /// pays to ask again.
    Nothing,
}

impl VideoBlurb {
    /// The kept answer for `video_id`, `None` when nobody asked yet.
    pub async fn find(client: &impl GenericClient, video_id: &str) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT blurb FROM video_blurbs WHERE video_id = $1",
                &[&video_id],
            )
            .await?;
        Ok(row.map(|row| match row.get::<_, Option<String>>("blurb") {
            Some(text) => Self::About(text),
            None => Self::Nothing,
        }))
    }

    /// Keep the answer for `video_id`. The first one stays: two replicas
    /// asking at once keep one line between them.
    pub async fn keep(&self, client: &impl GenericClient, video_id: &str) -> Result<()> {
        let blurb = match self {
            Self::About(text) => Some(text.as_str()),
            Self::Nothing => None,
        };
        client
            .execute(
                "INSERT INTO video_blurbs (video_id, blurb) VALUES ($1, $2)
                 ON CONFLICT (video_id) DO NOTHING",
                &[&video_id, &blurb],
            )
            .await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "video_blurb_test.rs"]
mod video_blurb_test;
