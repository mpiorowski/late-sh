//! One line on what a YouTube video is about, kept by video id.
//!
//! The table is what holds the cost of the feature. A row is first a claim,
//! so of every session and replica that sees a new video one makes the paid
//! calls, and then the answer, so nobody pays for that video again.

use anyhow::Result;
use chrono::{DateTime, Utc};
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
    /// The answer for `video_id`, `None` when there is none yet: nobody
    /// asked, or a claim is still out.
    pub async fn find(client: &impl GenericClient, video_id: &str) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT blurb FROM video_blurbs
                 WHERE video_id = $1 AND answered IS NOT NULL",
                &[&video_id],
            )
            .await?;
        Ok(row.map(|row| match row.get::<_, Option<String>>("blurb") {
            Some(text) => Self::About(text),
            None => Self::Nothing,
        }))
    }

    /// How many videos were claimed at or after `since`, answered or not:
    /// what a daily cap counts, the same on every replica.
    pub async fn claimed_since(client: &impl GenericClient, since: DateTime<Utc>) -> Result<i64> {
        let row = client
            .query_one(
                "SELECT count(*) FROM video_blurbs WHERE created >= $1",
                &[&since],
            )
            .await?;
        Ok(row.get(0))
    }

    /// Claim the right to ask about `video_id`. Won by the first to ask, and
    /// again by the first to ask once an unanswered claim is older than
    /// `stale_before` (its call failed, or its pod died). Returns whether
    /// this caller won; only the winner makes the paid calls.
    pub async fn claim(
        client: &impl GenericClient,
        video_id: &str,
        stale_before: DateTime<Utc>,
    ) -> Result<bool> {
        let claimed = client
            .execute(
                "INSERT INTO video_blurbs (video_id) VALUES ($1)
                 ON CONFLICT (video_id) DO UPDATE SET created = current_timestamp
                 WHERE video_blurbs.answered IS NULL AND video_blurbs.created < $2",
                &[&video_id, &stale_before],
            )
            .await?;
        Ok(claimed == 1)
    }

    /// Keep the answer on the claim for `video_id`. Only the claim's winner
    /// calls this; an answer already there stays.
    pub async fn answer(&self, client: &impl GenericClient, video_id: &str) -> Result<()> {
        let blurb = match self {
            Self::About(text) => Some(text.as_str()),
            Self::Nothing => None,
        };
        client
            .execute(
                "UPDATE video_blurbs SET blurb = $2, answered = current_timestamp
                 WHERE video_id = $1 AND answered IS NULL",
                &[&video_id, &blurb],
            )
            .await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "video_blurb_test.rs"]
mod video_blurb_test;
