use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use tokio_postgres::Client;
use uuid::Uuid;

use super::marketplace::{CHAT_BADGE_SLOT, CHAT_FLAG_SLOT};
use super::profile_award::{
    CHAT_LABEL_BADGE_LIMIT, ChatBadgePicks, MILESTONE_AWARD_CATEGORIES, PROFILE_AWARD_RANK_LIMIT,
    chat_badge_rows, chat_label_badges,
};
use super::statusline::{
    StatusComponentSetting, default_statusline_components, parse_statusline_components,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    Youtube,
    /// Direct station streams from the radio catalogue (`crate::radio`).
    /// The default for users who never picked a source, so fresh `late`
    /// sessions land on the radio.
    #[default]
    Radio,
}

impl AudioSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Radio => "radio",
        }
    }

    /// `icecast` is the retired house-stream source; migration 220 moved
    /// its users to `radio` on the mount they had.
    pub fn from_settings_str(value: &str) -> Self {
        match value {
            "youtube" => Self::Youtube,
            _ => Self::Radio,
        }
    }
}

/// How a session is driven. Chosen on first entry (see the onboarding prompt),
/// then editable in settings. The key behavioural lever is whether the terminal
/// mouse reporting is turned on: off in `Keyboard` so native selection/copy keep
/// working; on in `Mouse` and `Hybrid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionMode {
    /// Keyboard only, the classic terminal/programmer experience; mouse
    /// reporting stays off so the terminal's own text selection works.
    Keyboard,
    /// Mouse-first, Discord-like: everything is clickable, mouse reporting on.
    Mouse,
    /// Both keyboard shortcuts and the mouse work. The safe default.
    #[default]
    Hybrid,
}

impl InteractionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keyboard => "keyboard",
            Self::Mouse => "mouse",
            Self::Hybrid => "hybrid",
        }
    }

    pub fn from_settings_str(value: &str) -> Self {
        match value {
            "keyboard" => Self::Keyboard,
            "mouse" => Self::Mouse,
            _ => Self::Hybrid,
        }
    }

    /// Whether the terminal's mouse reporting should be enabled in this mode.
    pub fn mouse_enabled(self) -> bool {
        matches!(self, Self::Mouse | Self::Hybrid)
    }

    /// Whether keyboard shortcuts are the primary/expected input (for which set
    /// of on-screen hints to show). Both keyboard-only and hybrid say yes.
    pub fn keyboard_primary(self) -> bool {
        matches!(self, Self::Keyboard | Self::Hybrid)
    }
}

pub use crate::radio::{RADIO_SLOTS, RadioSlots, RadioStation};

crate::model! {
    table = "users";
    params = UserParams;
    struct User {
        @generated
        pub last_seen: DateTime<Utc>,
        pub login_count: i32,
        pub is_admin: bool,
        pub is_moderator: bool;

        @data
        pub fingerprint: String,
        pub username: String,
        pub settings: serde_json::Value,
    }
}

pub const USERNAME_MAX_LEN: usize = 32;

/// The page a session starts on (Settings, Tweaks, Startup). Brand-new users
/// always start in the Clubhouse regardless, so the first-visit tour runs.
/// A stored `zen` is not a landing (`zen` is a Home layout) and reads as
/// the Clubhouse, as every unknown value does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandingPage {
    Clubhouse,
    Home,
}

impl LandingPage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clubhouse => "clubhouse",
            Self::Home => "home",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "clubhouse" => Some(Self::Clubhouse),
            "home" => Some(Self::Home),
            _ => None,
        }
    }

    pub fn cycle(self, forward: bool) -> Self {
        match (self, forward) {
            (Self::Clubhouse, true) | (Self::Clubhouse, false) => Self::Home,
            (Self::Home, true) | (Self::Home, false) => Self::Clubhouse,
        }
    }
}

/// A colour scene from ascii.rest: shaded per cell, drawn in a
/// `SceneStyle`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scene {
    /// A slow one, the default: the Earth turning over the lunar horizon,
    /// played at a crawl.
    Earthrise,
    /// A slow one: fog and sunbeams through pines, played at a crawl.
    MistyForest,
    AuroraFjord,
    AlpineDawn,
}

impl Scene {
    pub const ALL: [Scene; 4] = [
        Scene::Earthrise,
        Scene::MistyForest,
        Scene::AuroraFjord,
        Scene::AlpineDawn,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Earthrise => "earthrise",
            Self::MistyForest => "misty_forest",
            Self::AuroraFjord => "aurora_fjord",
            Self::AlpineDawn => "alpine_dawn",
        }
    }

    /// Lowercase display name, the way ascii.rest names its pieces.
    pub fn label(self) -> &'static str {
        match self {
            Self::Earthrise => "earthrise",
            Self::MistyForest => "misty forest",
            Self::AuroraFjord => "aurora fjord",
            Self::AlpineDawn => "alpine dawn",
        }
    }
}

/// How a scene is drawn on the terminal's cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneStyle {
    /// The original's halftone: a grid of dots sized and lit by
    /// brightness.
    Dots,
    /// Solid half-block pixels, two to a cell, in true colour.
    Pixels,
}

impl SceneStyle {
    pub const ALL: [SceneStyle; 2] = [SceneStyle::Dots, SceneStyle::Pixels];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dots => "dots",
            Self::Pixels => "pixels",
        }
    }
}

/// An animated ascii piece (`late-ssh/src/app/ascii`): what a Home ascii tile
/// shows and what the away screensaver plays, a scene in one of its styles.
/// Ported from ascii.rest by @bas3line (MIT). Stored by key (`as_str`) in
/// `users.settings` and in Home's layouts: a scene's key is its name for
/// dots, `<name>_pixels` for pixels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsciiPiece {
    pub scene: Scene,
    pub style: SceneStyle,
}

impl AsciiPiece {
    /// What plays when nothing was picked, on a Home ascii tile and as the
    /// screensaver alike: earthrise in dots, a slow piece, a frame a second
    /// that moves a few cells, so a tile left up or an away session costs
    /// about what idling does.
    pub const DEFAULT: AsciiPiece = AsciiPiece {
        scene: Scene::Earthrise,
        style: SceneStyle::Dots,
    };

    /// Picker and cycle order: each scene in both styles, the screensaver's
    /// default first.
    pub const ALL: [AsciiPiece; 8] = [
        AsciiPiece {
            scene: Scene::Earthrise,
            style: SceneStyle::Dots,
        },
        AsciiPiece {
            scene: Scene::Earthrise,
            style: SceneStyle::Pixels,
        },
        AsciiPiece {
            scene: Scene::MistyForest,
            style: SceneStyle::Dots,
        },
        AsciiPiece {
            scene: Scene::MistyForest,
            style: SceneStyle::Pixels,
        },
        AsciiPiece {
            scene: Scene::AuroraFjord,
            style: SceneStyle::Dots,
        },
        AsciiPiece {
            scene: Scene::AuroraFjord,
            style: SceneStyle::Pixels,
        },
        AsciiPiece {
            scene: Scene::AlpineDawn,
            style: SceneStyle::Dots,
        },
        AsciiPiece {
            scene: Scene::AlpineDawn,
            style: SceneStyle::Pixels,
        },
    ];

    pub fn as_str(self) -> &'static str {
        match (self.scene, self.style) {
            (Scene::Earthrise, SceneStyle::Dots) => "earthrise",
            (Scene::Earthrise, SceneStyle::Pixels) => "earthrise_pixels",
            (Scene::MistyForest, SceneStyle::Dots) => "misty_forest",
            (Scene::MistyForest, SceneStyle::Pixels) => "misty_forest_pixels",
            (Scene::AuroraFjord, SceneStyle::Dots) => "aurora_fjord",
            (Scene::AuroraFjord, SceneStyle::Pixels) => "aurora_fjord_pixels",
            (Scene::AlpineDawn, SceneStyle::Dots) => "alpine_dawn",
            (Scene::AlpineDawn, SceneStyle::Pixels) => "alpine_dawn_pixels",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let key = key.trim();
        Self::ALL.into_iter().find(|piece| piece.as_str() == key)
    }

    /// Lowercase display name, the way ascii.rest names its pieces, with the
    /// style: `aurora fjord · dots`.
    pub fn label(self) -> String {
        format!("{} · {}", self.scene.label(), self.style.label())
    }
}

impl Serialize for AsciiPiece {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AsciiPiece {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        match Self::from_key(&key) {
            Some(piece) => Ok(piece),
            None => Err(serde::de::Error::custom(format!(
                "unknown ascii piece {key:?}"
            ))),
        }
    }
}

/// What an animated view plays. Persist the selection, never its random result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AsciiSelection {
    Piece(AsciiPiece),
    Random,
    Randomer,
}

impl AsciiSelection {
    pub const DEFAULT: Self = Self::Piece(AsciiPiece::DEFAULT);
    /// Fixed pieces in their existing order, then the two random modes.
    pub const ALL: [Self; AsciiPiece::ALL.len() + 2] = {
        let mut choices = [Self::Random; AsciiPiece::ALL.len() + 2];
        let mut i = 0;
        while i < AsciiPiece::ALL.len() {
            choices[i] = Self::Piece(AsciiPiece::ALL[i]);
            i += 1;
        }
        choices[i + 1] = Self::Randomer;
        choices
    };

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Piece(piece) => piece.as_str(),
            Self::Random => "random",
            Self::Randomer => "randomer",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "random" => Some(Self::Random),
            "randomer" => Some(Self::Randomer),
            other => AsciiPiece::from_key(other).map(Self::Piece),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Piece(piece) => piece.label(),
            Self::Random => "random".to_string(),
            Self::Randomer => "randomer".to_string(),
        }
    }

    pub fn cycle(self, forward: bool) -> Self {
        let at = Self::ALL
            .iter()
            .position(|choice| *choice == self)
            .expect("every selection is in ALL");
        let len = Self::ALL.len();
        Self::ALL[(at + if forward { 1 } else { len - 1 }) % len]
    }
}

impl Serialize for AsciiSelection {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AsciiSelection {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Self::from_key(&key)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown ascii selection {key:?}")))
    }
}

/// Tweak: what covers the screen while the session is away. Defaults to
/// earthrise in dots; random selections are resolved separately per activation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screensaver {
    Off,
    On(AsciiSelection),
}

impl Screensaver {
    pub const DEFAULT: Self = Self::On(AsciiSelection::DEFAULT);

    pub fn selection(self) -> Option<AsciiSelection> {
        match self {
            Self::Off => None,
            Self::On(selection) => Some(selection),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On(selection) => selection.as_str(),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "off" => Some(Self::Off),
            other => AsciiSelection::from_key(other).map(Self::On),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Off => "off".to_string(),
            Self::On(selection) => selection.label(),
        }
    }

    /// Off, then every selection in picker order, then Off again.
    pub fn cycle(self, forward: bool) -> Self {
        let first = AsciiSelection::ALL[0];
        let last = AsciiSelection::ALL[AsciiSelection::ALL.len() - 1];
        match (self, forward) {
            (Self::Off, true) => Self::On(first),
            (Self::Off, false) => Self::On(last),
            (Self::On(selection), true) if selection == last => Self::Off,
            (Self::On(selection), false) if selection == first => Self::Off,
            (Self::On(selection), forward) => Self::On(selection.cycle(forward)),
        }
    }
}

/// Inline terminal image previews (Settings, Tweaks, Display). `Auto` trusts
/// what the terminal reports. The other two override it for terminals that
/// report wrong: tmux can pass on sixel support its host terminal lacks, and
/// some terminals draw sixel without ever advertising it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalImagesMode {
    Auto,
    Off,
    Sixel,
}

impl TerminalImagesMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Off => "off",
            Self::Sixel => "sixel",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "auto" => Some(Self::Auto),
            "off" => Some(Self::Off),
            "sixel" => Some(Self::Sixel),
            _ => None,
        }
    }

    pub fn cycle(self, forward: bool) -> Self {
        match (self, forward) {
            (Self::Auto, true) => Self::Off,
            (Self::Off, true) => Self::Sixel,
            (Self::Sixel, true) => Self::Auto,
            (Self::Auto, false) => Self::Sixel,
            (Self::Off, false) => Self::Auto,
            (Self::Sixel, false) => Self::Off,
        }
    }
}

const IGNORED_USER_IDS_KEY: &str = "ignored_user_ids";
const FRIEND_USER_IDS_KEY: &str = "friend_user_ids";
const INTERACTION_MODE_KEY: &str = "interaction_mode";
const THEME_ID_KEY: &str = "theme_id";
const AUDIO_SOURCE_KEY: &str = "audio_source";
const RADIO_STATION_KEY: &str = "radio_station";
const RADIO_SLOTS_KEY: &str = "radio_slots";
const NOTIFY_KINDS_KEY: &str = "notify_kinds";
const NOTIFY_BELL_KEY: &str = "notify_bell";
const NOTIFY_COOLDOWN_MINS_KEY: &str = "notify_cooldown_mins";
const NOTIFY_FORMAT_KEY: &str = "notify_format";
const ENABLE_BACKGROUND_COLOR_KEY: &str = "enable_background_color";
const TEXT_BRIGHTNESS_ADJUSTMENT_KEY: &str = "text_brightness_adjustment";
const STATUSLINE_COMPONENTS_KEY: &str = "statusline_components";
/// A single stored `zen` tiling layout, from before layouts had names: read
/// only as the seed for a device's stock `zen` Home layout
/// (`late-ssh/src/app/zen/presets.rs`).
const HOME_LAYOUT_KEY: &str = "home_layout";
const KEEP_COMPOSER_FOCUSED_KEY: &str = "keep_composer_focused";
const START_WITH_MUSIC_MUTED_KEY: &str = "start_with_music_muted";
const LANDING_PAGE_KEY: &str = "landing_page";
const SCREENSAVER_KEY: &str = "screensaver";
const PAPER_AT_LOGIN_KEY: &str = "paper_at_login";
const AUTO_RESTART_KEY: &str = "auto_restart";
const BULLETIN_POP_KEY: &str = "bulletin_pop";
const TERMINAL_IMAGES_KEY: &str = "terminal_images";
/// The award badges the user picked for their chat label, in order
/// ([`ChatBadgePicks`]).
const CHAT_BADGES_KEY: &str = "chat_badges";
/// The edition (UTC date, ISO) whose login pop this account has had.
const PAPER_SHOWN_ON_KEY: &str = "paper_shown_on";
/// The last comeback moment this account was shown (its number in the
/// series) and the UTC date (ISO) it was shown on; see [`ComebackMark`].
const COMEBACK_STEP_KEY: &str = "comeback_step";
const COMEBACK_DAY_KEY: &str = "comeback_day";
/// The moment (RFC 3339) up to which this account has read the bulletin;
/// see [`User::advance_bulletin_seen`].
const BULLETIN_SEEN_KEY: &str = "bulletin_seen";
const TRANSLATE_TO_KEY: &str = "translate_to";
const AUTO_TRANSLATE_KEY: &str = "auto_translate";
const TRANSLATE_MINE_TO_EN_KEY: &str = "translate_mine_to_en";
const SHOW_FLAG_FALLBACK_KEY: &str = "show_flag_fallback";
const CLUBHOUSE_TUTORIAL_DONE_KEY: &str = "clubhouse_tutorial_done";
const FIRST_CONTACT_GLITCH_HITS_KEY: &str = "first_contact_glitch_hits";
const FIRST_CONTACT_NAME_HITS_KEY: &str = "first_contact_name_hits";
const FIRST_CONTACT_WHISPER_HITS_KEY: &str = "first_contact_whisper_hits";
const FIRST_CONTACT_WHISPER_AT_KEY: &str = "first_contact_whisper_at";
const FIRST_CONTACT_INVITED_AT_KEY: &str = "first_contact_invited_at";
const FIRST_CONTACT_GLITCH_DAY_KEY: &str = "first_contact_glitch_day";
const FIRST_CONTACT_GLITCH_DAY_HITS_KEY: &str = "first_contact_glitch_day_hits";
const FIRST_CONTACT_NAME_DAY_KEY: &str = "first_contact_name_day";
const FIRST_CONTACT_NAME_DAY_HITS_KEY: &str = "first_contact_name_day_hits";
const FIRST_CONTACT_BIO_KEY: &str = "first_contact_bio";
const FAVORITE_ROOM_IDS_KEY: &str = "favorite_room_ids";
const FAVORITE_THEME_IDS_KEY: &str = "favorite_theme_ids";
const BIO_KEY: &str = "bio";
const COUNTRY_KEY: &str = "country";
const TIMEZONE_KEY: &str = "timezone";
const IDE_KEY: &str = "ide";
const TERMINAL_KEY: &str = "terminal";
const OS_KEY: &str = "os";
const LANGS_KEY: &str = "langs";

impl User {
    /// Whether this account is one of the app's own actors (the ghost bots,
    /// the `system` feed author). Set in `settings.bot` when the row is
    /// ensured. Callers use it to keep player-to-player mechanics between
    /// players: nobody tips the house.
    pub fn is_bot(&self) -> bool {
        self.settings
            .get("bot")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    }

    pub async fn find_by_fingerprint(client: &Client, fingerprint: &str) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT u.*
                 FROM user_ssh_keys k
                 JOIN users u ON u.id = k.user_id
                 WHERE k.fingerprint = $1",
                &[&fingerprint],
            )
            .await?;
        if let Some(row) = row {
            return Ok(Some(Self::from(row)));
        }

        let row = client
            .query_opt(
                "SELECT * FROM users WHERE fingerprint = $1",
                &[&fingerprint],
            )
            .await?;
        Ok(row.map(Self::from))
    }

    /// One more login for the account: the count after it. A drain handoff
    /// resuming on another pod is not a login and does not call this.
    pub async fn note_login(client: &Client, user_id: Uuid) -> Result<i32> {
        let row = client
            .query_opt(
                &format!(
                    "UPDATE {} SET login_count = login_count + 1 WHERE id = $1 RETURNING login_count",
                    Self::TABLE
                ),
                &[&user_id],
            )
            .await?;
        match row {
            Some(row) => Ok(row.get("login_count")),
            None => bail!("user not found"),
        }
    }

    pub async fn update_last_seen(&mut self, client: &Client) -> Result<()> {
        self.last_seen = Utc::now();
        client
            .execute(
                &format!("UPDATE {} SET last_seen = $1 WHERE id = $2", Self::TABLE),
                &[&self.last_seen, &self.id],
            )
            .await?;
        Ok(())
    }

    /// Seconds since the account was created, or `None` if the user is unknown.
    /// Used by the chat link rate-limiter to pick a cooldown tier by account age.
    pub async fn account_age_seconds(client: &Client, user_id: Uuid) -> Result<Option<i64>> {
        let row = client
            .query_opt(
                "SELECT EXTRACT(EPOCH FROM (now() - created))::bigint AS age FROM users WHERE id = $1",
                &[&user_id],
            )
            .await?;
        Ok(row.map(|r| r.get::<_, i64>("age")))
    }

    pub async fn list_usernames_by_ids(
        client: &Client,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = client
            .query(
                "SELECT id, username
                 FROM users
                 WHERE id = ANY($1) AND username <> ''",
                &[&user_ids],
            )
            .await?;

        let mut usernames = HashMap::with_capacity(rows.len());
        for row in rows {
            usernames.insert(row.get("id"), row.get("username"));
        }
        Ok(usernames)
    }

    /// Staff (admin/moderator) flags for the given users. Users with neither
    /// flag are omitted; values are `(is_admin, is_moderator)`.
    pub async fn staff_flags_by_ids(
        client: &impl GenericClient,
        user_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (bool, bool)>> {
        if user_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = client
            .query(
                "SELECT id, is_admin, is_moderator
                 FROM users
                 WHERE id = ANY($1) AND (is_admin OR is_moderator)",
                &[&user_ids],
            )
            .await?;

        let mut flags = HashMap::with_capacity(rows.len());
        for row in rows {
            flags.insert(
                row.get("id"),
                (row.get("is_admin"), row.get("is_moderator")),
            );
        }
        Ok(flags)
    }

    pub async fn list_all_usernames(client: &Client) -> Result<Vec<String>> {
        let rows = client
            .query(
                "SELECT username FROM users
                 WHERE username <> ''
                 ORDER BY username",
                &[],
            )
            .await?;
        Ok(rows.iter().map(|r| r.get("username")).collect())
    }

    pub async fn list_all_username_map(client: &Client) -> Result<HashMap<Uuid, String>> {
        let rows = client
            .query(
                "SELECT id, username
                 FROM users
                 WHERE username <> ''",
                &[],
            )
            .await?;
        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            map.insert(row.get("id"), row.get("username"));
        }
        Ok(map)
    }

    pub async fn list_ids(client: &Client) -> Result<Vec<Uuid>> {
        let rows = client.query("SELECT id FROM users", &[]).await?;
        Ok(rows.into_iter().map(|row| row.get("id")).collect())
    }

    pub async fn list_spotlight_candidates(client: &Client) -> Result<Vec<Self>> {
        let rows = client
            .query(
                "SELECT *
                 FROM users
                 WHERE username <> ''
                   AND settings ? 'bio'
                   AND btrim(settings->>'bio') <> ''
                   AND COALESCE(settings->'bot', 'false'::jsonb) <> 'true'::jsonb
                 ORDER BY last_seen DESC, created DESC, id DESC",
                &[],
            )
            .await?;
        Ok(rows.into_iter().map(Self::from).collect())
    }

    pub async fn delete_by_id(client: &Client, user_id: Uuid) -> Result<u64> {
        let deleted = client
            .execute("DELETE FROM users WHERE id = $1", &[&user_id])
            .await?;
        Ok(deleted)
    }

    pub async fn list_chat_author_metadata(
        client: &Client,
        user_ids: &[Uuid],
    ) -> Result<Vec<ChatAuthorMetadata>> {
        if user_ids.is_empty() {
            return Ok(Vec::new());
        }

        // The rankless milestone badges show whatever month they were earned,
        // unlike the ranked boards. Bound as a parameter so the set lives in
        // `profile_award` alone rather than being respelled in SQL.
        let milestone_categories: Vec<&str> = MILESTONE_AWARD_CATEGORIES.to_vec();
        let rows = client
            .query(
                "SELECT u.id,
                        u.username,
                        u.is_admin,
                        u.is_moderator,
                        t.badge_glyph AS bonsai_badge_glyph,
                        flag_rental.payload->>'emoji' AS chat_flag,
                        badge_rental.payload->>'emoji' AS chat_badge,
                        award.categories AS award_categories,
                        award.ranks AS award_ranks,
                        u.settings->($6::text) AS chat_badge_picks
                 FROM users u
                 -- The bonsai badge is precomputed by the tree's owner session
                 -- (`bonsai_trees.badge_glyph`), never derived per message.
                 -- No row yet means no glyph: the tree is planted at login.
                 LEFT JOIN bonsai_trees t ON t.user_id = u.id
                 -- A rental is the only thing that fills these two slots.
                 -- Expiry is read-time: once `ends_at` passes the label goes
                 -- bare, with no background job to run. Migration 165 cleared
                 -- the last permanent equips (and migration 177 the bonsai
                 -- variant, the last equip of any kind), so `equipped_slot`
                 -- carries nothing; $2 and $3 are effect kinds here.
                 LEFT JOIN LATERAL (
                    SELECT e.payload
                    FROM shop_consumable_effects e
                    WHERE e.user_id = u.id
                      AND e.room_id IS NULL
                      AND e.effect_kind = $2
                      AND e.active = true
                      AND e.ends_at > current_timestamp
                    ORDER BY e.ends_at DESC
                    LIMIT 1
                 ) badge_rental ON true
                 LEFT JOIN LATERAL (
                    SELECT e.payload
                    FROM shop_consumable_effects e
                    WHERE e.user_id = u.id
                      AND e.room_id IS NULL
                      AND e.effect_kind = $3
                      AND e.active = true
                      AND e.ends_at > current_timestamp
                    ORDER BY e.ends_at DESC
                    LIMIT 1
                 ) flag_rental ON true
                 LEFT JOIN LATERAL (
                    -- The awards the label can show; which of them it does
                    -- show, in what order, is `chat_label_badges`.
                    SELECT array_agg(pa.category) AS categories,
                           array_agg(pa.rank) AS ranks
                    FROM profile_awards pa
                    WHERE pa.user_id = u.id
                      AND pa.rank <= $4
                      AND (
                        pa.period_month = (date_trunc('month', now() AT TIME ZONE 'UTC')::date - INTERVAL '1 month')::date
                        OR pa.category = ANY($5)
                      )
                 ) award ON true
                 WHERE u.id = ANY($1)",
                &[
                    &user_ids,
                    &CHAT_BADGE_SLOT,
                    &CHAT_FLAG_SLOT,
                    &PROFILE_AWARD_RANK_LIMIT,
                    &milestone_categories,
                    &CHAT_BADGES_KEY,
                ],
            )
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| {
                let categories: Vec<String> = row
                    .get::<_, Option<Vec<String>>>("award_categories")
                    .unwrap_or_default();
                let ranks: Vec<i32> = row
                    .get::<_, Option<Vec<i32>>>("award_ranks")
                    .unwrap_or_default();
                let held: Vec<(String, i32)> = categories.into_iter().zip(ranks).collect();
                let picks = parse_chat_badge_picks(
                    row.get::<_, Option<Value>>("chat_badge_picks").as_ref(),
                );
                let badges = chat_label_badges(&held, &picks).join(" ");
                ChatAuthorMetadata {
                    user_id: row.get("id"),
                    username: row.get("username"),
                    is_admin: row.get("is_admin"),
                    is_moderator: row.get("is_moderator"),
                    bonsai_badge_glyph: row.get("bonsai_badge_glyph"),
                    chat_flag: row.get("chat_flag"),
                    chat_badge: row.get("chat_badge"),
                    profile_award_badges: (!badges.is_empty()).then_some(badges),
                }
            })
            .collect())
    }

    pub async fn list_all_country_map(client: &Client) -> Result<HashMap<Uuid, String>> {
        let rows = client
            .query(
                "SELECT id, settings
                 FROM users
                 WHERE settings ? $1",
                &[&COUNTRY_KEY],
            )
            .await?;
        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            let settings: Value = row.get("settings");
            if let Some(country) = extract_country(&settings) {
                map.insert(row.get("id"), country);
            }
        }
        Ok(map)
    }

    /// How many accounts claim each country, optionally only counting people
    /// seen since `since`.
    ///
    /// `None` is everybody who ever set a country; a cutoff drops the
    /// long-dormant, which is what keeps a map of "who is here" from being a
    /// map of "who signed up once in 2019". Counted in SQL rather than by
    /// pulling every row: this is a whole-table question and the answer is at
    /// most a couple of hundred rows.
    pub async fn country_counts_since(
        client: &Client,
        since: Option<DateTime<Utc>>,
    ) -> Result<Vec<(String, usize)>> {
        let rows = client
            .query(
                "SELECT upper(btrim(settings->>$1)) AS code, count(*)::bigint AS people
                 FROM users
                 WHERE settings ? $1
                   AND btrim(coalesce(settings->>$1, '')) <> ''
                   AND ($2::timestamptz IS NULL OR last_seen >= $2)
                 GROUP BY 1",
                &[&COUNTRY_KEY, &since],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let code: String = row.get("code");
                let people: i64 = row.get("people");
                (code, people.max(0) as usize)
            })
            .collect())
    }

    pub async fn find_by_username(client: &Client, username: &str) -> Result<Option<Self>> {
        let row = client
            .query_opt(
                "SELECT * FROM users WHERE LOWER(username) = LOWER($1)",
                &[&username],
            )
            .await?;
        Ok(row.map(Self::from))
    }

    pub async fn next_available_username(client: &Client, desired: &str) -> Result<String> {
        let base_username = sanitize_username_input(desired);
        let mut candidate = base_username.clone();
        let mut suffix = 2usize;

        loop {
            let row = client
                .query_opt(
                    "SELECT 1 FROM users WHERE LOWER(username) = LOWER($1)",
                    &[&candidate],
                )
                .await?;
            if row.is_none() {
                return Ok(candidate);
            }

            let suffix_text = format!("-{suffix}");
            let max_base_len = USERNAME_MAX_LEN.saturating_sub(suffix_text.len());
            candidate = format!(
                "{}{}",
                truncate_to_boundary(&base_username, max_base_len),
                suffix_text
            );
            suffix += 1;
        }
    }

    pub async fn ignored_user_ids(client: &Client, user_id: Uuid) -> Result<Vec<Uuid>> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_uuid_ids(&settings, IGNORED_USER_IDS_KEY))
    }

    pub async fn friend_user_ids(client: &Client, user_id: Uuid) -> Result<Vec<Uuid>> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_uuid_ids(&settings, FRIEND_USER_IDS_KEY))
    }

    /// Friends and ignores from one read. Both lists live in the same
    /// `users.settings` document and the chat snapshot needs both on every
    /// pass, so calling the two single-list helpers fetched the identical row
    /// twice: 11.1M `SELECT settings` calls in an 18-day window, exactly 2.006
    /// per snapshot.
    pub async fn friend_and_ignored_user_ids(
        client: &Client,
        user_id: Uuid,
    ) -> Result<(Vec<Uuid>, Vec<Uuid>)> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok((
            extract_uuid_ids(&settings, FRIEND_USER_IDS_KEY),
            extract_uuid_ids(&settings, IGNORED_USER_IDS_KEY),
        ))
    }

    pub async fn favorite_room_ids(client: &Client, user_id: Uuid) -> Result<Vec<Uuid>> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_favorite_room_ids(&settings))
    }

    pub async fn theme_id(client: &Client, user_id: Uuid) -> Result<Option<String>> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_theme_id(&settings))
    }

    pub async fn audio_source(client: &Client, user_id: Uuid) -> Result<AudioSource> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_audio_source(&settings))
    }

    pub async fn radio_slots(client: &Client, user_id: Uuid) -> Result<RadioSlots> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_radio_slots(&settings))
    }

    pub async fn radio_station(client: &Client, user_id: Uuid) -> Result<RadioStation> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_radio_station(&settings))
    }

    /// The audio source and radio station each of `user_ids` has picked, read
    /// from their settings as `audio_source` and `radio_station` read them.
    /// An id with no account is left out.
    pub async fn audio_tunings_by_ids(
        client: &impl GenericClient,
        user_ids: &[Uuid],
    ) -> Result<Vec<AudioTuning>> {
        if user_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = client
            .query(
                "SELECT id, settings FROM users WHERE id = ANY($1)",
                &[&user_ids],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let settings: Value = row.get("settings");
                AudioTuning {
                    user_id: row.get("id"),
                    source: extract_audio_source(&settings),
                    station: extract_radio_station(&settings),
                }
            })
            .collect())
    }

    pub async fn start_with_music_muted(client: &Client, user_id: Uuid) -> Result<bool> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_start_with_music_muted(&settings))
    }

    pub async fn translate_mine_to_en(client: &Client, user_id: Uuid) -> Result<bool> {
        let settings = Self::settings_for_user(client, user_id).await?;
        Ok(extract_translate_mine_to_en(&settings))
    }

    /// Atomically merge `audio_source` into `settings` without clobbering other keys.
    pub async fn set_audio_source(
        client: &Client,
        user_id: Uuid,
        source: AudioSource,
    ) -> Result<()> {
        let value = source.as_str();
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::text),
                     updated = current_timestamp
                 WHERE id = $3",
                &[&AUDIO_SOURCE_KEY, &value, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Persist the chosen interaction mode (keyboard / mouse / hybrid).
    pub async fn set_interaction_mode(
        client: &Client,
        user_id: Uuid,
        mode: InteractionMode,
    ) -> Result<()> {
        let value = mode.as_str();
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::text),
                     updated = current_timestamp
                 WHERE id = $3",
                &[&INTERACTION_MODE_KEY, &value, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Atomically mark the clubhouse first-visit tutorial as completed.
    pub async fn set_clubhouse_tutorial_done(client: &Client, user_id: Uuid) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, true),
                     updated = current_timestamp
                 WHERE id = $2",
                &[&CLUBHOUSE_TUTORIAL_DONE_KEY, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Count one first-contact clock-glitch burst (stage 1). The counter is
    /// what opens stage 2 once the ladder's share of bursts has been seen,
    /// and it quiets the clock afterwards.
    pub async fn record_first_contact_glitch_hit(client: &Client, user_id: Uuid) -> Result<()> {
        Self::increment_first_contact_counter(client, FIRST_CONTACT_GLITCH_HITS_KEY, user_id).await
    }

    /// Count one first-contact name-flicker hit (stage 2). The counter is
    /// what arms the stage-3 whisper for the next fresh connect, and it caps
    /// the total flickers a person ever gets.
    pub async fn record_first_contact_name_hit(client: &Client, user_id: Uuid) -> Result<()> {
        Self::increment_first_contact_counter(client, FIRST_CONTACT_NAME_HITS_KEY, user_id).await
    }

    async fn increment_first_contact_counter(
        client: &Client,
        key: &str,
        user_id: Uuid,
    ) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = jsonb_set(
                         settings,
                         ARRAY[$1::text],
                         to_jsonb(COALESCE((settings->>$1)::int, 0) + 1)
                     ),
                     updated = current_timestamp
                 WHERE id = $2",
                &[&key, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Claim one capped first-contact clock-glitch burst (stage 1). The
    /// row is the only judge of both caps, so two devices on two replicas
    /// cannot double a day: the increment lands only while the lifetime
    /// counter is under `caps.total` and today's counter under
    /// `caps.daily`, and the day rolls inside the same statement.
    pub async fn claim_first_contact_glitch_burst(
        client: &Client,
        user_id: Uuid,
        today: chrono::NaiveDate,
        caps: FirstContactHitCaps,
    ) -> Result<FirstContactHitClaim> {
        Self::claim_first_contact_hit(
            client,
            FirstContactHitKeys {
                hits: FIRST_CONTACT_GLITCH_HITS_KEY,
                day: FIRST_CONTACT_GLITCH_DAY_KEY,
                day_hits: FIRST_CONTACT_GLITCH_DAY_HITS_KEY,
            },
            user_id,
            today,
            caps,
        )
        .await
    }

    /// Claim one capped first-contact name-flicker hit (stage 2). Same
    /// contract as [`User::claim_first_contact_glitch_burst`].
    pub async fn claim_first_contact_name_hit(
        client: &Client,
        user_id: Uuid,
        today: chrono::NaiveDate,
        caps: FirstContactHitCaps,
    ) -> Result<FirstContactHitClaim> {
        Self::claim_first_contact_hit(
            client,
            FirstContactHitKeys {
                hits: FIRST_CONTACT_NAME_HITS_KEY,
                day: FIRST_CONTACT_NAME_DAY_KEY,
                day_hits: FIRST_CONTACT_NAME_DAY_HITS_KEY,
            },
            user_id,
            today,
            caps,
        )
        .await
    }

    async fn claim_first_contact_hit(
        client: &Client,
        keys: FirstContactHitKeys,
        user_id: Uuid,
        today: chrono::NaiveDate,
        caps: FirstContactHitCaps,
    ) -> Result<FirstContactHitClaim> {
        let today = today.format("%Y-%m-%d").to_string();
        let total_cap = i32::try_from(caps.total).unwrap_or(i32::MAX);
        let daily_cap = i32::try_from(caps.daily).unwrap_or(i32::MAX);
        let won = client
            .query_opt(
                "UPDATE users
                 SET settings = settings || jsonb_build_object(
                         $1::text, COALESCE((settings->>$1)::int, 0) + 1,
                         $2::text, $4::text,
                         $3::text, CASE WHEN settings->>$2 = $4
                                        THEN COALESCE((settings->>$3)::int, 0) + 1
                                        ELSE 1 END
                     ),
                     updated = current_timestamp
                 WHERE id = $5
                   AND COALESCE((settings->>$1)::int, 0) < $6
                   AND (settings->>$2 IS DISTINCT FROM $4
                        OR COALESCE((settings->>$3)::int, 0) < $7)
                 RETURNING (settings->>$1)::int AS hits",
                &[
                    &keys.hits,
                    &keys.day,
                    &keys.day_hits,
                    &today,
                    &user_id,
                    &total_cap,
                    &daily_cap,
                ],
            )
            .await?;
        if let Some(row) = won {
            let hits: i32 = row.get("hits");
            return Ok(FirstContactHitClaim::Won {
                hits: u32::try_from(hits).unwrap_or(0),
            });
        }
        let row = client
            .query_opt(
                "SELECT COALESCE((settings->>$1)::int, 0) AS hits FROM users WHERE id = $2",
                &[&keys.hits, &user_id],
            )
            .await?;
        let Some(row) = row else {
            bail!("user not found");
        };
        let hits: i32 = row.get("hits");
        Ok(FirstContactHitClaim::Capped {
            hits: u32::try_from(hits).unwrap_or(0),
        })
    }

    /// Claim one delivery of the first-contact splash whisper (stage 3).
    /// The row judges both limits: the increment lands only while the
    /// delivery counter is under `cap` and the last delivery is at least
    /// `gap` before `at` (or there was none), so two devices that both
    /// played the held door in one window leave exactly one mark, and the
    /// second whisper never lands the same evening as the first. The
    /// stamp is what schedules the stage-4 invitation once the counter
    /// reaches the cap. Returns whether this caller won.
    pub async fn claim_first_contact_whisper(
        client: &Client,
        user_id: Uuid,
        at: DateTime<Utc>,
        gap: chrono::Duration,
        cap: u32,
    ) -> Result<bool> {
        let value = at.to_rfc3339();
        let cap = i32::try_from(cap).unwrap_or(i32::MAX);
        let not_before = at - gap;
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object(
                         $1::text, COALESCE((settings->>$1)::int, 0) + 1,
                         $2::text, $3::text
                     ),
                     updated = current_timestamp
                 WHERE id = $4
                   AND COALESCE((settings->>$1)::int, 0) < $5
                   AND (settings->>$2 IS NULL
                        OR (settings->>$2)::timestamptz <= $6)",
                &[
                    &FIRST_CONTACT_WHISPER_HITS_KEY,
                    &FIRST_CONTACT_WHISPER_AT_KEY,
                    &value,
                    &user_id,
                    &cap,
                    &not_before,
                ],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Claim the right to screen this user's bio (the first-contact
    /// eligibility gate). The verdict is keyed to a hash of the bio text:
    /// the claim wins when no verdict exists for this hash, or when the one
    /// that exists is not a pass and is older than `retry_after` (a pending
    /// claim whose replica died, or a failure worth one more look). A won
    /// claim stamps a pending verdict, so racing sessions on any number of
    /// replicas spend exactly one AI call per bio text. Returns whether
    /// this caller won.
    pub async fn claim_first_contact_bio_screen(
        client: &Client,
        user_id: Uuid,
        hash: &str,
        now: DateTime<Utc>,
        retry_after: chrono::Duration,
    ) -> Result<bool> {
        let stale_before = now - retry_after;
        let pending = json!({
            "hash": hash,
            "verdict": FirstContactBioVerdict::Pending.as_str(),
            "at": now.to_rfc3339(),
        });
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::jsonb),
                     updated = current_timestamp
                 WHERE id = $3
                   AND (settings->$1->>'hash' IS DISTINCT FROM $4
                        OR (settings->$1->>'verdict' <> $5
                            AND (settings->$1->>'at')::timestamptz < $6))",
                &[
                    &FIRST_CONTACT_BIO_KEY,
                    &pending,
                    &user_id,
                    &hash,
                    &FirstContactBioVerdict::Passed.as_str(),
                    &stale_before,
                ],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Record the screen's verdict for the bio text `hash` names. Lands only
    /// while that text is still the one on record: a bio rewritten during
    /// the call gets no stale verdict, and the next session claims a fresh
    /// screen for it. Returns whether the verdict landed.
    pub async fn set_first_contact_bio_verdict(
        client: &Client,
        user_id: Uuid,
        hash: &str,
        verdict: FirstContactBioVerdict,
        at: DateTime<Utc>,
    ) -> Result<bool> {
        let value = json!({
            "hash": hash,
            "verdict": verdict.as_str(),
            "at": at.to_rfc3339(),
        });
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::jsonb),
                     updated = current_timestamp
                 WHERE id = $3 AND settings->$1->>'hash' = $4",
                &[&FIRST_CONTACT_BIO_KEY, &value, &user_id, &hash],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Claim the right to send this user their one first-contact invitation
    /// (stage 4). Conditional on the stamp being absent, so of several
    /// sessions noticing the due date at once exactly one sends the DM.
    /// Returns whether this caller won the claim.
    pub async fn claim_first_contact_invitation(
        client: &Client,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<bool> {
        let value = at.to_rfc3339();
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::text),
                     updated = current_timestamp
                 WHERE id = $3 AND NOT (settings ? $1)",
                &[&FIRST_CONTACT_INVITED_AT_KEY, &value, &user_id],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Give back a won-but-unspent invitation claim: the send after the
    /// claim failed, so the stamp comes off and a later session retries.
    /// Only the claim's winner calls this, so a plain key removal is
    /// enough; a stamp left behind here is a burned invitation.
    pub async fn release_first_contact_invitation(client: &Client, user_id: Uuid) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings - $1,
                     updated = current_timestamp
                 WHERE id = $2",
                &[&FIRST_CONTACT_INVITED_AT_KEY, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Wipe every first-contact chain mark (the admin `/haunt reset` test
    /// hook): glitch hits, name hits, both daily counters, the whisper
    /// counter and stamp, and the invitation stamp. The bio screen verdict stays: it is
    /// a cache of a paid check on the bio text, not a rung of the chain.
    pub async fn reset_first_contact(client: &Client, user_id: Uuid) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings - $1::text[],
                     updated = current_timestamp
                 WHERE id = $2",
                &[
                    &vec![
                        FIRST_CONTACT_GLITCH_HITS_KEY,
                        FIRST_CONTACT_NAME_HITS_KEY,
                        FIRST_CONTACT_WHISPER_HITS_KEY,
                        FIRST_CONTACT_WHISPER_AT_KEY,
                        FIRST_CONTACT_INVITED_AT_KEY,
                        FIRST_CONTACT_GLITCH_DAY_KEY,
                        FIRST_CONTACT_GLITCH_DAY_HITS_KEY,
                        FIRST_CONTACT_NAME_DAY_KEY,
                        FIRST_CONTACT_NAME_DAY_HITS_KEY,
                    ],
                    &user_id,
                ],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Write one pinned slot: `Some(station)` pins it there and vacates any
    /// other slot it held, `None` empties the slot. One statement against
    /// the stored slots (the defaults when none are saved), never a whole
    /// array from session memory, so two sessions pinning different slots
    /// both land.
    pub async fn set_radio_slot(
        client: &Client,
        user_id: Uuid,
        index: usize,
        slot: Option<RadioStation>,
    ) -> Result<()> {
        if index >= RADIO_SLOTS {
            bail!("radio slot {index} is out of range");
        }
        let position = index as i32 + 1;
        let value = match slot {
            Some(station) => Value::String(station.as_str().to_string()),
            None => Value::Null,
        };
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, (
                         SELECT jsonb_agg(
                                    CASE
                                        WHEN n = $4::int THEN $5::jsonb
                                        WHEN stored.slots -> (n - 1) = $5::jsonb THEN 'null'::jsonb
                                        ELSE coalesce(stored.slots -> (n - 1), 'null'::jsonb)
                                    END
                                    ORDER BY n)
                         FROM generate_series(1, $6::int) AS n,
                              (SELECT CASE
                                          WHEN jsonb_typeof(settings -> $1::text) = 'array'
                                          THEN settings -> $1::text
                                          ELSE $2::jsonb
                                      END AS slots) AS stored
                     )),
                     updated = current_timestamp
                 WHERE id = $3",
                &[
                    &RADIO_SLOTS_KEY,
                    &RadioSlots::default().to_json(),
                    &user_id,
                    &position,
                    &value,
                    &(RADIO_SLOTS as i32),
                ],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    pub async fn set_radio_station(
        client: &Client,
        user_id: Uuid,
        station: RadioStation,
    ) -> Result<()> {
        let value = station.as_str();
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::text),
                     updated = current_timestamp
                 WHERE id = $3",
                &[&RADIO_STATION_KEY, &value, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Adds `target_id` to the ignore list. Returns `(changed, ids)` —
    /// `changed` is false if the id was already present.
    pub async fn add_ignored_user_id(
        client: &Client,
        user_id: Uuid,
        target_id: Uuid,
    ) -> Result<(bool, Vec<Uuid>)> {
        Self::add_uuid_setting_id(client, user_id, target_id, IGNORED_USER_IDS_KEY).await
    }

    /// Removes `target_id` from the ignore list. Returns `(changed, ids)` —
    /// `changed` is false if the id was not present.
    pub async fn remove_ignored_user_id(
        client: &Client,
        user_id: Uuid,
        target_id: Uuid,
    ) -> Result<(bool, Vec<Uuid>)> {
        Self::remove_uuid_setting_id(client, user_id, target_id, IGNORED_USER_IDS_KEY).await
    }

    pub async fn add_friend_user_id(
        client: &Client,
        user_id: Uuid,
        target_id: Uuid,
    ) -> Result<(bool, Vec<Uuid>)> {
        Self::add_uuid_setting_id(client, user_id, target_id, FRIEND_USER_IDS_KEY).await
    }

    pub async fn remove_friend_user_id(
        client: &Client,
        user_id: Uuid,
        target_id: Uuid,
    ) -> Result<(bool, Vec<Uuid>)> {
        Self::remove_uuid_setting_id(client, user_id, target_id, FRIEND_USER_IDS_KEY).await
    }

    async fn add_uuid_setting_id(
        client: &Client,
        user_id: Uuid,
        target_id: Uuid,
        key: &str,
    ) -> Result<(bool, Vec<Uuid>)> {
        let mut settings = Self::settings_for_user(client, user_id).await?;
        let mut ids = extract_uuid_ids(&settings, key);

        if ids.contains(&target_id) {
            return Ok((false, ids));
        }

        ids.push(target_id);
        ids.sort();
        set_uuid_ids(&mut settings, key, &ids);
        Self::update_settings(client, user_id, &settings).await?;
        Ok((true, ids))
    }

    async fn remove_uuid_setting_id(
        client: &Client,
        user_id: Uuid,
        target_id: Uuid,
        key: &str,
    ) -> Result<(bool, Vec<Uuid>)> {
        let mut settings = Self::settings_for_user(client, user_id).await?;
        let mut ids = extract_uuid_ids(&settings, key);

        if !ids.contains(&target_id) {
            return Ok((false, ids));
        }

        ids.retain(|entry| entry != &target_id);
        set_uuid_ids(&mut settings, key, &ids);
        Self::update_settings(client, user_id, &settings).await?;
        Ok((true, ids))
    }

    /// Atomically merge `theme_id` into `settings` without clobbering other keys.
    pub async fn set_theme_id(client: &Client, user_id: Uuid, theme_id: &str) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::text),
                     updated = current_timestamp
                 WHERE id = $3",
                &[&THEME_ID_KEY, &theme_id, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    pub async fn set_moderator(
        client: &impl GenericClient,
        user_id: Uuid,
        is_moderator: bool,
    ) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET is_moderator = $1, updated = current_timestamp
                 WHERE id = $2",
                &[&is_moderator, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    pub async fn set_admin(
        client: &impl GenericClient,
        user_id: Uuid,
        is_admin: bool,
    ) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET is_admin = $1, updated = current_timestamp
                 WHERE id = $2",
                &[&is_admin, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    pub async fn rename(
        client: &impl GenericClient,
        user_id: Uuid,
        username: &str,
    ) -> Result<Self> {
        let username = sanitize_username_input(username);
        let row = client
            .query_one(
                "UPDATE users
                 SET username = $1, updated = current_timestamp
                 WHERE id = $2
                 RETURNING *",
                &[&username, &user_id],
            )
            .await?;
        Ok(Self::from(row))
    }

    async fn settings_for_user(client: &Client, user_id: Uuid) -> Result<Value> {
        let row = client
            .query_opt("SELECT settings FROM users WHERE id = $1", &[&user_id])
            .await?;
        let Some(row) = row else {
            bail!("user not found");
        };
        Ok(row.get("settings"))
    }

    /// Claim this account's one login pop of the paper for `edition`. Wins
    /// once per edition across every device and replica: the stamp is the
    /// only judge, and ISO dates compare as text, so a later edition always
    /// beats the stamp and the same or an older one never does.
    pub async fn claim_paper_shown(
        client: &Client,
        user_id: Uuid,
        edition: chrono::NaiveDate,
    ) -> Result<bool> {
        let value = edition.format("%Y-%m-%d").to_string();
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::text),
                     updated = current_timestamp
                 WHERE id = $3
                   AND COALESCE(settings->>$1, '') < $2",
                &[&PAPER_SHOWN_ON_KEY, &value, &user_id],
            )
            .await?;
        Ok(updated == 1)
    }

    /// Stamp the comeback moment a login just showed, so the next login
    /// knows which one comes next and that today's is spent.
    pub async fn set_comeback_mark(
        client: &Client,
        user_id: Uuid,
        mark: ComebackMark,
    ) -> Result<()> {
        let day = mark.day.format("%Y-%m-%d").to_string();
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object($1::text, $2::int, $3::text, $4::text),
                     updated = current_timestamp
                 WHERE id = $5",
                &[&COMEBACK_STEP_KEY, &mark.step, &COMEBACK_DAY_KEY, &day, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// Move this account's bulletin mark forward to `through`: everything
    /// on the bulletin up to that moment is read. The mark never moves
    /// back, so the write is safe from any device or replica in any order
    /// and needs no claim.
    pub async fn advance_bulletin_seen(
        client: &Client,
        user_id: Uuid,
        through: DateTime<Utc>,
    ) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings || jsonb_build_object(
                         $1::text,
                         to_jsonb(GREATEST(
                             COALESCE((settings->>$1)::timestamptz, '-infinity'::timestamptz),
                             $2::timestamptz
                         ))
                     ),
                     updated = current_timestamp
                 WHERE id = $3",
                &[&BULLETIN_SEEN_KEY, &through, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    /// What the bulletin reads of an account, off its row: what decides
    /// which items are new to it, and whether it wants the daily pop.
    pub async fn bulletin_reader(client: &Client, user_id: Uuid) -> Result<BulletinReader> {
        let row = client
            .query_opt(
                "SELECT created,
                        (settings->>$1)::timestamptz AS seen,
                        COALESCE((settings->>$2)::bool, true) AS pop
                 FROM users
                 WHERE id = $3",
                &[&BULLETIN_SEEN_KEY, &BULLETIN_POP_KEY, &user_id],
            )
            .await?;
        let Some(row) = row else {
            bail!("user not found");
        };
        Ok(BulletinReader {
            created: row.get("created"),
            seen: row.get("seen"),
            pop: row.get("pop"),
        })
    }

    /// Take the paper's login stamp off (the admin `/paper reset` hook), so
    /// the next session pops the paper again whatever edition is printed.
    pub async fn clear_paper_shown(client: &Client, user_id: Uuid) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = settings - $1,
                     updated = current_timestamp
                 WHERE id = $2",
                &[&PAPER_SHOWN_ON_KEY, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }

    pub async fn update_settings(client: &Client, user_id: Uuid, settings: &Value) -> Result<()> {
        let updated = client
            .execute(
                "UPDATE users
                 SET settings = $1, updated = current_timestamp
                 WHERE id = $2",
                &[settings, &user_id],
            )
            .await?;
        if updated == 0 {
            bail!("user not found");
        }
        Ok(())
    }
}

/// What one account has picked to hear: its source, and the station it
/// would be on whenever that source is the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioTuning {
    pub user_id: Uuid,
    pub source: AudioSource,
    pub station: RadioStation,
}

#[derive(Clone, Debug)]
pub struct ChatAuthorMetadata {
    pub user_id: Uuid,
    pub username: String,
    pub is_admin: bool,
    pub is_moderator: bool,
    /// The precomputed chat glyph from `bonsai_trees.badge_glyph`; `None`
    /// until the user's first login plants a tree, empty while it is dead.
    pub bonsai_badge_glyph: Option<String>,
    pub chat_flag: Option<String>,
    pub chat_badge: Option<String>,
    pub profile_award_badges: Option<String>,
}

fn extract_uuid_ids(settings: &Value, key: &str) -> Vec<Uuid> {
    let Some(entries) = settings.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut deduped = BTreeSet::new();
    for entry in entries {
        if let Some(id) = entry.as_str().and_then(|s| Uuid::parse_str(s.trim()).ok()) {
            deduped.insert(id);
        }
    }
    deduped.into_iter().collect()
}

fn set_uuid_ids(settings: &mut Value, key: &str, ids: &[Uuid]) {
    if !settings.is_object() {
        *settings = json!({});
    }
    settings[key] = json!(ids.iter().map(Uuid::to_string).collect::<Vec<_>>());
}

/// The chosen interaction mode, or `None` if the user has never picked one -
/// which is the signal to show the first-run onboarding prompt.
pub fn extract_interaction_mode(settings: &Value) -> Option<InteractionMode> {
    settings
        .get(INTERACTION_MODE_KEY)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(InteractionMode::from_settings_str)
}

pub fn extract_theme_id(settings: &Value) -> Option<String> {
    settings
        .get(THEME_ID_KEY)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

pub fn extract_audio_source(settings: &Value) -> AudioSource {
    settings
        .get(AUDIO_SOURCE_KEY)
        .and_then(Value::as_str)
        .map(AudioSource::from_settings_str)
        .unwrap_or_default()
}

pub fn extract_radio_station(settings: &Value) -> RadioStation {
    settings
        .get(RADIO_STATION_KEY)
        .and_then(Value::as_str)
        .map(RadioStation::from_settings_str)
        .unwrap_or_default()
}

/// The user's pinned slots, or the defaults when they never pinned
/// anything. The defaults do not depend on the current station, so a slot
/// never moves because the user retuned.
pub fn extract_radio_slots(settings: &Value) -> RadioSlots {
    settings
        .get(RADIO_SLOTS_KEY)
        .and_then(RadioSlots::from_json)
        .unwrap_or_default()
}

pub fn extract_notify_kinds(settings: &Value) -> Vec<String> {
    settings
        .get(NOTIFY_KINDS_KEY)
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn extract_notify_bell(settings: &Value) -> bool {
    settings
        .get(NOTIFY_BELL_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub fn extract_notify_cooldown_mins(settings: &Value) -> i32 {
    settings
        .get(NOTIFY_COOLDOWN_MINS_KEY)
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0) as i32
}

/// Valid values: `"both"` (default), `"osc777"`, `"osc9"`. Returns `None`
/// for missing, empty, or unrecognized values so the caller can fall back
/// to the default.
pub fn extract_notify_format(settings: &Value) -> Option<String> {
    let raw = settings.get(NOTIFY_FORMAT_KEY).and_then(Value::as_str)?;
    match raw.trim() {
        "both" | "osc777" | "osc9" => Some(raw.trim().to_string()),
        _ => None,
    }
}

pub fn extract_enable_background_color(settings: &Value) -> bool {
    settings
        .get(ENABLE_BACKGROUND_COLOR_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

pub fn normalize_text_brightness_adjustment(value: i32) -> i32 {
    value.clamp(-5, 5)
}

pub fn extract_text_brightness_adjustment(settings: &Value) -> i32 {
    settings
        .get(TEXT_BRIGHTNESS_ADJUSTMENT_KEY)
        .and_then(Value::as_i64)
        .map(|value| normalize_text_brightness_adjustment(value as i32))
        .unwrap_or(0)
}

/// The user's bottom status bar. An absent key means "never customized" and
/// yields the shipped defaults (Keyhints, station, voice, mentions), so this is also
/// what every existing account reads until the customizer writes for the
/// first time.
pub fn extract_statusline_components(settings: &Value) -> Vec<StatusComponentSetting> {
    let Some(values) = settings
        .get(STATUSLINE_COMPONENTS_KEY)
        .and_then(Value::as_array)
    else {
        return default_statusline_components();
    };
    parse_statusline_components(values)
}

/// Tweak: when true, pressing Enter in the chat composer sends the message
/// but keeps the composer focused (same behavior as Alt+S, which becomes a
/// no-op while the tweak is on). Opt-in; defaults to false so existing
/// muscle memory is preserved.
pub fn extract_keep_composer_focused(settings: &Value) -> bool {
    settings
        .get(KEEP_COMPOSER_FOCUSED_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Tweak: when true, the first paired audio client for a new SSH session is
/// silently muted as soon as it reports `muted: false`. Opt-in; defaults to
/// false so audio plays on connect like today.
pub fn extract_start_with_music_muted(settings: &Value) -> bool {
    settings
        .get(START_WITH_MUSIC_MUTED_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// The language chat translations render into for this user. Defaults to
/// English: inert for the English-reading majority (their messages are
/// already in it), one settings flip for everyone else.
pub fn extract_translate_to(settings: &Value) -> crate::models::message_translation::TranslateLang {
    settings
        .get(TRANSLATE_TO_KEY)
        .and_then(Value::as_str)
        .and_then(crate::models::message_translation::TranslateLang::from_key)
        .unwrap_or(crate::models::message_translation::TranslateLang::En)
}

/// Tweak: auto-translate foreign-script messages arriving in the room being
/// viewed (plus anything already cached). Opt-in; defaults to false so
/// translation stays on-demand (`t`) until the user asks for more.
pub fn extract_auto_translate(settings: &Value) -> bool {
    settings
        .get(AUTO_TRANSLATE_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Tweak: pre-translate this author's outgoing messages to English at send
/// time, warming the shared cache so English readers see them without
/// asking. Opt-in; defaults to false since it spends an API call per
/// message the author writes.
pub fn extract_translate_mine_to_en(settings: &Value) -> bool {
    settings
        .get(TRANSLATE_MINE_TO_EN_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Tweak: where a session starts. Absent or unreadable values land in the
/// Clubhouse, the front door.
pub fn extract_landing_page(settings: &Value) -> LandingPage {
    match settings.get(LANDING_PAGE_KEY).and_then(Value::as_str) {
        Some(key) => LandingPage::from_key(key).unwrap_or(LandingPage::Clubhouse),
        None => LandingPage::Clubhouse,
    }
}

/// Tweak: what plays over the screen while the session is away. Absent or
/// unreadable values play the default, earthrise.
pub fn extract_screensaver(settings: &Value) -> Screensaver {
    match settings.get(SCREENSAVER_KEY).and_then(Value::as_str) {
        Some(key) => Screensaver::from_key(key).unwrap_or(Screensaver::DEFAULT),
        None => Screensaver::DEFAULT,
    }
}

/// Tweak: the award badges picked for the user's chat label.
pub fn extract_chat_badge_picks(settings: &Value) -> ChatBadgePicks {
    parse_chat_badge_picks(settings.get(CHAT_BADGES_KEY))
}

/// Absent or `null` is [`ChatBadgePicks::Auto`]; a list keeps the picker
/// rows it names, first occurrence wins, capped at the label's limit.
/// Anything else is read as `Auto` too, so a broken value never empties a
/// label.
fn parse_chat_badge_picks(value: Option<&Value>) -> ChatBadgePicks {
    let Some(entries) = value.and_then(Value::as_array) else {
        return ChatBadgePicks::Auto;
    };
    let rows = chat_badge_rows();
    let mut keys: Vec<&'static str> = Vec::new();
    for entry in entries {
        let Some(row) = rows.iter().find(|row| entry.as_str() == Some(row.key)) else {
            continue;
        };
        if !keys.contains(&row.key) {
            keys.push(row.key);
        }
    }
    keys.truncate(CHAT_LABEL_BADGE_LIMIT);
    ChatBadgePicks::Picked(keys)
}

/// How [`ChatBadgePicks`] is stored: `null` for auto, else the row keys.
pub fn chat_badge_picks_json(picks: &ChatBadgePicks) -> Value {
    match picks {
        ChatBadgePicks::Auto => Value::Null,
        ChatBadgePicks::Picked(keys) => json!(keys),
    }
}

/// Tweak: how inline images reach the terminal. Absent or unreadable means
/// `Auto`, the detected protocol.
pub fn extract_terminal_images(settings: &Value) -> TerminalImagesMode {
    match settings.get(TERMINAL_IMAGES_KEY).and_then(Value::as_str) {
        Some(key) => TerminalImagesMode::from_key(key).unwrap_or(TerminalImagesMode::Auto),
        None => TerminalImagesMode::Auto,
    }
}

/// Tweak: open The Late Edition (the daily paper) once a day at login.
/// Defaults to true; `/paper` still opens it by hand when off.
pub fn extract_paper_at_login(settings: &Value) -> bool {
    settings
        .get(PAPER_AT_LOGIN_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// An account as the bulletin reads it (`User::bulletin_reader`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BulletinReader {
    /// When the account was made: nothing older is news to it.
    pub created: DateTime<Utc>,
    /// Its mark, `None` until it has closed a bulletin.
    pub seen: Option<DateTime<Utc>>,
    /// The tweak: whether the bulletin opens by itself.
    pub pop: bool,
}

/// Tweak: let the bulletin open by itself once a day (late-ssh
/// `app/bulletin`). Defaults to true; off, `/bulletin` and the `now` row
/// still open it by hand.
pub fn extract_bulletin_pop(settings: &Value) -> bool {
    settings
        .get(BULLETIN_POP_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Tweak: during a server update, move an idle `late` CLI session to the new
/// version on its own (late-ssh `app/handoff`). Defaults to true; off keeps
/// the update banner and the manual reconnect.
pub fn extract_auto_restart(settings: &Value) -> bool {
    settings
        .get(AUTO_RESTART_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Ask before displaying Artboard content on each visit. Enabled by default.
pub fn extract_artboard_disclaimer(settings: &Value) -> bool {
    settings
        .get("artboard_disclaimer")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// The account's stored Home layout, the seed for an SSH key with none
/// (`user_ssh_key::extract_key_home_layout`). Parsed by the page, which
/// falls back to the stock Home on anything unreadable.
pub fn extract_home_layout(settings: &Value) -> Option<Value> {
    settings.get(HOME_LAYOUT_KEY).cloned()
}

/// The last comeback moment an account was shown and the UTC day it was
/// shown on. `step` is the moment's number in the series; the series itself
/// (which moment is which, what comes next) is `late-ssh/src/app/comeback`,
/// and this is only its stored form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComebackMark {
    pub step: i32,
    pub day: chrono::NaiveDate,
}

/// The account's comeback mark, `None` until a moment has been shown. A
/// mark with either half missing or malformed reads as none.
pub fn extract_comeback_mark(settings: &Value) -> Option<ComebackMark> {
    let step = settings.get(COMEBACK_STEP_KEY)?.as_i64()?;
    let day = settings.get(COMEBACK_DAY_KEY)?.as_str()?;
    let day = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some(ComebackMark {
        step: i32::try_from(step).ok()?,
        day,
    })
}

/// The account's bulletin mark as the login path reads it off the row it
/// already holds; `None` for no mark or one that does not parse.
pub fn extract_bulletin_seen(settings: &Value) -> Option<DateTime<Utc>> {
    let seen = settings.get(BULLETIN_SEEN_KEY)?.as_str()?;
    let seen = DateTime::parse_from_rfc3339(seen).ok()?;
    Some(seen.with_timezone(&Utc))
}

/// True once the user has finished (or skipped) the clubhouse first-visit
/// tutorial; defaults to false so brand-new users get the walkthrough.
pub fn extract_clubhouse_tutorial_done(settings: &Value) -> bool {
    settings
        .get(CLUBHOUSE_TUTORIAL_DONE_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// First-contact stage-1 clock-glitch bursts seen so far; defaults to 0.
/// Opens stage 2 at the ladder's threshold and quiets the clock after.
pub fn extract_first_contact_glitch_hits(settings: &Value) -> u32 {
    extract_counter(settings, FIRST_CONTACT_GLITCH_HITS_KEY)
}

/// First-contact stage-2 name-flicker hits so far; defaults to 0. Arms the
/// stage-3 whisper at the ladder's threshold, and caps total flickers per
/// person.
pub fn extract_first_contact_name_hits(settings: &Value) -> u32 {
    extract_counter(settings, FIRST_CONTACT_NAME_HITS_KEY)
}

fn extract_counter(settings: &Value, key: &str) -> u32 {
    settings
        .get(key)
        .and_then(Value::as_u64)
        .map(|hits| hits.min(u32::MAX as u64) as u32)
        .unwrap_or(0)
}

fn extract_rfc3339(settings: &Value, key: &str) -> Option<DateTime<Utc>> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
        .map(|at| at.with_timezone(&Utc))
}

/// First-contact stage-3 whispers delivered so far; defaults to 0. The
/// held door plays a capped number of times per person (GAME.md, First
/// contact), each on a later day; the counter at its cap schedules the
/// stage-4 invitation.
pub fn extract_first_contact_whisper_hits(settings: &Value) -> u32 {
    extract_counter(settings, FIRST_CONTACT_WHISPER_HITS_KEY)
}

/// When the last first-contact splash whisper was delivered, or `None`
/// while none has been. Spaces the whispers apart and, once the counter
/// is at its cap, starts the clock on the stage-4 invitation.
pub fn extract_first_contact_whisper_at(settings: &Value) -> Option<DateTime<Utc>> {
    extract_rfc3339(settings, FIRST_CONTACT_WHISPER_AT_KEY)
}

/// When the first-contact invitation DM was sent, or `None` while it is
/// still ahead.
pub fn extract_first_contact_invited_at(settings: &Value) -> Option<DateTime<Utc>> {
    extract_rfc3339(settings, FIRST_CONTACT_INVITED_AT_KEY)
}

/// The keys the "touched settings" leg of the first-contact eligibility gate
/// counts. Closed list; a key that every account gets written by default
/// (audio source, tutorial done, the first-contact marks) does not belong
/// here, since it would measure nothing. The leg is a low bar: `Profile::update`
/// writes `theme_id`, `notify_kinds`, `translate_to` and `favorite_theme_ids`
/// on every save, so one settings save of anything clears it. What it tells
/// apart is an account that has saved settings from one that never has.
const TOUCHED_SETTINGS_KEYS: [&str; 9] = [
    THEME_ID_KEY,
    COUNTRY_KEY,
    TIMEZONE_KEY,
    IDE_KEY,
    TERMINAL_KEY,
    OS_KEY,
    NOTIFY_KINDS_KEY,
    TRANSLATE_TO_KEY,
    FAVORITE_THEME_IDS_KEY,
];

/// How many of the [`TOUCHED_SETTINGS_KEYS`] this account carries.
pub fn count_touched_settings(settings: &Value) -> usize {
    TOUCHED_SETTINGS_KEYS
        .iter()
        .filter(|key| settings.get(**key).is_some_and(|value| !value.is_null()))
        .count()
}

/// The screen's standing on one bio text, keyed by a hash of that text so
/// a rewritten bio never inherits a verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstContactBioVerdict {
    /// A session claimed the screen and the call is (or was) in flight.
    Pending,
    Passed,
    Failed,
}

impl FirstContactBioVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key {
            "pending" => Some(Self::Pending),
            "passed" => Some(Self::Passed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// The persisted bio screen: which text it judged, what it said, when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstContactBioScreen {
    pub hash: String,
    pub verdict: FirstContactBioVerdict,
    pub at: DateTime<Utc>,
}

/// The bio screen on record, or `None` when no bio was ever screened (or
/// the record is unreadable, which the gate treats the same way: screen
/// again).
pub fn extract_first_contact_bio_screen(settings: &Value) -> Option<FirstContactBioScreen> {
    let record = settings.get(FIRST_CONTACT_BIO_KEY)?;
    let hash = record.get("hash")?.as_str()?.to_string();
    let verdict = FirstContactBioVerdict::from_key(record.get("verdict")?.as_str()?)?;
    let at = DateTime::parse_from_rfc3339(record.get("at")?.as_str()?)
        .ok()?
        .with_timezone(&Utc);
    Some(FirstContactBioScreen { hash, verdict, at })
}

/// The two caps a first-contact hit claim enforces in the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstContactHitCaps {
    /// Hits allowed per UTC day.
    pub daily: u32,
    /// Hits allowed ever.
    pub total: u32,
}

/// What a capped first-contact hit claim decided. Both carry the lifetime
/// counter after the claim, so the caller's mirror stays honest either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstContactHitClaim {
    Won { hits: u32 },
    Capped { hits: u32 },
}

/// The three settings keys one capped counter lives in.
#[derive(Clone, Copy)]
struct FirstContactHitKeys {
    hits: &'static str,
    day: &'static str,
    day_hits: &'static str,
}

/// Tweak: show text labels instead of flag emoji in the shop Flags tab for
/// terminal/font stacks that render regional-indicator flags as letters.
pub fn extract_show_flag_fallback(settings: &Value) -> bool {
    settings
        .get(SHOW_FLAG_FALLBACK_KEY)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Ordered list of room ids the user has pinned as favorites. Insertion
/// order is preserved (user-chosen ordering); missing/invalid entries are
/// dropped silently. Duplicates are collapsed while keeping the first
/// occurrence so cycling on the dashboard doesn't flicker.
pub fn extract_favorite_room_ids(settings: &Value) -> Vec<Uuid> {
    let Some(entries) = settings
        .get(FAVORITE_ROOM_IDS_KEY)
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(id) = entry.as_str().and_then(|s| Uuid::parse_str(s.trim()).ok()) else {
            continue;
        };
        if seen.insert(id) {
            out.push(id);
        }
    }
    out
}

/// Theme ids the user has starred, in the order they starred them. Ids are
/// opaque strings rather than uuids and are not validated against the theme
/// table here: a theme that gets renamed or retired simply stops matching, and
/// the stale entry is inert until the user unstars it.
pub fn extract_favorite_theme_ids(settings: &Value) -> Vec<String> {
    let Some(entries) = settings
        .get(FAVORITE_THEME_IDS_KEY)
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(id) = entry.as_str().map(str::trim).filter(|id| !id.is_empty()) else {
            continue;
        };
        if seen.insert(id.to_string()) {
            out.push(id.to_string());
        }
    }
    out
}

pub fn extract_bio(settings: &Value) -> String {
    settings
        .get(BIO_KEY)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
        .unwrap_or_default()
}

pub fn extract_country(settings: &Value) -> Option<String> {
    settings
        .get(COUNTRY_KEY)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_uppercase())
}

pub fn extract_timezone(settings: &Value) -> Option<String> {
    settings
        .get(TIMEZONE_KEY)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

pub fn extract_ide(settings: &Value) -> Option<String> {
    extract_trimmed_profile_text(settings, IDE_KEY)
}

pub fn extract_terminal(settings: &Value) -> Option<String> {
    extract_trimmed_profile_text(settings, TERMINAL_KEY)
}

pub fn extract_os(settings: &Value) -> Option<String> {
    extract_trimmed_profile_text(settings, OS_KEY)
}

pub fn extract_langs(settings: &Value) -> Vec<String> {
    let Some(value) = settings.get(LANGS_KEY) else {
        return Vec::new();
    };

    let raw_tags: Vec<String> = if let Some(entries) = value.as_array() {
        entries
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect()
    } else if let Some(text) = value.as_str() {
        vec![text.to_string()]
    } else {
        Vec::new()
    };

    crate::vocab::normalize_langs(raw_tags.iter().map(String::as_str))
}

fn extract_trimmed_profile_text(settings: &Value, key: &str) -> Option<String> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

pub fn sanitize_username_input(username: &str) -> String {
    let trimmed = username.trim();
    if trimmed.is_empty() {
        return "user".to_string();
    }

    let mut normalized = String::with_capacity(trimmed.len());
    let mut previous_was_separator = false;

    for ch in trimmed.chars() {
        if ch == '@' {
            continue;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
            normalized.push(ch);
            previous_was_separator = false;
        } else if !previous_was_separator {
            normalized.push('_');
            previous_was_separator = true;
        }
    }

    let normalized = normalized.trim_matches('_');
    if normalized.is_empty() {
        return "user".to_string();
    }

    // A trailing dot goes with the trailing underscores: "thanks @alice."
    // must read as alice and a full stop, never as a longer handle.
    let truncated = truncate_to_boundary(normalized, USERNAME_MAX_LEN);
    let truncated = truncated
        .trim_start_matches('_')
        .trim_end_matches(['_', '.']);
    if truncated.is_empty() {
        "user".to_string()
    } else {
        truncated.to_string()
    }
}

fn truncate_to_boundary(value: &str, max_len: usize) -> String {
    value.chars().take(max_len).collect()
}

#[cfg(test)]
#[path = "user_internal_test.rs"]
mod user_internal_test;
