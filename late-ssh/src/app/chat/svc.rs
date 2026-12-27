use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

use late_core::models::daily_rung::{STAR_GLYPH, list_starred_on};
use late_core::models::daily_streak::{
    DailyStreakSnapshot, StreakMark, list_daily_streak_snapshots,
};
use late_core::{
    MutexRecover,
    db::Db,
    models::{
        bug_issue::{BugIssue, BugIssueSummary, parse_bug_issue_payload},
        character_sheet::{CharacterSheet, CharacterSheetParams},
        chat_message::{ChatMessage, ChatMessageParams, HistoryDirection},
        chat_message_gild::{
            ChatMessageGild, ChatMessageGildSummary, GILD_FEED_THRESHOLD, GildPlacement, GildTier,
            parse_gilded_payload,
        },
        chat_message_reaction::{
            ChatMessageReaction, ChatMessageReactionAction, ChatMessageReactionOwners,
            ChatMessageReactionSummary,
        },
        chat_poll::{self, ActiveChatPoll, CreateChatPoll},
        chat_room::{ChatRoom, RoomKind, RoomVisibility, UserRoomState},
        chat_room_member::ChatRoomMember,
        chat_slow_mode::ChatSlowMode,
        chips::UserChips,
        deadchannel_name_hit::{NameHitSignal, notify_name_hit, parse_name_hit_payload},
        drinks::UserDrinks,
        message_translation::{TranslateLang, needs_translation},
        moderation_audit_log::ModerationAuditLog,
        room_ban::RoomBan,
        user::User,
        voice_channel::{TARGET_CHAT_ROOM, VoiceChannel},
    },
};
use serde_json::json;
use tokio::sync::{Semaphore, broadcast, mpsc, watch};
use tracing::{Instrument, info_span};

use crate::app::activity::lounge::SYSTEM_FINGERPRINT;
use crate::app::chat::headline::{self, Headline};
use crate::app::chat::slur;
use crate::app::games::chips::svc::ChipService;
use crate::authz::{Caps, Permissions, Tier};
use crate::ircd::registry::IrcRegistry;
use crate::metrics;
use crate::moderation::command::RoomModAction;
use crate::moderation::event::ModerationEvent;
use crate::moderation::service::{
    ModerationInfra, ModerationService, RoomModRequest, target_tier_for_user_id,
};
use crate::moderation::session_effects::ModerationSessionEffects;
use crate::pg_listener::{Channel, Signal};
use crate::session::SessionRegistry;
use crate::state::ActiveUsers;
use crate::usernames::UsernameDirectory;

use super::commands::RoomScopedCommand;

/// Messages before and after a search hit, plus a username lookup for their
/// authors, as loaded by `load_message_context_task`.
type MessageContext = (Vec<ChatMessage>, Vec<ChatMessage>, HashMap<Uuid, String>);

/// One page of history plus the usernames its authors need, as loaded by
/// `load_history_page_task` and `load_history_anchor_task`.
type HistoryPage = (Vec<ChatMessage>, HashMap<Uuid, String>);

/// The staff room a new public room is reported to. A missing room means the
/// report is skipped, not that opening the room fails.
const MODERATORS_SLUG: &str = "moderators";

const HISTORY_LIMIT: i64 = 500;
/// The most live pins a room load reads. Only the newest shows; the rest
/// are the ones that come back as it runs out.
const PINNED_LIMIT: i64 = 8;
/// Concurrent chat reads (room tails, discover) allowed at once; the rest
/// queue on `read_permits`.
const READ_PERMITS: usize = 8;
const CHAT_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
const USERNAME_DIRECTORY_TTL: Duration = Duration::from_secs(30);
const POLL_FINALIZER_RECOVERY_INTERVAL: Duration = Duration::from_secs(10 * 60);
const POLL_FINALIZER_BATCH_LIMIT: i64 = 25;
pub(crate) const GIFT_MAX_AMOUNT: i64 = 1_000_000;
/// The most an admin can mint in one `/grant`. A typo guard, not a policy.
pub(crate) const GRANT_MAX_AMOUNT: i64 = 10_000_000;
const GIFT_COOLDOWN: Duration = Duration::from_secs(30);
/// Same window as a gift, for the same reason: one buyer cannot machine-gun
/// a room with paid markers.
const GILD_COOLDOWN: Duration = Duration::from_secs(30);
const SEARCH_RESULTS_LIMIT: i64 = 50;
/// Minimum query length before a message search fires; also the trigram
/// index floor, so shorter queries would seq-scan anyway.
pub(crate) const SEARCH_MIN_CHARS: usize = 3;
/// Messages fetched on each side of a selected search hit for the modal's
/// context window.
const SEARCH_CONTEXT_EACH_SIDE: i64 = 4;

/// Messages per history-modal page. Large enough that scrolling rarely
/// stalls on a fetch, small enough that the first page renders promptly and
/// a fast scroller cannot queue many large pages. Pages are index-only walks
/// (see `ChatMessage::list_page_for_viewer`), so this trades render work, not
/// query cost.
pub(crate) const HISTORY_PAGE_SIZE: i64 = 50;

/// The two report-only rooms. `#bugs` and `#suggestions` accept only
/// `/bug` / `/suggest` report cards from regular users; free-text posting is
/// reserved for staff so reports don't drown in conversation. A report is a
/// normal chat message whose body starts with the kind's marker, so
/// reactions, replies, and deletes all work on it unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReportKind {
    Bug,
    Suggestion,
}

impl ReportKind {
    pub(crate) const fn slug(self) -> &'static str {
        match self {
            Self::Bug => "bugs",
            Self::Suggestion => "suggestions",
        }
    }

    pub(crate) const fn marker(self) -> &'static str {
        match self {
            Self::Bug => "---BUG---",
            Self::Suggestion => "---SUGGESTION---",
        }
    }

    /// The body a report of `text` is posted as: what `send_report` sends,
    /// and what the composer measures against the cap before it clears.
    pub(crate) fn card_body(self, text: &str) -> String {
        format!("{} {}", self.marker(), text)
    }

    pub(crate) const fn command(self) -> &'static str {
        match self {
            Self::Bug => "/bug",
            Self::Suggestion => "/suggest",
        }
    }

    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Bug => "🐛",
            Self::Suggestion => "💡",
        }
    }

    /// Verb phrase for the card header: `<author> filed a bug <stamp>`.
    pub(crate) const fn verb(self) -> &'static str {
        match self {
            Self::Bug => "filed a bug",
            Self::Suggestion => "made a suggestion",
        }
    }

    /// The report kind a room slug enforces, if any.
    pub(crate) fn for_room_slug(slug: &str) -> Option<Self> {
        match slug {
            "bugs" => Some(Self::Bug),
            "suggestions" => Some(Self::Suggestion),
            _ => None,
        }
    }

    /// The report kind `room` enforces: only the public topic rooms #bugs
    /// and #suggestions, the rooms `send_report` posts into. Topic slugs are
    /// unique per visibility, so a private room may carry the same name and
    /// stays free text for its members.
    pub(crate) fn for_room(room: &ChatRoom) -> Option<Self> {
        match room.kind {
            RoomKind::Topic(RoomVisibility::Public) => Self::for_room_slug(room.slug.as_deref()?),
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(RoomVisibility::Private)
            | RoomKind::Dm
            | RoomKind::Game(_)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => None,
        }
    }
}

/// What a game-room join found. Public game rooms (house tables, stream
/// chats, match chats) take anyone who is not banned; a match claimed while
/// match chat was players-only keeps a private room, and a spectator staying
/// outside it is a normal answer, not a failure to report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GameRoomJoin {
    Joined(Uuid),
    PlayersOnly,
}

/// Why a gild did not happen. Every arm is a rule the buyer can act on, and
/// every arm costs nothing: a refused gild never touches the ledger. Kept
/// closed so a new guard has to write its own line rather than fall into a
/// generic "could not gild".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GildRefusal {
    /// The message was deleted while the tier picker was open.
    MessageNotFound,
    /// The buyer cannot read the room the message is in.
    NotAMember,
    /// DMs and private rooms. A gild is a public mark; paying for one where
    /// two people can see it is not the product.
    NotPublic,
    /// Arcade tables, daily matches and `#user-live` stream chats. They are
    /// `kind = 'game'` and mostly `visibility = 'public'`, so a visibility
    /// check alone would let them through; gilds are for the rooms on the
    /// Home rail, where the #lounge line can point somewhere people can go.
    GameRoom,
    /// Your own message. Also a table constraint (migration 154).
    SelfGild,
    /// A ghost bot or the #lounge system author. Chips move between players.
    BotAuthor,
    /// Inside [`GILD_COOLDOWN`] of this buyer's last gild.
    OnCooldown,
    /// This buyer already holds exactly this tier on this message. A gild
    /// only goes up, so the one move left is a higher tier.
    AlreadyGilded,
    /// This buyer holds a higher tier on this message. A gild never goes
    /// down, and nobody pays to lower their own marker.
    HeldHigher,
    /// The tier would take the buyer below the chip floor.
    InsufficientChips,
}

impl GildRefusal {
    /// Sentence-case banner copy, the one place a refusal is worded.
    pub fn message(self) -> &'static str {
        match self {
            Self::MessageNotFound => "That message is gone",
            Self::NotAMember => "You are not a member of this room",
            Self::NotPublic => "Gilds only work in public rooms",
            Self::GameRoom => "Gilds do not work in game or stream chats",
            Self::SelfGild => "You cannot gild your own message",
            Self::BotAuthor => "Bots do not take chips",
            Self::OnCooldown => "Gilding is on cooldown",
            Self::AlreadyGilded => "You already gilded this message at that tier",
            Self::HeldHigher => "Your gild on this message is already higher",
            Self::InsufficientChips => "Not enough chips for that tier",
        }
    }
}

/// A gild attempt that did not pay: a rule said no, or the database did.
/// The two are separated because only one of them is the buyer's business.
#[derive(Debug)]
pub enum GildError {
    Refused(GildRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for GildError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

/// What `settle_gild` hands back from inside the transaction.
struct SettledGild {
    buyer_balance: i64,
    author_balance: i64,
    total_gilds: i64,
    upgraded_from: Option<GildTier>,
}

/// A settled gild: what the room must repaint, what the buyer is told, and
/// what the author is told.
#[derive(Clone, Debug)]
pub struct GildOutcome {
    pub message_id: Uuid,
    pub tier: GildTier,
    pub buyer_username: String,
    pub buyer_balance: i64,
    pub author_user_id: Uuid,
    pub author_balance: i64,
    /// Buyers this message now holds (one gild each), counted under the
    /// message row lock.
    pub total_gilds: i64,
    /// The tier this buyer held before, when the buy raised an existing
    /// gild instead of adding one.
    pub upgraded_from: Option<GildTier>,
    /// `#slug` of the room, for the #lounge line. Public rooms always have
    /// one; the option is the schema being honest, not a real case.
    pub room_slug: Option<String>,
}

impl GildOutcome {
    /// The #lounge line fires on the buy that made this the threshold buyer,
    /// and only there. A raise adds no buyer, so it never fires it, however
    /// many buyers the message already holds.
    pub fn fires_feed_line(&self) -> bool {
        self.upgraded_from.is_none() && self.total_gilds == GILD_FEED_THRESHOLD
    }
}

#[derive(Clone)]
pub struct ChatService {
    db: Db,
    username_tx: watch::Sender<Arc<Vec<String>>>,
    username_rx: watch::Receiver<Arc<Vec<String>>>,
    evt_tx: broadcast::Sender<ChatEvent>,
    moderation_event_tx: broadcast::Sender<ModerationEvent>,
    notification_svc: super::notifications::svc::NotificationService,
    active_users: Option<ActiveUsers>,
    username_directory: Option<UsernameDirectory>,
    session_registry: Option<SessionRegistry>,
    irc_registry: Option<IrcRegistry>,
    moderation_infra: ModerationInfra,
    chip_service: Option<ChipService>,
    bug_sync_service: Option<crate::app::bugsync::svc::BugSyncService>,
    /// Pre-warms the English translation cache for authors who opted into
    /// "Translate my messages to English" (send and edit paths). `None` only
    /// in tests that never exercise sending.
    translation_svc: Option<crate::app::ai::translate::TranslationService>,
    gift_cooldowns: Arc<Mutex<HashMap<Uuid, std::time::Instant>>>,
    /// Per-buyer gild throttle. Deliberately its own map rather than sharing
    /// `gift_cooldowns`: gifting and gilding are two separate sinks, and one
    /// silently locking the other out would read as a bug.
    gild_cooldowns: Arc<Mutex<HashMap<Uuid, std::time::Instant>>>,
    /// The #lounge feed publisher. `None` in tests and in any process that
    /// runs chat without the activity broadcast; the gild still lands, it
    /// just tells nobody.
    activity: Option<crate::app::activity::publisher::ActivityPublisher>,
    /// Last time each user posted a message containing a link. Drives the
    /// account-age link cooldown (blunts fresh-account spam-and-leave). Keyed by
    /// user, so it survives reconnects; holds at most one entry per link-poster.
    link_last_sent: Arc<Mutex<HashMap<Uuid, std::time::Instant>>>,
    username_refresh_started: Arc<AtomicBool>,
    refresh_sessions: Arc<Mutex<HashMap<Uuid, ChatRefreshSession>>>,
    refresh_scheduler_started: Arc<AtomicBool>,
    refresh_signal_tx: mpsc::UnboundedSender<Uuid>,
    refresh_signal_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<Uuid>>>>,
    read_permits: Arc<Semaphore>,
    /// The #lounge feed bot's user id, published once by
    /// `activity::lounge::start_lounge_feed_task` after it ensures the row:
    /// the author of the house lines (`send_house_line_task`). `None` until
    /// that task runs, and the house says nothing before it.
    system_user_id: Arc<Mutex<Option<Uuid>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoverRoomItem {
    pub room_id: Uuid,
    pub slug: String,
    /// The room's topic, shown under its name in the discover list.
    pub topic: Option<String>,
    pub member_count: i64,
    pub message_count: i64,
    pub last_message_at: Option<DateTime<Utc>>,
    /// A snapshot of the room's most recent messages, oldest-first, captured at
    /// list-load time so the discover preview pane can render instantly while
    /// scrolling. Empty when the room has no messages yet.
    pub recent: Vec<PreviewMessage>,
}

/// One line of a room's recent activity, shown in the discover preview pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewMessage {
    pub author: String,
    pub body: String,
    pub created: DateTime<Utc>,
}

pub struct SendMessageTask {
    pub user_id: Uuid,
    pub room_id: Uuid,
    pub room_slug: Option<String>,
    pub body: String,
    pub reply_to_message_id: Option<Uuid>,
    pub request_id: Uuid,
    pub is_admin: bool,
}

pub struct SendLoungeMessageTask {
    pub user_id: Uuid,
    pub body: String,
    pub request_id: Option<Uuid>,
    pub join_if_needed: bool,
    pub wording: Wording,
    pub failure_log: &'static str,
}

/// Fully-resolved inputs for persisting a single chat message.
struct SendMessageParams {
    user_id: Uuid,
    room_id: Uuid,
    room_slug: Option<String>,
    body: String,
    reply_to_message_id: Option<Uuid>,
    reply_to_user_id: Option<Uuid>,
    is_admin: bool,
    wording: Wording,
}

/// Whose words a line carries. The bar slurs a patron's own words and
/// their `@name`s notify; a line the house builds for them out of text
/// they never wrote (a News card's page title, a hung piece's title, an
/// activity line) gets neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wording {
    /// Typed by the author.
    Typed,
    /// A #lounge card the house writes in the author's name: a News
    /// share's or a hung Artboard piece's. Kept out of chat standings from
    /// the instant it is inserted.
    HouseCard,
    /// A #lounge activity-feed line (`activity/lounge.rs`): stored marked
    /// (`ChatMessage::create_activity_line`), drawn only in the ticker, and
    /// left out of history, search, unread counts, `/summary` and the paper.
    Activity,
    /// A headline the house posts in its own name (`headline.rs`): an
    /// ordinary message whose `@name`s notify, pinned to the room's title
    /// for `headline::PIN_HOURS`.
    Headline(Headline),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomMemberListItem {
    pub user_id: Uuid,
    pub username: Option<String>,
}

/// Why a send did not land: a rule of the room's that the sender can act
/// on. Every arm words its own banner, so a new guard has to say what the
/// sender should do rather than fall into "could not send", and the metric
/// label is the same closed list. Kept apart from a failure because only a
/// refusal is the sender's business.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SendRefusal {
    NotAMember,
    Banned,
    /// `#announcements` is read-only for everyone but admins.
    AnnouncementsAdminOnly,
    /// Free text from a non-moderator in `#bugs` or `#suggestions`.
    ReportOnly(ReportKind),
    SlowMode {
        remaining: Duration,
        scope: SlowModeScope,
        /// The room's slug as the sender's session knows it, for the banner.
        /// `None` when the send named no slug.
        room_slug: Option<String>,
    },
    /// A young account posting a link inside its cooldown.
    LinkCooldown {
        remaining: Duration,
    },
    /// A body past `chat_message::BODY_MAX_CHARS`, with its own count.
    TooLong {
        chars: usize,
    },
}

/// Which slow mode is holding a send: the room's own, or the server-wide one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlowModeScope {
    Room,
    Server,
}

impl SendRefusal {
    /// Sentence-case banner copy, the one place a refusal is worded.
    pub(crate) fn message(&self) -> String {
        match self {
            Self::NotAMember => "You are not a member of this room.".to_string(),
            Self::Banned => "You are banned from this room.".to_string(),
            Self::AnnouncementsAdminOnly => "Only admins can post in #announcements.".to_string(),
            Self::ReportOnly(kind) => format!(
                "#{} takes reports only: post with {} <text>, or react to an existing one.",
                kind.slug(),
                kind.command()
            ),
            Self::SlowMode {
                remaining,
                scope,
                room_slug,
            } => {
                let room = match (scope, room_slug) {
                    (SlowModeScope::Server, _) => "server".to_string(),
                    (SlowModeScope::Room, Some(slug)) => format!("#{slug}"),
                    (SlowModeScope::Room, None) => "this room".to_string(),
                };
                format!(
                    "Slow mode in {room}: wait {} before sending again.",
                    format_cooldown(remaining.as_secs())
                )
            }
            Self::LinkCooldown { remaining } => format!(
                "🔗 New accounts can only post a link occasionally — next link in {}.",
                format_cooldown(remaining.as_secs())
            ),
            Self::TooLong { chars } => format!(
                "Message too long: {chars} characters, the limit is {}.",
                late_core::models::chat_message::BODY_MAX_CHARS
            ),
        }
    }
}

enum RoomTailLoad {
    Loaded,
    NotAMember,
}

/// A send that did not land: a room rule said no, or something broke. The
/// two are separated because only the first is the sender's to fix; the
/// second is ours, and marks its span.
#[derive(Debug)]
pub(crate) enum SendError {
    Refused(SendRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for SendError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(refusal) => write!(f, "send refused: {}", refusal.message()),
            Self::Failed(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for SendError {}

/// Which send path a refusal or failure came through: the span it marks and
/// the line it logs name it, so the four paths read as one story.
#[derive(Clone, Copy, Debug)]
enum SendPath {
    Message,
    Report,
    BotReply,
    /// A custom `#lounge` line, with the caller's word for what it was.
    Lounge {
        what: &'static str,
    },
    /// A game line on the wire, from the voice.
    Wire,
    /// A game line to one runner, a DM from the voice.
    VoiceDm,
}

impl SendPath {
    fn error_type(self) -> &'static str {
        match self {
            Self::Message => "chat_send_failed",
            Self::Report => "chat_report_send_failed",
            Self::BotReply => "chat_bot_send_failed",
            Self::Lounge { .. } => "chat_lounge_send_failed",
            Self::Wire => "deadchannel_wire_line_failed",
            Self::VoiceDm => "deadchannel_voice_dm_failed",
        }
    }

    /// What did not land, for the log line.
    fn what(self) -> &'static str {
        match self {
            Self::Message => "a message",
            Self::Report => "a report",
            Self::BotReply => "a bot reply",
            Self::Lounge { what } => what,
            Self::Wire => "a wire line",
            Self::VoiceDm => "a dm from the voice",
        }
    }
}

const SEND_FAILED_MESSAGE: &str = "Could not send message. Please try again.";

/// The one place a send that did not land is accounted for: a refusal is
/// counted and noted at info, since the sender can act on it; a failure
/// marks the span. Hands back the banner, which each path acknowledges its
/// own way (a bot reply has nobody to tell).
fn account_send_error(path: SendPath, error: &SendError) -> String {
    match error {
        SendError::Refused(refusal) => {
            metrics::record_chat_send_refused(refusal);
            tracing::info!(what = path.what(), refusal = ?refusal, "send refused by room rules");
            refusal.message()
        }
        SendError::Failed(error) => {
            late_core::error_span!(
                path.error_type(),
                error = ?error,
                what = path.what(),
                "send failed"
            );
            SEND_FAILED_MESSAGE.to_string()
        }
    }
}

/// Why an edit did not land: a rule the editor can act on. Every arm words
/// its own banner, so a new guard has to say what the editor should do
/// rather than fall into "could not edit".
#[derive(Clone, Copy, Debug)]
enum EditRefusal {
    /// Nothing left once trimmed.
    Empty,
    /// The message was deleted while its edit was open.
    Gone,
    /// Someone else's message, past the editor's rank.
    NotTheirs,
    /// A report in `#bugs` or `#suggestions` losing its marker, which would
    /// get free text past the send gate.
    ReportMarker,
    /// A #lounge card the house wrote (`ChatMessage::is_house_card`): it is
    /// drawn from its story or piece, so its line is not what anyone reads.
    HouseCard,
}

impl EditRefusal {
    /// Sentence-case banner copy, the one place a refusal is worded.
    fn message(self) -> &'static str {
        match self {
            Self::Empty => "Edited message cannot be empty.",
            Self::Gone => "That message is gone.",
            Self::NotTheirs => "You can't edit this message.",
            Self::ReportMarker => "Reports here must keep their marker; edit the text after it.",
            Self::HouseCard => "That card can't be edited.",
        }
    }
}

/// An edit that did not land: a rule said no, or something broke. Kept
/// apart like `SendError`: only the first is the editor's to fix.
#[derive(Debug)]
enum EditError {
    Refused(EditRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for EditError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

/// Why a delete did not land: a rule the deleter can act on, each worded
/// once, as `EditRefusal` is.
#[derive(Clone, Copy, Debug)]
enum DeleteRefusal {
    /// Someone else deleted the message first.
    Gone,
    /// Someone else's message, past the deleter's rank.
    NotTheirs,
}

impl DeleteRefusal {
    /// Sentence-case banner copy, the one place a refusal is worded.
    fn message(self) -> &'static str {
        match self {
            Self::Gone => "That message is gone.",
            Self::NotTheirs => "You can't delete this message.",
        }
    }
}

/// A delete that did not land: a rule said no, or something broke. Kept
/// apart like `EditError`: only the first is the deleter's to fix.
#[derive(Debug)]
enum DeleteError {
    Refused(DeleteRefusal),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for DeleteError {
    fn from(error: anyhow::Error) -> Self {
        Self::Failed(error)
    }
}

/// Render a remaining cooldown as a compact human string, e.g. `29m 30s`, `45s`.
fn format_cooldown(secs: u64) -> String {
    let secs = secs.max(1);
    let minutes = secs / 60;
    let seconds = secs % 60;
    if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

async fn slow_mode_remaining_for_mode(
    client: &tokio_postgres::Client,
    room_id: Uuid,
    user_id: Uuid,
    slow_mode: ChatSlowMode,
) -> Result<Option<Duration>> {
    let Some(last_sent) = ChatMessage::last_sent_at_in_room(client, room_id, user_id).await? else {
        return Ok(None);
    };

    let elapsed = Utc::now()
        .signed_duration_since(last_sent)
        .num_seconds()
        .max(0);
    let remaining = i64::from(slow_mode.interval_secs) - elapsed;
    if remaining > 0 {
        Ok(Some(Duration::from_secs(remaining as u64)))
    } else {
        Ok(None)
    }
}

async fn server_slow_mode_remaining_for_mode(
    client: &tokio_postgres::Client,
    user_id: Uuid,
    slow_mode: ChatSlowMode,
) -> Result<Option<Duration>> {
    let Some(last_sent) = ChatMessage::last_sent_at_in_public_rooms(client, user_id).await? else {
        return Ok(None);
    };

    let elapsed = Utc::now()
        .signed_duration_since(last_sent)
        .num_seconds()
        .max(0);
    let remaining = i64::from(slow_mode.interval_secs) - elapsed;
    if remaining > 0 {
        Ok(Some(Duration::from_secs(remaining as u64)))
    } else {
        Ok(None)
    }
}

async fn slow_mode_remaining(
    client: &tokio_postgres::Client,
    room: &ChatRoom,
    user_id: Uuid,
) -> Result<Option<(Duration, SlowModeScope)>> {
    if let Some(slow_mode) =
        ChatSlowMode::find_active_for_room_and_user(client, room.id, user_id).await?
        && let Some(remaining) =
            slow_mode_remaining_for_mode(client, room.id, user_id, slow_mode).await?
    {
        return Ok(Some((remaining, SlowModeScope::Room)));
    }

    let server_slow_mode_applies = match room.kind {
        RoomKind::Dm => false,
        RoomKind::Lounge
        | RoomKind::Language
        | RoomKind::Topic(_)
        | RoomKind::Game(_)
        | RoomKind::Deadchannel
        | RoomKind::Nightcap => true,
    };
    if server_slow_mode_applies
        && let Some(slow_mode) = ChatSlowMode::find_active_server_for_user(client, user_id).await?
        && let Some(remaining) =
            server_slow_mode_remaining_for_mode(client, user_id, slow_mode).await?
    {
        return Ok(Some((remaining, SlowModeScope::Server)));
    }

    Ok(None)
}

/// Account-age tiers for the chat link rate limit. An account under a day old may
/// only post a link every 30 minutes; under a week, every 5 minutes; older
/// accounts are unlimited.
const LINK_TIER_YOUNG_SECS: i64 = 24 * 60 * 60; // 1 day
const LINK_TIER_ESTABLISHED_SECS: i64 = 7 * 24 * 60 * 60; // 7 days
const LINK_COOLDOWN_FRESH: std::time::Duration = std::time::Duration::from_secs(30 * 60);
const LINK_COOLDOWN_YOUNG: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// The link cooldown for an account of the given age, or `None` if the account is
/// established enough (7d+) to post links freely.
fn link_cooldown_for_age(age_secs: i64) -> Option<std::time::Duration> {
    if age_secs >= LINK_TIER_ESTABLISHED_SECS {
        None
    } else if age_secs >= LINK_TIER_YOUNG_SECS {
        Some(LINK_COOLDOWN_YOUNG)
    } else {
        Some(LINK_COOLDOWN_FRESH)
    }
}

/// Common TLDs used to spot a bare-domain link (one with no http/www scheme).
const LINK_TLDS: &[&str] = &[
    ".com", ".net", ".org", ".io", ".gg", ".xyz", ".co", ".me", ".tv", ".link", ".app", ".dev",
    ".info", ".biz", ".online", ".site", ".shop", ".ru", ".cn", ".to", ".ly", ".ai",
];

/// A fresh seed for one message's typos. The slurred text is stored, so the
/// roll happens once and never has to be reproducible after the fact; only
/// [`slur::slur`] itself takes a caller-supplied seed, which is what keeps it
/// testable.
/// `body` as a patron at `level` gets it into the room: slurred, unless the
/// slur grew it past the column cap (a thickened `s`, a `*hic*`). Text that
/// fit as typed goes out as typed then, instead of failing at the insert
/// after the composer cleared.
fn drunk_body(body: &str, level: u8, seed: u64) -> String {
    let slurred = slur::slur(body, level, seed);
    match slurred.chars().count() > late_core::models::chat_message::BODY_MAX_CHARS {
        true => body.to_string(),
        false => slurred,
    }
}

fn slur_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
}

/// Whether a message body contains anything that looks like a clickable link.
/// Catches `http(s)://`, `www.`, and bare `domain.tld` forms so a link can't slip
/// through without a scheme.
fn contains_link(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    if lower.contains("http://") || lower.contains("https://") || lower.contains("www.") {
        return true;
    }
    LINK_TLDS.iter().any(|tld| {
        lower.match_indices(tld).any(|(i, _)| {
            // Require an alphanumeric host char before the dot and a boundary
            // after the TLD, so "x.com" and "buy.io/now" match but "etc." does not.
            let before = lower[..i].chars().last();
            let after = lower[i + tld.len()..].chars().next();
            before.is_some_and(|c| c.is_alphanumeric())
                && after.is_none_or(|c| !c.is_alphanumeric())
        })
    })
}

fn poll_error_message(error: &anyhow::Error) -> String {
    let text = error.to_string();
    if text.contains("already has an active poll")
        || text.contains("at least two options")
        || text.contains("at most four options")
        || text.contains("too long")
        || text.contains("duration must")
        || text.contains("question is required")
        || text.contains("join the room")
        || text.contains("no longer available")
        || text.contains("invalid poll option")
    {
        service_sentence_case(&text)
    } else {
        "Could not update poll".to_string()
    }
}

fn poll_vote_key(option_position: i32) -> String {
    match option_position {
        1 => "va".to_string(),
        2 => "vb".to_string(),
        3 => "vc".to_string(),
        4 => "vd".to_string(),
        _ => format!("v{option_position}"),
    }
}

fn format_poll_results_message(poll: &ActiveChatPoll) -> String {
    let total_votes = poll
        .options
        .iter()
        .map(|option| option.vote_count.max(0))
        .sum::<i64>();
    let mut lines = vec![
        "---POLL RESULTS---".to_string(),
        poll.poll.question.trim().to_string(),
    ];

    for option in &poll.options {
        let count = option.vote_count.max(0);
        let percent = if total_votes > 0 {
            ((count * 100 + total_votes / 2) / total_votes).clamp(0, 100)
        } else {
            0
        };
        lines.push(format!(
            "{}. {} - {} vote{} ({}%)",
            option.position,
            option.label.trim(),
            count,
            if count == 1 { "" } else { "s" },
            percent
        ));
    }

    match winning_poll_labels(poll, total_votes) {
        PollWinner::None => lines.push("Winner: no votes cast".to_string()),
        PollWinner::One(label) => lines.push(format!("Winner: {label}")),
        PollWinner::Tie(labels) => lines.push(format!("Tie: {}", labels.join(", "))),
    }

    lines.join("\n")
}

enum PollWinner {
    None,
    One(String),
    Tie(Vec<String>),
}

fn winning_poll_labels(poll: &ActiveChatPoll, total_votes: i64) -> PollWinner {
    if total_votes <= 0 {
        return PollWinner::None;
    }
    let winning_count = poll
        .options
        .iter()
        .map(|option| option.vote_count.max(0))
        .max()
        .unwrap_or(0);
    let labels = poll
        .options
        .iter()
        .filter(|option| option.vote_count.max(0) == winning_count)
        .map(|option| option.label.trim().to_string())
        .collect::<Vec<_>>();

    if labels.len() == 1 {
        PollWinner::One(labels.into_iter().next().unwrap_or_default())
    } else {
        PollWinner::Tie(labels)
    }
}

fn service_sentence_case(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    first.to_uppercase().collect::<String>() + chars.as_str()
}

#[derive(Clone)]
struct ChatRefreshSession {
    user_id: Uuid,
    snapshot_tx: watch::Sender<ChatSnapshot>,
    /// Point-to-point delivery for single-recipient events (tail loads,
    /// search results, discover lists). These carry full message payloads;
    /// sending them over the global broadcast would clone them into every
    /// connected session only to be filtered out by all but one.
    event_tx: mpsc::UnboundedSender<ChatEvent>,
}

struct ChatRefreshSessionGuard {
    sessions: Arc<Mutex<HashMap<Uuid, ChatRefreshSession>>>,
    session_id: Uuid,
}

impl Drop for ChatRefreshSessionGuard {
    fn drop(&mut self) {
        self.sessions.lock_recover().remove(&self.session_id);
    }
}

#[derive(Clone, Default)]
pub struct ChatSnapshot {
    pub user_id: Option<Uuid>,
    /// When this snapshot's reads began. Its friend and ignore lists are only
    /// as fresh as that instant, so a session that has already applied a newer
    /// `IgnoreListUpdated`/`FriendListUpdated` must not take them back.
    /// `None` only on the placeholder snapshot the watch channel starts with,
    /// which never carries a user id and so is never applied.
    pub read_started_at: Option<Instant>,
    pub chat_rooms: Vec<(ChatRoom, Vec<ChatMessage>)>,
    pub voice_channels_by_room_id: HashMap<Uuid, VoiceChannel>,
    pub message_reactions: HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
    pub lounge_room_id: Option<Uuid>,
    pub usernames: HashMap<Uuid, String>,
    pub countries: HashMap<Uuid, String>,
    pub unread_counts: HashMap<Uuid, i64>,
    pub room_last_message_at: HashMap<Uuid, Option<DateTime<Utc>>>,
    pub active_polls: HashMap<Uuid, ActiveChatPoll>,
    pub bonsai_glyphs: HashMap<Uuid, String>,
    /// The ladder's marks beside each author's name: the streak's moon and
    /// today's star, as one short string, absent when there is nothing.
    pub ladder_marks: HashMap<Uuid, String>,
    pub chat_badges: HashMap<Uuid, String>,
    pub profile_award_badges: HashMap<Uuid, String>,
    pub ignored_user_ids: Vec<Uuid>,
    pub friend_user_ids: Vec<Uuid>,
    /// Derived owner per private room (see `ChatRoom::owner_ids_for_rooms`).
    /// Only private topic rooms are owned; public rooms answer to the house, so
    /// they are absent here.
    pub room_owner_ids: HashMap<Uuid, Uuid>,
}

#[derive(Clone, Debug)]
pub struct ChatReactionDelta {
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub actor_user_id: Uuid,
    pub icon: String,
    pub action: ChatReactionAction,
    pub previous_icon: Option<String>,
    pub target_user_ids: Option<Vec<Uuid>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatReactionAction {
    React,
    Unreact,
    Replace,
}

impl From<ChatMessageReactionAction> for ChatReactionAction {
    fn from(action: ChatMessageReactionAction) -> Self {
        match action {
            ChatMessageReactionAction::React => Self::React,
            ChatMessageReactionAction::Unreact => Self::Unreact,
            ChatMessageReactionAction::Replace => Self::Replace,
        }
    }
}

#[derive(Clone, Debug)]
pub enum ChatEvent {
    MessageCreated {
        message: ChatMessage,
        target_user_ids: Option<Vec<Uuid>>,
        author_username: Option<String>,
        author_bonsai_glyph: Option<String>,
        author_ladder_marks: Option<String>,
        author_chat_badge: Option<String>,
        author_profile_award_badges: Option<String>,
    },
    MessageEdited {
        message: ChatMessage,
        target_user_ids: Option<Vec<Uuid>>,
        author_username: Option<String>,
        author_bonsai_glyph: Option<String>,
        author_ladder_marks: Option<String>,
        author_chat_badge: Option<String>,
        author_profile_award_badges: Option<String>,
    },
    RoomTailLoaded {
        user_id: Uuid,
        room_id: Uuid,
        messages: Vec<ChatMessage>,
        /// The room's live pins (`headline.rs`), newest first. Not a slice
        /// of `messages`: a pin can be older than the whole tail.
        pinned: Vec<ChatMessage>,
        message_reactions: HashMap<Uuid, Vec<ChatMessageReactionSummary>>,
        /// Gild markers for this page. Absent means ungilded, which is
        /// almost every message.
        message_gilds: HashMap<Uuid, ChatMessageGildSummary>,
        /// GitHub issue links/status for `#bugs` reports on this page.
        message_bug_issues: HashMap<Uuid, BugIssueSummary>,
        usernames: HashMap<Uuid, String>,
        bonsai_glyphs: HashMap<Uuid, String>,
        ladder_marks: HashMap<Uuid, String>,
        chat_badges: HashMap<Uuid, String>,
        profile_award_badges: HashMap<Uuid, String>,
    },
    RoomTailLoadFailed {
        user_id: Uuid,
        room_id: Uuid,
    },
    DiscoverRoomsLoaded {
        user_id: Uuid,
        rooms: Vec<DiscoverRoomItem>,
    },
    DiscoverRoomsFailed {
        user_id: Uuid,
        message: String,
    },
    MessageSearchLoaded {
        user_id: Uuid,
        request_id: Uuid,
        messages: Vec<ChatMessage>,
        usernames: HashMap<Uuid, String>,
    },
    MessageSearchFailed {
        user_id: Uuid,
        request_id: Uuid,
        message: String,
    },
    MessageContextLoaded {
        user_id: Uuid,
        request_id: Uuid,
        message_id: Uuid,
        before: Vec<ChatMessage>,
        after: Vec<ChatMessage>,
        usernames: HashMap<Uuid, String>,
    },
    MessageContextFailed {
        user_id: Uuid,
        request_id: Uuid,
        message_id: Uuid,
    },
    /// One page of the history modal, oldest first. `direction` says which
    /// edge asked for it, so the modal knows which end to splice onto and
    /// which "no more" flag an empty page retires.
    HistoryPageLoaded {
        user_id: Uuid,
        request_id: Uuid,
        direction: HistoryDirection,
        messages: Vec<ChatMessage>,
        usernames: HashMap<Uuid, String>,
    },
    HistoryPageFailed {
        user_id: Uuid,
        request_id: Uuid,
        direction: HistoryDirection,
    },
    /// The opening window for a history modal centered on one message:
    /// `messages` already has the anchor spliced between its two pages, so
    /// the modal never has to stitch them itself.
    HistoryAnchorLoaded {
        user_id: Uuid,
        request_id: Uuid,
        anchor_id: Uuid,
        messages: Vec<ChatMessage>,
        usernames: HashMap<Uuid, String>,
    },
    /// The anchor is gone (hard-deleted) or sits in a room this viewer may
    /// not read. Distinct from `HistoryPageFailed` because it is a settled
    /// answer, not a transient failure worth retrying.
    HistoryAnchorMissing {
        user_id: Uuid,
        request_id: Uuid,
    },
    MessageReactionsUpdated {
        room_id: Uuid,
        message_id: Uuid,
        reactions: Vec<ChatMessageReactionSummary>,
        target_user_ids: Option<Vec<Uuid>>,
    },
    MessageReactionDelta(ChatReactionDelta),
    /// A message's gild marker changed. Carries no `target_user_ids`: gilds
    /// only exist in public rooms, so there is no audience to narrow to.
    /// `summary` is `None` only if the last gild vanished with its message.
    MessageGildsUpdated {
        room_id: Uuid,
        message_id: Uuid,
        summary: Option<ChatMessageGildSummary>,
    },
    /// A `#bugs` report's GitHub issue link or status changed.
    MessageBugIssueUpdated {
        room_id: Uuid,
        message_id: Uuid,
        summary: Option<BugIssueSummary>,
    },
    /// The static took somebody's name (`app/deadchannel/haunt`, stage 2):
    /// this message's author label corrupts on every screen in the room.
    /// Off the Postgres notify like a gild, so every replica, this one
    /// included, hears it one way. Carries no `target_user_ids`: the beat
    /// is only ever put on the wire for a room the sender is in, and a
    /// session that does not hold that room drops it.
    NameHit {
        room_id: Uuid,
        message_id: Uuid,
        seed: u64,
    },
    /// A gild landed. Read by the buyer (what it cost, what is left) and by
    /// the author (who paid, what arrived); everyone else repaints off
    /// `MessageGildsUpdated`.
    GildSucceeded {
        user_id: Uuid,
        message_id: Uuid,
        tier: GildTier,
        buyer_username: String,
        buyer_balance: i64,
        author_user_id: Uuid,
        author_balance: i64,
    },
    /// A gild was refused or failed. Nothing was charged either way.
    GildFailed {
        user_id: Uuid,
        message: String,
    },
    SendSucceeded {
        user_id: Uuid,
        request_id: Uuid,
    },
    SendFailed {
        user_id: Uuid,
        request_id: Uuid,
        message: String,
    },
    EditSucceeded {
        user_id: Uuid,
        request_id: Uuid,
    },
    EditFailed {
        user_id: Uuid,
        request_id: Uuid,
        message: String,
    },
    DmOpened {
        user_id: Uuid,
        room_id: Uuid,
    },
    DmFailed {
        user_id: Uuid,
        message: String,
    },
    OpenProfileResolved {
        user_id: Uuid,
        target_user_id: Uuid,
        target_username: String,
        section: ProfileSection,
    },
    OpenProfileFailed {
        user_id: Uuid,
        message: String,
    },
    OpenSheetResolved {
        user_id: Uuid,
        room_id: Uuid,
        target_user_id: Uuid,
        target_username: String,
        name: String,
        body: String,
    },
    SheetError {
        user_id: Uuid,
        message: String,
    },
    RoomJoined {
        user_id: Uuid,
        room_id: Uuid,
        slug: String,
    },
    GameRoomJoined {
        user_id: Uuid,
        room_id: Uuid,
    },
    RoomFailed {
        user_id: Uuid,
        message: String,
    },
    RoomLeft {
        user_id: Uuid,
        slug: String,
    },
    LeaveFailed {
        user_id: Uuid,
        message: String,
    },
    RoomCreated {
        user_id: Uuid,
        room_id: Uuid,
        slug: String,
    },
    RoomCreateFailed {
        user_id: Uuid,
        message: String,
    },
    PermanentRoomCreated {
        user_id: Uuid,
        slug: String,
    },
    PermanentRoomDeleted {
        user_id: Uuid,
        slug: String,
    },
    RoomFilled {
        user_id: Uuid,
        slug: String,
        users_added: u64,
    },
    AdminFailed {
        user_id: Uuid,
        message: String,
    },
    MessageDeleted {
        user_id: Uuid,
        room_id: Uuid,
        message_id: Uuid,
    },
    DeleteFailed {
        user_id: Uuid,
        message: String,
    },
    IgnoreListUpdated {
        user_id: Uuid,
        ignored_user_ids: Vec<Uuid>,
        message: String,
    },
    FriendListUpdated {
        user_id: Uuid,
        friend_user_ids: Vec<Uuid>,
        target_user_id: Uuid,
        target_username: String,
        message: String,
    },
    RoomMembersListed {
        user_id: Uuid,
        title: String,
        members: Vec<RoomMemberListItem>,
    },
    PublicRoomsListed {
        user_id: Uuid,
        title: String,
        rooms: Vec<String>,
    },
    InviteSucceeded {
        user_id: Uuid,
        room_id: Uuid,
        room_slug: String,
        username: String,
    },
    RoomModSucceeded {
        user_id: Uuid,
        room_slug: String,
        username: String,
        action: RoomModAction,
    },
    RoomInfoUpdated {
        user_id: Uuid,
        room_id: Uuid,
        room_slug: String,
    },
    RoomModFailed {
        user_id: Uuid,
        message: String,
    },
    IgnoreFailed {
        user_id: Uuid,
        message: String,
    },
    FriendFailed {
        user_id: Uuid,
        message: String,
    },
    RoomMembersListFailed {
        user_id: Uuid,
        message: String,
    },
    ReactionOwnersListed {
        user_id: Uuid,
        message_id: Uuid,
        /// Who gilded the message, best tier first; shown above the reactions.
        gilds: Vec<ChatMessageGild>,
        owners: Vec<ChatMessageReactionOwners>,
        usernames: HashMap<Uuid, String>,
    },
    ReactionOwnersListFailed {
        user_id: Uuid,
        message: String,
    },
    PublicRoomsListFailed {
        user_id: Uuid,
        message: String,
    },
    InviteFailed {
        user_id: Uuid,
        message: String,
    },
    ModCommandOutput {
        user_id: Uuid,
        request_id: Uuid,
        lines: Vec<String>,
        success: bool,
    },
    PollUpdated {
        actor_user_id: Uuid,
        room_id: Uuid,
        poll: ActiveChatPoll,
        message: String,
    },
    PollStartAllowed {
        user_id: Uuid,
        room_id: Uuid,
    },
    PollFailed {
        user_id: Uuid,
        message: String,
    },
    GiftSucceeded {
        /// The sender's id.
        user_id: Uuid,
        sender_username: String,
        recipient_id: Uuid,
        recipient_username: String,
        amount: i64,
        sender_balance: i64,
        recipient_balance: i64,
        /// Optional note the sender attached to the gift.
        message: Option<String>,
    },
    GiftFailed {
        user_id: Uuid,
        message: String,
    },
    GrantSucceeded {
        /// The admin who granted.
        user_id: Uuid,
        recipient_id: Uuid,
        recipient_username: String,
        amount: i64,
        recipient_balance: i64,
    },
    GrantFailed {
        user_id: Uuid,
        message: String,
    },
}

/// Where an opened profile modal lands: the top, or scrolled to the chips
/// ledger (`/chips`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileSection {
    Top,
    Chips,
}

/// Result of a successful admin chip grant, returned by `grant_chips`.
struct GrantOutcome {
    recipient_id: Uuid,
    recipient_username: String,
    recipient_balance: i64,
}

/// Result of a successful chip gift, returned by `gift_chips`.
struct GiftOutcome {
    sender_username: String,
    recipient_id: Uuid,
    recipient_username: String,
    sender_balance: i64,
    recipient_balance: i64,
}

impl ChatService {
    pub fn new(db: Db, notification_svc: super::notifications::svc::NotificationService) -> Self {
        let (username_tx, username_rx) = watch::channel(Arc::new(Vec::new()));
        let (evt_tx, _) = broadcast::channel(512);
        let (moderation_event_tx, _) = broadcast::channel(256);
        let (refresh_signal_tx, refresh_signal_rx) = mpsc::unbounded_channel();

        Self {
            db,
            username_tx,
            username_rx,
            evt_tx,
            moderation_event_tx,
            notification_svc,
            active_users: None,
            username_directory: None,
            session_registry: None,
            irc_registry: None,
            moderation_infra: ModerationInfra::default(),
            chip_service: None,
            bug_sync_service: None,
            translation_svc: None,
            gift_cooldowns: Arc::new(Mutex::new(HashMap::new())),
            gild_cooldowns: Arc::new(Mutex::new(HashMap::new())),
            activity: None,
            link_last_sent: Arc::new(Mutex::new(HashMap::new())),
            username_refresh_started: Arc::new(AtomicBool::new(false)),
            refresh_sessions: Arc::new(Mutex::new(HashMap::new())),
            refresh_scheduler_started: Arc::new(AtomicBool::new(false)),
            refresh_signal_tx,
            refresh_signal_rx: Arc::new(Mutex::new(Some(refresh_signal_rx))),
            read_permits: Arc::new(Semaphore::new(READ_PERMITS)),
            system_user_id: Arc::new(Mutex::new(None)),
        }
    }

    /// Put the read-permit semaphore on the dashboard. Called once at
    /// startup.
    pub fn observe_read_permits(&self) {
        metrics::observe_chat_read_permits(self.read_permits.clone(), READ_PERMITS);
    }

    /// Publish the #lounge feed bot's id. Called once at startup by
    /// `activity::lounge::start_lounge_feed_task`, which owns ensuring the row.
    pub fn set_system_user_id(&self, user_id: Uuid) {
        *self.system_user_id.lock_recover() = Some(user_id);
    }

    fn system_user_id(&self) -> Option<Uuid> {
        *self.system_user_id.lock_recover()
    }

    pub fn new_with_active_users(
        db: Db,
        notification_svc: super::notifications::svc::NotificationService,
        active_users: ActiveUsers,
    ) -> Self {
        let mut service = Self::new(db, notification_svc);
        service.active_users = Some(active_users);
        service
    }

    pub fn with_session_registry(mut self, session_registry: SessionRegistry) -> Self {
        self.session_registry = Some(session_registry);
        self
    }

    pub fn with_irc_registry(mut self, irc_registry: IrcRegistry) -> Self {
        self.irc_registry = Some(irc_registry);
        self
    }

    pub fn with_username_directory(mut self, username_directory: UsernameDirectory) -> Self {
        self.username_directory = Some(username_directory);
        self
    }

    pub fn with_force_admin(mut self, force_admin: bool) -> Self {
        self.moderation_infra = self.moderation_infra.with_force_admin(force_admin);
        self
    }

    pub fn with_moderation_infra(mut self, moderation_infra: ModerationInfra) -> Self {
        self.moderation_infra = moderation_infra;
        self
    }

    pub fn with_activity(
        mut self,
        activity: crate::app::activity::publisher::ActivityPublisher,
    ) -> Self {
        self.activity = Some(activity);
        self
    }

    pub fn with_chip_service(mut self, chip_service: ChipService) -> Self {
        self.chip_service = Some(chip_service);
        self
    }

    pub fn with_bug_sync_service(
        mut self,
        bug_sync_service: Option<crate::app::bugsync::svc::BugSyncService>,
    ) -> Self {
        self.bug_sync_service = bug_sync_service;
        self
    }

    pub fn with_translation_service(
        mut self,
        translation_svc: crate::app::ai::translate::TranslationService,
    ) -> Self {
        self.translation_svc = Some(translation_svc);
        self
    }

    pub fn subscribe_usernames(&self) -> watch::Receiver<Arc<Vec<String>>> {
        self.ensure_username_refresh_task();
        self.username_rx.clone()
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<ChatEvent> {
        self.evt_tx.subscribe()
    }

    pub fn subscribe_moderation_events(&self) -> broadcast::Receiver<ModerationEvent> {
        self.moderation_event_tx.subscribe()
    }

    pub fn start_poll_finalizer_recovery_task(&self) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(
            async move {
                if let Err(e) = service.finalize_expired_poll_batch().await {
                    late_core::error_span!(
                        "chat_poll_finalizer_recovery_failed",
                        error = ?e,
                        "failed to recover expired chat polls"
                    );
                }

                let mut interval = tokio::time::interval(POLL_FINALIZER_RECOVERY_INTERVAL);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                interval.tick().await;

                loop {
                    interval.tick().await;
                    if let Err(e) = service.finalize_expired_poll_batch().await {
                        late_core::error_span!(
                            "chat_poll_finalizer_recovery_failed",
                            error = ?e,
                            "failed to recover expired chat polls"
                        );
                    }
                }
            }
            .instrument(info_span!("chat.poll_finalizer_recovery")),
        )
    }

    fn moderation_session_effects(&self) -> ModerationSessionEffects {
        ModerationSessionEffects::new(
            self.active_users.clone(),
            self.username_directory.clone(),
            self.session_registry.clone(),
            self.irc_registry.clone(),
        )
    }

    pub fn run_mod_command_task(
        &self,
        user_id: Uuid,
        permissions: Permissions,
        request_id: Uuid,
        command: String,
    ) {
        let service = self.clone();
        let span = info_span!(
            "chat.run_mod_command_task",
            user_id = %user_id,
            request_id = %request_id
        );
        tokio::spawn(
            async move {
                let moderation = service.moderation_service();
                let (success, lines) =
                    match moderation.run_command(user_id, permissions, &command).await {
                        Ok(lines) => (true, lines),
                        Err(e) => (false, vec![format!("error: {e}")]),
                    };
                let _ = service.evt_tx.send(ChatEvent::ModCommandOutput {
                    user_id,
                    request_id,
                    lines,
                    success,
                });
            }
            .instrument(span),
        );
    }

    pub(crate) async fn run_mod_command(
        &self,
        user_id: Uuid,
        permissions: Permissions,
        command: &str,
    ) -> Result<Vec<String>> {
        self.moderation_service()
            .run_command(user_id, permissions, command)
            .await
    }

    fn moderation_service(&self) -> ModerationService {
        ModerationService::new(
            self.db.clone(),
            self.moderation_session_effects(),
            self.moderation_event_tx.clone(),
            self.moderation_infra.clone(),
            self.clone(),
        )
    }

    /// Awaited reply path for IRC room moderation, preserving the joined
    /// room's identity instead of resolving its potentially shared slug.
    pub(crate) async fn run_room_mod_command(
        &self,
        user_id: Uuid,
        permissions: Permissions,
        request: RoomModRequest,
    ) -> Result<Vec<String>> {
        self.moderation_service()
            .room_command(user_id, permissions, request)
            .await
            .map(|done| done.messages)
    }

    /// Rebuild the mention-autocomplete name list.
    ///
    /// This reads the process-wide `UsernameDirectory` rather than the DB. That
    /// directory already holds every username, and it is written through on
    /// login, profile save, mod rename, and account delete, so autocomplete is
    /// fresher this way than the scan ever was. The scan it replaces
    /// (`SELECT username FROM users ... ORDER BY username`, all 14k rows every
    /// 30 s) was 1.9% of all database execution time on its own, purely to
    /// re-fetch data already in memory. The DB arm remains for constructions
    /// with no directory attached, such as tests.
    async fn refresh_username_directory(&self) -> Result<()> {
        let usernames = match &self.username_directory {
            Some(directory) => {
                let mut names: Vec<String> = crate::usernames::snapshot(directory)
                    .values()
                    .filter(|name| !name.trim().is_empty())
                    .cloned()
                    .collect();
                // The DB arm sorts under the C collation, which is byte order.
                names.sort();
                names
            }
            None => {
                let client = self.db.get().await?;
                User::list_all_usernames(&client).await?
            }
        };
        let _ = self.username_tx.send(Arc::new(usernames));
        Ok(())
    }

    fn ensure_username_refresh_task(&self) {
        if self
            .username_refresh_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let service = self.clone();
        tokio::spawn(
            async move {
                if let Err(e) = service.refresh_username_directory().await {
                    late_core::error_span!(
                        "chat_username_directory_refresh_failed",
                        error = ?e,
                        "chat username directory refresh failed"
                    );
                }

                let mut interval = tokio::time::interval(USERNAME_DIRECTORY_TTL);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                interval.tick().await;

                loop {
                    interval.tick().await;
                    if let Err(e) = service.refresh_username_directory().await {
                        late_core::error_span!(
                            "chat_username_directory_refresh_failed",
                            error = ?e,
                            "chat username directory refresh failed"
                        );
                    }
                }
            }
            .instrument(info_span!("chat.username_directory_refresh_loop")),
        );
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id))]
    async fn build_chat_snapshot(&self, user_id: Uuid) -> Result<ChatSnapshot> {
        // Stamped before the permit wait, not after: time spent queueing for a
        // read slot is time this snapshot spends going stale.
        let read_started_at = Some(Instant::now());
        let _permit = self.read_permits.acquire().await?;
        let client = self.db.get().await?;

        // Two pipelined rounds rather than eight serial round trips.
        // tokio-postgres pipelines concurrent queries on one connection, so
        // each round costs about one round trip instead of one per query.
        // Postgres still executes them in order, so this buys latency, not
        // server CPU; latency is what bounds `refresh_registered_sessions`,
        // which walks every live session in turn.
        let (room_state, friends_and_ignored) = tokio::join!(
            ChatRoom::list_for_user_with_state(&client, user_id),
            User::friend_and_ignored_user_ids(&client, user_id),
        );
        let UserRoomState {
            rooms,
            last_message_at: room_last_message_at,
            unread_counts,
        } = room_state?;
        let (friend_user_ids, ignored_user_ids) = friends_and_ignored?;

        let room_ids: Vec<Uuid> = rooms.iter().map(|room| room.id).collect();
        let lounge_room_id = rooms
            .iter()
            .find(|room| match room.kind {
                RoomKind::Lounge => room.slug.as_deref() == Some("lounge"),
                RoomKind::Language
                | RoomKind::Topic(_)
                | RoomKind::Dm
                | RoomKind::Game(_)
                | RoomKind::Deadchannel
                | RoomKind::Nightcap => false,
            })
            .map(|room| room.id);

        let mut visible_user_ids = vec![user_id];
        for room in &rooms {
            match room.kind {
                RoomKind::Dm => {
                    if let Some(id) = room.dm_user_a {
                        visible_user_ids.push(id);
                    }
                    if let Some(id) = room.dm_user_b {
                        visible_user_ids.push(id);
                    }
                }
                RoomKind::Lounge
                | RoomKind::Language
                | RoomKind::Topic(_)
                | RoomKind::Game(_)
                | RoomKind::Deadchannel
                | RoomKind::Nightcap => {}
            }
        }
        visible_user_ids.extend(friend_user_ids.iter().copied());
        visible_user_ids.sort();
        visible_user_ids.dedup();
        let private_room_ids: Vec<Uuid> = rooms
            .iter()
            .filter(|room| match room.kind {
                RoomKind::Topic(RoomVisibility::Private) => true,
                RoomKind::Lounge
                | RoomKind::Language
                | RoomKind::Topic(RoomVisibility::Public)
                | RoomKind::Dm
                | RoomKind::Game(_)
                | RoomKind::Deadchannel
                | RoomKind::Nightcap => false,
            })
            .map(|room| room.id)
            .collect();

        // Round two: everything that needed the room and friend sets. Joined
        // rather than try_join'd so each failure keeps its own handling, and
        // so a poll failure stays non-fatal to the rest of the snapshot.
        let (voice_channels_by_room_id, active_polls, author_metadata, room_owner_ids) = tokio::join!(
            VoiceChannel::enabled_for_chat_rooms(&client, &room_ids),
            chat_poll::list_active_polls_for_rooms(&client, user_id, &room_ids),
            Self::load_chat_author_metadata(&client, &visible_user_ids),
            ChatRoom::owner_ids_for_rooms(&client, &private_room_ids),
        );
        let voice_channels_by_room_id = voice_channels_by_room_id?;
        // The only failure in this snapshot that is not fatal: a room's poll
        // is decoration, so a poll read that fails costs the poll, not the
        // chat. Every other arm propagates.
        let active_polls = match active_polls {
            Ok(polls) => polls,
            Err(error) => {
                tracing::warn!(error = ?error, user_id = %user_id, "failed to load active chat polls");
                HashMap::new()
            }
        };
        let author_metadata = author_metadata?;
        let room_owner_ids = room_owner_ids?;

        let rooms = rooms.into_iter().map(|chat| (chat, Vec::new())).collect();

        Ok(ChatSnapshot {
            user_id: Some(user_id),
            read_started_at,
            chat_rooms: rooms,
            voice_channels_by_room_id,
            message_reactions: HashMap::new(),
            lounge_room_id,
            usernames: author_metadata.usernames,
            countries: HashMap::new(),
            unread_counts,
            room_last_message_at,
            active_polls,
            bonsai_glyphs: author_metadata.bonsai_glyphs,
            ladder_marks: author_metadata.ladder_marks,
            chat_badges: author_metadata.chat_badges,
            profile_award_badges: author_metadata.profile_award_badges,
            ignored_user_ids,
            friend_user_ids,
            room_owner_ids,
        })
    }

    async fn load_chat_author_metadata(
        client: &tokio_postgres::Client,
        user_ids: &[Uuid],
    ) -> Result<ChatAuthorMaps> {
        if user_ids.is_empty() {
            return Ok(ChatAuthorMaps::default());
        }

        // The ladder's marks are read on the UTC day the label is built
        // for: a star is today's only, and the moon goes the day after a
        // run breaks. Both ride every author metadata load, so they are
        // never staler than the badges beside them. The three reads are
        // independent, so they share one round trip on the connection.
        let today = Utc::now().date_naive();
        let (metadata, streaks, starred) = tokio::try_join!(
            User::list_chat_author_metadata(client, user_ids),
            list_daily_streak_snapshots(client, user_ids, today),
            list_starred_on(client, user_ids, today),
        )?;

        let mut maps = ChatAuthorMaps {
            usernames: HashMap::with_capacity(metadata.len()),
            bonsai_glyphs: HashMap::new(),
            ladder_marks: HashMap::new(),
            chat_badges: HashMap::new(),
            profile_award_badges: HashMap::new(),
        };
        for user_id in user_ids {
            if let Some(marks) = ladder_marks(streaks.get(user_id), starred.contains(user_id)) {
                maps.ladder_marks.insert(*user_id, marks);
            }
        }
        for item in metadata {
            if !item.username.trim().is_empty() {
                maps.usernames.insert(item.user_id, item.username);
            }

            if let Some(glyph) = item
                .bonsai_badge_glyph
                .as_deref()
                .filter(|glyph| !glyph.is_empty())
            {
                maps.bonsai_glyphs.insert(item.user_id, glyph.to_string());
            }

            if let Some(badge) = chat_author_badge(item.chat_flag, item.chat_badge) {
                maps.chat_badges.insert(item.user_id, badge);
            }
            if let Some(badge) = item
                .profile_award_badges
                .filter(|badge| !badge.trim().is_empty())
            {
                maps.profile_award_badges.insert(item.user_id, badge);
            }
        }

        Ok(maps)
    }
}

#[derive(Default)]
struct ChatAuthorMaps {
    usernames: HashMap<Uuid, String>,
    bonsai_glyphs: HashMap<Uuid, String>,
    ladder_marks: HashMap<Uuid, String>,
    chat_badges: HashMap<Uuid, String>,
    profile_award_badges: HashMap<Uuid, String>,
}

/// What the ladder may add to a name: the streak's moon, then today's
/// star, a space between them when both show (glued, `●✦` reads as one
/// smudge). At most three single-width cells, and nothing at all for most
/// people, so the label's budget holds.
fn ladder_marks(streak: Option<&DailyStreakSnapshot>, starred_today: bool) -> Option<String> {
    let moon = streak
        .and_then(|s| StreakMark::for_days(s.consecutive_days))
        .map(StreakMark::glyph);
    match (moon, starred_today) {
        (Some(moon), true) => Some(format!("{moon} {STAR_GLYPH}")),
        (Some(moon), false) => Some(moon.to_string()),
        (None, true) => Some(STAR_GLYPH.to_string()),
        (None, false) => None,
    }
}

fn chat_author_badge(flag: Option<String>, badge: Option<String>) -> Option<String> {
    let joined = [flag, badge]
        .into_iter()
        .flatten()
        .filter(|value| !value.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!joined.is_empty()).then_some(joined)
}

impl ChatService {
    async fn list_all_discover_rooms(
        client: &tokio_postgres::Client,
    ) -> Result<Vec<DiscoverRoomItem>> {
        let rows = ChatRoom::list_discover_public_topic_rooms(client).await?;

        Ok(rows
            .into_iter()
            .map(|row| DiscoverRoomItem {
                room_id: row.room_id,
                slug: row.slug,
                topic: row.topic,
                member_count: row.member_count,
                message_count: row.message_count,
                last_message_at: row.last_message_at,
                recent: Vec::new(),
            })
            .collect())
    }

    fn ensure_refresh_scheduler(&self) {
        if self
            .refresh_scheduler_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let service = self.clone();
        let mut refresh_signal_rx = self
            .refresh_signal_rx
            .lock_recover()
            .take()
            .expect("chat refresh scheduler receiver missing");
        tokio::spawn(
            async move {
                let mut interval = tokio::time::interval(CHAT_REFRESH_INTERVAL);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                interval.tick().await;

                loop {
                    tokio::select! {
                        _ = interval.tick() => {
                            service.refresh_registered_sessions().await;
                        }
                        Some(session_id) = refresh_signal_rx.recv() => {
                            service.refresh_registered_session(session_id).await;
                        }
                    }
                }
            }
            .instrument(info_span!("chat.refresh_scheduler")),
        );
    }

    async fn refresh_registered_sessions(&self) {
        let sessions: Vec<ChatRefreshSession> = self
            .refresh_sessions
            .lock_recover()
            .values()
            .cloned()
            .collect();

        for session in sessions {
            self.refresh_session(session).await;
        }
    }

    async fn refresh_registered_session(&self, session_id: Uuid) {
        let session = self
            .refresh_sessions
            .lock_recover()
            .get(&session_id)
            .cloned();
        if let Some(session) = session {
            self.refresh_session(session).await;
        }
    }

    async fn refresh_session(&self, session: ChatRefreshSession) {
        match self.build_chat_snapshot(session.user_id).await {
            Ok(snapshot) => {
                let _ = session.snapshot_tx.send(snapshot);
            }
            Err(e) => {
                late_core::error_span!(
                    "chat_refresh_failed",
                    user_id = %session.user_id,
                    error = ?e,
                    "chat service refresh failed"
                );
            }
        }
    }

    pub fn start_user_refresh_task(
        &self,
        user_id: Uuid,
        room_rx: watch::Receiver<Option<Uuid>>,
    ) -> (
        watch::Receiver<ChatSnapshot>,
        mpsc::UnboundedReceiver<ChatEvent>,
        mpsc::UnboundedSender<()>,
        tokio::task::AbortHandle,
    ) {
        self.ensure_refresh_scheduler();

        let session_id = Uuid::now_v7();
        let (snapshot_tx, snapshot_rx) = watch::channel(ChatSnapshot::default());
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (force_refresh_tx, mut force_refresh_rx) = mpsc::unbounded_channel();
        let initial_room_id = *room_rx.borrow();
        self.refresh_sessions.lock_recover().insert(
            session_id,
            ChatRefreshSession {
                user_id,
                snapshot_tx,
                event_tx,
            },
        );
        let _ = self.refresh_signal_tx.send(session_id);

        let sessions = self.refresh_sessions.clone();
        let refresh_signal_tx = self.refresh_signal_tx.clone();
        let mut room_rx = room_rx;
        let handle = tokio::spawn(
            async move {
                let _guard = ChatRefreshSessionGuard {
                    sessions: sessions.clone(),
                    session_id,
                };
                let mut last_selected_room_id = initial_room_id;

                loop {
                    tokio::select! {
                        changed = room_rx.changed() => {
                            if changed.is_err() {
                                break;
                            }

                            let selected_room_id = *room_rx.borrow_and_update();
                            if selected_room_id == last_selected_room_id {
                                continue;
                            }
                            last_selected_room_id = selected_room_id;
                            let _ = refresh_signal_tx.send(session_id);
                        }
                        Some(()) = force_refresh_rx.recv() => {
                            let _ = refresh_signal_tx.send(session_id);
                        }
                    }
                }
            }
            .instrument(info_span!("chat.refresh_registration", user_id = %user_id, session_id = %session_id)),
        );
        (
            snapshot_rx,
            event_rx,
            force_refresh_tx,
            handle.abort_handle(),
        )
    }

    /// Deliver a single-recipient event to every registered session of
    /// `user_id` (a user can hold several SSH sessions). Events for users
    /// with no live session are dropped, same as an unobserved broadcast.
    fn send_user_event(&self, user_id: Uuid, event: ChatEvent) {
        let sessions: Vec<mpsc::UnboundedSender<ChatEvent>> = self
            .refresh_sessions
            .lock_recover()
            .values()
            .filter(|session| session.user_id == user_id)
            .map(|session| session.event_tx.clone())
            .collect();
        // Common case is one session; move the payload instead of cloning it.
        if sessions.len() == 1 {
            let _ = sessions[0].send(event);
            return;
        }
        for session in &sessions {
            let _ = session.send(event.clone());
        }
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id))]
    pub async fn auto_join_public_rooms(&self, user_id: Uuid) -> Result<u64> {
        let client = self.db.get().await?;
        let joined = ChatRoomMember::auto_join_public_rooms(&client, user_id).await?;
        Ok(joined)
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id, room_id = %room_id))]
    /// A session that has just left the room marks nothing: the `UPDATE` is
    /// scoped to the membership row, so no row means no cursor to move.
    async fn mark_room_read(&self, user_id: Uuid, room_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        ChatRoomMember::mark_read_now(&client, room_id, user_id).await?;
        Ok(())
    }

    pub fn mark_room_read_task(&self, user_id: Uuid, room_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                if let Err(e) = service.mark_room_read(user_id, room_id).await {
                    late_core::error_span!(
                        "chat_mark_read_failed",
                        error = ?e,
                        "failed to mark room read"
                    );
                }
            }
            .instrument(info_span!(
                "chat.mark_room_read_task",
                user_id = %user_id,
                room_id = %room_id
            )),
        );
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id, room_id = %room_id))]
    async fn load_room_tail(&self, user_id: Uuid, room_id: Uuid) -> Result<RoomTailLoad> {
        let _permit = self.read_permits.acquire().await?;
        let client = self.db.get().await?;
        let is_member = ChatRoomMember::is_member(&client, room_id, user_id).await?;
        if !is_member {
            return Ok(RoomTailLoad::NotAMember);
        }
        // The tail deliberately carries no read cursor. It used to, and the
        // session drew its `new messages` divider from it, which made a room
        // being *opened* on any one of the account's sessions rewrite the
        // divider on all of them (`send_user_event` fans out per user), from a
        // cursor read before that session's own mark had committed. The
        // divider is now this session's AFK line and nothing over the wire
        // can move it.
        let messages = ChatMessage::list_recent(&client, room_id, HISTORY_LIMIT).await?;
        // Read apart from the tail: on a busy night a headline that is
        // still pinned can be further back than the newest `HISTORY_LIMIT`
        // messages.
        let pinned = ChatMessage::list_pinned(&client, room_id, Utc::now(), PINNED_LIMIT).await?;
        let message_ids: Vec<Uuid> = messages.iter().map(|message| message.id).collect();
        let author_ids: Vec<Uuid> = messages.iter().map(|message| message.user_id).collect();
        let message_reactions =
            ChatMessageReaction::list_summaries_for_messages(&client, &message_ids).await?;
        let message_gilds =
            ChatMessageGild::list_summaries_for_messages(&client, &message_ids).await?;
        let is_bugs_room = ChatRoom::get(&client, room_id)
            .await?
            .is_some_and(|room| ReportKind::for_room(&room) == Some(ReportKind::Bug));
        let message_bug_issues = if is_bugs_room {
            BugIssue::summaries_for_messages(&client, &message_ids).await?
        } else {
            HashMap::new()
        };
        let author_metadata = Self::load_chat_author_metadata(&client, &author_ids).await?;

        self.send_user_event(
            user_id,
            ChatEvent::RoomTailLoaded {
                user_id,
                room_id,
                messages,
                pinned,
                message_reactions,
                message_gilds,
                message_bug_issues,
                usernames: author_metadata.usernames,
                bonsai_glyphs: author_metadata.bonsai_glyphs,
                ladder_marks: author_metadata.ladder_marks,
                chat_badges: author_metadata.chat_badges,
                profile_award_badges: author_metadata.profile_award_badges,
            },
        );
        Ok(RoomTailLoad::Loaded)
    }

    pub fn load_room_tail_task(&self, user_id: Uuid, room_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                match service.load_room_tail(user_id, room_id).await {
                    Ok(RoomTailLoad::Loaded) => {}
                    // The expected race: the session asked just as it left.
                    Ok(RoomTailLoad::NotAMember) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::RoomTailLoadFailed { user_id, room_id },
                        );
                        tracing::warn!("chat room tail refused: not a member");
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::RoomTailLoadFailed { user_id, room_id },
                        );
                        late_core::error_span!(
                            "chat_load_room_tail_failed",
                            error = ?e,
                            "failed to load chat room tail"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.load_room_tail_task",
                user_id = %user_id,
                room_id = %room_id
            )),
        );
    }

    #[tracing::instrument(skip(self, query, exclude_user_ids), fields(user_id = %user_id))]
    async fn search_messages(
        &self,
        user_id: Uuid,
        room_id: Option<Uuid>,
        query: String,
        exclude_user_ids: Vec<Uuid>,
    ) -> Result<(Vec<ChatMessage>, HashMap<Uuid, String>)> {
        if query.chars().count() < SEARCH_MIN_CHARS {
            anyhow::bail!("search query too short");
        }
        let _permit = self.read_permits.acquire().await?;
        let client = self.db.get().await?;
        let messages = ChatMessage::search_for_user(
            &client,
            user_id,
            &query,
            room_id,
            &exclude_user_ids,
            SEARCH_RESULTS_LIMIT,
        )
        .await?;
        let author_ids: Vec<Uuid> = messages.iter().map(|message| message.user_id).collect();
        let usernames = User::list_usernames_by_ids(&client, &author_ids).await?;
        Ok((messages, usernames))
    }

    /// Load up to `SEARCH_CONTEXT_EACH_SIDE` messages either side of a search
    /// hit (`MessageContextLoaded`, user-targeted, keyed by request id) for
    /// the modal's detail-pane context window. Read scoping, activity lines
    /// and the caller's ignored users are all handled inside
    /// `list_page_for_viewer`; an unreadable room yields an empty window.
    #[allow(clippy::too_many_arguments)]
    pub fn load_message_context_task(
        &self,
        user_id: Uuid,
        request_id: Uuid,
        room_id: Uuid,
        message_id: Uuid,
        created: DateTime<Utc>,
        exclude_user_ids: Vec<Uuid>,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result: Result<MessageContext> = async {
                    let _permit = service.read_permits.acquire().await?;
                    let client = service.db.get().await?;
                    let (before, after) = ChatMessage::list_around(
                        &client,
                        room_id,
                        user_id,
                        created,
                        message_id,
                        &exclude_user_ids,
                        SEARCH_CONTEXT_EACH_SIDE,
                    )
                    .await?;
                    let author_ids: Vec<Uuid> = before
                        .iter()
                        .chain(after.iter())
                        .map(|message| message.user_id)
                        .collect();
                    let usernames = User::list_usernames_by_ids(&client, &author_ids).await?;
                    Ok((before, after, usernames))
                }
                .await;
                match result {
                    Ok((before, after, usernames)) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageContextLoaded {
                                user_id,
                                request_id,
                                message_id,
                                before,
                                after,
                                usernames,
                            },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageContextFailed {
                                user_id,
                                request_id,
                                message_id,
                            },
                        );
                        late_core::error_span!(
                            "chat_message_context_failed",
                            error = ?e,
                            "failed to load chat message context"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.load_message_context_task",
                user_id = %user_id,
                message_id = %message_id
            )),
        );
    }

    /// Load one page of room history for the history modal
    /// (`HistoryPageLoaded`, user-targeted, keyed by request id). `cursor` is
    /// the edge message the page walks away from, `None` for the first page
    /// at the room tail. Read scoping lives in `list_page_for_viewer`, so an
    /// unreadable room comes back as an empty page rather than an error.
    #[allow(clippy::too_many_arguments)]
    pub fn load_history_page_task(
        &self,
        user_id: Uuid,
        request_id: Uuid,
        room_id: Uuid,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        direction: HistoryDirection,
        exclude_user_ids: Vec<Uuid>,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result: Result<HistoryPage> = async {
                    let _permit = service.read_permits.acquire().await?;
                    let client = service.db.get().await?;
                    let messages = ChatMessage::list_page_for_viewer(
                        &client,
                        room_id,
                        user_id,
                        cursor,
                        direction,
                        &exclude_user_ids,
                        HISTORY_PAGE_SIZE,
                    )
                    .await?;
                    let author_ids: Vec<Uuid> =
                        messages.iter().map(|message| message.user_id).collect();
                    let usernames = User::list_usernames_by_ids(&client, &author_ids).await?;
                    Ok((messages, usernames))
                }
                .await;
                match result {
                    Ok((messages, usernames)) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryPageLoaded {
                                user_id,
                                request_id,
                                direction,
                                messages,
                                usernames,
                            },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryPageFailed {
                                user_id,
                                request_id,
                                direction,
                            },
                        );
                        late_core::error_span!(
                            "chat_history_page_failed",
                            error = ?e,
                            "failed to load chat history page"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.load_history_page_task",
                user_id = %user_id,
                room_id = %room_id
            )),
        );
    }

    /// Load the opening window for a history modal centered on `message_id`:
    /// the anchor itself plus a page either side, spliced into one
    /// chronological run (`HistoryAnchorLoaded`). Resolving the anchor here
    /// rather than passing it in from the caller keeps the one case that has
    /// no answer (a hard-deleted message, or a room this viewer cannot read)
    /// in a single place (`HistoryAnchorMissing`). The room is the anchor's
    /// own; taking a separate room id would only make a mismatched pair
    /// representable.
    pub fn load_history_anchor_task(
        &self,
        user_id: Uuid,
        request_id: Uuid,
        message_id: Uuid,
        exclude_user_ids: Vec<Uuid>,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result: Result<Option<HistoryPage>> = async {
                    let _permit = service.read_permits.acquire().await?;
                    let client = service.db.get().await?;
                    let Some(anchor) =
                        ChatMessage::get_for_viewer(&client, message_id, user_id).await?
                    else {
                        return Ok(None);
                    };
                    let (before, after) = ChatMessage::list_around(
                        &client,
                        anchor.room_id,
                        user_id,
                        anchor.created,
                        anchor.id,
                        &exclude_user_ids,
                        HISTORY_PAGE_SIZE,
                    )
                    .await?;
                    // The anchor is spliced in unconditionally: the viewer
                    // asked for this message by name, so it shows even when
                    // the page filters would have dropped it (an ignored
                    // author, an activity line).
                    let mut messages = before;
                    messages.push(anchor);
                    messages.extend(after);
                    let author_ids: Vec<Uuid> =
                        messages.iter().map(|message| message.user_id).collect();
                    let usernames = User::list_usernames_by_ids(&client, &author_ids).await?;
                    Ok(Some((messages, usernames)))
                }
                .await;
                match result {
                    Ok(Some((messages, usernames))) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryAnchorLoaded {
                                user_id,
                                request_id,
                                anchor_id: message_id,
                                messages,
                                usernames,
                            },
                        );
                    }
                    Ok(None) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryAnchorMissing {
                                user_id,
                                request_id,
                            },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryPageFailed {
                                user_id,
                                request_id,
                                direction: HistoryDirection::Older,
                            },
                        );
                        late_core::error_span!(
                            "chat_history_anchor_failed",
                            error = ?e,
                            "failed to load chat history anchor"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.load_history_anchor_task",
                user_id = %user_id,
                message_id = %message_id
            )),
        );
    }

    /// Open the history modal at the room's first unread message: resolve
    /// the oldest message past `cutoff` by someone else, then load a page
    /// either side of it and answer with the anchor pipeline
    /// (`HistoryAnchorLoaded`). When nothing past the cutoff survives the
    /// page filters (deleted since, ignored authors, activity lines) the
    /// answer degrades to a plain tail page (`HistoryPageLoaded`) under the
    /// same request id, so the modal opens at the newest messages exactly
    /// like a `/history` on a caught-up room.
    pub fn load_history_unread_task(
        &self,
        user_id: Uuid,
        request_id: Uuid,
        room_id: Uuid,
        cutoff: DateTime<Utc>,
        exclude_user_ids: Vec<Uuid>,
    ) {
        // The two ways this open can land; both carry a full page run.
        enum UnreadOpen {
            Anchor(Uuid, HistoryPage),
            Tail(HistoryPage),
        }
        let service = self.clone();
        tokio::spawn(
            async move {
                let result: Result<UnreadOpen> = async {
                    let _permit = service.read_permits.acquire().await?;
                    let client = service.db.get().await?;
                    let Some(anchor) = ChatMessage::first_unread_after(
                        &client,
                        room_id,
                        user_id,
                        cutoff,
                        &exclude_user_ids,
                    )
                    .await?
                    else {
                        let messages = ChatMessage::list_page_for_viewer(
                            &client,
                            room_id,
                            user_id,
                            None,
                            HistoryDirection::Older,
                            &exclude_user_ids,
                            HISTORY_PAGE_SIZE,
                        )
                        .await?;
                        let author_ids: Vec<Uuid> =
                            messages.iter().map(|message| message.user_id).collect();
                        let usernames = User::list_usernames_by_ids(&client, &author_ids).await?;
                        return Ok(UnreadOpen::Tail((messages, usernames)));
                    };
                    let (before, after) = ChatMessage::list_around(
                        &client,
                        room_id,
                        user_id,
                        anchor.created,
                        anchor.id,
                        &exclude_user_ids,
                        HISTORY_PAGE_SIZE,
                    )
                    .await?;
                    let anchor_id = anchor.id;
                    let mut messages = before;
                    messages.push(anchor);
                    messages.extend(after);
                    let author_ids: Vec<Uuid> =
                        messages.iter().map(|message| message.user_id).collect();
                    let usernames = User::list_usernames_by_ids(&client, &author_ids).await?;
                    Ok(UnreadOpen::Anchor(anchor_id, (messages, usernames)))
                }
                .await;
                match result {
                    Ok(UnreadOpen::Anchor(anchor_id, (messages, usernames))) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryAnchorLoaded {
                                user_id,
                                request_id,
                                anchor_id,
                                messages,
                                usernames,
                            },
                        );
                    }
                    Ok(UnreadOpen::Tail((messages, usernames))) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryPageLoaded {
                                user_id,
                                request_id,
                                direction: HistoryDirection::Older,
                                messages,
                                usernames,
                            },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::HistoryPageFailed {
                                user_id,
                                request_id,
                                direction: HistoryDirection::Older,
                            },
                        );
                        late_core::error_span!(
                            "chat_history_unread_failed",
                            error = ?e,
                            "failed to load chat history at first unread"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.load_history_unread_task",
                user_id = %user_id,
                room_id = %room_id
            )),
        );
    }

    /// Fetch one membership-gated message as a single-hit search result
    /// (`MessageSearchLoaded`). Backs the Mentions fallback: previewing a
    /// mention whose message is older than the loaded room history.
    pub fn load_message_preview_task(&self, user_id: Uuid, request_id: Uuid, message_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result: Result<Option<(ChatMessage, HashMap<Uuid, String>)>> = async {
                    let _permit = service.read_permits.acquire().await?;
                    let client = service.db.get().await?;
                    let Some(message) =
                        ChatMessage::get_for_viewer(&client, message_id, user_id).await?
                    else {
                        return Ok(None);
                    };
                    let usernames =
                        User::list_usernames_by_ids(&client, &[message.user_id]).await?;
                    Ok(Some((message, usernames)))
                }
                .await;
                match result {
                    Ok(Some((message, usernames))) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageSearchLoaded {
                                user_id,
                                request_id,
                                messages: vec![message],
                                usernames,
                            },
                        );
                    }
                    Ok(None) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageSearchFailed {
                                user_id,
                                request_id,
                                message: "message is no longer available".to_string(),
                            },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageSearchFailed {
                                user_id,
                                request_id,
                                message: "preview failed, try again".to_string(),
                            },
                        );
                        late_core::error_span!(
                            "chat_message_preview_failed",
                            error = ?e,
                            "failed to load chat message preview"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.load_message_preview_task",
                user_id = %user_id,
                message_id = %message_id
            )),
        );
    }

    /// Fire-and-forget message search. Results come back as a user-targeted
    /// `MessageSearchLoaded` keyed by `request_id`; consumers drop results
    /// whose request id is no longer current (latest wins).
    pub fn search_messages_task(
        &self,
        user_id: Uuid,
        request_id: Uuid,
        room_id: Option<Uuid>,
        query: String,
        exclude_user_ids: Vec<Uuid>,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                match service
                    .search_messages(user_id, room_id, query, exclude_user_ids)
                    .await
                {
                    Ok((messages, usernames)) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageSearchLoaded {
                                user_id,
                                request_id,
                                messages,
                                usernames,
                            },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::MessageSearchFailed {
                                user_id,
                                request_id,
                                message: "search failed, try again".to_string(),
                            },
                        );
                        late_core::error_span!(
                            "chat_search_messages_failed",
                            error = ?e,
                            "failed to search chat messages"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.search_messages_task",
                user_id = %user_id,
                request_id = %request_id
            )),
        );
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id))]
    async fn list_discover_rooms(&self, user_id: Uuid) -> Result<Vec<DiscoverRoomItem>> {
        let _permit = self.read_permits.acquire().await?;
        let client = self.db.get().await?;
        let joined_ids: HashSet<Uuid> = ChatRoom::list_for_user(&client, user_id)
            .await?
            .into_iter()
            .map(|room| room.id)
            .collect();
        let mut rooms: Vec<DiscoverRoomItem> = Self::list_all_discover_rooms(&client)
            .await?
            .into_iter()
            .filter(|room| !joined_ids.contains(&room.room_id))
            .collect();

        Self::attach_recent_previews(&client, &mut rooms).await?;
        Ok(rooms)
    }

    /// Fetch a snapshot of each room's most recent messages and attach them as
    /// the `recent` preview, so the discover UI can render a preview pane
    /// instantly while the user scrolls. Best-effort: a preview-fetch failure is
    /// logged but leaves the rooms usable with empty previews.
    async fn attach_recent_previews(
        client: &tokio_postgres::Client,
        rooms: &mut [DiscoverRoomItem],
    ) -> Result<()> {
        const PREVIEW_MESSAGES_PER_ROOM: i64 = 10;

        let room_ids: Vec<Uuid> = rooms.iter().map(|room| room.room_id).collect();
        if room_ids.is_empty() {
            return Ok(());
        }

        let mut messages_by_room =
            ChatMessage::list_recent_for_rooms(client, &room_ids, PREVIEW_MESSAGES_PER_ROOM)
                .await?;

        let author_ids: Vec<Uuid> = messages_by_room
            .values()
            .flatten()
            .map(|msg| msg.user_id)
            .collect();
        let usernames = User::list_usernames_by_ids(client, &author_ids).await?;

        for room in rooms.iter_mut() {
            let Some(mut messages) = messages_by_room.remove(&room.room_id) else {
                continue;
            };
            // `list_recent_for_rooms` returns newest-first; flip to chronological
            // so the preview reads top-to-bottom like a normal chat transcript.
            messages.reverse();
            room.recent = messages
                .into_iter()
                .map(|msg| PreviewMessage {
                    author: usernames
                        .get(&msg.user_id)
                        .cloned()
                        .unwrap_or_else(|| "someone".to_string()),
                    body: msg.body,
                    created: msg.created,
                })
                .collect();
        }

        Ok(())
    }

    pub fn list_discover_rooms_task(&self, user_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                match service.list_discover_rooms(user_id).await {
                    Ok(rooms) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::DiscoverRoomsLoaded { user_id, rooms },
                        );
                    }
                    Err(e) => {
                        service.send_user_event(
                            user_id,
                            ChatEvent::DiscoverRoomsFailed {
                                user_id,
                                message: "Could not load public rooms.".to_string(),
                            },
                        );
                        late_core::error_span!(
                            "chat_discover_rooms_failed",
                            error = ?e,
                            "failed to list discover rooms"
                        );
                    }
                }
            }
            .instrument(info_span!("chat.list_discover_rooms_task", user_id = %user_id)),
        );
    }

    pub fn check_poll_start_task(&self, user_id: Uuid, room_id: Uuid) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result = async {
                    let client = service.db.get().await?;
                    chat_poll::ensure_can_start_poll(&client, user_id, room_id).await
                }
                .await;
                match result {
                    Ok(()) => {
                        let _ = service
                            .evt_tx
                            .send(ChatEvent::PollStartAllowed { user_id, room_id });
                    }
                    Err(error) => {
                        let _ = service.evt_tx.send(ChatEvent::PollFailed {
                            user_id,
                            message: poll_error_message(&error),
                        });
                    }
                }
            }
            .instrument(info_span!(
                "chat.check_poll_start_task",
                user_id = %user_id,
                room_id = %room_id
            )),
        );
    }

    pub fn create_poll_task(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        question: String,
        options: Vec<String>,
        duration_secs: i64,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result = async {
                    let mut client = service.db.get().await?;
                    chat_poll::create_poll(
                        &mut client,
                        CreateChatPoll {
                            user_id,
                            room_id,
                            question,
                            options,
                            duration_secs,
                        },
                    )
                    .await
                }
                .await;
                match result {
                    Ok(poll) => {
                        service.schedule_poll_finalizer(poll.poll.id, poll.poll.ends_at);
                        let _ = service.evt_tx.send(ChatEvent::PollUpdated {
                            actor_user_id: user_id,
                            room_id,
                            poll,
                            message: "Poll started".to_string(),
                        });
                        service.refresh_registered_sessions().await;
                    }
                    Err(error) => {
                        let _ = service.evt_tx.send(ChatEvent::PollFailed {
                            user_id,
                            message: poll_error_message(&error),
                        });
                    }
                }
            }
            .instrument(info_span!(
                "chat.create_poll_task",
                user_id = %user_id,
                room_id = %room_id
            )),
        );
    }

    fn schedule_poll_finalizer(&self, poll_id: Uuid, ends_at: DateTime<Utc>) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let wait = (ends_at - Utc::now())
                    .to_std()
                    .unwrap_or(Duration::ZERO)
                    .saturating_add(Duration::from_millis(250));
                tokio::time::sleep(wait).await;
                if let Err(e) = service.finalize_expired_poll(poll_id).await {
                    late_core::error_span!(
                        "chat_poll_finalize_failed",
                        poll_id = %poll_id,
                        error = ?e,
                        "failed to finalize chat poll"
                    );
                }
            }
            .instrument(info_span!("chat.poll_finalizer", poll_id = %poll_id)),
        );
    }

    async fn finalize_expired_poll_batch(&self) -> Result<usize> {
        let client = self.db.get().await?;
        let poll_ids =
            chat_poll::list_expired_active_poll_ids(&client, POLL_FINALIZER_BATCH_LIMIT).await?;
        drop(client);

        let mut finalized = 0;
        for poll_id in poll_ids {
            if self.finalize_expired_poll(poll_id).await? {
                finalized += 1;
            }
        }

        Ok(finalized)
    }

    async fn finalize_expired_poll(&self, poll_id: Uuid) -> Result<bool> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await?;
        let Some(poll) = chat_poll::claim_expired_poll(&tx, poll_id).await? else {
            return Ok(false);
        };
        let body = format_poll_results_message(&poll);
        let message = ChatMessageParams {
            room_id: poll.poll.room_id,
            user_id: poll.poll.user_id,
            body,
        };
        let chat = ChatMessage::create_with_reply_to(&tx, message, None).await?;
        ChatRoom::touch_updated(&tx, poll.poll.room_id).await?;
        tx.commit().await?;

        let target_user_ids = ChatRoom::get_target_user_ids(&client, poll.poll.room_id).await?;
        let mut author_metadata =
            Self::load_chat_author_metadata(&client, &[poll.poll.user_id]).await?;
        let _ = self.evt_tx.send(ChatEvent::MessageCreated {
            message: chat,
            target_user_ids,
            author_username: author_metadata.usernames.remove(&poll.poll.user_id),
            author_bonsai_glyph: author_metadata.bonsai_glyphs.remove(&poll.poll.user_id),
            author_ladder_marks: author_metadata.ladder_marks.remove(&poll.poll.user_id),
            author_chat_badge: author_metadata.chat_badges.remove(&poll.poll.user_id),
            author_profile_award_badges: author_metadata
                .profile_award_badges
                .remove(&poll.poll.user_id),
        });
        self.refresh_registered_sessions().await;
        Ok(true)
    }

    pub fn cast_poll_vote_task(&self, user_id: Uuid, poll_id: Uuid, option_position: i32) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let result = async {
                    let mut client = service.db.get().await?;
                    chat_poll::cast_vote(&mut client, user_id, poll_id, option_position).await
                }
                .await;
                match result {
                    Ok(poll) => {
                        let room_id = poll.poll.room_id;
                        let _ = service.evt_tx.send(ChatEvent::PollUpdated {
                            actor_user_id: user_id,
                            room_id,
                            poll,
                            message: format!("Poll vote {}", poll_vote_key(option_position)),
                        });
                        service.refresh_registered_sessions().await;
                    }
                    Err(error) => {
                        let _ = service.evt_tx.send(ChatEvent::PollFailed {
                            user_id,
                            message: poll_error_message(&error),
                        });
                    }
                }
            }
            .instrument(info_span!(
                "chat.cast_poll_vote_task",
                user_id = %user_id,
                poll_id = %poll_id,
                option_position = option_position
            )),
        );
    }

    pub fn send_message_task(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        room_slug: Option<String>,
        body: String,
        request_id: Uuid,
        is_admin: bool,
    ) {
        self.send_message_with_reply_task(SendMessageTask {
            user_id,
            room_id,
            room_slug,
            body,
            reply_to_message_id: None,
            request_id,
            is_admin,
        });
    }

    /// Post a `/bug` or `/suggest` report card into its report-only room,
    /// regardless of which room the composer was focused on. Joins the room
    /// first so a report never bounces on membership. Success/failure surfaces
    /// through the usual `SendSucceeded`/`SendFailed` events; the submitting
    /// session banners a success, since the card lands out of sight.
    pub(crate) fn send_report_task(
        &self,
        user_id: Uuid,
        kind: ReportKind,
        text: String,
        request_id: Uuid,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                match service.send_report(user_id, kind, text).await {
                    Ok(()) => {
                        let _ = service.evt_tx.send(ChatEvent::SendSucceeded {
                            user_id,
                            request_id,
                        });
                    }
                    Err(e) => {
                        let message = account_send_error(SendPath::Report, &e);
                        let _ = service.evt_tx.send(ChatEvent::SendFailed {
                            user_id,
                            request_id,
                            message,
                        });
                    }
                }
            }
            .instrument(info_span!(
                "chat.send_report_task",
                user_id = %user_id,
                slug = kind.slug(),
                request_id = %request_id
            )),
        );
    }

    async fn send_report(
        &self,
        user_id: Uuid,
        kind: ReportKind,
        text: String,
    ) -> Result<(), SendError> {
        let client = self.db.get().await?;
        // Resolve only the public report room. Slugs are not globally unique
        // (a private topic room or a game room may share one), so a loose
        // slug lookup could leak the report into, and join the reporter to,
        // whichever same-slug row happened to come back first.
        let room = ChatRoom::find_topic_room(&client, RoomVisibility::Public, kind.slug())
            .await?
            .ok_or_else(|| anyhow::anyhow!("room #{} not found", kind.slug()))?;
        ChatRoomMember::join(&client, room.id, user_id).await?;
        drop(client);

        self.send_message(SendMessageParams {
            user_id,
            room_id: room.id,
            room_slug: Some(kind.slug().to_string()),
            body: kind.card_body(&text),
            reply_to_message_id: None,
            reply_to_user_id: None,
            is_admin: false,
            wording: Wording::Typed,
        })
        .await
    }

    /// Send a bot/automated reply that is a response to `reply_to_user_id`.
    /// Recording the triggering user lets each viewer hide the reply when they
    /// ignore that user, so ignored users cannot use a bot to be heard.
    pub fn send_bot_reply_task(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        body: String,
        reply_to_user_id: Option<Uuid>,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                service
                    .send_bot_reply(user_id, room_id, body, reply_to_user_id)
                    .await;
            }
            .instrument(info_span!(
                "chat.send_bot_reply_task",
                user_id = %user_id,
                room_id = %room_id,
            )),
        );
    }

    /// [`Self::send_bot_reply_task`], awaited, handing back the row it
    /// wrote. `None` when nothing landed: a body that trimmed to nothing,
    /// or a send that did not land, accounted for here. For a bot that
    /// needs to know what landed and when: @bartender remembers the
    /// exchange off it.
    #[tracing::instrument(skip(self, body), fields(user_id = %user_id, room_id = %room_id))]
    pub async fn send_bot_reply(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        body: String,
        reply_to_user_id: Option<Uuid>,
    ) -> Option<ChatMessage> {
        let sent = self
            .send_message_returning(SendMessageParams {
                user_id,
                room_id,
                room_slug: None,
                body,
                reply_to_message_id: None,
                reply_to_user_id,
                is_admin: false,
                wording: Wording::Typed,
            })
            .await;
        match sent {
            Ok(chat) => chat,
            Err(e) => {
                // A bot is a regular user to the room rules, so a mention
                // in a report-only room gets its reply refused there. The
                // banner has nobody to go to: a bot is not at a keyboard.
                account_send_error(SendPath::BotReply, &e);
                None
            }
        }
    }

    /// Ensure the game's first voice exists (GAME.md, First contact stage
    /// 4). Runs at startup like the `system` user: the first deploy creates
    /// the row, and the case-insensitive unique username index reserves the
    /// name from then on. The invitation task calls it again, so a lost
    /// startup race or a squatted username self-heals the moment the squat
    /// clears. Unlike `system`, the voice never auto-joins public rooms: it
    /// only ever speaks in its one DM.
    pub(crate) async fn ensure_first_contact_voice(&self) -> anyhow::Result<User> {
        use crate::app::deadchannel::haunt::state::{VOICE_FINGERPRINT, VOICE_USERNAME};
        let client = self.db.get().await?;
        let voice = match User::find_by_fingerprint(&client, VOICE_FINGERPRINT).await? {
            Some(existing) => existing,
            None => {
                let created = User::create(
                    &client,
                    late_core::models::user::UserParams {
                        fingerprint: VOICE_FINGERPRINT.to_string(),
                        username: VOICE_USERNAME.to_string(),
                        settings: serde_json::json!({ "bot": true }),
                    },
                )
                .await;
                match created {
                    Ok(created) => {
                        late_core::models::user_ssh_key::UserSshKey::ensure(
                            &client,
                            created.id,
                            VOICE_FINGERPRINT,
                        )
                        .await?;
                        created
                    }
                    // Two callers racing the first ensure: the loser's
                    // create collides on the unique indexes, and the
                    // winner's row is there to find. Anything else (a
                    // squatted username) finds nothing and propagates the
                    // original failure.
                    Err(create_error) => User::find_by_fingerprint(&client, VOICE_FINGERPRINT)
                        .await?
                        .ok_or(create_error)?,
                }
            }
        };
        if let Some(directory) = &self.username_directory {
            crate::usernames::upsert(directory, voice.id, VOICE_USERNAME);
        }
        Ok(voice)
    }

    /// Fire-and-forget startup ensure for the voice (main.rs, beside the
    /// lounge feed's `system` ensure). Failure is only logged: the
    /// invitation task retries the ensure itself, so a bad boot costs
    /// nothing but the early name reservation.
    pub fn ensure_first_contact_voice_task(&self) {
        let service = self.clone();
        tokio::spawn(
            async move {
                if let Err(error) = service.ensure_first_contact_voice().await {
                    tracing::warn!(?error, "first contact voice not ensured at startup");
                }
            }
            .instrument(info_span!("chat.ensure_first_contact_voice_task")),
        );
    }

    /// First contact, stage 4 (`app/deadchannel/haunt`): the one
    /// invitation DM from the game's first voice, carried in by the
    /// breakthrough. Ensures the voice's ghost user (fixed fingerprint,
    /// @bartender's shape, but never auto-joined into public rooms: the
    /// voice lives in the dark), opens the DM, claims the once-ever right to
    /// invite this user (a conditional settings stamp, so two devices whose
    /// sends come due at once share one DM), and answers the claim on the
    /// returned channel right away: the asking session plays the scene only
    /// on `Won`. Then it waits `send_after` (the scene typing its line) and
    /// sends the plea through the normal send path, whether or not that
    /// session is still around. It persists on purpose: an invitation that
    /// vanishes cannot be followed three days later.
    pub fn send_first_contact_invitation_task(
        &self,
        target_user_id: Uuid,
        target_username: String,
        send_after: std::time::Duration,
    ) -> tokio::sync::oneshot::Receiver<crate::app::deadchannel::haunt::state::InvitationClaim>
    {
        use crate::app::deadchannel::haunt::state::{INVITATION_PLEA, InvitationClaim};
        let (claim_tx, claim_rx) = tokio::sync::oneshot::channel();
        let service = self.clone();
        tokio::spawn(
            async move {
                let claimed: anyhow::Result<Option<(Uuid, Uuid)>> = async {
                    // The voice and the DM are ensured BEFORE the once-ever
                    // claim is taken: a failure here (say, a real account
                    // squatting the username, the `system` squat of
                    // 2026-07-12 aimed at the voice) must leave the claim
                    // untaken so a later send retries. The claim guards
                    // only the send.
                    let voice = service.ensure_first_contact_voice().await?;
                    let client = service.db.get().await?;
                    let room =
                        ChatRoom::get_or_create_dm(&client, voice.id, target_user_id).await?;
                    ChatRoomMember::join(&client, room.id, voice.id).await?;
                    ChatRoomMember::join(&client, room.id, target_user_id).await?;
                    VoiceChannel::upsert_for_target(&client, TARGET_CHAT_ROOM, room.id, "dm", true)
                        .await?;
                    let won = User::claim_first_contact_invitation(
                        &client,
                        target_user_id,
                        chrono::Utc::now(),
                    )
                    .await?;
                    match won {
                        true => Ok(Some((voice.id, room.id))),
                        false => Ok(None),
                    }
                }
                .await;
                let (voice_id, room_id) = match claimed {
                    Ok(Some(ids)) => {
                        let _ = claim_tx.send(InvitationClaim::Won);
                        ids
                    }
                    Ok(None) => {
                        // Another session claimed it first: nothing to send.
                        let _ = claim_tx.send(InvitationClaim::Taken);
                        return;
                    }
                    Err(error) => {
                        // Logged here, whether or not the asking session is
                        // still around: it only settles its scene.
                        late_core::error_span!(
                            "first_contact_invitation_failed",
                            error = ?error,
                            user_id = %target_user_id,
                            username = %target_username,
                            "failed to claim first contact invitation"
                        );
                        let _ = claim_tx.send(InvitationClaim::Failed);
                        return;
                    }
                };
                tokio::time::sleep(send_after).await;
                let sent = service
                    .send_message(SendMessageParams {
                        user_id: voice_id,
                        room_id,
                        room_slug: None,
                        body: INVITATION_PLEA.to_string(),
                        reply_to_message_id: None,
                        reply_to_user_id: None,
                        is_admin: false,
                        wording: Wording::Typed,
                    })
                    .await;
                match sent {
                    Ok(_) => {
                        tracing::info!(user_id = %target_user_id, username = %target_username, "first contact invitation sent");
                    }
                    Err(send_error) => {
                        // Give the claim back so a later send retries. Losing
                        // the release too leaves a burned claim, which is
                        // worth its own line.
                        let released: anyhow::Result<()> = async {
                            let client = service.db.get().await?;
                            User::release_first_contact_invitation(&client, target_user_id).await
                        }
                        .await;
                        if let Err(release_error) = released {
                            tracing::error!(
                                error = ?release_error,
                                user_id = %target_user_id,
                                username = %target_username,
                                "failed to release a burned first contact claim"
                            );
                        }
                        late_core::error_span!(
                            "first_contact_invitation_failed",
                            error = ?send_error,
                            user_id = %target_user_id,
                            username = %target_username,
                            "failed to send first contact invitation"
                        );
                    }
                }
            }
            .instrument(info_span!(
                "chat.send_first_contact_invitation_task",
                user_id = %target_user_id,
            )),
        );
        claim_rx
    }

    /// The wire (GAME.md, "The three surfaces"): the game's log posts into
    /// #deadchannel as real messages, from the voice for now (the
    /// announcer's own name is a design-review question). Fire-and-forget:
    /// nobody upstream waits on a line, so the outcome is accounted here,
    /// the room rules included (the voice is no admin, so slow mode holds
    /// it too). The voice joins the room on first use; the room seeds
    /// itself the same way the invited join seeds it.
    pub fn post_wire_line_task(&self, body: String) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let posted: Result<(), SendError> = async {
                    let (voice_id, room_id) = async {
                        let voice = service.ensure_first_contact_voice().await?;
                        let client = service.db.get().await?;
                        let room = ChatRoom::get_or_create_deadchannel_room(&client).await?;
                        ChatRoomMember::join(&client, room.id, voice.id).await?;
                        anyhow::Ok((voice.id, room.id))
                    }
                    .await?;
                    service
                        .send_message(SendMessageParams {
                            user_id: voice_id,
                            room_id,
                            room_slug: None,
                            body,
                            reply_to_message_id: None,
                            reply_to_user_id: None,
                            is_admin: false,
                            wording: Wording::Typed,
                        })
                        .await
                }
                .await;
                if let Err(error) = posted {
                    account_send_error(SendPath::Wire, &error);
                }
            }
            .instrument(info_span!("chat.post_wire_line_task")),
        );
    }

    /// A line of the game's for one runner: a DM from the voice, for what
    /// a runner must not miss (a call to the ring). The DM room is the one
    /// the first contact invitation opened, or made here; the message is a
    /// real one, so it is unread until read and notifies like any DM.
    /// Fire-and-forget, accounted here like the wire's lines.
    pub fn post_voice_dm_task(&self, target_user_id: Uuid, body: String) {
        let service = self.clone();
        tokio::spawn(
            async move {
                let posted: Result<(), SendError> = async {
                    let (voice_id, room_id) = async {
                        let voice = service.ensure_first_contact_voice().await?;
                        let client = service.db.get().await?;
                        let room =
                            ChatRoom::get_or_create_dm(&client, voice.id, target_user_id).await?;
                        ChatRoomMember::join(&client, room.id, voice.id).await?;
                        ChatRoomMember::join(&client, room.id, target_user_id).await?;
                        VoiceChannel::upsert_for_target(
                            &client,
                            TARGET_CHAT_ROOM,
                            room.id,
                            "dm",
                            true,
                        )
                        .await?;
                        anyhow::Ok((voice.id, room.id))
                    }
                    .await?;
                    service
                        .send_message(SendMessageParams {
                            user_id: voice_id,
                            room_id,
                            room_slug: None,
                            body,
                            reply_to_message_id: None,
                            reply_to_user_id: None,
                            is_admin: false,
                            wording: Wording::Typed,
                        })
                        .await
                }
                .await;
                if let Err(error) = posted {
                    account_send_error(SendPath::VoiceDm, &error);
                }
            }
            .instrument(info_span!("chat.post_voice_dm_task", user_id = %target_user_id)),
        );
    }

    pub fn send_message_with_reply_task(&self, task: SendMessageTask) {
        let SendMessageTask {
            user_id,
            room_id,
            room_slug,
            body,
            reply_to_message_id,
            request_id,
            is_admin,
        } = task;
        let service = self.clone();
        tokio::spawn(
            async move {
                match service
                    .send_message(SendMessageParams {
                        user_id,
                        room_id,
                        room_slug,
                        body,
                        reply_to_message_id,
                        reply_to_user_id: None,
                        is_admin,
                        wording: Wording::Typed,
                    })
                    .await
                {
                    Err(e) => {
                        let message = account_send_error(SendPath::Message, &e);
                        let _ = service.evt_tx.send(ChatEvent::SendFailed {
                            user_id,
                            request_id,
                            message,
                        });
                    }
                    Ok(()) => {
                        let _ = service.evt_tx.send(ChatEvent::SendSucceeded {
                            user_id,
                            request_id,
                        });
                    }
                }
            }
            .instrument(info_span!(
                "chat.send_message_task",
                user_id = %user_id,
                room_id = %room_id,
                request_id = %request_id
            )),
        );
    }

    pub fn send_lounge_message_task(&self, task: SendLoungeMessageTask) {
        let SendLoungeMessageTask {
            user_id,
            body,
            request_id,
            join_if_needed,
            wording,
            failure_log,
        } = task;
        let service = self.clone();
        tokio::spawn(
            async move {
                match service
                    .send_lounge_message_returning(user_id, body, join_if_needed, wording)
                    .await
                {
                    Ok(_) => {
                        if let Some(request_id) = request_id {
                            let _ = service.evt_tx.send(ChatEvent::SendSucceeded {
                                user_id,
                                request_id,
                            });
                        }
                    }
                    Err(e) => {
                        let message =
                            account_send_error(SendPath::Lounge { what: failure_log }, &e);
                        // Only a session's own line has a composer to banner.
                        if let Some(request_id) = request_id {
                            let _ = service.evt_tx.send(ChatEvent::SendFailed {
                                user_id,
                                request_id,
                                message,
                            });
                        }
                    }
                }
            }
            .instrument(info_span!("chat.send_lounge_message_task", user_id = %user_id)),
        );
    }

    /// Post a headline to #lounge as `system_user_id` and wait for the
    /// result, handing back the row it wrote, `None` for an empty body. For
    /// callers that already run in their own task and own the outcome's
    /// telemetry (the herald's project, the award roll, a vote call); the
    /// activity feed's headlines go through `send_lounge_message_task`.
    pub(crate) async fn send_lounge_headline(
        &self,
        system_user_id: Uuid,
        headline: Headline,
        body: String,
    ) -> Result<Option<ChatMessage>, SendError> {
        self.send_lounge_message_returning(system_user_id, body, true, Wording::Headline(headline))
            .await
    }

    /// Post to #lounge and wait for the result, with the `Wording` chosen
    /// by the caller, handing back the row it wrote, `None` for an empty
    /// body: for a caller that keeps a pointer to its line (a News share's
    /// card, a hung piece's or a pet spar's, `Wording::HouseCard`), and under
    /// `send_lounge_message_task` and `send_lounge_headline`.
    pub(crate) async fn send_lounge_message_returning(
        &self,
        user_id: Uuid,
        body: String,
        join_if_needed: bool,
        wording: Wording,
    ) -> Result<Option<ChatMessage>, SendError> {
        let client = self.db.get().await?;
        let room = ChatRoom::find_lounge(&client)
            .await?
            .ok_or_else(|| anyhow::anyhow!("lounge room not found"))?;
        if join_if_needed {
            ChatRoomMember::join(&client, room.id, user_id).await?;
        }
        drop(client);

        self.send_message_returning(SendMessageParams {
            user_id,
            room_id: room.id,
            room_slug: Some("lounge".to_string()),
            body,
            reply_to_message_id: None,
            reply_to_user_id: None,
            is_admin: false,
            wording,
        })
        .await
    }

    /// Take a house card out of #lounge with what it stood for: a News
    /// share's story, a hung piece, a pet spar that was never stored. The
    /// caller already decided who may
    /// delete that and audited it, so the row goes as the house's, and
    /// every session drops it. A card already gone (its author deleted it
    /// first) is nothing to do.
    pub(crate) async fn delete_house_card(&self, deleted_by: Uuid, message_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        let room_id = match ChatMessage::get(&client, message_id).await? {
            Some(message) => message.room_id,
            None => return Ok(()),
        };
        ChatMessage::delete_by_admin(&client, message_id).await?;
        let _ = self.evt_tx.send(ChatEvent::MessageDeleted {
            user_id: deleted_by,
            room_id,
            message_id,
        });
        Ok(())
    }

    /// How much longer `user_id` must wait before posting another link, or `None`
    /// if they may post one now. Records the send time when it returns `None`.
    /// Established accounts (7d+) always return `None`.
    async fn link_cooldown_remaining(
        &self,
        client: &tokio_postgres::Client,
        user_id: Uuid,
    ) -> Result<Option<std::time::Duration>> {
        let age = User::account_age_seconds(client, user_id)
            .await?
            .unwrap_or(i64::MAX);
        let Some(cooldown) = link_cooldown_for_age(age) else {
            return Ok(None);
        };
        let now = std::time::Instant::now();
        let mut last_sent = self.link_last_sent.lock_recover();
        if let Some(prev) = last_sent.get(&user_id) {
            let elapsed = now.duration_since(*prev);
            if elapsed < cooldown {
                return Ok(Some(cooldown - elapsed));
            }
        }
        last_sent.insert(user_id, now);
        Ok(None)
    }

    async fn send_message(&self, params: SendMessageParams) -> Result<(), SendError> {
        self.send_message_returning(params).await.map(|_| ())
    }

    #[tracing::instrument(skip(self, params), fields(user_id = %params.user_id, room_id = %params.room_id, body_len = params.body.len()))]
    async fn send_message_returning(
        &self,
        params: SendMessageParams,
    ) -> Result<Option<ChatMessage>, SendError> {
        let SendMessageParams {
            user_id,
            room_id,
            room_slug,
            body,
            reply_to_message_id,
            reply_to_user_id,
            is_admin,
            wording,
        } = params;
        let body = body.trim_start_matches('\n').trim_end();
        if body.is_empty() {
            return Ok(None);
        }
        let chars = body.chars().count();
        if chars > late_core::models::chat_message::BODY_MAX_CHARS {
            return Err(SendError::Refused(SendRefusal::TooLong { chars }));
        }

        if room_slug.as_deref() == Some("announcements") && !is_admin {
            return Err(SendError::Refused(SendRefusal::AnnouncementsAdminOnly));
        }

        let client = self.db.get().await?;
        let is_member = ChatRoomMember::is_member(&client, room_id, user_id).await?;
        if !is_member {
            return Err(SendError::Refused(SendRefusal::NotAMember));
        }
        if RoomBan::is_active_for_room_and_user(&client, room_id, user_id).await? {
            return Err(SendError::Refused(SendRefusal::Banned));
        }
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("room not found"))?;
        // Report-only rooms: regular users may only post report cards (bodies
        // built by /bug and /suggest); staff keep free text so they can reply
        // under a report. Checked against the DB slug so the IRC path is
        // covered too. The staff lookup only runs on this rare gated path.
        if !is_admin
            && let Some(kind) = ReportKind::for_room(&room)
            && !body.trim_start().starts_with(kind.marker())
        {
            let is_moderator = User::staff_flags_by_ids(&client, &[user_id])
                .await?
                .get(&user_id)
                .is_some_and(|(_, is_moderator)| *is_moderator);
            if !is_moderator {
                return Err(SendError::Refused(SendRefusal::ReportOnly(kind)));
            }
        }
        if !is_admin
            && let Some((remaining, scope)) = slow_mode_remaining(&client, &room, user_id).await?
        {
            return Err(SendError::Refused(SendRefusal::SlowMode {
                remaining,
                scope,
                room_slug: room_slug.clone(),
            }));
        }

        // Account-age link rate limit: younger accounts can only post a link
        // every so often, to blunt spam-and-leave without silencing them. Old
        // (7d+) accounts and admins are unlimited. The age lookup only runs when
        // a non-admin message actually contains a link, which is rare.
        if !is_admin
            && contains_link(body)
            && let Some(remaining) = self.link_cooldown_remaining(&client, user_id).await?
        {
            return Err(SendError::Refused(SendRefusal::LinkCooldown { remaining }));
        }

        if let Some(reply_to_message_id) = reply_to_message_id {
            let reply_target = ChatMessage::get(&client, reply_to_message_id)
                .await?
                .ok_or_else(|| anyhow::anyhow!("reply target not found"))?;
            if reply_target.room_id != room_id {
                return Err(SendError::Failed(anyhow::anyhow!(
                    "reply target is not in this room"
                )));
            }
        }
        match room.kind {
            RoomKind::Dm => {
                let user_a = room
                    .dm_user_a
                    .ok_or_else(|| anyhow::anyhow!("dm room is missing first participant"))?;
                let user_b = room
                    .dm_user_b
                    .ok_or_else(|| anyhow::anyhow!("dm room is missing second participant"))?;
                ChatRoomMember::join(&client, room_id, user_a).await?;
                ChatRoomMember::join(&client, room_id, user_b).await?;
            }
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(_)
            | RoomKind::Game(_)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => {}
        }

        // Last thing before the row is written, so every check above (report
        // markers, link cooldown, slow mode) judged the sober text, and the
        // mention task below sees the same body the room will.
        let body = match wording {
            Wording::Typed => self.slurred_body(&client, user_id, &room, body).await?,
            Wording::HouseCard | Wording::Activity | Wording::Headline(_) => body.to_string(),
        };

        let message = ChatMessageParams {
            room_id,
            user_id,
            body: body.clone(),
        };
        let chat = match wording {
            Wording::Typed => {
                ChatMessage::create_with_reply_targets(
                    &client,
                    message,
                    reply_to_message_id,
                    reply_to_user_id,
                )
                .await?
            }
            Wording::HouseCard => ChatMessage::create_house_card(&client, message).await?,
            Wording::Activity => ChatMessage::create_activity_line(&client, message).await?,
            Wording::Headline(headline) => {
                let pinned_until = headline::pinned_until(Utc::now());
                let chat = ChatMessage::create_headline(&client, message, pinned_until).await?;
                metrics::record_chat_headline(headline);
                chat
            }
        };
        ChatRoom::touch_updated(&client, room_id).await?;
        ChatRoomMember::mark_read_now(&client, room_id, user_id).await?;
        let target_user_ids = ChatRoom::get_target_user_ids(&client, room_id).await?;
        let mut author_metadata = Self::load_chat_author_metadata(&client, &[user_id]).await?;
        let _ = self.evt_tx.send(ChatEvent::MessageCreated {
            message: chat.clone(),
            target_user_ids,
            author_username: author_metadata.usernames.remove(&user_id),
            author_bonsai_glyph: author_metadata.bonsai_glyphs.remove(&user_id),
            author_ladder_marks: author_metadata.ladder_marks.remove(&user_id),
            author_chat_badge: author_metadata.chat_badges.remove(&user_id),
            author_profile_award_badges: author_metadata.profile_award_badges.remove(&user_id),
        });
        metrics::record_chat_message_sent();
        match wording {
            // A headline names the people it is about so that they hear of
            // it: the winner is the one most likely to have been away.
            Wording::Typed | Wording::Headline(_) => {
                self.notification_svc
                    .create_mentions_task(user_id, chat.id, room_id, body);
            }
            // An `@name` the author never wrote notifies nobody in their
            // name.
            Wording::HouseCard | Wording::Activity => {}
        }
        self.pretranslate_for_author(&client, &chat).await;
        tracing::info!(chat_id = %chat.id, "message sent");
        Ok(Some(chat))
    }

    /// Translate an opted-in author's message to English up front (send and
    /// edit paths, after the row exists) and mark it author-shared, so every
    /// English-reading session shows it without auto mode or a `t`.
    /// Fire-and-forget on top of a fire-and-forget service: a failed
    /// settings lookup only means the message goes out unshared (readers
    /// can still `t` it), so it logs here and never fails the send.
    async fn pretranslate_for_author(&self, client: &tokio_postgres::Client, chat: &ChatMessage) {
        let Some(translation_svc) = &self.translation_svc else {
            return;
        };
        if !needs_translation(&chat.body, TranslateLang::En) {
            return;
        }
        let opted_in = match User::translate_mine_to_en(client, chat.user_id).await {
            Ok(opted_in) => opted_in,
            Err(error) => {
                tracing::error!(
                    error = ?error,
                    user_id = %chat.user_id,
                    "author pre-translate settings lookup failed"
                );
                return;
            }
        };
        if !opted_in {
            return;
        }
        translation_svc.request_shared(chat.id, chat.room_id, chat.body.clone(), TranslateLang::En);
    }

    /// The patron's message after the bar gets a say in it: a drink deep
    /// enough to earn a `(tipsy)` label starts putting typos in what they
    /// type, scaling up to `(wasted)`.
    ///
    /// Public rooms only. A DM or a private room can carry something that
    /// genuinely needs reading, and the joke is a tavern joke, so it stays out
    /// on the floor where the drinking happens. Sober patrons and the ghost
    /// bots (who never drink) pass through untouched, and the level lookup
    /// only runs where it can matter.
    async fn slurred_body(
        &self,
        client: &tokio_postgres::Client,
        user_id: Uuid,
        room: &ChatRoom,
        body: &str,
    ) -> Result<String> {
        match room.kind {
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(RoomVisibility::Public)
            | RoomKind::Game(RoomVisibility::Public)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => {}
            RoomKind::Topic(RoomVisibility::Private)
            | RoomKind::Dm
            | RoomKind::Game(RoomVisibility::Private) => return Ok(body.to_string()),
        }

        let level = match UserDrinks::find(client, user_id).await? {
            Some(drinks) => drinks.level(Utc::now()),
            None => 0,
        };
        // Rolled once, here, and stored: the level at the moment of typing is
        // the only one that ever made sense, and it must not re-roll or sober
        // up under a reader later.
        Ok(drunk_body(body, level, slur_seed()))
    }

    pub fn edit_message_task(
        &self,
        user_id: Uuid,
        message_id: Uuid,
        new_body: String,
        request_id: Uuid,
        permissions: Permissions,
    ) {
        let service = self.clone();
        tokio::spawn(
            async move {
                match service
                    .edit_message(user_id, message_id, new_body, permissions)
                    .await
                {
                    Err(error) => {
                        let message = match error {
                            EditError::Refused(refusal) => refusal.message(),
                            EditError::Failed(error) => {
                                late_core::error_span!(
                                    "chat_edit_failed",
                                    error = ?error,
                                    "edit failed"
                                );
                                "Could not edit message. Please try again."
                            }
                        };
                        let _ = service.evt_tx.send(ChatEvent::EditFailed {
                            user_id,
                            request_id,
                            message: message.to_string(),
                        });
                    }
                    Ok(()) => {
                        let _ = service.evt_tx.send(ChatEvent::EditSucceeded {
                            user_id,
                            request_id,
                        });
                    }
                }
            }
            .instrument(info_span!(
                "chat.edit_message_task",
                user_id = %user_id,
                message_id = %message_id,
                request_id = %request_id
            )),
        );
    }

    #[tracing::instrument(skip(self, new_body), fields(user_id = %user_id, message_id = %message_id, body_len = new_body.len()))]
    async fn edit_message(
        &self,
        user_id: Uuid,
        message_id: Uuid,
        new_body: String,
        permissions: Permissions,
    ) -> Result<(), EditError> {
        let new_body = new_body.trim_start_matches('\n').trim_end();
        if new_body.is_empty() {
            return Err(EditError::Refused(EditRefusal::Empty));
        }

        let mut client = self.db.get().await?;
        let existing = match ChatMessage::get(&client, message_id).await? {
            Some(existing) => existing,
            None => return Err(EditError::Refused(EditRefusal::Gone)),
        };
        let is_owner = existing.user_id == user_id;
        let target_tier = if is_owner {
            Tier::Regular
        } else {
            target_tier_for_user_id(&client, existing.user_id).await?
        };
        if !is_owner && !permissions.can(Caps::EDIT_OTHER_MESSAGE, target_tier) {
            return Err(EditError::Refused(EditRefusal::NotTheirs));
        }

        // A house card (a News share's, a hung piece's) is drawn from its
        // story or piece, not from its line, so an edit would change what
        // IRC and search read while every TUI reader, moderators included,
        // still saw the original. Nobody edits one; taking the story or the
        // piece down takes it out.
        if ChatMessage::is_house_card(&client, message_id).await? {
            return Err(EditError::Refused(EditRefusal::HouseCard));
        }
        // Report-only rooms: a regular user's only messages there are their own
        // report cards, and an edit must not strip the marker, or editing
        // would get free text past the send gate.
        if !permissions.is_admin() && !permissions.is_moderator() {
            let room = ChatRoom::get(&client, existing.room_id)
                .await?
                .ok_or_else(|| anyhow::anyhow!("room not found"))?;
            if let Some(kind) = ReportKind::for_room(&room)
                && !new_body.trim_start().starts_with(kind.marker())
            {
                return Err(EditError::Refused(EditRefusal::ReportMarker));
            }
        }

        let tx = client
            .transaction()
            .await
            .context("opening the edit's transaction")?;
        // Deleted between the read above and here: the same lost race.
        let updated = match ChatMessage::edit_after_authorization(&tx, message_id, new_body).await?
        {
            Some(updated) => updated,
            None => return Err(EditError::Refused(EditRefusal::Gone)),
        };
        // Cached translations describe the pre-edit body; they die with it.
        late_core::models::message_translation::MessageTranslation::delete_for_message(
            &tx, message_id,
        )
        .await?;
        ModerationAuditLog::record_if(
            &tx,
            permissions.should_audit(is_owner),
            user_id,
            "message_edit",
            "message",
            Some(message_id),
            json!({ "room_id": existing.room_id }),
        )
        .await?;
        tx.commit().await.context("committing the edit")?;
        let target_user_ids = ChatRoom::get_target_user_ids(&client, existing.room_id).await?;
        let mut author_metadata =
            Self::load_chat_author_metadata(&client, &[existing.user_id]).await?;
        let _ = self.evt_tx.send(ChatEvent::MessageEdited {
            message: updated.clone(),
            target_user_ids,
            author_username: author_metadata.usernames.remove(&existing.user_id),
            author_bonsai_glyph: author_metadata.bonsai_glyphs.remove(&existing.user_id),
            author_ladder_marks: author_metadata.ladder_marks.remove(&existing.user_id),
            author_chat_badge: author_metadata.chat_badges.remove(&existing.user_id),
            author_profile_award_badges: author_metadata
                .profile_award_badges
                .remove(&existing.user_id),
        });
        metrics::record_chat_message_edited();
        // The edit's transaction dropped the old cached translations; keep
        // the author's opt-in warranty alive for the new body.
        self.pretranslate_for_author(&client, &updated).await;
        Ok(())
    }

    pub fn toggle_message_reaction_task(&self, user_id: Uuid, message_id: Uuid, icon: String) {
        let service = self.clone();
        let span_icon = icon.clone();
        tokio::spawn(
            async move {
                if let Err(e) = service
                    .toggle_message_reaction(user_id, message_id, &icon)
                    .await
                {
                    late_core::error_span!(
                        "chat_toggle_reaction_failed",
                        error = ?e,
                        "failed to toggle message reaction"
                    );
                }
            }
            .instrument(info_span!(
                "chat.toggle_message_reaction_task",
                user_id = %user_id,
                message_id = %message_id,
                icon = %span_icon
            )),
        );
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id, message_id = %message_id, icon = %icon))]
    pub async fn toggle_message_reaction(
        &self,
        user_id: Uuid,
        message_id: Uuid,
        icon: &str,
    ) -> Result<()> {
        let client = self.db.get().await?;
        let message = ChatMessage::get(&client, message_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("message not found"))?;
        let is_member = ChatRoomMember::is_member(&client, message.room_id, user_id).await?;
        if !is_member {
            anyhow::bail!("user is not a member of room");
        }

        let delta = ChatMessageReaction::toggle(&client, message_id, user_id, icon).await?;
        let should_promote = matches!(
            delta.action,
            ChatMessageReactionAction::React | ChatMessageReactionAction::Replace
        ) && delta.icon == crate::app::bugsync::state::PROMOTE_REACTION;
        self.emit_message_reaction_events(&client, &message, user_id, delta)
            .await?;
        if should_promote {
            self.maybe_promote_bug(&client, &message, user_id).await;
        }
        Ok(())
    }

    /// Promote a `#bugs` report to GitHub when staff (admin or moderator)
    /// reacts with `PROMOTE_REACTION`. Errors are logged and never fail the
    /// reaction itself.
    async fn maybe_promote_bug(
        &self,
        client: &tokio_postgres::Client,
        message: &ChatMessage,
        actor_id: Uuid,
    ) {
        let Some(bug_sync) = self.bug_sync_service.as_ref() else {
            return;
        };
        if !matches!(
            super::ui_text::parse_report_payload(&message.body),
            Some((ReportKind::Bug, _))
        ) {
            return;
        }
        let room_ok = match ChatRoom::get(client, message.room_id).await {
            Ok(Some(room)) => ReportKind::for_room(&room) == Some(ReportKind::Bug),
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(error = ?error, room_id = %message.room_id, "failed to load room for bug promote");
                return;
            }
        };
        if !room_ok {
            return;
        }
        let is_staff = match User::get(client, actor_id).await {
            Ok(Some(user)) => user.is_admin || user.is_moderator,
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(error = ?error, user_id = %actor_id, "failed to load user for bug promote");
                return;
            }
        };
        if !is_staff {
            return;
        }
        match BugIssue::enqueue(
            client,
            message.id,
            message.room_id,
            actor_id,
            bug_sync.repo(),
        )
        .await
        {
            Ok(Some(_)) => {
                bug_sync.kick();
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    message_id = %message.id,
                    "failed to enqueue bug issue promotion"
                );
            }
        }
    }

    #[tracing::instrument(skip(self), fields(user_id = %user_id, message_id = %message_id, icon = %icon))]
    pub async fn unreact_message_reaction(
        &self,
        user_id: Uuid,
        message_id: Uuid,
        icon: &str,
    ) -> Result<()> {
        let client = self.db.get().await?;
        let message = ChatMessage::get(&client, message_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("message not found"))?;
        let is_member = ChatRoomMember::is_member(&client, message.room_id, user_id).await?;
        if !is_member {
            anyhow::bail!("user is not a member of room");
        }

        if let Some(delta) =
            ChatMessageReaction::unreact_matching(&client, message_id, user_id, icon).await?
        {
            self.emit_message_reaction_events(&client, &message, user_id, delta)
                .await?;
        }
        Ok(())
    }

    async fn emit_message_reaction_events(
        &self,
        client: &tokio_postgres::Client,
        message: &ChatMessage,
        user_id: Uuid,
        delta: late_core::models::chat_message_reaction::ChatMessageReactionToggle,
    ) -> Result<()> {
        let reactions = ChatMessageReaction::list_summaries_for_messages(client, &[message.id])
            .await?
            .remove(&message.id)
            .unwrap_or_default();
        let target_user_ids = ChatRoom::get_target_user_ids(client, message.room_id).await?;
        let delta_target_user_ids = target_user_ids.clone();
        let _ = self.evt_tx.send(ChatEvent::MessageReactionsUpdated {
            room_id: message.room_id,
            message_id: message.id,
            reactions,
            target_user_ids,
        });
        let _ = self
            .evt_tx
            .send(ChatEvent::MessageReactionDelta(ChatReactionDelta {
                room_id: message.room_id,
                message_id: message.id,
                actor_user_id: user_id,
                icon: delta.icon,
                action: delta.action.into(),
                previous_icon: delta.previous_icon,
                target_user_ids: delta_target_user_ids,
            }));
        Ok(())
    }

    pub fn start_dm_task(&self, user_id: Uuid, target_username: String) {
        let service = self.clone();
        let span = info_span!("chat.start_dm_task", user_id = %user_id, target = %target_username);
        tokio::spawn(
            async move {
                match service.open_dm(user_id, &target_username).await {
                    Ok(room_id) => {
                        let _ = service
                            .evt_tx
                            .send(ChatEvent::DmOpened { user_id, room_id });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::DmFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn open_dm(&self, user_id: Uuid, target_username: &str) -> Result<Uuid> {
        let client = self.db.get().await?;
        let target = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("User '{}' not found", target_username))?;
        if target.id == user_id {
            anyhow::bail!("Cannot DM yourself");
        }
        let room = ChatRoom::get_or_create_dm(&client, user_id, target.id).await?;
        ChatRoomMember::join(&client, room.id, user_id).await?;
        ChatRoomMember::join(&client, room.id, target.id).await?;
        VoiceChannel::upsert_for_target(&client, TARGET_CHAT_ROOM, room.id, "dm", true).await?;
        Ok(room.id)
    }

    /// Resolve `@name` for `/profile` and `/chips`; `section` says where the
    /// opened modal lands.
    pub fn open_profile_by_username_task(
        &self,
        user_id: Uuid,
        target_username: String,
        section: ProfileSection,
    ) {
        let service = self.clone();
        let span = info_span!(
            "chat.open_profile_by_username_task",
            user_id = %user_id,
            target = %target_username
        );
        tokio::spawn(
            async move {
                match service.resolve_profile_target(&target_username).await {
                    Ok((target_user_id, name)) => {
                        let _ = service.evt_tx.send(ChatEvent::OpenProfileResolved {
                            user_id,
                            target_user_id,
                            target_username: name,
                            section,
                        });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::OpenProfileFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn resolve_profile_target(&self, target_username: &str) -> Result<(Uuid, String)> {
        let client = self.db.get().await?;
        let target = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("user '{}' not found", target_username))?;
        Ok((target.id, target.username))
    }

    /// Resolve `/sheet [username]`: fetch the target's sheet for `room_id` and
    /// emit `OpenSheetResolved`, or `SheetError` when the target is unknown or
    /// (for other users only) has no sheet yet. `None` targets the caller; a
    /// missing own sheet resolves to an empty draft so the modal opens
    /// editable.
    pub fn open_sheet_task(&self, user_id: Uuid, room_id: Uuid, target_username: Option<String>) {
        let service = self.clone();
        let span = info_span!(
            "chat.open_sheet_task",
            user_id = %user_id,
            room_id = %room_id,
        );
        tokio::spawn(
            async move {
                match service
                    .resolve_sheet(user_id, room_id, target_username)
                    .await
                {
                    Ok(event) => {
                        let _ = service.evt_tx.send(event);
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::SheetError {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn resolve_sheet(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        target_username: Option<String>,
    ) -> Result<ChatEvent> {
        let client = self.db.get().await?;
        let room = self
            .ensure_room_scoped_command_access(&client, user_id, room_id, RoomScopedCommand::Sheet)
            .await?;
        let (target_user_id, target_username) = match target_username {
            Some(name) => {
                let target = User::find_by_username(&client, &name)
                    .await?
                    .ok_or_else(|| anyhow::anyhow!("user '{}' not found", name))?;
                (target.id, target.username)
            }
            None => {
                let user = User::get(&client, user_id)
                    .await?
                    .ok_or_else(|| anyhow::anyhow!("user not found"))?;
                (user.id, user.username)
            }
        };
        if target_user_id != user_id
            && !ChatRoomMember::is_member(&client, room_id, target_user_id).await?
        {
            anyhow::bail!(
                "@{} is not a member of #{}",
                target_username,
                room.slug.as_deref().unwrap_or("room")
            );
        }
        let sheet = CharacterSheet::find_by_user_room(&client, target_user_id, room_id).await?;
        if sheet.is_none() && target_user_id != user_id {
            anyhow::bail!("@{} has no character sheet here yet", target_username);
        }
        let (name, body) = sheet.map(|s| (s.name, s.body)).unwrap_or_default();
        Ok(ChatEvent::OpenSheetResolved {
            user_id,
            room_id,
            target_user_id,
            target_username,
            name,
            body,
        })
    }

    /// Persist a sheet edit. Success is silent (the modal already shows the
    /// committed state); failure surfaces as a chat banner via `SheetError`.
    pub fn save_sheet_task(&self, user_id: Uuid, room_id: Uuid, name: String, body: String) {
        let service = self.clone();
        let span = info_span!(
            "chat.save_sheet_task",
            user_id = %user_id,
            room_id = %room_id,
        );
        tokio::spawn(
            async move {
                if let Err(e) = service.save_sheet(user_id, room_id, name, body).await {
                    let _ = service.evt_tx.send(ChatEvent::SheetError {
                        user_id,
                        message: format!("failed to save sheet: {e}"),
                    });
                }
            }
            .instrument(span),
        );
    }

    async fn save_sheet(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        name: String,
        body: String,
    ) -> Result<()> {
        let client = self.db.get().await?;
        self.ensure_room_scoped_command_access(&client, user_id, room_id, RoomScopedCommand::Sheet)
            .await?;
        CharacterSheet::upsert(
            &client,
            CharacterSheetParams {
                user_id,
                room_id,
                name,
                body,
            },
        )
        .await?;
        Ok(())
    }

    async fn ensure_room_scoped_command_access(
        &self,
        client: &tokio_postgres::Client,
        user_id: Uuid,
        room_id: Uuid,
        command: RoomScopedCommand,
    ) -> Result<ChatRoom> {
        let room = ChatRoom::get(client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Room not found"))?;
        if !command.available_in(&room) {
            anyhow::bail!(
                "/{} is only available in #{}",
                command.name(),
                command.room_slug()
            );
        }
        let is_member = ChatRoomMember::is_member(client, room_id, user_id).await?;
        if !is_member {
            anyhow::bail!("You are not a member of this room");
        }
        Ok(room)
    }

    pub fn list_room_members_task(&self, user_id: Uuid, room_id: Uuid) {
        let service = self.clone();
        let span = info_span!(
            "chat.list_room_members_task",
            user_id = %user_id,
            room_id = %room_id
        );
        tokio::spawn(
            async move {
                let event = match service.list_room_members(user_id, room_id).await {
                    Ok((title, members)) => ChatEvent::RoomMembersListed {
                        user_id,
                        title,
                        members,
                    },
                    Err(e) => ChatEvent::RoomMembersListFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    async fn list_room_members(
        &self,
        user_id: Uuid,
        room_id: Uuid,
    ) -> Result<(String, Vec<RoomMemberListItem>)> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Room not found"))?;
        let is_member = ChatRoomMember::is_member(&client, room_id, user_id).await?;
        if !is_member {
            anyhow::bail!("You are not a member of this room");
        }

        let user_ids = ChatRoomMember::list_user_ids(&client, room_id).await?;
        let usernames = User::list_usernames_by_ids(&client, &user_ids).await?;
        let members = user_ids
            .into_iter()
            .map(|id| {
                let username = usernames.get(&id).cloned();
                RoomMemberListItem {
                    user_id: id,
                    username,
                }
            })
            .collect();
        let title = match room.kind {
            RoomKind::Dm => "DM Members".to_string(),
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(_)
            | RoomKind::Game(_)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => room
                .slug
                .as_deref()
                .map(|slug| format!("#{slug} Members"))
                .unwrap_or_else(|| "Room Members".to_string()),
        };

        Ok((title, members))
    }

    pub fn gift_chips_task(
        &self,
        user_id: Uuid,
        target_username: String,
        amount: i64,
        message: Option<String>,
    ) {
        let service = self.clone();
        let span = info_span!(
            "chat.gift_chips_task",
            user_id = %user_id,
            target_username = %target_username,
            amount
        );
        tokio::spawn(
            async move {
                let event = match service.gift_chips(user_id, &target_username, amount).await {
                    Ok(gift) => ChatEvent::GiftSucceeded {
                        user_id,
                        sender_username: gift.sender_username,
                        recipient_id: gift.recipient_id,
                        recipient_username: gift.recipient_username,
                        amount,
                        sender_balance: gift.sender_balance,
                        recipient_balance: gift.recipient_balance,
                        message,
                    },
                    Err(error) => ChatEvent::GiftFailed {
                        user_id,
                        message: service_sentence_case(&error.to_string()),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    pub fn grant_chips_task(&self, admin_id: Uuid, target_username: String, amount: i64) {
        let service = self.clone();
        let span = info_span!(
            "chat.grant_chips_task",
            admin_id = %admin_id,
            target_username = %target_username,
            amount
        );
        tokio::spawn(
            async move {
                let event = match service
                    .grant_chips(admin_id, &target_username, amount)
                    .await
                {
                    Ok(grant) => ChatEvent::GrantSucceeded {
                        user_id: admin_id,
                        recipient_id: grant.recipient_id,
                        recipient_username: grant.recipient_username,
                        amount,
                        recipient_balance: grant.recipient_balance,
                    },
                    Err(error) => ChatEvent::GrantFailed {
                        user_id: admin_id,
                        message: service_sentence_case(&error.to_string()),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    /// `/grant @user <amount>`: an admin mints chips for a player. Admin is
    /// decided here by the same rule the session bootstrap uses,
    /// `users.is_admin || force_admin`, rather than trusted from the
    /// session; the credit leaves no ledger row by decision (see
    /// `UserChips::admin_grant`).
    async fn grant_chips(
        &self,
        admin_id: Uuid,
        target_username: &str,
        amount: i64,
    ) -> Result<GrantOutcome> {
        if amount <= 0 {
            anyhow::bail!("grant amount must be positive");
        }
        if amount > GRANT_MAX_AMOUNT {
            anyhow::bail!("grant amount is too large");
        }
        let Some(chip_service) = &self.chip_service else {
            anyhow::bail!("chip grants are unavailable");
        };

        let client = self.db.get().await?;
        let admin = User::get(&client, admin_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("admin not found"))?;
        if !(admin.is_admin || self.moderation_infra.force_admin()) {
            anyhow::bail!("/grant is admin-only");
        }
        let recipient = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("recipient not found"))?;
        drop(client);

        let recipient_balance = chip_service.grant_chips(recipient.id, amount).await?;
        Ok(GrantOutcome {
            recipient_id: recipient.id,
            recipient_username: recipient.username,
            recipient_balance,
        })
    }

    async fn gift_chips(
        &self,
        user_id: Uuid,
        target_username: &str,
        amount: i64,
    ) -> Result<GiftOutcome> {
        if amount <= 0 {
            anyhow::bail!("gift amount must be positive");
        }
        if amount > GIFT_MAX_AMOUNT {
            anyhow::bail!("gift amount is too large");
        }
        let Some(chip_service) = &self.chip_service else {
            anyhow::bail!("chip gifts are unavailable");
        };

        let client = self.db.get().await?;
        let sender = User::get(&client, user_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("sender not found"))?;
        let sender_username = sender.username.clone();
        let recipient = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("recipient not found"))?;
        if recipient.id == user_id {
            anyhow::bail!("cannot gift yourself");
        }
        let recipient_id = recipient.id;
        let recipient_username = recipient.username.clone();
        drop(client);

        let now = std::time::Instant::now();
        {
            let mut cooldowns = self.gift_cooldowns.lock_recover();
            if let Some(last) = cooldowns.get(&user_id)
                && now.duration_since(*last) < GIFT_COOLDOWN
            {
                anyhow::bail!("gift is on cooldown");
            }
            cooldowns.insert(user_id, now);
        }

        match chip_service
            .transfer_chips(user_id, recipient.id, amount)
            .await
        {
            Ok((sender_balance, recipient_balance)) => Ok(GiftOutcome {
                sender_username,
                recipient_id,
                recipient_username,
                sender_balance,
                recipient_balance,
            }),
            Err(error) => {
                self.gift_cooldowns.lock_recover().remove(&user_id);
                Err(error)
            }
        }
    }

    /// Tell the room the static took a name (`app/deadchannel/haunt`, stage
    /// 2). Fire and forget on purpose, and logged here rather than
    /// upstream: the beat is one frame of theater, and the session that
    /// just won its claim must not wait on Postgres to paint it. This
    /// replica hears the beat back over the listener like every other.
    pub(crate) fn publish_name_hit(&self, signal: NameHitSignal) {
        let db = self.db.clone();
        tokio::spawn(
            async move {
                let sent = async {
                    let client = db.get().await?;
                    notify_name_hit(&client, &signal).await
                }
                .await;
                if let Err(error) = sent {
                    tracing::warn!(
                        error = ?error,
                        user_id = %signal.user_id,
                        message_id = %signal.message_id,
                        "first contact name flicker never reached the room"
                    );
                }
            }
            .instrument(info_span!("chat.publish_name_hit")),
        );
    }

    /// What the notify worker subscribes to.
    pub const CHANNELS: &'static [Channel] = &[
        Channel::ChatMessageGilded,
        Channel::BugIssueChanged,
        Channel::DeadchannelNameHit,
    ];

    /// Keep every replica's per-message markers in step: gilds and
    /// deadchannel name hits are rebroadcast to this replica's sessions.
    /// Nothing is re-read on a resync: while the listener reconnects, gild
    /// markers only lag until the next room tail load, and a name hit fired
    /// meanwhile is simply not witnessed here.
    pub fn start_notify_worker(
        &self,
        mut signals: mpsc::UnboundedReceiver<Signal>,
    ) -> tokio::task::JoinHandle<()> {
        let service = self.clone();
        tokio::spawn(async move {
            while let Some(signal) = signals.recv().await {
                match signal {
                    Signal::Resync => {}
                    Signal::Notify {
                        channel: Channel::ChatMessageGilded,
                        payload,
                    } => service.apply_gild_notification(&payload).await,
                    Signal::Notify {
                        channel: Channel::BugIssueChanged,
                        payload,
                    } => service.apply_bug_issue_notification(&payload).await,
                    Signal::Notify {
                        channel: Channel::DeadchannelNameHit,
                        payload,
                    } => service.apply_name_hit(&payload),
                    Signal::Notify { channel, .. } => {
                        unreachable!(
                            "chat subscribed only to gilds, bug issues and name hits, got {channel:?}"
                        )
                    }
                }
            }
        })
    }

    async fn apply_bug_issue_notification(&self, payload: &str) {
        let Some((message_id, room_id)) = parse_bug_issue_payload(payload) else {
            tracing::warn!(payload, "unparseable bug issue notification payload");
            return;
        };
        let summary = match self.db.get().await {
            Ok(client) => match BugIssue::summary_for_message(&client, message_id).await {
                Ok(summary) => summary,
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        message_id = %message_id,
                        "failed to load bug issue summary for notification"
                    );
                    return;
                }
            },
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    message_id = %message_id,
                    "failed to connect for bug issue notification"
                );
                return;
            }
        };
        let _ = self.evt_tx.send(ChatEvent::MessageBugIssueUpdated {
            room_id,
            message_id,
            summary,
        });
    }

    fn apply_name_hit(&self, payload: &str) {
        match parse_name_hit_payload(payload) {
            Some(signal) => {
                let _ = self.evt_tx.send(ChatEvent::NameHit {
                    room_id: signal.room_id,
                    message_id: signal.message_id,
                    seed: signal.seed,
                });
            }
            None => tracing::warn!(payload, "unreadable deadchannel name hit payload"),
        }
    }

    async fn apply_gild_notification(&self, payload: &str) {
        let Some((message_id, room_id)) = parse_gilded_payload(payload) else {
            tracing::warn!(payload, "unparseable gild notification payload");
            return;
        };
        // A failed lookup is this one marker lagging until the next tail
        // load.
        let summary = match self.load_gild_summary(message_id).await {
            Ok(summary) => summary,
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    message_id = %message_id,
                    "failed to load gild summary for notification"
                );
                return;
            }
        };
        let _ = self.evt_tx.send(ChatEvent::MessageGildsUpdated {
            room_id,
            message_id,
            summary,
        });
    }

    async fn load_gild_summary(&self, message_id: Uuid) -> Result<Option<ChatMessageGildSummary>> {
        let client = self.db.get().await?;
        ChatMessageGild::summary_for_message(&client, message_id).await
    }

    /// Buy a gild on someone else's message. The whole thing is one
    /// fire-and-forget task because the buyer is in a modal, not in a
    /// request/response: the picker closes on the keypress and the banner
    /// arrives with the answer.
    ///
    /// This is the orchestration layer for gilding: every refusal, every
    /// failure, the ledger span, and the #lounge line are decided here, and
    /// `settle_gild` below does nothing but the transaction.
    pub fn gild_message_task(&self, user_id: Uuid, message_id: Uuid, tier: GildTier) {
        let service = self.clone();
        let span = info_span!(
            "chat.gild_message_task",
            user_id = %user_id,
            message_id = %message_id,
            tier = tier.label(),
            price = tier.price()
        );
        tokio::spawn(
            async move {
                match service.gild_message(user_id, message_id, tier).await {
                    Ok(outcome) => service.announce_gild(user_id, tier, outcome),
                    Err(GildError::Refused(refusal)) => {
                        metrics::record_gild_refused(refusal);
                        let _ = service.evt_tx.send(ChatEvent::GildFailed {
                            user_id,
                            message: refusal.message().to_string(),
                        });
                    }
                    Err(GildError::Failed(error)) => {
                        late_core::error_span!(
                            "chat_gild_failed",
                            error = ?error,
                            "failed to gild chat message"
                        );
                        let _ = service.evt_tx.send(ChatEvent::GildFailed {
                            user_id,
                            message: "Gilding failed, nothing was charged".to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    /// Everything a settled gild has to tell: the buyer, the author, every
    /// viewer of the room, and (on the threshold gild only) #lounge.
    fn announce_gild(&self, user_id: Uuid, tier: GildTier, outcome: GildOutcome) {
        metrics::record_gild_bought(tier);
        let fires_feed_line = outcome.fires_feed_line();
        // The marker itself repaints off the Postgres notify (see
        // `settle_gild`), including in this process; what is sent here is
        // only what the two people involved are told.
        let _ = self.evt_tx.send(ChatEvent::GildSucceeded {
            user_id,
            message_id: outcome.message_id,
            tier,
            buyer_username: outcome.buyer_username,
            buyer_balance: outcome.buyer_balance,
            author_user_id: outcome.author_user_id,
            author_balance: outcome.author_balance,
        });
        // The feed line fires on the threshold gild and only there, so the
        // room hears "this message is being paid for" once instead of once
        // per buyer.
        if fires_feed_line && let Some(activity) = &self.activity {
            activity.message_gilded_task(
                outcome.author_user_id,
                outcome.message_id,
                outcome.total_gilds,
                outcome.room_slug,
            );
        }
    }

    /// Read every guard, then settle. Guards run on a pooled read before the
    /// transaction opens, so a refusal costs one connection and no lock.
    pub(super) async fn gild_message(
        &self,
        user_id: Uuid,
        message_id: Uuid,
        tier: GildTier,
    ) -> Result<GildOutcome, GildError> {
        let client = self.db.get().await?;
        let Some(message) = ChatMessage::get(&client, message_id).await? else {
            return Err(GildError::Refused(GildRefusal::MessageNotFound));
        };
        if !ChatRoomMember::is_member(&client, message.room_id, user_id).await? {
            return Err(GildError::Refused(GildRefusal::NotAMember));
        }
        let Some(room) = ChatRoom::get(&client, message.room_id).await? else {
            return Err(GildError::Refused(GildRefusal::MessageNotFound));
        };
        match room.kind {
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(RoomVisibility::Public)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => {}
            RoomKind::Topic(RoomVisibility::Private)
            | RoomKind::Dm
            | RoomKind::Game(RoomVisibility::Private) => {
                return Err(GildError::Refused(GildRefusal::NotPublic));
            }
            RoomKind::Game(RoomVisibility::Public) => {
                return Err(GildError::Refused(GildRefusal::GameRoom));
            }
        }
        if message.user_id == user_id {
            return Err(GildError::Refused(GildRefusal::SelfGild));
        }
        let Some(author) = User::get(&client, message.user_id).await? else {
            return Err(GildError::Refused(GildRefusal::MessageNotFound));
        };
        if author.is_bot() {
            return Err(GildError::Refused(GildRefusal::BotAuthor));
        }
        // The buyer is the session that pressed the key, so a missing row
        // here is not a rule saying no, it is the database contradicting
        // itself. Nothing to tell the buyer, everything to tell the log.
        let Some(buyer) = User::get(&client, user_id).await? else {
            return Err(GildError::Failed(anyhow::anyhow!(
                "gild buyer {user_id} has no user row"
            )));
        };
        drop(client);

        let now = std::time::Instant::now();
        {
            let mut cooldowns = self.gild_cooldowns.lock_recover();
            if let Some(last) = cooldowns.get(&user_id)
                && now.duration_since(*last) < GILD_COOLDOWN
            {
                return Err(GildError::Refused(GildRefusal::OnCooldown));
            }
            cooldowns.insert(user_id, now);
        }

        // A gild that never landed must not spend the buyer's window.
        match self.settle_gild(user_id, &message, author.id, tier).await {
            Ok(settled) => Ok(GildOutcome {
                message_id,
                tier,
                buyer_username: buyer.username,
                buyer_balance: settled.buyer_balance,
                author_user_id: author.id,
                author_balance: settled.author_balance,
                total_gilds: settled.total_gilds,
                upgraded_from: settled.upgraded_from,
                room_slug: room.slug,
            }),
            Err(error) => {
                self.gild_cooldowns.lock_recover().remove(&user_id);
                Err(error)
            }
        }
    }

    /// Test seam: forget this buyer's cooldown stamp, so a test can walk one
    /// buyer through several buys without waiting out [`GILD_COOLDOWN`].
    #[cfg(test)]
    pub(super) fn lift_gild_cooldown(&self, user_id: Uuid) {
        self.gild_cooldowns.lock_recover().remove(&user_id);
    }

    /// The one transaction: lock the message, place the gild, move the
    /// chips, count what the message now holds. Every early return drops the
    /// transaction, which rolls it back, so a refusal here is uncharged too.
    async fn settle_gild(
        &self,
        user_id: Uuid,
        message: &ChatMessage,
        author_id: Uuid,
        tier: GildTier,
    ) -> Result<SettledGild, GildError> {
        let mut client = self.db.get().await?;
        let tx = client.transaction().await.map_err(anyhow::Error::from)?;
        // Serializes every gild on this message, which is what makes both the
        // placement's read-then-write and the threshold count exact.
        let Some(locked_author) = ChatMessageGild::lock_message_author(&tx, message.id).await?
        else {
            return Err(GildError::Refused(GildRefusal::MessageNotFound));
        };
        if locked_author != author_id {
            return Err(GildError::Failed(anyhow::anyhow!(
                "message author changed under the gild lock"
            )));
        }
        let (upgraded_from, gild_id) =
            match ChatMessageGild::place_in_tx(&tx, message.id, author_id, user_id, tier).await? {
                GildPlacement::Placed(gild) => (None, gild.id),
                GildPlacement::Upgraded { from, gild } => (Some(from), gild.id),
                GildPlacement::SameTier => {
                    return Err(GildError::Refused(GildRefusal::AlreadyGilded));
                }
                GildPlacement::HeldHigher(_) => {
                    return Err(GildError::Refused(GildRefusal::HeldHigher));
                }
            };
        let Some((buyer_chips, author_chips)) = UserChips::transfer_gild(
            &tx,
            user_id,
            author_id,
            tier.price(),
            tier.author_share(),
            gild_id,
        )
        .await?
        else {
            return Err(GildError::Refused(GildRefusal::InsufficientChips));
        };
        let total_gilds = ChatMessageGild::count_for_message(&tx, message.id).await?;
        // The repaint rides Postgres, not this process's broadcast, so both
        // replicas learn about the marker the same way and there is exactly
        // one code path that draws it.
        ChatMessageGild::notify_gilded(&tx, message.id, message.room_id).await?;
        tx.commit().await.map_err(anyhow::Error::from)?;
        drop(client);

        Ok(SettledGild {
            buyer_balance: buyer_chips.balance,
            author_balance: author_chips.balance,
            total_gilds,
            upgraded_from,
        })
    }

    pub fn list_reaction_owners_task(&self, user_id: Uuid, message_id: Uuid) {
        let service = self.clone();
        let span = info_span!(
            "chat.list_reaction_owners_task",
            user_id = %user_id,
            message_id = %message_id
        );
        tokio::spawn(
            async move {
                let event = match service.list_reaction_owners(user_id, message_id).await {
                    Ok((gilds, owners, usernames)) => ChatEvent::ReactionOwnersListed {
                        user_id,
                        message_id,
                        gilds,
                        owners,
                        usernames,
                    },
                    Err(e) => ChatEvent::ReactionOwnersListFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    /// The `ff` overlay: who gilded the message and who reacted, with the
    /// usernames for both. Room membership is the auth boundary, as for the
    /// reactions alone.
    async fn list_reaction_owners(
        &self,
        user_id: Uuid,
        message_id: Uuid,
    ) -> Result<(
        Vec<ChatMessageGild>,
        Vec<ChatMessageReactionOwners>,
        HashMap<Uuid, String>,
    )> {
        let client = self.db.get().await?;
        let message = ChatMessage::get(&client, message_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Message not found"))?;
        let is_member = ChatRoomMember::is_member(&client, message.room_id, user_id).await?;
        if !is_member {
            anyhow::bail!("You are not a member of this room");
        }
        let gilds = ChatMessageGild::list_for_message(&client, message_id).await?;
        let owners = ChatMessageReaction::list_owners_for_message(&client, message_id).await?;
        let mut owner_ids: Vec<Uuid> = owners
            .iter()
            .flat_map(|reaction| reaction.user_ids.iter().copied())
            .chain(gilds.iter().map(|gild| gild.user_id))
            .collect();
        owner_ids.sort();
        owner_ids.dedup();
        let usernames = User::list_usernames_by_ids(&client, &owner_ids).await?;
        Ok((gilds, owners, usernames))
    }

    pub fn list_public_rooms_task(&self, user_id: Uuid) {
        let service = self.clone();
        let span = info_span!("chat.list_public_rooms_task", user_id = %user_id);
        tokio::spawn(
            async move {
                let event = match service.list_public_rooms().await {
                    Ok((title, rooms)) => ChatEvent::PublicRoomsListed {
                        user_id,
                        title,
                        rooms,
                    },
                    Err(e) => ChatEvent::PublicRoomsListFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    async fn list_public_rooms(&self) -> Result<(String, Vec<String>)> {
        let client = self.db.get().await?;
        let rows = ChatRoom::list_public_topic_room_summaries(&client).await?;

        let rooms: Vec<String> = rows
            .into_iter()
            .map(|row| {
                let label = row
                    .slug
                    .map(|slug| format!("#{slug}"))
                    .or_else(|| row.language_code.map(|code| format!("language:{code}")))
                    .unwrap_or(row.kind);
                let noun = if row.member_count == 1 {
                    "member"
                } else {
                    "members"
                };
                format!("{label} ({} {noun})", row.member_count)
            })
            .collect();
        let rooms = if rooms.is_empty() {
            vec!["No public rooms".to_string()]
        } else {
            rooms
        };

        Ok(("Public Rooms".to_string(), rooms))
    }

    pub fn ignore_user_task(&self, user_id: Uuid, target_username: String) {
        let service = self.clone();
        let span =
            info_span!("chat.ignore_user_task", user_id = %user_id, target = %target_username);
        tokio::spawn(
            async move {
                let event = match service.ignore_user(user_id, &target_username).await {
                    Ok((ignored_user_ids, message)) => ChatEvent::IgnoreListUpdated {
                        user_id,
                        ignored_user_ids,
                        message,
                    },
                    Err(e) => ChatEvent::IgnoreFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    async fn ignore_user(
        &self,
        user_id: Uuid,
        target_username: &str,
    ) -> Result<(Vec<Uuid>, String)> {
        let client = self.db.get().await?;
        let target = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("User '{}' not found", target_username))?;
        if target.id == user_id {
            anyhow::bail!("Cannot ignore yourself");
        }
        let (changed, ids) = User::add_ignored_user_id(&client, user_id, target.id).await?;
        if !changed {
            anyhow::bail!("@{} is already ignored", target.username);
        }
        Ok((ids, format!("Ignored @{}", target.username)))
    }

    pub fn unignore_user_task(&self, user_id: Uuid, target_username: String) {
        let service = self.clone();
        let span =
            info_span!("chat.unignore_user_task", user_id = %user_id, target = %target_username);
        tokio::spawn(
            async move {
                let event = match service.unignore_user(user_id, &target_username).await {
                    Ok((ignored_user_ids, message)) => ChatEvent::IgnoreListUpdated {
                        user_id,
                        ignored_user_ids,
                        message,
                    },
                    Err(e) => ChatEvent::IgnoreFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    async fn unignore_user(
        &self,
        user_id: Uuid,
        target_username: &str,
    ) -> Result<(Vec<Uuid>, String)> {
        let client = self.db.get().await?;
        let target = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("User '{}' not found", target_username))?;
        if target.id == user_id {
            anyhow::bail!("Cannot unignore yourself");
        }
        let (changed, ids) = User::remove_ignored_user_id(&client, user_id, target.id).await?;
        if !changed {
            anyhow::bail!("@{} is not ignored", target.username);
        }
        Ok((ids, format!("Unignored @{}", target.username)))
    }

    pub fn friend_user_task(&self, user_id: Uuid, target_username: String) {
        self.friend_mark_task(user_id, target_username, true);
    }

    pub fn unfriend_user_task(&self, user_id: Uuid, target_username: String) {
        self.friend_mark_task(user_id, target_username, false);
    }

    fn friend_mark_task(&self, user_id: Uuid, target_username: String, add: bool) {
        let service = self.clone();
        let span =
            info_span!("chat.friend_mark_task", user_id = %user_id, target = %target_username, add);
        tokio::spawn(
            async move {
                let event = match service
                    .update_friend_mark(user_id, &target_username, add)
                    .await
                {
                    Ok((friend_user_ids, target_user_id, target_username, message)) => {
                        ChatEvent::FriendListUpdated {
                            user_id,
                            friend_user_ids,
                            target_user_id,
                            target_username,
                            message,
                        }
                    }
                    Err(e) => ChatEvent::FriendFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    async fn update_friend_mark(
        &self,
        user_id: Uuid,
        target_username: &str,
        add: bool,
    ) -> Result<(Vec<Uuid>, Uuid, String, String)> {
        let client = self.db.get().await?;
        let target = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("User '{}' not found", target_username))?;
        if target.id == user_id {
            anyhow::bail!(
                "Cannot {} yourself",
                if add { "friend" } else { "unfriend" }
            );
        }
        let (changed, ids) = if add {
            User::add_friend_user_id(&client, user_id, target.id).await?
        } else {
            User::remove_friend_user_id(&client, user_id, target.id).await?
        };
        if !changed && add {
            anyhow::bail!("@{} is already a friend", target.username);
        } else if !changed {
            anyhow::bail!("@{} is not a friend", target.username);
        }
        let message = if add {
            format!("Added @{} to friends", target.username)
        } else {
            format!("Removed @{} from friends", target.username)
        };
        Ok((ids, target.id, target.username, message))
    }

    pub fn open_public_room_task(&self, user_id: Uuid, slug: String) {
        let service = self.clone();
        let span = info_span!("chat.open_public_room_task", user_id = %user_id, slug = %slug);
        tokio::spawn(
            async move {
                match service.open_public_room(user_id, &slug).await {
                    Ok(room_id) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomJoined {
                            user_id,
                            room_id,
                            slug,
                        });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    pub fn join_public_room_task(&self, user_id: Uuid, room_id: Uuid, slug: String) {
        let service = self.clone();
        let span = info_span!("chat.join_public_room_task", user_id = %user_id, room_id = %room_id, slug = %slug);
        tokio::spawn(
            async move {
                match service.join_public_room(user_id, room_id).await {
                    Ok(room_id) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomJoined {
                            user_id,
                            room_id,
                            slug,
                        });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    pub fn join_game_room_task(&self, user_id: Uuid, room_id: Uuid) {
        let service = self.clone();
        let span = info_span!("chat.join_game_room_task", user_id = %user_id, room_id = %room_id);
        tokio::spawn(
            async move {
                match service.join_game_room(user_id, room_id).await {
                    Ok(GameRoomJoin::Joined(room_id)) => {
                        let _ = service
                            .evt_tx
                            .send(ChatEvent::GameRoomJoined { user_id, room_id });
                    }
                    // Nothing to tell the user: the surface that asked for
                    // this join draws no chat when the join does not land.
                    Ok(GameRoomJoin::PlayersOnly) => {}
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn join_public_room(&self, user_id: Uuid, room_id: Uuid) -> Result<Uuid> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Room not found"))?;
        match room.kind {
            RoomKind::Topic(RoomVisibility::Public) => {}
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(RoomVisibility::Private)
            | RoomKind::Dm
            | RoomKind::Game(_)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => {
                anyhow::bail!("Only public rooms can be joined from discover")
            }
        }
        ChatRoomMember::join(&client, room.id, user_id).await?;
        Ok(room.id)
    }

    pub(crate) async fn join_game_room(
        &self,
        user_id: Uuid,
        room_id: Uuid,
    ) -> Result<GameRoomJoin> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Room not found"))?;
        match room.kind {
            // House tables, stream chats and match chats are public: anyone
            // who opens the surface joins and talks.
            RoomKind::Game(RoomVisibility::Public) => {}
            // The one private flavor left is a match claimed while match
            // chat was players-only, where the two memberships written at
            // claim time are the whole room; a spectator walking into one
            // stays out, which is an outcome and not an error.
            RoomKind::Game(RoomVisibility::Private) => {
                if !ChatRoomMember::is_member(&client, room.id, user_id).await? {
                    return Ok(GameRoomJoin::PlayersOnly);
                }
            }
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(_)
            | RoomKind::Dm
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => anyhow::bail!("Only game rooms can be joined here"),
        }
        // A ban is what keeps someone out of a public game room, and
        // `ChatRoomMember::join` is where that is enforced for every join path.
        ChatRoomMember::join(&client, room.id, user_id).await?;
        Ok(GameRoomJoin::Joined(room.id))
    }

    async fn open_public_room(&self, user_id: Uuid, slug: &str) -> Result<Uuid> {
        // The one gated join in the app (GAME.md, First contact stage 4):
        // the invitation is the key, because an open door would let people
        // skip the eligibility funnel the haunting exists to drive.
        if slug
            .trim()
            .eq_ignore_ascii_case(late_core::models::chat_room::DEADCHANNEL_SLUG)
        {
            return self.join_deadchannel_room(user_id).await;
        }
        let client = self.db.get().await?;
        // Public rooms are hosted, not owned: only mods edit their topic and
        // rules. Whether this call opens a brand-new room decides whether the
        // house gets told about it, so look before creating.
        let existed = ChatRoom::find_topic_room(&client, RoomVisibility::Public, slug)
            .await?
            .is_some();
        // A new room is created without auto-join. An existing one keeps
        // whatever a mod set: `/join` on a filled room must not unfill it.
        let room = ChatRoom::get_or_create_public_room(&client, slug).await?;
        if !existed {
            ChatRoom::set_creator(&client, room.id, user_id).await?;
        }
        tracing::info!(
            slug = %slug,
            room_id = %room.id,
            existed,
            "public room opened"
        );
        ChatRoomMember::join(&client, room.id, user_id).await?;
        drop(client);
        if !existed && let Err(error) = self.announce_new_public_room(user_id, room.id, slug).await
        {
            // The room exists and the caller is in it. A missed notice is worth
            // logging, never worth telling them their room failed to open.
            tracing::error!(?error, slug = %slug, room_id = %room.id, "failed to announce new public room");
        }
        Ok(room.id)
    }

    /// `/join #deadchannel`, the invitation's only instruction (GAME.md,
    /// First contact stage 4). Without the stamp the caller gets the exact
    /// static line the reserved topic slug always gives, so from outside
    /// the door and the wall are indistinguishable; with it the haunted
    /// channel opens, seeded on the first invited entry.
    async fn join_deadchannel_room(&self, user_id: Uuid) -> Result<Uuid> {
        let client = self.db.get().await?;
        let user = User::get(&client, user_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("user not found"))?;
        if late_core::models::user::extract_first_contact_invited_at(&user.settings).is_none() {
            anyhow::bail!("only static on that channel");
        }
        let room = ChatRoom::get_or_create_deadchannel_room(&client).await?;
        ChatRoomMember::join(&client, room.id, user_id).await?;
        tracing::info!(user_id = %user_id, username = %user.username, room_id = %room.id, "deadchannel joined by invitation");
        // Consent creates the character (GAME.md, Phase 2): the runner row,
        // wearing a random level-1 look. A conditional insert, so a second
        // device finds the runner already there and keeps its face, and a
        // runner who left comes back wearing the same one; only a fresh row
        // counts as the ladder's last beat, and the statements say which
        // this was.
        let look = crate::app::deadchannel::runner::state::Look::random(1, &mut rand::thread_rng());
        let (runner, origin) =
            late_core::models::deadchannel_runner::DeadchannelRunner::ensure_for_user(
                &client,
                user_id,
                &look.to_json(),
            )
            .await?;
        match origin {
            late_core::models::deadchannel_runner::RunnerOrigin::Created => {
                tracing::info!(user_id = %user_id, username = %user.username, runner_id = %runner.id, "runner created");
                crate::metrics::record_first_contact_beat(
                    crate::metrics::FirstContactBeat::RunnerCreated,
                );
                // The voice welcomes a new runner on the wire: the story,
                // the keys, the rules, the way out. Once per person, because
                // only the winning insert lands here; a return or a second
                // device finds the welcome already in the room's history.
                self.post_wire_line_task(crate::app::deadchannel::runner::data::welcome(
                    &user.username,
                ));
            }
            late_core::models::deadchannel_runner::RunnerOrigin::Returned => {
                tracing::info!(user_id = %user_id, username = %user.username, runner_id = %runner.id, "runner returned");
                crate::metrics::record_runner_door(crate::metrics::RunnerDoor::Returned);
                // The wire hears who is around: the same conditional clear
                // that reopened the door says this was the one join that did.
                // Named, not mentioned: the runner is the one who came back.
                self.post_wire_line_task(format!("{} is back on the wire.", user.username));
            }
            late_core::models::deadchannel_runner::RunnerOrigin::Existing => {}
        }
        Ok(room.id)
    }

    /// A fresh public room gets two system lines: one in the room telling the
    /// creator to write down what it is about and its rules, and one in
    /// #moderators so a mod can come and set them for real. Written as
    /// ordinary messages, never activity lines (`Wording::Activity`): these
    /// have to read as messages and light an unread badge for the mods.
    async fn announce_new_public_room(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        slug: &str,
    ) -> Result<()> {
        let client = self.db.get().await?;
        let system_user_id = match User::find_by_fingerprint(&client, SYSTEM_FINGERPRINT).await? {
            Some(user) => user.id,
            None => return Ok(()),
        };
        let creator = User::get(&client, user_id)
            .await?
            .map(|user| user.username)
            .unwrap_or_else(|| "someone".to_string());
        let moderators =
            ChatRoom::find_topic_room(&client, RoomVisibility::Private, MODERATORS_SLUG).await?;
        drop(client);

        self.send_system_message(
            system_user_id,
            room_id,
            format!(
                "Welcome to #{slug}. Say here what this room is about and what its rules \
                 should be, then message a moderator (ask in #help) and they will set them \
                 on the room."
            ),
        )
        .await?;

        if let Some(moderators) = moderators {
            self.send_system_message(
                system_user_id,
                moderators.id,
                format!("{creator} opened #{slug}. Set its topic and rules with /roominfo."),
            )
            .await?;
        }
        Ok(())
    }

    /// Say a house line into `room_id` as the `system` author, off-thread.
    /// The Nightcap's one caller (`clubhouse/nightcap/svc.rs`) announces
    /// every drink the bar pours; nothing waits on it, so a failure is
    /// logged here and nowhere else.
    ///
    /// An ordinary message, never an activity line: a marked line
    /// (`chat_messages.is_activity`) is diverted into the #lounge activity
    /// ticker and stripped out of every room's messages, and this one has to
    /// read as a message on the wall out back.
    /// The system user is ensured at startup by the lounge feed task; before
    /// that lands (or with the feed disabled) the house says nothing.
    pub fn send_house_line_task(&self, room_id: Uuid, body: String) {
        let Some(system_user_id) = self.system_user_id() else {
            return;
        };
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(error) = service
                .send_system_message(system_user_id, room_id, body)
                .await
            {
                crate::metrics::record_nightcap_house_failure(
                    crate::app::clubhouse::nightcap::svc::NightcapHouseFailure::HouseLine,
                );
                tracing::warn!(error = ?error, room_id = %room_id, "failed to post a house line");
            }
        });
    }

    /// Post `body` into `room_id` as the system bot, joining it to the room
    /// first: `send_message` requires membership of every author.
    async fn send_system_message(
        &self,
        system_user_id: Uuid,
        room_id: Uuid,
        body: String,
    ) -> Result<()> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("room not found"))?;
        ChatRoomMember::join(&client, room_id, system_user_id).await?;
        drop(client);
        self.send_message(SendMessageParams {
            user_id: system_user_id,
            room_id,
            room_slug: room.slug,
            body,
            reply_to_message_id: None,
            reply_to_user_id: None,
            is_admin: false,
            wording: Wording::Typed,
        })
        .await?;
        Ok(())
    }

    async fn create_private_room(&self, user_id: Uuid, slug: &str) -> Result<Uuid> {
        let client = self.db.get().await?;
        let room = ChatRoom::create_private_room(&client, slug, user_id).await?;
        ChatRoomMember::join(&client, room.id, user_id).await?;
        let display_name = room.slug.as_deref().unwrap_or("private");
        VoiceChannel::upsert_for_target(&client, TARGET_CHAT_ROOM, room.id, display_name, true)
            .await?;
        Ok(room.id)
    }

    /// Create a private room and record its topic/rules in one go, from the
    /// room-info form. Reuses the plain create path so the voice channel,
    /// membership and creator are set up identically. Public rooms never come
    /// through here: they are hosted, and only a mod sets their info.
    pub fn create_private_room_with_info_task(
        &self,
        user_id: Uuid,
        slug: String,
        topic: Option<String>,
        rules: Option<String>,
    ) {
        let service = self.clone();
        let span =
            info_span!("chat.create_private_room_with_info", user_id = %user_id, slug = %slug);
        tokio::spawn(
            async move {
                let result = service
                    .create_private_room_with_info(
                        user_id,
                        &slug,
                        topic.as_deref(),
                        rules.as_deref(),
                    )
                    .await;
                match result {
                    Ok(room_id) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomCreated {
                            user_id,
                            room_id,
                            slug,
                        });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomCreateFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn create_private_room_with_info(
        &self,
        user_id: Uuid,
        slug: &str,
        topic: Option<&str>,
        rules: Option<&str>,
    ) -> Result<Uuid> {
        let room_id = self.create_private_room(user_id, slug).await?;
        let client = self.db.get().await?;
        ChatRoom::set_topic_and_rules(&client, room_id, topic, rules).await?;
        Ok(room_id)
    }

    /// Update a room's topic and rules from the `/roominfo` form. `is_mod` is
    /// the actor's staff standing, passed in because authority differs by room:
    /// a private room answers to its owner, a public one to the house.
    pub fn set_room_info_task(
        &self,
        user_id: Uuid,
        is_mod: bool,
        room_id: Uuid,
        topic: Option<String>,
        rules: Option<String>,
    ) {
        let service = self.clone();
        let span = info_span!("chat.set_room_info", user_id = %user_id, room_id = %room_id, is_mod);
        tokio::spawn(
            async move {
                let event = match service
                    .set_room_info(user_id, is_mod, room_id, topic.as_deref(), rules.as_deref())
                    .await
                {
                    Ok(room_slug) => ChatEvent::RoomInfoUpdated {
                        user_id,
                        room_id,
                        room_slug,
                    },
                    Err(e) => ChatEvent::RoomFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    /// The one place room-info authority is decided. Mods may edit any room's
    /// info; otherwise only a private topic room, and only by its current
    /// owner (`ChatRoom::owner_id`, which succeeds to the earliest remaining
    /// member when a creator leaves).
    async fn set_room_info(
        &self,
        user_id: Uuid,
        is_mod: bool,
        room_id: Uuid,
        topic: Option<&str>,
        rules: Option<&str>,
    ) -> Result<String> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("room not found"))?;
        if !is_mod {
            match room.kind {
                RoomKind::Topic(RoomVisibility::Private) => {}
                RoomKind::Lounge
                | RoomKind::Language
                | RoomKind::Topic(RoomVisibility::Public)
                | RoomKind::Dm
                | RoomKind::Game(_)
                | RoomKind::Deadchannel
                | RoomKind::Nightcap => {
                    anyhow::bail!("only a moderator can set this room's info")
                }
            }
            match ChatRoom::owner_id(&client, room_id).await? {
                Some(owner) if owner == user_id => {}
                _ => anyhow::bail!("only the room's owner can set its info"),
            }
        }
        let room = ChatRoom::set_topic_and_rules(&client, room_id, topic, rules).await?;
        Ok(room.slug.unwrap_or_else(|| room.kind.as_str().to_string()))
    }

    pub fn leave_room_task(&self, user_id: Uuid, room_id: Uuid, slug: String) {
        let service = self.clone();
        let span = info_span!("chat.leave_room_task", user_id = %user_id, slug = %slug);
        tokio::spawn(
            async move {
                match service.leave_room(user_id, room_id).await {
                    Ok(()) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomLeft { user_id, slug });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::LeaveFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn leave_room(&self, user_id: Uuid, room_id: Uuid) -> Result<()> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Room not found"))?;
        if room.permanent {
            let name = room.slug.as_deref().unwrap_or("this room");
            anyhow::bail!("Cannot leave #{name} (permanent room)");
        }
        // The name for the wire's "went dark" line, read before anything
        // is written: a lookup that fails here fails the leave whole, never
        // after the membership and the stamp have already landed.
        let deadchannel_username = match room.kind {
            RoomKind::Deadchannel => match User::get(&client, user_id).await? {
                Some(user) => Some(user.username),
                None => anyhow::bail!("user not found"),
            },
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(_)
            | RoomKind::Dm
            | RoomKind::Game(_)
            | RoomKind::Nightcap => None,
        };
        ChatRoomMember::leave(&client, room_id, user_id).await?;
        // Leaving #deadchannel closes the undercity gate, on this replica
        // and every other: the stamp fires `deadchannel_runner_changed`, so
        // the runner drops out of each replica's looks directory and out of
        // `App::is_runner` on the next tick edge. The character survives the
        // leave, so an invited rejoin gets the same face back.
        if let Some(username) = deadchannel_username {
            let left = late_core::models::deadchannel_runner::DeadchannelRunner::mark_left(
                &client, user_id,
            )
            .await?;
            if left {
                tracing::info!(user_id = %user_id, username = %username, "runner left the deadchannel");
                crate::metrics::record_runner_door(crate::metrics::RunnerDoor::Left);
                // Going dark is news, once: the conditional stamp says this
                // was the leave that shut the door. The name is said, not
                // mentioned: the leaver asked the wire to go quiet.
                self.post_wire_line_task(format!("{username} went dark."));
            }
        }
        Ok(())
    }

    pub fn create_permanent_room_task(&self, user_id: Uuid, slug: String) {
        let service = self.clone();
        let span = info_span!("chat.create_permanent_room", user_id = %user_id, slug = %slug);
        tokio::spawn(
            async move {
                match service.create_permanent_room(&slug).await {
                    Ok(_) => {
                        let _ = service
                            .evt_tx
                            .send(ChatEvent::PermanentRoomCreated { user_id, slug });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::AdminFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn create_permanent_room(&self, slug: &str) -> Result<()> {
        let client = self.db.get().await?;
        let room = ChatRoom::ensure_permanent(&client, slug).await?;
        let added = ChatRoom::add_all_users(&client, room.id).await?;
        tracing::info!(slug = %slug, room_id = %room.id, users_added = added, "permanent room created");
        Ok(())
    }

    pub fn fill_room_task(&self, user_id: Uuid, slug: String) {
        let service = self.clone();
        let span = info_span!("chat.fill_room", user_id = %user_id, slug = %slug);
        tokio::spawn(
            async move {
                match service.fill_room(&slug).await {
                    Ok(users_added) => {
                        let _ = service.evt_tx.send(ChatEvent::RoomFilled {
                            user_id,
                            slug,
                            users_added,
                        });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::AdminFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn fill_room(&self, slug: &str) -> Result<u64> {
        let client = self.db.get().await?;
        if let Some(room) = ChatRoom::find_topic_room(&client, RoomVisibility::Public, slug).await?
        {
            ChatRoom::set_auto_join(&client, room.id, true).await?;
            let users_added = ChatRoom::add_all_users(&client, room.id).await?;
            tracing::info!(slug = %slug, room_id = %room.id, users_added, "room filled and auto-join enabled");
            return Ok(users_added);
        }
        if ChatRoom::find_topic_room(&client, RoomVisibility::Private, slug)
            .await?
            .is_some()
        {
            anyhow::bail!("Only public rooms can be filled");
        }
        anyhow::bail!("Public room #{slug} not found")
    }

    pub fn invite_user_to_room_task(&self, user_id: Uuid, room_id: Uuid, target_username: String) {
        let service = self.clone();
        let span = info_span!(
            "chat.invite_user_to_room_task",
            user_id = %user_id,
            room_id = %room_id,
            target = %target_username
        );
        tokio::spawn(
            async move {
                let event = match service
                    .invite_user_to_room(user_id, room_id, &target_username)
                    .await
                {
                    Ok((room_slug, username)) => ChatEvent::InviteSucceeded {
                        user_id,
                        room_id,
                        room_slug,
                        username,
                    },
                    Err(e) => ChatEvent::InviteFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    /// Run `/kick`, `/ban` or `/unban` against a room. The work is the
    /// moderation service's room action, so ownership, staff rank, the audit
    /// log and the target's live session all behave exactly as they do from
    /// the mod surface.
    pub(crate) fn room_mod_task(
        &self,
        user_id: Uuid,
        permissions: Permissions,
        request: RoomModRequest,
    ) {
        let service = self.clone();
        let action = request.action;
        let target_username = request.username.clone();
        let span = info_span!(
            "chat.room_mod_task",
            user_id = %user_id,
            action = action.past_tense(),
            room = ?request.room,
            target = %target_username
        );
        tokio::spawn(
            async move {
                let moderation = service.moderation_service();
                let event = match moderation.room_command(user_id, permissions, request).await {
                    Ok(done) => ChatEvent::RoomModSucceeded {
                        user_id,
                        room_slug: done.room_slug,
                        username: target_username,
                        action,
                    },
                    Err(e) => ChatEvent::RoomModFailed {
                        user_id,
                        message: e.to_string(),
                    },
                };
                let _ = service.evt_tx.send(event);
            }
            .instrument(span),
        );
    }

    async fn invite_user_to_room(
        &self,
        user_id: Uuid,
        room_id: Uuid,
        target_username: &str,
    ) -> Result<(String, String)> {
        let client = self.db.get().await?;
        let room = ChatRoom::get(&client, room_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Room not found"))?;
        match room.kind {
            RoomKind::Dm => anyhow::bail!("Cannot invite users to a DM"),
            RoomKind::Lounge
            | RoomKind::Language
            | RoomKind::Topic(_)
            | RoomKind::Game(_)
            | RoomKind::Deadchannel
            | RoomKind::Nightcap => {}
        }
        let is_member = ChatRoomMember::is_member(&client, room_id, user_id).await?;
        if !is_member {
            anyhow::bail!("You are not a member of this room");
        }

        let target = User::find_by_username(&client, target_username)
            .await?
            .ok_or_else(|| anyhow::anyhow!("User '{}' not found", target_username))?;
        if target.id == user_id {
            anyhow::bail!("Cannot invite yourself");
        }

        ChatRoomMember::join(&client, room_id, target.id).await?;
        let room_slug = room
            .slug
            .clone()
            .unwrap_or_else(|| room.kind.as_str().to_string());
        Ok((room_slug, target.username))
    }

    pub fn delete_permanent_room_task(&self, user_id: Uuid, slug: String) {
        let service = self.clone();
        let span = info_span!("chat.delete_permanent_room", user_id = %user_id, slug = %slug);
        tokio::spawn(
            async move {
                match service.delete_permanent_room(&slug).await {
                    Ok(_) => {
                        let _ = service
                            .evt_tx
                            .send(ChatEvent::PermanentRoomDeleted { user_id, slug });
                    }
                    Err(e) => {
                        let _ = service.evt_tx.send(ChatEvent::AdminFailed {
                            user_id,
                            message: e.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn delete_permanent_room(&self, slug: &str) -> Result<()> {
        let client = self.db.get().await?;
        let count = ChatRoom::delete_permanent(&client, slug).await?;
        if count == 0 {
            anyhow::bail!("Permanent room #{slug} not found");
        }
        tracing::info!(slug = %slug, "permanent room deleted");
        Ok(())
    }

    pub fn delete_message_task(&self, user_id: Uuid, message_id: Uuid, permissions: Permissions) {
        let service = self.clone();
        let span = info_span!("chat.delete_message", user_id = %user_id, message_id = %message_id);
        tokio::spawn(
            async move {
                match service
                    .delete_message(user_id, message_id, permissions)
                    .await
                {
                    Ok(room_id) => {
                        let _ = service.evt_tx.send(ChatEvent::MessageDeleted {
                            user_id,
                            room_id,
                            message_id,
                        });
                    }
                    Err(error) => {
                        let message = match error {
                            DeleteError::Refused(refusal) => refusal.message(),
                            DeleteError::Failed(error) => {
                                late_core::error_span!(
                                    "chat_delete_failed",
                                    error = ?error,
                                    "delete failed"
                                );
                                "Could not delete message. Please try again."
                            }
                        };
                        let _ = service.evt_tx.send(ChatEvent::DeleteFailed {
                            user_id,
                            message: message.to_string(),
                        });
                    }
                }
            }
            .instrument(span),
        );
    }

    async fn delete_message(
        &self,
        user_id: Uuid,
        message_id: Uuid,
        permissions: Permissions,
    ) -> Result<Uuid, DeleteError> {
        let mut client = self.db.get().await?;
        // Look up the message to get room_id
        let msg = match ChatMessage::get(&client, message_id).await? {
            Some(msg) => msg,
            None => return Err(DeleteError::Refused(DeleteRefusal::Gone)),
        };
        let is_owner = msg.user_id == user_id;
        let target_tier = if is_owner {
            Tier::Regular
        } else {
            target_tier_for_user_id(&client, msg.user_id).await?
        };
        if !is_owner && !permissions.can(Caps::DELETE_OTHER_MESSAGE, target_tier) {
            return Err(DeleteError::Refused(DeleteRefusal::NotTheirs));
        }
        let tx = client
            .transaction()
            .await
            .context("opening the delete's transaction")?;
        let count = if is_owner {
            ChatMessage::delete_by_author(&tx, message_id, user_id).await?
        } else {
            ChatMessage::delete_by_admin(&tx, message_id).await?
        };
        // Deleted between the read above and here.
        if count == 0 {
            return Err(DeleteError::Refused(DeleteRefusal::Gone));
        }
        ModerationAuditLog::record_if(
            &tx,
            permissions.should_audit(is_owner),
            user_id,
            "message_delete",
            "message",
            Some(message_id),
            // The row is hard-deleted below, and the body is the only pointer
            // to any uploaded image's R2 URL. Takedowns recover it from here.
            json!({ "room_id": msg.room_id, "body": msg.body }),
        )
        .await?;
        tx.commit().await.context("committing the delete")?;
        tracing::info!(message_id = %message_id, "message deleted");
        Ok(msg.room_id)
    }
}

#[cfg(test)]
#[path = "svc_internal_test.rs"]
mod svc_internal_test;
