//! The #lounge system feed: one background task drains the global activity
//! broadcast, keeps the events `filter::lounge_includes` approves, and posts
//! each as a persisted chat message authored by the `system` bot user and
//! marked an activity line (`chat_messages.is_activity`, `Wording::Activity`).
//! The TUI never shows these as chat rows: `ChatState` diverts them (see
//! `chat/ui_text.rs::activity_line_text`) into the one-row activity ticker
//! rendered in the composer-gap row. IRC clients see ordinary PRIVMSGs from
//! the `system` nick. History pages, search, unread counts, `/summary` and
//! the paper leave them out by the mark.
//!
//! A headline (`filter::lounge_headline`) is the other kind of line: a
//! plain message from `system`, unmarked, so it reads, pages, searches and
//! counts like any message, and pinned to the room's title for a while
//! (`chat/headline.rs`).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::Result;
use late_core::db::Db;
use late_core::models::{
    chat_room_member::ChatRoomMember,
    user::{User, UserParams},
};
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use uuid::Uuid;

use crate::app::chat::svc::{ChatService, SendLoungeMessageTask, Wording};
use crate::usernames::UsernameDirectory;

use super::channel::ActivityReceiver;
use super::event::{ActivityEvent, ActivityKind};
use super::filter::{lounge_headline, lounge_includes};

/// The system feed's author row. Same lazily-ensured bot pattern as the
/// ghost users; `settings.system` additionally keeps it off the chat
/// leaderboards (`leaderboard.rs`, the chat boards).
///
/// Prod note: `system` was squatted by a real zero-message account until
/// 2026-07-12, when the owner renamed it to `system-9` to free the nick.
/// First deploy creates this row and the case-insensitive unique username
/// index reserves it from then on.
pub const SYSTEM_FINGERPRINT: &str = "system-fp-000";
pub const SYSTEM_USERNAME: &str = "system";

/// What an activity line's body starts with. Presentation only, for IRC
/// clients, who read it verbatim (`<system> · mira joined`); the ticker
/// drops it. What makes a line an activity line is the mark it was stored
/// with (`ChatMessage::is_activity`), which nobody can type, so a pasted
/// `· ` is only text.
pub const SYSTEM_LINE_PREFIX: &str = "· ";

/// Same user re-sitting at the same table (or re-triggering any one event
/// shape) within this window is dropped: seat toggling must not fill the
/// lounge. Genuinely distinct events still pass — a chess win keys on its
/// `match_id`, so each match is its own line. Everything else is naturally
/// rare.
const REPEAT_WINDOW: Duration = Duration::from_secs(30 * 60);

/// Spawn the forwarder. Failure to ensure the system user disables the feed
/// for this process (logged); it does not take the server down.
pub fn start_lounge_feed_task(
    db: Db,
    chat: ChatService,
    username_directory: UsernameDirectory,
    mut rx: ActivityReceiver,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let system_user_id = match ensure_system_user(&db, &username_directory).await {
            Ok(id) => id,
            Err(error) => {
                tracing::warn!(?error, "lounge system feed disabled: no system user");
                return;
            }
        };
        // The house lines (`ChatService::send_house_line_task`) are
        // written as this user.
        chat.set_system_user_id(system_user_id);
        let mut recent: HashMap<String, Instant> = HashMap::new();
        loop {
            let event = match rx.recv().await {
                Ok(event) => event,
                Err(RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "lounge system feed lagged; events dropped");
                    continue;
                }
                Err(RecvError::Closed) => break,
            };
            if !lounge_includes(&event) {
                continue;
            }
            if is_repeat(&mut recent, &event) {
                continue;
            }
            chat.send_lounge_message_task(SendLoungeMessageTask {
                user_id: system_user_id,
                body: format!("{SYSTEM_LINE_PREFIX}{} {}", event.username, event.action),
                request_id: None,
                join_if_needed: true,
                wording: Wording::Activity,
                failure_log: "failed to post lounge system line",
            });
            // A headline is a real message from `system`, not a ticker
            // line: it renders as a chat row, stays in history and search,
            // its `@name` notifies, and the room's title pins it. Same
            // repeat gate as the line above.
            if let Some((headline, body)) = lounge_headline(&event) {
                chat.send_lounge_message_task(SendLoungeMessageTask {
                    user_id: system_user_id,
                    body,
                    request_id: None,
                    join_if_needed: true,
                    wording: Wording::Headline(headline),
                    failure_log: "failed to post lounge headline",
                });
            }
        }
    })
}

/// Drop a second identical (user, event-shape) line inside `REPEAT_WINDOW`.
/// Keyed on the kind's discriminant plus its game, not the full action text,
/// so "sat down at poker" twice in a row is a repeat even across re-seats.
fn is_repeat(recent: &mut HashMap<String, Instant>, event: &ActivityEvent) -> bool {
    let key = repeat_key(event);
    let now = Instant::now();
    recent.retain(|_, at| now.duration_since(*at) < REPEAT_WINDOW);
    match recent.get(&key) {
        Some(_) => true,
        None => {
            recent.insert(key, now);
            false
        }
    }
}

fn repeat_key(event: &ActivityEvent) -> String {
    let user = event
        .user_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| event.username.clone());
    let shape = match &event.kind {
        ActivityKind::UserJoined => "joined".to_string(),
        ActivityKind::GameStarted { game } => format!("started:{}", game.key()),
        ActivityKind::BossSlain { game, boss } => format!("boss:{}:{boss}", game.key()),
        ActivityKind::SatDown { game } => format!("sat:{}", game.key()),
        ActivityKind::DailyResult { game, match_id } => format!("daily:{game}:{match_id}"),
        // Daily-puzzle wins ride `GameWon` and carry the board (difficulty) in
        // `detail`, so two distinct same-game boards (Sudoku easy + hard) inside
        // the window must post separately; keep `detail` in the key so only an
        // exact re-emit of the same board collapses.
        ActivityKind::GameWon { game, detail, .. } => {
            format!(
                "won:{}:{}",
                game.key(),
                detail.as_deref().unwrap_or_default()
            )
        }
        ActivityKind::GameEvent { game, detail } => format!("event:{}:{detail}", game.key()),
        ActivityKind::GameLost { game, detail } => format!("lost:{}:{detail}", game.key()),
        // Keyed on the full style slug: rebuying the same look inside the
        // window stays quiet, but switching color or style re-announces
        // because the name visibly changed.
        ActivityKind::UsernameEffectApplied { effect } => {
            format!("username-effect:{}", effect.slug())
        }
        // Keyed on what is now visible: renewing the same badge or title
        // inside the window stays quiet, switching to a different one
        // announces because the name visibly changed.
        ActivityKind::BadgeRented { emoji } => format!("badge-rented:{emoji}"),
        ActivityKind::TitleApplied { title } => format!("title-applied:{title}"),
        // Keyed on the rung, which is once per account forever anyway: the
        // key only has to keep a Wick and a Furnace from throttling each
        // other when a whale climbs two rungs in one sitting.
        ActivityKind::BurnMilestone { name, .. } => format!("burn-milestone:{name}"),
        // Keyed on the message: the threshold already makes this once per
        // message forever, and keying on the author alone would swallow a
        // second message of theirs crossing the line in the same half hour.
        ActivityKind::MessageGilded { message_id, .. } => format!("gilded:{message_id}"),
        ActivityKind::RoundBought { round_id, .. } => format!("round-bought:{round_id}"),
        // Keyed on the pot: there is one draw a week, already once-only in
        // the table, so the key only has to keep two pots' lines from
        // throttling each other.
        ActivityKind::PotDrawn { pot_id, .. } => format!("pot-drawn:{pot_id}"),
        ActivityKind::PotClosing { pot_id, .. } => format!("pot-closing:{pot_id}"),
        // Keyed on the board, which clears once.
        ActivityKind::FieldCleared(story) => format!("field-cleared:{}", story.board_id),
        // Keyed on the board, which takes its first open once.
        ActivityKind::FieldOpened(story) => format!("field-opened:{}", story.board_id),
        // Keyed on the invitee: the referral pays once per invitee, so the
        // key only has to keep two invites paid in one sweep from throttling
        // each other.
        ActivityKind::ReferralRewarded { invitee, .. } => format!("referral:{invitee}"),
        // Keyed on the title so two distinct entries inside the window both
        // announce, while a retried publish of the same entry collapses.
        ActivityKind::CyberspacePosted { title } => {
            format!("cyberspace-posted:{}", title.as_deref().unwrap_or_default())
        }
        // Keyed on the kind alone: a publisher-page reconnect or a retitle
        // inside the window must not re-announce the same show, while a
        // genuinely new stream later in the day announces again.
        ActivityKind::WentLive { .. } => "went-live".to_string(),
        // Keyed on the streamer: one line per viewer per broadcaster inside
        // the window, so room-hopping between two live streams announces
        // both while re-opening the same room stays quiet.
        ActivityKind::WatchingStream { streamer } => format!("watching:{streamer}"),
        // Keyed on the event: two posts in one sitting both announce, a
        // re-emit of one collapses, and the start is once per row anyway.
        ActivityKind::EventPosted { event_id, .. } => format!("event-posted:{event_id}"),
        ActivityKind::EventStarting { event_id, .. } => format!("event-starting:{event_id}"),
        ActivityKind::GameScored { game, .. } => format!("scored:{}", game.key()),
        ActivityKind::BonsaiWatered => "bonsai-watered".to_string(),
        ActivityKind::BonsaiLost { .. } => "bonsai-lost".to_string(),
        ActivityKind::AquariumFed => "aquarium-fed".to_string(),
        ActivityKind::AquariumFryHatched { .. } => "aquarium-fry".to_string(),
        ActivityKind::AquariumFryNoRoom => "aquarium-fry-no-room".to_string(),
        ActivityKind::AquariumFishLost { .. } => "aquarium-lost".to_string(),
        ActivityKind::AquariumSprouted { .. } => "aquarium-sprouted".to_string(),
        ActivityKind::AquariumSproutRooted { .. } => "aquarium-rooted".to_string(),
        ActivityKind::AquariumSproutCut => "aquarium-cut".to_string(),
        ActivityKind::AquariumSproutWithered => "aquarium-withered".to_string(),
        ActivityKind::PetPetted => "pet-petted".to_string(),
        ActivityKind::RealmCalls { game_id, day } => format!("realm-calls:{game_id}:{day}"),
        // Keyed on the world: one line per rise and one per fall, however
        // close two seasons come.
        ActivityKind::RealmSeasonOpened { game_id, .. } => format!("realm-opened:{game_id}"),
        ActivityKind::RealmSeasonEnded { game_id, .. } => format!("realm-ended:{game_id}"),
    };
    format!("{user}:{shape}")
}

/// Mirror of the ghost-user ensure flow (`app/ai/ghost.rs::ensure_user`) with
/// the extra `system` settings flag. Idempotent per process start.
async fn ensure_system_user(db: &Db, username_directory: &UsernameDirectory) -> Result<Uuid> {
    let client = db.get().await?;
    let settings = json!({ "bot": true, "system": true });

    let user =
        if let Some(existing) = User::find_by_fingerprint(&client, SYSTEM_FINGERPRINT).await? {
            User::update_settings(&client, existing.id, &settings).await?;
            late_core::models::user_ssh_key::UserSshKey::ensure(
                &client,
                existing.id,
                SYSTEM_FINGERPRINT,
            )
            .await?;
            existing
        } else {
            let created = User::create(
                &client,
                UserParams {
                    fingerprint: SYSTEM_FINGERPRINT.to_string(),
                    username: SYSTEM_USERNAME.to_string(),
                    settings,
                },
            )
            .await?;
            late_core::models::user_ssh_key::UserSshKey::ensure(
                &client,
                created.id,
                SYSTEM_FINGERPRINT,
            )
            .await?;
            created
        };

    ChatRoomMember::auto_join_public_rooms(&client, user.id).await?;
    crate::usernames::upsert(username_directory, user.id, SYSTEM_USERNAME);
    Ok(user.id)
}

#[cfg(test)]
#[path = "lounge_test.rs"]
mod lounge_test;
