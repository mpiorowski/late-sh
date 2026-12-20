//! The watch modal: a YouTube video (a News story, or a link in a chat
//! message) or a live stream (inline in its room's pane) played inside the
//! user's own terminal by their paired CLI's `mpv`, or, when their setup
//! cannot play a video, the setup box naming what is missing. Pure state:
//! the player holds the play as the CLI last reported it and the rectangle
//! its last draw reserved; `sync` turns that into the pair messages the CLI
//! needs, and `svc.rs` sends them. Not a frame of video passes through the
//! server.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use late_core::models::article_read::WatchPosition;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use uuid::Uuid;

use crate::app::audio::client_state::{
    Capability, ClientAudioState, ClientPlatform, ClientSshMode, VideoBlocker,
};
use crate::app::files::terminal_image::TerminalImageProtocol;
use crate::paired_clients::{PairControlMessage, StreamSound, VideoControl, VideoReport};

/// A playing or paused play with no `video_state` for this long has lost
/// its CLI. A starting one is exempt: the CLI reports `starting` once and
/// nothing more until mpv has a position, and a yt-dlp resolve can take
/// longer than this; a start that fails is reported as `failed` by the CLI
/// itself.
pub(crate) const WATCH_LOST_AFTER: Duration = Duration::from_secs(10);
/// A resume lands this much before the saved position, so it opens on the
/// sentence that was playing rather than the middle of the next.
pub(crate) const WATCH_RESUME_REWIND_S: u64 = 3;
/// A play stopped inside its first seconds is not worth resuming.
pub(crate) const WATCH_SAVE_MIN_S: u64 = 10;
/// A play stopped this close to the end was watched: the next one starts
/// from the top.
pub(crate) const WATCH_SAVE_END_MARGIN_S: u64 = 30;
/// How often a playing position is saved, so a dropped session or a dead
/// CLI still resumes close to where it was.
pub(crate) const WATCH_SAVE_EVERY: Duration = Duration::from_secs(15);
/// How long the footer says `resumed` once a resumed play has a position.
pub(crate) const WATCH_RESUME_NOTE_FOR: Duration = Duration::from_secs(4);
const WINDOW_WIDTH_PERMILLE: u16 = 900;
const WINDOW_HEIGHT_PERMILLE: u16 = 900;
const WINDOW_MAX_WIDTH: u16 = 160;
/// The window's header: title and meta on one row, then a rule.
const WINDOW_HEADER_ROWS: u16 = 2;

/// The video id in `url`, the one rule for what the player plays, from
/// News and chat alike: a YouTube link to one video (the booth's parse,
/// `audio::youtube::video_id`). A channel or a playlist page has none.
pub(crate) fn youtube_video_id(url: &str) -> Option<String> {
    crate::app::audio::youtube::video_id(url)
}

/// Whether the player can play `url` (`youtube_video_id`).
pub(crate) fn is_watchable(url: &str) -> bool {
    youtube_video_id(url).is_some()
}

/// The session's video: the modal on screen, what the paired CLI was last
/// told, and where this session left the chat links it watched.
#[derive(Debug, Default)]
pub(crate) struct State {
    modal: Option<WatchModal>,
    /// What the CLI was last told to play, kept past the modal so closing
    /// it still sends the stop (`sync`).
    live_play: Option<LivePlay>,
    /// The last `play_id` handed out this session.
    last_play_id: u64,
    /// Where each chat link was left partway through, by URL. Kept for the
    /// session only: a chat link has no row to store it on.
    link_positions: HashMap<String, WatchPosition>,
    /// The session's `/watch` switch: whether a live stream room plays its
    /// stream by itself.
    streams: StreamSwitch,
    /// F5: what a stream playing here sounds like, its own audio or the
    /// house music. Kept for the session, so every stream after the switch
    /// plays the same way.
    sound: StreamSound,
    /// The room whose stream did not start by itself (not live any more, no
    /// ticket), so it is not asked again every tick. Forgotten once another
    /// room, or none, is on screen.
    auto_declined: Option<Uuid>,
}

/// How a stream playing inline shares its room's pane with the messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StreamPane {
    /// The picture on top, the room's messages under it.
    WithChat,
    /// The picture takes the messages' rows too: the chat is hidden until
    /// F4 brings it back.
    Alone,
}

/// What a bare `/watch` would do for this session right now, for the
/// stream row's hint (`svc::switch_hint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchHint {
    /// A stream is playing here, seen or only heard: `/watch` stops it.
    /// With what it sounds like when the paired CLI can switch that (F5).
    Stop(Option<StreamSound>),
    /// Nothing is playing and this session can play one: `/watch` does.
    Play,
    /// This session cannot play streams in the terminal: the watch URL is
    /// its way in, and the row says nothing about `/watch`.
    Unavailable,
}

/// The session's `/watch` switch. On until the user turns it off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StreamSwitch {
    #[default]
    On,
    Off,
}

impl State {
    /// The modal over the page, the one that takes every key and click. A
    /// live stream sitting inline in its room's pane is not one.
    pub(crate) fn modal(&self) -> Option<&WatchModal> {
        match self.inline_slot() {
            Some(_) => None,
            None => self.modal.as_ref(),
        }
    }

    /// Whether anything is up: the modal, or a stream playing inline.
    pub(crate) fn is_open(&self) -> bool {
        self.modal.is_some()
    }

    /// Whether the video has the screen: the modal, or an inline stream the
    /// last frame drew. A stream only heard (its room off screen) does not.
    pub(crate) fn on_screen(&self) -> bool {
        match self.inline_slot() {
            Some(slot) => slot.player.inline_placed.get(),
            None => self.modal.is_some(),
        }
    }

    /// The inline stream's seat, for the pane of the room it belongs to: a
    /// live stream at its small size.
    pub(crate) fn inline_slot(&self) -> Option<InlineSlot<'_>> {
        match &self.modal {
            Some(WatchModal::Player(player)) => match (&player.source, player.size) {
                (WatchSource::LiveStream(ticket), WatchSize::Small) => Some(InlineSlot {
                    player,
                    room_id: ticket.room_id,
                }),
                (WatchSource::LiveStream(_), WatchSize::Full)
                | (WatchSource::NewsArticle(_) | WatchSource::ChatLink, _) => None,
            },
            Some(WatchModal::Setup(_)) | None => None,
        }
    }

    /// F4: the messages under a stream drawn inline go, or come back
    /// (`Player::toggle_stream_pane`). With no player the key is not ours.
    pub(crate) fn toggle_stream_pane(&mut self) {
        if let Some(player) = self.player_mut() {
            player.toggle_stream_pane();
        }
    }

    /// What a stream playing here sounds like (F5).
    pub(crate) fn sound(&self) -> StreamSound {
        self.sound
    }

    /// F5, with a stream open here: it plays its own audio, or the house
    /// music instead. The choice is the session's; the message is for a
    /// play the CLI already has, and one it was not told about yet carries
    /// the choice itself. Nothing changes with no stream open: a video has
    /// no sound to switch.
    pub(crate) fn toggle_sound(&mut self) -> Option<PairControlMessage> {
        let player = match &self.modal {
            Some(WatchModal::Player(player)) => player,
            Some(WatchModal::Setup(_)) | None => return None,
        };
        match &player.source {
            WatchSource::LiveStream(_) => {}
            WatchSource::NewsArticle(_) | WatchSource::ChatLink => return None,
        }
        self.sound = match self.sound {
            StreamSound::Stream => StreamSound::Music,
            StreamSound::Music => StreamSound::Stream,
        };
        let play_id = self.live_play?.play_id;
        match player.play_id == play_id {
            true => Some(PairControlMessage::VideoSound {
                play_id,
                sound: self.sound,
            }),
            false => None,
        }
    }

    pub(crate) fn set_streams(&mut self, streams: StreamSwitch) {
        self.streams = streams;
    }

    /// Whether `room_id`'s stream may start by itself now. Remembers the
    /// room on screen: a refusal lasts while that room stays there.
    pub(crate) fn may_auto_start(&mut self, room_id: Option<Uuid>) -> Option<Uuid> {
        if self.auto_declined != room_id {
            self.auto_declined = None;
        }
        match (self.streams, room_id) {
            (StreamSwitch::On, Some(room_id)) if self.auto_declined.is_none() => Some(room_id),
            (StreamSwitch::On, Some(_) | None) | (StreamSwitch::Off, _) => None,
        }
    }

    /// `room_id`'s stream would not start by itself: leave it be until the
    /// room is entered again.
    pub(crate) fn decline_auto(&mut self, room_id: Uuid) {
        self.auto_declined = Some(room_id);
    }

    /// The room whose stream is playing here, seen or only heard.
    pub(crate) fn playing_stream_room(&self) -> Option<Uuid> {
        match &self.modal {
            Some(WatchModal::Player(player)) if player.status.is_live() => match &player.source {
                WatchSource::LiveStream(ticket) => Some(ticket.room_id),
                WatchSource::NewsArticle(_) | WatchSource::ChatLink => None,
            },
            Some(WatchModal::Player(_) | WatchModal::Setup(_)) | None => None,
        }
    }

    /// The room whose stream is open here, inline or full screen.
    pub(crate) fn stream_room(&self) -> Option<Uuid> {
        match &self.modal {
            Some(WatchModal::Player(player)) => match &player.source {
                WatchSource::LiveStream(ticket) => Some(ticket.room_id),
                WatchSource::NewsArticle(_) | WatchSource::ChatLink => None,
            },
            Some(WatchModal::Setup(_)) | None => None,
        }
    }

    /// The start of a frame: an inline stream forgets where it was drawn,
    /// so a frame that does not draw its room leaves it nowhere, and its
    /// picture is hidden (`Seat::Hidden`) while the stream plays on.
    pub(crate) fn begin_frame(&self) {
        if let Some(slot) = self.inline_slot() {
            slot.player.drawn.set(WatchLayout::default());
            slot.player.inline_placed.set(false);
        }
    }

    /// An inline stream that is over (failed, lost, ended) and that the
    /// last frame did not draw: nothing plays and nobody is looking at why,
    /// so it goes. One that is playing stays, heard and not seen.
    pub(crate) fn unseen_dead_stream(&self) -> bool {
        self.inline_slot()
            .is_some_and(|slot| !slot.player.inline_placed.get() && !slot.player.status.is_live())
    }

    pub(crate) fn player_mut(&mut self) -> Option<&mut Player> {
        match &mut self.modal {
            Some(WatchModal::Player(player)) => Some(player),
            Some(WatchModal::Setup(_)) | None => None,
        }
    }

    /// The player on `request` under a fresh `play_id`, in place of the
    /// modal that was up (`svc` closes that first, so its position is
    /// kept). It starts from `resume_from` when the video was left
    /// partway through. Returns the play's id.
    pub(crate) fn open_player(
        &mut self,
        request: WatchRequest,
        resume_from: Option<WatchPosition>,
        now: Instant,
    ) -> u64 {
        self.last_play_id += 1;
        let player = Player::new(request, self.last_play_id, now, resume_from);
        self.modal = Some(WatchModal::Player(Box::new(player)));
        self.last_play_id
    }

    /// The setup box for `url`, in place of the modal that was up.
    pub(crate) fn open_setup(&mut self, url: &str, inputs: &SetupInputs) {
        self.modal = Some(WatchModal::Setup(SetupBox::decide(url, inputs)));
    }

    /// Close the modal. A closing player hands back what it leaves for the
    /// next watch of its video (`Player::memory`); closing is state only,
    /// the next draw's `cli_messages` sends the stop.
    pub(crate) fn close(&mut self) -> Option<ClosedPlayer> {
        match self.modal.take() {
            Some(WatchModal::Player(player)) => Some(ClosedPlayer {
                memory: player.memory(),
                source: player.source,
                url: player.url,
            }),
            Some(WatchModal::Setup(_)) | None => None,
        }
    }

    /// Where this session left a chat link, if partway through.
    pub(crate) fn link_position(&self, url: &str) -> Option<WatchPosition> {
        self.link_positions.get(url).copied()
    }

    /// Keep what a closed chat link's player left, for its next watch.
    pub(crate) fn remember_link(&mut self, url: String, memory: WatchMemory) {
        match memory {
            WatchMemory::Save(position) => {
                self.link_positions.insert(url, position);
            }
            WatchMemory::Clear => {
                self.link_positions.remove(&url);
            }
            WatchMemory::Nothing => {}
        }
    }

    /// The pair messages that bring the CLI in line with the open player:
    /// a play, a move, a stop. Called after every draw, which is what
    /// records the player's body.
    pub(crate) fn cli_messages(&mut self) -> Vec<PairControlMessage> {
        let wanted = match &self.modal {
            Some(WatchModal::Player(player)) => player.wanted(self.sound),
            Some(WatchModal::Setup(_)) | None => None,
        };
        sync(&mut self.live_play, wanted)
    }
}

/// Who asked for a video, and so who keeps its position between watches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WatchSource {
    /// A News story: the position lives on the reader's `article_reads` row
    /// (`news::State::watch_position`).
    NewsArticle(Uuid),
    /// A YouTube link in a chat message: the position lives on this
    /// session's `State` and goes with it.
    ChatLink,
    /// A live stream, playing in its room. Nothing to pause,
    /// seek or resume; the CLI receives it itself with this ticket instead
    /// of handing mpv a URL.
    LiveStream(LiveTicket),
}

/// A live stream's seat in its room's pane, handed to the chat UI for one
/// frame: the pane reserves the rows, paints them black and reports the
/// rectangle back, which is what the CLI is then told to draw in.
#[derive(Clone, Copy)]
pub struct InlineSlot<'a> {
    player: &'a Player,
    room_id: Uuid,
}

impl InlineSlot<'_> {
    pub(crate) fn room_id(&self) -> Uuid {
        self.room_id
    }

    /// Whether the picture shares the pane with the messages (F4).
    pub(crate) fn pane(&self) -> StreamPane {
        self.player.stream_pane
    }

    /// The pane drew the stream's rectangle at `body` this frame. An empty
    /// one (a pane too small to hold a picture) still counts as drawn.
    pub(crate) fn place(&self, body: Rect) {
        self.player.inline_placed.set(true);
        self.player.drawn.set(WatchLayout {
            body,
            ..WatchLayout::default()
        });
    }

    /// Where the pane last drew the stream, for the click that takes it
    /// full screen.
    pub(crate) fn body(&self) -> Rect {
        self.player.drawn.get().body
    }

    /// The line the rectangle shows while there is no picture in it.
    pub(crate) fn caption(&self) -> Option<String> {
        match self.player.status {
            WatchStatus::Starting => Some("connecting…".to_string()),
            WatchStatus::Playing(_) | WatchStatus::Paused(_) => None,
            WatchStatus::Ended | WatchStatus::Failed | WatchStatus::Lost => {
                self.player.fallback_line()
            }
        }
    }
}

/// What the paired CLI needs to watch a live stream: a subscribe-only
/// LiveKit ticket for the stream's room, the one the web watch page gets.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct LiveTicket {
    /// The stream's chat room, whose pane the stream plays in.
    pub room_id: Uuid,
    /// The stream and this viewer in the stream registry: the heartbeat
    /// that keeps the viewer in the watcher count and notices the stream
    /// ending (`svc::tick`).
    pub stream_id: String,
    pub watcher_id: String,
    pub livekit_url: String,
    pub token: String,
    /// Whether the CLI plays the room's voices too. False when the viewer
    /// sits in the stream's voice channel and already hears them there.
    pub voices: bool,
}

impl std::fmt::Debug for LiveTicket {
    /// The token is a credential: it never reaches a log, and every watch
    /// line carries its source.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveTicket")
            .field("stream_id", &self.stream_id)
            .field("voices", &self.voices)
            .finish_non_exhaustive()
    }
}

/// Everything the player needs to open on a video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WatchRequest {
    pub source: WatchSource,
    /// The video's web address: what mpv is handed for a video, and for a
    /// live stream its watch page. `c` copies it and a failed play offers
    /// it.
    pub url: String,
    pub title: String,
    /// Who shared it, for the header.
    pub author: String,
    pub shared_at: DateTime<Utc>,
}

/// What a closed player leaves for the next watch of its video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedPlayer {
    pub source: WatchSource,
    pub url: String,
    pub memory: WatchMemory,
}

#[derive(Debug)]
pub(crate) enum WatchModal {
    /// Boxed: a play's state dwarfs the setup box.
    Player(Box<Player>),
    Setup(SetupBox),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WatchSize {
    /// Where a player opens. A video's is the window, a centered box over
    /// the page with the TUI visible around it. A live stream's is its
    /// room's pane (`InlineSlot`), since the room's chat is half of
    /// watching one; it never has the window.
    Small,
    /// The whole terminal but the footer row.
    Full,
}

/// The play as the CLI last reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WatchStatus {
    /// Asked for, nothing played yet.
    Starting,
    Playing(WatchPosition),
    Paused(WatchPosition),
    Ended,
    Failed,
    /// No word from the CLI for [`WATCH_LOST_AFTER`] while playing or
    /// paused, or a send reached nobody. Final: the stop already went out,
    /// so a late report must not bring the play back and replay it.
    Lost,
}

impl WatchStatus {
    /// Whether mpv is (as far as the server knows) up on the CLI.
    fn is_live(self) -> bool {
        match self {
            Self::Starting | Self::Playing(_) | Self::Paused(_) => true,
            Self::Ended | Self::Failed | Self::Lost => false,
        }
    }
}

/// How a watch went, for `metrics::record_video_watch`. Every watch press
/// ends in `Opened` or `Setup`; a player then reports `Played` at most
/// once and one of `Ended`, `Failed`, `Lost` at most once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WatchOutcome {
    Opened,
    /// The user asked to watch and their setup cannot: the setup box.
    Setup,
    Played,
    Ended,
    Failed,
    Lost,
}

/// Where the player's parts land in the terminal, in 0-based cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WatchLayout {
    pub popup: Rect,
    pub header: Rect,
    /// The reserved rectangle: painted black and sent to the CLI.
    pub body: Rect,
    pub footer: Rect,
    pub close: Rect,
}

/// Where a play's picture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seat {
    /// Drawn in this rectangle.
    At(Rect),
    /// Nowhere: a live stream playing on, heard and not seen, while its
    /// room's pane is off screen or under a modal. A video is never
    /// hidden; with nowhere to draw it does not play at all.
    Hidden,
}

/// A play the CLI was told about, and where it was last told to draw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LivePlay {
    pub play_id: u64,
    pub seat: Seat,
}

/// What the open player wants the CLI to be doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WantedPlay<'a> {
    pub play_id: u64,
    pub media: WantedMedia<'a>,
    pub seat: Seat,
}

/// What the CLI is told to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WantedMedia<'a> {
    Url {
        url: &'a str,
        /// Where to begin: zero, or the saved position less the rewind.
        start_s: u64,
    },
    Stream {
        ticket: &'a LiveTicket,
        sound: StreamSound,
    },
}

/// What the player leaves behind for the next watch of its video, decided
/// when it closes (`Player::memory`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WatchMemory {
    /// Partway through: resume here next time.
    Save(WatchPosition),
    /// Watched to the end, or stopped back at the top with a position
    /// stored: the next watch starts over.
    Clear,
    /// Nothing worth writing: no position ever came in, or a play with
    /// nothing stored stopped inside its first seconds.
    Nothing,
}

#[derive(Debug)]
pub(crate) struct Player {
    source: WatchSource,
    url: String,
    title: String,
    author: String,
    shared_at: DateTime<Utc>,
    size: WatchSize,
    /// F4's choice for a stream playing inline: whether its room's messages
    /// keep their rows under the picture. Every play opens with the chat.
    stream_pane: StreamPane,
    play_id: u64,
    status: WatchStatus,
    /// Whether `Played` was already reported for this play.
    played: bool,
    last_state_at: Instant,
    /// Where this video was left last time, if partway through.
    resume_from: Option<WatchPosition>,
    /// Whether a position is stored for this video: the one it resumed
    /// from, or a checkpoint since. Taken back to the top, the close then
    /// has a position to clear.
    position_stored: bool,
    /// The last position the CLI reported, kept past a failure or a loss
    /// so the close still saves it.
    last_seen: Option<WatchPosition>,
    /// When the position was last saved (`checkpoint`); opening counts.
    last_saved_at: Instant,
    /// While set and in the future, the footer says the play was resumed.
    resume_note_until: Option<Instant>,
    /// The layout the last draw produced: the `[x]` hit target and the
    /// rectangle `wanted` offers the CLI.
    drawn: Cell<WatchLayout>,
    /// Whether the room's pane drew the inline rectangle this frame.
    inline_placed: Cell<bool>,
}

impl Player {
    /// A player for `request`, resuming from `resume_from` when the video
    /// was left partway through last time.
    pub(crate) fn new(
        request: WatchRequest,
        play_id: u64,
        now: Instant,
        resume_from: Option<WatchPosition>,
    ) -> Self {
        Self {
            inline_placed: Cell::new(false),
            source: request.source,
            url: request.url,
            title: request.title,
            author: request.author,
            shared_at: request.shared_at,
            size: WatchSize::Small,
            stream_pane: StreamPane::WithChat,
            play_id,
            status: WatchStatus::Starting,
            played: false,
            last_state_at: now,
            resume_from,
            position_stored: resume_from.is_some(),
            last_seen: None,
            last_saved_at: now,
            resume_note_until: None,
            drawn: Cell::new(WatchLayout::default()),
        }
    }

    pub(crate) fn source(&self) -> &WatchSource {
        &self.source
    }

    /// Where the CLI is told to begin: the saved position less the rewind,
    /// zero for a fresh play.
    pub(crate) fn start_s(&self) -> u64 {
        match self.resume_from {
            Some(position) => position.position_s.saturating_sub(WATCH_RESUME_REWIND_S),
            None => 0,
        }
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn author(&self) -> &str {
        &self.author
    }

    pub(crate) fn shared_at(&self) -> DateTime<Utc> {
        self.shared_at
    }

    pub(crate) fn play_id(&self) -> u64 {
        self.play_id
    }

    pub(crate) fn size(&self) -> WatchSize {
        self.size
    }

    #[cfg(test)]
    pub(crate) fn status(&self) -> WatchStatus {
        self.status
    }

    /// `f`: small and full, so the window and full screen for a video, its
    /// room and full screen for a live stream. The next draw's body
    /// differs, and `sync` turns that into a `video_place`.
    pub(crate) fn toggle_size(&mut self) {
        self.size = match self.size {
            WatchSize::Small => WatchSize::Full,
            WatchSize::Full => WatchSize::Small,
        };
    }

    /// F4 on a stream its room's pane drew last frame: the messages under
    /// the picture go, or come back. Anywhere else (a video, full screen,
    /// the room off screen) nothing changes.
    fn toggle_stream_pane(&mut self) {
        match (&self.source, self.size, self.inline_placed.get()) {
            (WatchSource::LiveStream(_), WatchSize::Small, true) => {
                self.stream_pane = match self.stream_pane {
                    StreamPane::WithChat => StreamPane::Alone,
                    StreamPane::Alone => StreamPane::WithChat,
                };
            }
            (WatchSource::LiveStream(_), WatchSize::Small, false)
            | (WatchSource::LiveStream(_), WatchSize::Full, _)
            | (WatchSource::NewsArticle(_) | WatchSource::ChatLink, _, _) => {}
        }
    }

    /// Esc on a full-screen live stream goes back to its room instead of
    /// ending the watch. True when it did.
    pub(crate) fn back_inline(&mut self) -> bool {
        match (&self.source, self.size) {
            (WatchSource::LiveStream(_), WatchSize::Full) => {
                self.size = WatchSize::Small;
                true
            }
            (WatchSource::LiveStream(_), WatchSize::Small)
            | (WatchSource::NewsArticle(_) | WatchSource::ChatLink, _) => false,
        }
    }

    /// Whether the CLI plays the room's voices, as the viewer's voice
    /// channel decides it now (`LiveTicket::voices`): they joined or left
    /// the stream's channel while it plays. The message for a play that is
    /// up; one the CLI was not told about yet carries the flag itself.
    pub(crate) fn set_voices(&mut self, voices: bool) -> Option<PairControlMessage> {
        match &mut self.source {
            WatchSource::NewsArticle(_) | WatchSource::ChatLink => None,
            WatchSource::LiveStream(ticket) => {
                let changed = ticket.voices != voices;
                ticket.voices = voices;
                match changed && self.status.is_live() {
                    true => Some(PairControlMessage::VideoVoices {
                        play_id: self.play_id,
                        voices,
                    }),
                    false => None,
                }
            }
        }
    }

    pub(crate) fn drawn(&self) -> WatchLayout {
        self.drawn.get()
    }

    pub(crate) fn set_drawn(&self, layout: WatchLayout) {
        self.drawn.set(layout);
    }

    /// The parts of the player at `size` over `area`, a pure function of
    /// both. The body is what goes over the wire, so a terminal too small
    /// to hold one has an empty body and nothing plays.
    pub(crate) fn layout(size: WatchSize, area: Rect) -> WatchLayout {
        match size {
            WatchSize::Small => {
                let width = permille(area.width, WINDOW_WIDTH_PERMILLE).min(WINDOW_MAX_WIDTH);
                let height = permille(area.height, WINDOW_HEIGHT_PERMILLE);
                let popup = centered_rect(width, height, area);
                let close = close_rect(popup);
                // Inside the border: header, body, footer.
                if popup.width < 3 || popup.height < WINDOW_HEADER_ROWS + 4 {
                    return WatchLayout {
                        popup,
                        close,
                        ..WatchLayout::default()
                    };
                }
                let inner = Rect::new(popup.x + 1, popup.y + 1, popup.width - 2, popup.height - 2);
                WatchLayout {
                    popup,
                    header: Rect::new(inner.x, inner.y, inner.width, WINDOW_HEADER_ROWS),
                    body: Rect::new(
                        inner.x,
                        inner.y + WINDOW_HEADER_ROWS,
                        inner.width,
                        inner.height - WINDOW_HEADER_ROWS - 1,
                    ),
                    footer: Rect::new(inner.x, inner.bottom() - 1, inner.width, 1),
                    close,
                }
            }
            WatchSize::Full => {
                if area.width == 0 || area.height < 2 {
                    return WatchLayout {
                        popup: area,
                        ..WatchLayout::default()
                    };
                }
                WatchLayout {
                    popup: area,
                    header: Rect::default(),
                    body: Rect::new(area.x, area.y, area.width, area.height - 1),
                    footer: Rect::new(area.x, area.bottom() - 1, area.width, 1),
                    close: Rect::default(),
                }
            }
        }
    }

    /// The play the CLI should be running: this one, in the last drawn
    /// body, while mpv is up and there is a body to hold it. A stream plays
    /// with the session's `sound`; a video ignores it.
    pub(crate) fn wanted(&self, sound: StreamSound) -> Option<WantedPlay<'_>> {
        let body = self.drawn.get().body;
        if !self.status.is_live() {
            return None;
        }
        let (media, seat) = match (&self.source, body.is_empty()) {
            (WatchSource::NewsArticle(_) | WatchSource::ChatLink, true) => return None,
            (WatchSource::NewsArticle(_) | WatchSource::ChatLink, false) => (
                WantedMedia::Url {
                    url: &self.url,
                    start_s: self.start_s(),
                },
                Seat::At(body),
            ),
            (WatchSource::LiveStream(ticket), true) => {
                (WantedMedia::Stream { ticket, sound }, Seat::Hidden)
            }
            (WatchSource::LiveStream(ticket), false) => {
                (WantedMedia::Stream { ticket, sound }, Seat::At(body))
            }
        };
        Some(WantedPlay {
            play_id: self.play_id,
            media,
            seat,
        })
    }

    /// The control message for a key, while mpv is up. A live stream has
    /// nothing to pause or seek: only its mute goes out.
    pub(crate) fn control(&self, control: VideoControl) -> Option<PairControlMessage> {
        let applies = match (&self.source, control) {
            (WatchSource::NewsArticle(_) | WatchSource::ChatLink, _) => true,
            (WatchSource::LiveStream(_), VideoControl::ToggleMute) => true,
            (
                WatchSource::LiveStream(_),
                VideoControl::TogglePause
                | VideoControl::SeekBack
                | VideoControl::SeekForward
                | VideoControl::SeekBackFar
                | VideoControl::SeekForwardFar
                | VideoControl::Restart,
            ) => false,
        };
        match self.status.is_live() && applies {
            true => Some(PairControlMessage::VideoControl {
                play_id: self.play_id,
                control,
            }),
            false => None,
        }
    }

    /// One `video_state` from the CLI, already matched to this play.
    /// `Ended`, `Failed` and `Lost` settle the play for good: a report
    /// after any of them is late and changes nothing.
    pub(crate) fn apply(&mut self, report: &VideoReport, now: Instant) -> Option<WatchOutcome> {
        match self.status {
            WatchStatus::Ended | WatchStatus::Failed | WatchStatus::Lost => return None,
            WatchStatus::Starting | WatchStatus::Playing(_) | WatchStatus::Paused(_) => {}
        }
        self.last_state_at = now;
        match report {
            VideoReport::Starting => {
                self.status = WatchStatus::Starting;
                None
            }
            VideoReport::Playing {
                position_s,
                duration_s,
            } => {
                let position = WatchPosition {
                    position_s: *position_s,
                    duration_s: *duration_s,
                };
                self.status = WatchStatus::Playing(position);
                self.last_seen = Some(position);
                match self.played {
                    true => None,
                    false => {
                        self.played = true;
                        self.resume_note_until =
                            self.resume_from.map(|_| now + WATCH_RESUME_NOTE_FOR);
                        Some(WatchOutcome::Played)
                    }
                }
            }
            VideoReport::Paused {
                position_s,
                duration_s,
            } => {
                let position = WatchPosition {
                    position_s: *position_s,
                    duration_s: *duration_s,
                };
                self.status = WatchStatus::Paused(position);
                self.last_seen = Some(position);
                None
            }
            VideoReport::Ended => {
                self.status = WatchStatus::Ended;
                Some(WatchOutcome::Ended)
            }
            VideoReport::Failed { .. } => {
                self.status = WatchStatus::Failed;
                Some(WatchOutcome::Failed)
            }
            // Answers a stop the server sent; the modal that asked is
            // already gone or lost, and stays as it is.
            VideoReport::Stopped => None,
        }
    }

    /// A playing or paused play the CLI has gone quiet on for
    /// [`WATCH_LOST_AFTER`]. A starting one waits for mpv however long it
    /// takes; `Esc` is the way out of a start that never comes.
    pub(crate) fn expire(&mut self, now: Instant) -> Option<WatchOutcome> {
        let quiet = match self.status {
            WatchStatus::Playing(_) | WatchStatus::Paused(_) => true,
            WatchStatus::Starting
            | WatchStatus::Ended
            | WatchStatus::Failed
            | WatchStatus::Lost => false,
        };
        match quiet && now.saturating_duration_since(self.last_state_at) >= WATCH_LOST_AFTER {
            true => self.lose(),
            false => None,
        }
    }

    /// The stream this player shows is over (the registry no longer has
    /// it): the play ends here, without waiting for the CLI to notice.
    pub(crate) fn end(&mut self) -> Option<WatchOutcome> {
        match self.status.is_live() {
            true => {
                self.status = WatchStatus::Ended;
                Some(WatchOutcome::Ended)
            }
            false => None,
        }
    }

    /// A send that reached no paired CLI: the play is lost at once.
    pub(crate) fn lose(&mut self) -> Option<WatchOutcome> {
        match self.status.is_live() {
            true => {
                self.status = WatchStatus::Lost;
                Some(WatchOutcome::Lost)
            }
            false => None,
        }
    }

    /// A position worth saving now: the last one reported, while the play
    /// is playing or paused, once [`WATCH_SAVE_EVERY`] has passed since the
    /// last save and the play is past its first seconds. Called after every
    /// report; most answer `None`. A play that is over is the close's to
    /// decide (`memory`).
    pub(crate) fn checkpoint(&mut self, now: Instant) -> Option<WatchPosition> {
        match self.status {
            WatchStatus::Playing(_) | WatchStatus::Paused(_) => {}
            WatchStatus::Starting
            | WatchStatus::Ended
            | WatchStatus::Failed
            | WatchStatus::Lost => return None,
        }
        let position = self.last_seen?;
        if position.position_s < WATCH_SAVE_MIN_S {
            return None;
        }
        if now.saturating_duration_since(self.last_saved_at) < WATCH_SAVE_EVERY {
            return None;
        }
        self.last_saved_at = now;
        self.position_stored = true;
        Some(position)
    }

    /// What to remember for the next watch, as the player closes: the last
    /// position while partway through, a clear once the video was watched
    /// to its end (or taken back to the top with a position stored),
    /// nothing when no position ever came in or a play with nothing stored
    /// stopped at once.
    pub(crate) fn memory(&self) -> WatchMemory {
        match self.source {
            WatchSource::NewsArticle(_) | WatchSource::ChatLink => {}
            // Live: there is no position to come back to.
            WatchSource::LiveStream(_) => return WatchMemory::Nothing,
        }
        if self.status == WatchStatus::Ended {
            return WatchMemory::Clear;
        }
        let Some(position) = self.last_seen else {
            return WatchMemory::Nothing;
        };
        let near_the_end = match position.duration_s {
            Some(duration_s) => position.position_s + WATCH_SAVE_END_MARGIN_S >= duration_s,
            None => false,
        };
        if near_the_end {
            return WatchMemory::Clear;
        }
        if position.position_s < WATCH_SAVE_MIN_S {
            return match self.position_stored {
                true => WatchMemory::Clear,
                false => WatchMemory::Nothing,
            };
        }
        WatchMemory::Save(position)
    }

    /// The footer's right edge. A resumed play says so while it starts and
    /// for [`WATCH_RESUME_NOTE_FOR`] once it plays.
    pub(crate) fn status_text(&self, now: Instant) -> String {
        let resumed = match self.resume_note_until {
            Some(until) => until > now,
            None => false,
        };
        match &self.source {
            WatchSource::NewsArticle(_) | WatchSource::ChatLink => {}
            WatchSource::LiveStream(_) => {
                return match self.status {
                    WatchStatus::Starting => "connecting…".to_string(),
                    // The CLI's position counts frames, not time: not shown.
                    WatchStatus::Playing(_) | WatchStatus::Paused(_) => "● live".to_string(),
                    WatchStatus::Ended => "stream ended".to_string(),
                    WatchStatus::Failed => "couldn't play".to_string(),
                    WatchStatus::Lost => "lost the CLI".to_string(),
                };
            }
        }
        match self.status {
            WatchStatus::Starting => match self.resume_from {
                Some(position) => format!("resuming from {}…", clock(position.position_s)),
                None => "starting…".to_string(),
            },
            WatchStatus::Playing(position) => match resumed {
                true => format!("▶ {} · resumed", position_label(position)),
                false => format!("▶ {}", position_label(position)),
            },
            WatchStatus::Paused(position) => format!("⏸ {}", position_label(position)),
            WatchStatus::Ended => "ended".to_string(),
            WatchStatus::Failed => "couldn't play".to_string(),
            WatchStatus::Lost => "lost the CLI".to_string(),
        }
    }

    /// The body's one line when there is nothing to watch here any more.
    pub(crate) fn fallback_line(&self) -> Option<String> {
        match (&self.source, self.status) {
            (_, WatchStatus::Failed | WatchStatus::Lost) => {
                Some(format!("Watch on the web: {}", self.url))
            }
            (WatchSource::LiveStream(_), WatchStatus::Ended) => {
                Some("The stream ended.".to_string())
            }
            (WatchSource::NewsArticle(_) | WatchSource::ChatLink, WatchStatus::Ended)
            | (_, WatchStatus::Starting | WatchStatus::Playing(_) | WatchStatus::Paused(_)) => None,
        }
    }

    /// `key hint` pairs in the order they drop off when the width runs
    /// short: the last one goes first. `Esc` is drawn after them. `sound`
    /// is what a stream sounds like when the paired CLI can switch it (F5).
    pub(crate) fn footer_hints(
        &self,
        sound: Option<StreamSound>,
    ) -> Vec<(&'static str, &'static str)> {
        let size = (
            "f",
            match self.size {
                WatchSize::Small => "full",
                WatchSize::Full => "window",
            },
        );
        match self.source {
            WatchSource::NewsArticle(_) | WatchSource::ChatLink => vec![
                ("Space", "pause"),
                ("←/→", "seek 10s"),
                ("⇧←/→", "60s"),
                ("0", "restart"),
                ("m", "mute"),
                size,
            ],
            WatchSource::LiveStream(_) => match sound {
                Some(sound) => vec![
                    ("m", "mute"),
                    ("f", "back to chat"),
                    ("F5", sound_hint(sound)),
                ],
                None => vec![("m", "mute"), ("f", "back to chat")],
            },
        }
    }
}

/// The pair messages that bring the CLI from `live` (what it was last
/// told) to `wanted` (what the open player wants), updating `live` to
/// match. One comparison covers opening, `f`, a resize, closing, a page
/// change, and a play that ended: whatever made the player go away or
/// move, the CLI hears about it here.
pub(crate) fn sync(
    live: &mut Option<LivePlay>,
    wanted: Option<WantedPlay<'_>>,
) -> Vec<PairControlMessage> {
    let Some(wanted) = wanted else {
        return match live.take() {
            Some(current) => vec![PairControlMessage::VideoStop {
                play_id: current.play_id,
            }],
            None => Vec::new(),
        };
    };
    // The play the CLI already has, when it is the wanted one.
    let (stop, seated) = match *live {
        Some(current) if current.play_id == wanted.play_id => (None, Some(current.seat)),
        Some(current) => (
            Some(PairControlMessage::VideoStop {
                play_id: current.play_id,
            }),
            None,
        ),
        None => (None, None),
    };
    let message = match (seated, wanted.seat) {
        // A play starts where it can be drawn: a stream wanted before its
        // room is on screen waits for the pane.
        (None, Seat::Hidden) => {
            *live = None;
            return stop.into_iter().collect();
        }
        (None, Seat::At(rect)) => Some(play_message(wanted, rect)),
        (Some(Seat::Hidden), Seat::Hidden) => None,
        (Some(Seat::At(old)), Seat::At(rect)) if old == rect => None,
        // Out of hiding is a move like any other: the CLI draws again.
        (Some(Seat::At(_) | Seat::Hidden), Seat::At(rect)) => {
            Some(PairControlMessage::VideoPlace {
                play_id: wanted.play_id,
                left: rect.x,
                top: rect.y,
                cols: rect.width,
                rows: rect.height,
            })
        }
        (Some(Seat::At(_)), Seat::Hidden) => Some(PairControlMessage::VideoHide {
            play_id: wanted.play_id,
        }),
    };
    *live = Some(LivePlay {
        play_id: wanted.play_id,
        seat: wanted.seat,
    });
    stop.into_iter().chain(message).collect()
}

fn play_message(wanted: WantedPlay<'_>, rect: Rect) -> PairControlMessage {
    match wanted.media {
        WantedMedia::Url { url, start_s } => PairControlMessage::VideoPlay {
            play_id: wanted.play_id,
            url: url.to_string(),
            left: rect.x,
            top: rect.y,
            cols: rect.width,
            rows: rect.height,
            start_s,
        },
        WantedMedia::Stream { ticket, sound } => PairControlMessage::VideoPlayStream {
            play_id: wanted.play_id,
            livekit_url: ticket.livekit_url.clone(),
            token: ticket.token.clone(),
            voices: ticket.voices,
            sound,
            left: rect.x,
            top: rect.y,
            cols: rect.width,
            rows: rect.height,
        },
    }
}

/// What F5 does to a stream sounding like `sound`, for the hints.
pub(crate) fn sound_hint(sound: StreamSound) -> &'static str {
    match sound {
        StreamSound::Stream => "hear music",
        StreamSound::Music => "hear stream",
    }
}

/// `1:23 / 12:04`, or just the position for a live stream.
pub(crate) fn position_label(position: WatchPosition) -> String {
    match position.duration_s {
        Some(duration_s) => format!("{} / {}", clock(position.position_s), clock(duration_s)),
        None => clock(position.position_s),
    }
}

/// `m:ss`, or `h:mm:ss` from an hour on.
pub(crate) fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// One thing a setup needs before a video can play here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Requirement {
    /// The Tweaks "Terminal images" row is `Off`.
    ImagesOn,
    Cli,
    /// A `late` that is paired but does not own the tty: OpenSSH or an
    /// old mode.
    CliNative,
    /// A `late` from before `video`: it reports neither the capability nor
    /// what blocks it.
    CliUpdate,
    KittyTerminal,
    NoMultiplexer,
    Mpv,
    /// The `mpv_too_old` blocker: the mpv row says so.
    MpvTooOld,
    YtDlp,
}

impl Requirement {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::ImagesOn => "terminal images on",
            Self::Cli => "the late CLI",
            Self::CliNative => "late in native mode",
            Self::CliUpdate => "an up-to-date late CLI",
            Self::KittyTerminal => "a Kitty-graphics terminal",
            Self::NoMultiplexer => "no tmux or screen",
            Self::Mpv => "mpv 0.36 or newer",
            Self::MpvTooOld => "mpv is too old",
            Self::YtDlp => "yt-dlp",
        }
    }

    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::ImagesOn => "Ctrl+O, Tweaks, Terminal images",
            Self::Cli => "run late.sh through `late`, not plain ssh",
            Self::CliNative => "`late` must own the terminal, not hand it to ssh",
            Self::CliUpdate => "this `late` predates video; reinstall it",
            Self::KittyTerminal => "kitty, Ghostty, WezTerm, Konsole, Rio",
            Self::NoMultiplexer => "the video is drawn straight to the terminal",
            Self::Mpv | Self::MpvTooOld => "plays the video",
            Self::YtDlp => "fetches it for mpv",
        }
    }
}

/// What the server knows about one requirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Holds,
    Fails,
    /// No paired CLI said: nothing to go on.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SetupRow {
    pub requirement: Requirement,
    pub mark: Mark,
}

/// The one install line under the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstallHint {
    CliInstaller,
    /// The forwarded env says Windows Terminal.
    CliInstallerWindows,
    LinuxPackages,
    Brew,
    WindowsUnsupported,
}

impl InstallHint {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::CliInstaller => "curl -fsSL https://cli.late.sh/install.sh | bash",
            Self::CliInstallerWindows => "irm https://cli.late.sh/install.ps1 | iex",
            Self::LinuxPackages => {
                "Install mpv and yt-dlp with your package manager (apt, dnf, pacman, nix)"
            }
            Self::Brew => "brew install mpv yt-dlp",
            Self::WindowsUnsupported => "Windows is not supported yet",
        }
    }
}

/// Everything the server holds about why a watch might not play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetupInputs {
    /// The paired CLI's last `client_state`; `None` is plain SSH.
    pub cli: Option<ClientAudioState>,
    /// The protocol the server would draw images with, the Tweaks row
    /// applied except `Off`, which is `images_off`. A hint for the terminal
    /// row until a CLI reports; the CLI's own blockers decide after that.
    pub protocol: Option<TerminalImageProtocol>,
    /// The session's `TERM` is tmux or screen.
    pub multiplexer_term: bool,
    /// The forwarded env says Windows Terminal.
    pub windows_terminal: bool,
    /// The Tweaks "Terminal images" row is `Off`.
    pub images_off: bool,
}

#[derive(Debug)]
pub(crate) struct SetupBox {
    url: String,
    rows: Vec<SetupRow>,
    install: Option<InstallHint>,
    close: Cell<Rect>,
}

impl SetupBox {
    /// The box for `inputs`, every row decided here and nowhere else.
    pub(crate) fn decide(url: &str, inputs: &SetupInputs) -> Self {
        let blockers: &[VideoBlocker] = match &inputs.cli {
            Some(cli) => &cli.video_blockers,
            None => &[],
        };
        let blocked = |blocker: VideoBlocker| blockers.contains(&blocker);
        // A CLI that knows about video reports either the capability or
        // what blocks it; one that reports neither predates it.
        let reports = match &inputs.cli {
            Some(cli) => cli.supports(Capability::Video) || !cli.video_blockers.is_empty(),
            None => false,
        };

        let mut rows = Vec::new();
        if inputs.images_off {
            rows.push(row(Requirement::ImagesOn, Mark::Fails));
        }
        rows.push(match &inputs.cli {
            None => row(Requirement::Cli, Mark::Fails),
            Some(cli)
                if cli.ssh_mode != ClientSshMode::Native || blocked(VideoBlocker::NotNative) =>
            {
                row(Requirement::CliNative, Mark::Fails)
            }
            Some(_) if !reports => row(Requirement::CliUpdate, Mark::Fails),
            Some(_) => row(Requirement::Cli, Mark::Holds),
        });
        // The CLI sits in the terminal and is the authority on it; the
        // server's image detection serves images (WezTerm reads as iTerm2
        // there) and can only confirm a Kitty terminal, never rule one out.
        let kitty = match reports {
            true => holds(
                !blocked(VideoBlocker::NotKitty)
                    && !blocked(VideoBlocker::NoPixelSize)
                    && !blocked(VideoBlocker::Platform),
            ),
            false => match inputs.protocol {
                Some(TerminalImageProtocol::Kitty) => Mark::Holds,
                Some(TerminalImageProtocol::Iterm2 | TerminalImageProtocol::Sixel) | None => {
                    Mark::Unknown
                }
            },
        };
        rows.push(row(Requirement::KittyTerminal, kitty));
        let multiplexer = inputs.multiplexer_term || blocked(VideoBlocker::Multiplexer);
        rows.push(row(Requirement::NoMultiplexer, holds(!multiplexer)));
        rows.push(match reports {
            false => row(Requirement::Mpv, Mark::Unknown),
            true if blocked(VideoBlocker::NoMpv) => row(Requirement::Mpv, Mark::Fails),
            true if blocked(VideoBlocker::MpvTooOld) => row(Requirement::MpvTooOld, Mark::Fails),
            true => row(Requirement::Mpv, Mark::Holds),
        });
        rows.push(match reports {
            false => row(Requirement::YtDlp, Mark::Unknown),
            true => row(Requirement::YtDlp, holds(!blocked(VideoBlocker::NoYtDlp))),
        });

        let tools_missing = blocked(VideoBlocker::NoMpv)
            || blocked(VideoBlocker::MpvTooOld)
            || blocked(VideoBlocker::NoYtDlp);
        let install = match (&inputs.cli, reports) {
            (None, _) | (Some(_), false) => match inputs.windows_terminal {
                true => Some(InstallHint::CliInstallerWindows),
                false => Some(InstallHint::CliInstaller),
            },
            (Some(cli), true) => match (cli.platform, tools_missing) {
                (ClientPlatform::Windows, _) => Some(InstallHint::WindowsUnsupported),
                (
                    ClientPlatform::Linux
                    | ClientPlatform::Macos
                    | ClientPlatform::Android
                    | ClientPlatform::Unknown,
                    false,
                ) => None,
                (ClientPlatform::Macos, true) => Some(InstallHint::Brew),
                (
                    ClientPlatform::Linux | ClientPlatform::Android | ClientPlatform::Unknown,
                    true,
                ) => Some(InstallHint::LinuxPackages),
            },
        };

        Self {
            url: url.to_string(),
            rows,
            install,
            close: Cell::new(Rect::default()),
        }
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn rows(&self) -> &[SetupRow] {
        &self.rows
    }

    pub(crate) fn install(&self) -> Option<InstallHint> {
        self.install
    }

    pub(crate) fn close(&self) -> Rect {
        self.close.get()
    }

    pub(crate) fn set_close(&self, close: Rect) {
        self.close.set(close);
    }
}

fn row(requirement: Requirement, mark: Mark) -> SetupRow {
    SetupRow { requirement, mark }
}

fn holds(holds: bool) -> Mark {
    match holds {
        true => Mark::Holds,
        false => Mark::Fails,
    }
}

/// The `[x]` on a popup's top border, or nothing on one too small for it.
pub(crate) fn close_rect(popup: Rect) -> Rect {
    match popup.width >= 5 && popup.height > 0 {
        true => Rect::new(popup.right() - 4, popup.y, 3, 1),
        false => Rect::default(),
    }
}

/// `value * permille / 1000` without the `u16` overflow a wide terminal
/// would hit.
fn permille(value: u16, permille: u16) -> u16 {
    (u32::from(value) * u32::from(permille) / 1000) as u16
}

pub(crate) fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .split(area);
    let horizontal = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .split(vertical[0]);
    horizontal[0]
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;
