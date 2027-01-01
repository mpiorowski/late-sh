//! The bulletin's rows (`bulletin_items`, migration 312): one per chat
//! message the bulletin lists, an operator's `#announcements` post or a
//! headline the house lists. The row points at the message and copies none
//! of it, so an edit shows and a hard delete takes the item with it.
//!
//! Every read keeps to the kinds this build knows (`kind = ANY(..)`): a pod
//! of an older release never meets a kind a newer one wrote. And every read
//! keeps to public rooms, so a room made private takes its items off the
//! bulletin without a write.

use anyhow::Result;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use uuid::Uuid;

/// Cross-process refresh channel, fired by the trigger on `bulletin_items`
/// (migration 312). Empty payload: every replica re-reads.
pub const BULLETIN_CHANGED_CHANNEL: &str = "bulletin_changed";

/// The most announcements one day's page or one herald post reads, the
/// newest. A day with more than this is not a day anyone has had.
pub const ANNOUNCEMENTS_LIMIT: i64 = 50;

/// What a bulletin item is. `Announcement` is the operator's word; every
/// other kind is a headline the house lists
/// (`late-ssh/src/app/chat/headline.rs` decides which).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletinKind {
    Announcement,
    AwardRoll,
    RoguelikeWin,
    FieldCleared,
    FieldOpened,
    FeaturedProject,
    ReferralRewarded,
    VoteCall,
}

impl BulletinKind {
    pub const ALL: [Self; 8] = [
        Self::Announcement,
        Self::AwardRoll,
        Self::RoguelikeWin,
        Self::FieldCleared,
        Self::FieldOpened,
        Self::FeaturedProject,
        Self::ReferralRewarded,
        Self::VoteCall,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Announcement => "announcement",
            Self::AwardRoll => "award_roll",
            Self::RoguelikeWin => "roguelike_win",
            Self::FieldCleared => "field_cleared",
            Self::FieldOpened => "field_opened",
            Self::FeaturedProject => "featured_project",
            Self::ReferralRewarded => "referral_rewarded",
            Self::VoteCall => "vote_call",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "announcement" => Self::Announcement,
            "award_roll" => Self::AwardRoll,
            "roguelike_win" => Self::RoguelikeWin,
            "field_cleared" => Self::FieldCleared,
            "field_opened" => Self::FieldOpened,
            "featured_project" => Self::FeaturedProject,
            "referral_rewarded" => Self::ReferralRewarded,
            "vote_call" => Self::VoteCall,
            other => panic!("unknown bulletin kind in the database: {other}"),
        }
    }
}

crate::text_column_enum!(BulletinKind);

/// The kinds this build reads, as the `kind = ANY($n)` parameter.
fn known_kinds() -> Vec<&'static str> {
    BulletinKind::ALL.iter().map(|kind| kind.as_str()).collect()
}

/// One item as the bulletin shows it: the message's words as they stand now
/// and who wrote them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulletinEntry {
    pub kind: BulletinKind,
    pub created: DateTime<Utc>,
    pub author: String,
    pub body: String,
}

/// The table has no row type of its own: nothing reads an item without its
/// message.
pub struct BulletinItem;

impl BulletinItem {
    /// List `message_id` on the bulletin. `created` is the message's own, so
    /// an item and its message never disagree on the day. The caller writes
    /// the message in the same transaction.
    pub async fn record(
        client: &impl GenericClient,
        message_id: Uuid,
        kind: BulletinKind,
    ) -> Result<()> {
        client
            .execute(
                "INSERT INTO bulletin_items (message_id, kind, created)
                 SELECT msg.id, $2, msg.created
                 FROM chat_messages msg
                 WHERE msg.id = $1",
                &[&message_id, &kind],
            )
            .await?;
        Ok(())
    }

    /// When each item since `since` was posted, newest first: all a session
    /// needs to count what is new to it and to know a pop is due.
    pub async fn list_stamps_since(
        client: &tokio_postgres::Client,
        since: DateTime<Utc>,
    ) -> Result<Vec<DateTime<Utc>>> {
        let rows = client
            .query(
                "SELECT item.created
                 FROM bulletin_items item
                 JOIN chat_messages msg ON msg.id = item.message_id
                 JOIN chat_rooms room ON room.id = msg.room_id
                 WHERE item.created > $1
                   AND item.kind = ANY($2)
                   AND room.visibility = 'public'
                 ORDER BY item.created DESC, item.id DESC",
                &[&since, &known_kinds()],
            )
            .await?;
        Ok(rows.into_iter().map(|row| row.get("created")).collect())
    }

    /// The items since `since` with their words and authors, newest first.
    /// No limit: `since` is the bound, and a reader who closes the list has
    /// read all of it (`User::advance_bulletin_seen`), so none may be cut.
    pub async fn list_entries_since(
        client: &tokio_postgres::Client,
        since: DateTime<Utc>,
    ) -> Result<Vec<BulletinEntry>> {
        let rows = client
            .query(
                "SELECT item.kind, item.created, msg.body, author.username AS author
                 FROM bulletin_items item
                 JOIN chat_messages msg ON msg.id = item.message_id
                 JOIN chat_rooms room ON room.id = msg.room_id
                 JOIN users author ON author.id = msg.user_id
                 WHERE item.created > $1
                   AND item.kind = ANY($2)
                   AND room.visibility = 'public'
                 ORDER BY item.created DESC, item.id DESC",
                &[&since, &known_kinds()],
            )
            .await?;
        Ok(rows.into_iter().map(entry_from).collect())
    }

    /// The operator's announcements inside `[floor, ceiling)`, or all of
    /// them with no range: the newest `limit`, returned oldest first. The
    /// one read behind the web's bulletin pages and the herald's post, so
    /// the page the herald links holds what it posted.
    pub async fn list_announcements(
        client: &tokio_postgres::Client,
        range: Option<(DateTime<Utc>, DateTime<Utc>)>,
        limit: i64,
    ) -> Result<Vec<BulletinEntry>> {
        let (floor, ceiling) = match range {
            Some((floor, ceiling)) => (Some(floor), Some(ceiling)),
            None => (None, None),
        };
        let rows = client
            .query(
                "SELECT item.kind, item.created, msg.body, author.username AS author
                 FROM bulletin_items item
                 JOIN chat_messages msg ON msg.id = item.message_id
                 JOIN chat_rooms room ON room.id = msg.room_id
                 JOIN users author ON author.id = msg.user_id
                 WHERE item.kind = $1
                   AND room.visibility = 'public'
                   AND ($2::timestamptz IS NULL OR item.created >= $2)
                   AND ($3::timestamptz IS NULL OR item.created < $3)
                 ORDER BY item.created DESC, item.id DESC
                 LIMIT $4",
                &[&BulletinKind::Announcement, &floor, &ceiling, &limit],
            )
            .await?;
        let mut page: Vec<BulletinEntry> = rows.into_iter().map(entry_from).collect();
        page.reverse();
        Ok(page)
    }
}

fn entry_from(row: tokio_postgres::Row) -> BulletinEntry {
    BulletinEntry {
        kind: row.get("kind"),
        created: row.get("created"),
        author: row.get("author"),
        body: row.get("body"),
    }
}
