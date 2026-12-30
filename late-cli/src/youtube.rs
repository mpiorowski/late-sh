//! The YouTube source: the house's shared queue (the booth), played on this
//! machine. By default through the user's own `mpv` and the `yt-dlp` its
//! ytdl hook calls: one mpv per track, always heard, and seen when the TUI
//! seats its picture in the music tile (`queue_place`). Through the
//! `late-webview` helper instead when the machine has no mpv or yt-dlp, or
//! once mpv has failed here.
//!
//! The server owns which track plays (`load_video`, `queue_update`,
//! `source_changed`, the same broadcast the webview follows); this module
//! owns playing it. It runs a second mpv next to the video player's
//! (`video.rs`), because a live stream switched to the house music (F5)
//! keeps its picture while the queue is what is heard. Only one of the two
//! ever draws: the queue's picture gives way to any video or stream.
//!
//! This module does the work and returns [`QueueOutcome`]s; the pair loop in
//! `ws.rs` logs them.

use anyhow::Result;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs, io,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
use super::audio::{
    VizSample,
    loopback::{HelperAudioCapture, helper_stream_env},
};
use super::config::{YoutubePlayerChoice, open_state_log};
use super::video::{
    self, IPC_CONNECT_DEADLINE, IpcLink, IpcReply, MpvIpc, TtySize, VideoRect, VideoTools,
};
use super::ws::{PairAudioSource, WebviewPlaybackController};

/// Sound only, for a terminal that cannot draw the picture.
const QUEUE_AUDIO_FORMAT: &str = "bestaudio/best";
/// One small file with picture and sound together, so the picture can come
/// up in the middle of a track without a second stream. Also what a stale
/// yt-dlp still plays when YouTube refuses its split tracks.
const QUEUE_MUXED_FORMAT: &str = "best[height<=360]/bestvideo[height<=360]+bestaudio/best";
/// A live item, the fallback, or a play that broke mid-track starts again
/// after this long.
const RESTART_PAUSE: Duration = Duration::from_secs(5);
/// This many restarts of one item inside [`RESTART_WINDOW`] and the item is
/// given up on.
const RESTART_LIMIT: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);
/// No play starts this soon after a mute or volume control. The server's
/// connect-time alignment sends a volume and then a mute toggle, and the
/// instant between them reads as unmuted.
const AUDIO_CONTROL_SETTLE: Duration = Duration::from_millis(300);
/// A track that starts playing this far behind where the queue is by then
/// is moved up to it. mpv takes seconds to start (yt-dlp, then the wait its
/// hook holds a fresh YouTube URL for), and without the move every track
/// would lose that much of its end to the next one.
const CATCH_UP_SLACK_S: f64 = 3.0;
/// An mpv that has reported no position this long after it was started is
/// not going to: yt-dlp or the network hangs. Well past the slowest start
/// seen (eight seconds).
const START_DEADLINE: Duration = Duration::from_secs(45);
/// A join that would land this close to the track's end, or past it, starts
/// from the top instead: the wall clocks disagree, or the track is all but
/// over and the server is about to move on.
const JOIN_END_MARGIN_MS: i64 = 5_000;

/// Which player the YouTube queue plays through, as the server is told
/// (`youtube_player`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum YoutubePlayer {
    Mpv,
    Webview(WebviewReason),
}

/// Why the webview helper plays the queue and not mpv.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WebviewReason {
    /// No usable mpv or yt-dlp on this machine.
    NoTools,
    /// mpv was tried here and given up on (`Latch`).
    AfterFailure,
    /// The user asked for it (`youtube-player = "webview"`).
    Forced,
}

impl YoutubePlayer {
    pub(super) fn wire_name(self) -> &'static str {
        match self {
            Self::Mpv => "mpv",
            Self::Webview(WebviewReason::NoTools) => "webview_no_tools",
            Self::Webview(WebviewReason::AfterFailure) => "webview_after_failure",
            Self::Webview(WebviewReason::Forced) => "webview_forced",
        }
    }
}

/// The yt-dlp format a track is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rung {
    Audio,
    Muxed,
}

impl Rung {
    fn format(self) -> &'static str {
        match self {
            Self::Audio => QUEUE_AUDIO_FORMAT,
            Self::Muxed => QUEUE_MUXED_FORMAT,
        }
    }
}

/// What this process has learned about playing the queue through mpv. Made
/// once per process and shared by every pairing, so a drain handoff (which
/// builds a new pairing) does not try a broken mpv all over again.
#[derive(Debug, Default)]
pub(super) struct Latch {
    /// mpv was given up on: the webview plays for the rest of the process.
    demoted: bool,
    /// The muxed format played here after the audio one failed.
    muxed: bool,
    /// mpv reported a position at least once.
    ever_played: bool,
    /// Different tracks given up on since one last played.
    failed_in_a_row: u8,
    /// The last track given up on. A pairing that starts over (a drain
    /// handoff) meets the same bad track again, and it is still one track.
    last_failed: Option<ItemKey>,
}

pub(super) type SharedLatch = Arc<Mutex<Latch>>;

/// What a failed track costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TrackFate {
    /// One bad track among good ones: silence until the next.
    Skipped,
    /// mpv is given up on for this process.
    Demoted,
}

impl Latch {
    /// The format a track's first start asks for: the muxed one on a
    /// terminal that can draw, or once it is what plays here.
    fn first_rung(&self, can_draw: bool) -> Rung {
        match can_draw || self.muxed {
            true => Rung::Muxed,
            false => Rung::Audio,
        }
    }

    /// mpv reported a position on `rung`.
    fn played(&mut self, rung: Rung) {
        self.ever_played = true;
        self.failed_in_a_row = 0;
        self.last_failed = None;
        match rung {
            Rung::Muxed => self.muxed = true,
            Rung::Audio => {}
        }
    }

    /// `key` was given up on. A setup that has never played is broken, and
    /// falls back at once rather than sit silent through a long track; one
    /// that has played skips a single bad track and falls back on the
    /// second different one in a row.
    fn track_failed(&mut self, key: &ItemKey) -> TrackFate {
        if self.last_failed.as_ref() != Some(key) {
            self.failed_in_a_row = self.failed_in_a_row.saturating_add(1);
            self.last_failed = Some(key.clone());
        }
        match !self.ever_played || self.failed_in_a_row >= 2 {
            true => {
                self.demoted = true;
                TrackFate::Demoted
            }
            false => TrackFate::Skipped,
        }
    }

    /// mpv could not be started at all.
    fn spawn_failed(&mut self) {
        self.demoted = true;
    }
}

/// The player for the queue: the user's choice, then what the machine has,
/// then what this process learned.
pub(super) fn choose_player(
    choice: YoutubePlayerChoice,
    tools_found: bool,
    latch: &Latch,
) -> YoutubePlayer {
    match (choice, tools_found, latch.demoted) {
        (YoutubePlayerChoice::Webview, _, _) => YoutubePlayer::Webview(WebviewReason::Forced),
        (YoutubePlayerChoice::Mpv, _, _) => YoutubePlayer::Mpv,
        (YoutubePlayerChoice::Auto, false, _) => YoutubePlayer::Webview(WebviewReason::NoTools),
        (YoutubePlayerChoice::Auto, true, true) => {
            YoutubePlayer::Webview(WebviewReason::AfterFailure)
        }
        (YoutubePlayerChoice::Auto, true, false) => YoutubePlayer::Mpv,
    }
}

/// One thing the queue plays. The id alone is not enough: the fallback
/// source keeps its id when staff point it at another video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ItemKey {
    pub(super) item_id: String,
    pub(super) video_id: String,
}

/// The queue's current item as `queue_update` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub(super) key: ItemKey,
    /// The server's wall clock when the item started.
    pub(super) started_at_ms: Option<i64>,
    pub(super) duration_ms: Option<i64>,
    pub(super) is_stream: bool,
}

/// The server's audio mode (`source_changed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum QueueMode {
    /// Nothing plays on YouTube: no queue item and no fallback.
    Icecast,
    Youtube,
}

/// How far into an item a play starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timing {
    /// The item was already current when this socket came up: the server's
    /// start time against this machine's wall clock.
    Joined,
    /// This process watched the item become current: timed from then, by
    /// the local monotonic clock, so a skewed wall clock costs nothing.
    Watched { since: Instant },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Loaded {
    key: ItemKey,
    is_stream: bool,
    timing: Timing,
    /// A `queue_update` named it as the queue's current item. The fallback
    /// source never is: it is loaded with no queue item behind it.
    queued: bool,
}

/// What the follower wants played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Track {
    pub(super) key: ItemKey,
    pub(super) start_s: u64,
}

/// Follows the server's queue broadcast on the CLI's own pair socket,
/// whatever the user's source is, so a switch to YouTube starts at once.
/// Pure: it is told what arrived and when, and says what should play.
#[derive(Debug, Default)]
pub(super) struct QueueFollower {
    mode: Option<QueueMode>,
    loaded: Option<Loaded>,
    current: Option<Snapshot>,
    /// What was current in the first `queue_update` since the socket came
    /// up; unset until one arrives.
    joined: Option<Option<ItemKey>>,
    /// A `load_video` arrived on this socket: what is loaded is what the
    /// server plays now, not what it played before an outage.
    confirmed: bool,
}

impl QueueFollower {
    /// A pair socket came up: the next `queue_update` says what was already
    /// playing, and nothing is wanted until the catch-up burst's
    /// `load_video` says what plays now. What is loaded stays, so a burst
    /// for the same item keeps its timing.
    pub(super) fn socket_up(&mut self) {
        self.joined = None;
        self.confirmed = false;
    }

    pub(super) fn source_changed(&mut self, mode: QueueMode) {
        self.mode = Some(mode);
    }

    pub(super) fn queue_update(&mut self, current: Option<Snapshot>) {
        if self.joined.is_none() {
            self.joined = Some(current.as_ref().map(|snapshot| snapshot.key.clone()));
        }
        if let (Some(loaded), Some(snapshot)) = (self.loaded.as_mut(), current.as_ref())
            && loaded.key == snapshot.key
        {
            loaded.queued = true;
        }
        self.current = current;
    }

    /// `load_video`: the track change, and the same again every ten seconds
    /// as the server's heartbeat. A repeat for the loaded item is nothing.
    pub(super) fn load_video(&mut self, key: ItemKey, is_stream: bool, now: Instant) {
        self.confirmed = true;
        if self.loaded.as_ref().is_some_and(|loaded| loaded.key == key) {
            return;
        }
        let timing = match &self.joined {
            Some(joined) if joined.as_ref() != Some(&key) => Timing::Watched { since: now },
            Some(_) | None => Timing::Joined,
        };
        let queued = self
            .current
            .as_ref()
            .is_some_and(|snapshot| snapshot.key == key);
        self.loaded = Some(Loaded {
            key,
            is_stream,
            timing,
            queued,
        });
    }

    /// The loaded item's place in the queue: `None` for the fallback
    /// source, which is loaded with no queue item behind it, and for a
    /// queue item the queue has moved on from.
    fn snapshot_of(&self, key: &ItemKey) -> Option<&Snapshot> {
        self.current
            .as_ref()
            .filter(|snapshot| snapshot.key == *key)
    }

    /// What should be playing now, and from where.
    pub(super) fn wanted(&self, now: Instant, now_ms: i64) -> Option<Track> {
        match self.mode {
            Some(QueueMode::Icecast) => return None,
            Some(QueueMode::Youtube) | None => {}
        }
        if !self.confirmed {
            return None;
        }
        let loaded = self.loaded.as_ref()?;
        let snapshot = self.snapshot_of(&loaded.key);
        // A queue item the queue no longer names is over, whatever mpv
        // still has of it: the last track skipped with nothing behind it
        // gets an empty queue and no load.
        if loaded.queued && snapshot.is_none() {
            return None;
        }
        let start_s = match (loaded.is_stream, snapshot) {
            (true, _) | (false, None) => 0,
            (false, Some(snapshot)) if snapshot.is_stream => 0,
            (false, Some(snapshot)) => match loaded.timing {
                Timing::Watched { since } => {
                    watched_start_s(now.saturating_duration_since(since), snapshot.duration_ms)
                }
                Timing::Joined => {
                    joined_start_s(now_ms, snapshot.started_at_ms, snapshot.duration_ms)
                }
            },
        };
        Some(Track {
            key: loaded.key.clone(),
            start_s,
        })
    }

    /// Whether `key` starts again after mpv reaches its end: it is still
    /// what is loaded, and it is live or the fallback source (loaded while
    /// the queue is empty, and never a queue item). Nothing on the server
    /// ends those (no timer, no heartbeat behind the fallback), so an mpv
    /// that stopped is the only reason they went quiet.
    pub(super) fn restarts(&self, key: &ItemKey) -> bool {
        let Some(loaded) = self.loaded.as_ref().filter(|loaded| loaded.key == *key) else {
            return false;
        };
        match &self.current {
            None => !loaded.queued,
            Some(snapshot) if snapshot.key == *key => loaded.is_stream || snapshot.is_stream,
            Some(_) => false,
        }
    }
}

/// Where a track this process watched start is by now.
fn watched_start_s(elapsed: Duration, duration_ms: Option<i64>) -> u64 {
    let elapsed_s = elapsed.as_secs();
    match duration_ms.filter(|duration| *duration > 0) {
        Some(duration) => elapsed_s.min((duration as u64 / 1_000).saturating_sub(1)),
        None => elapsed_s,
    }
}

/// Where a track that was already playing is by now, by the wall clocks.
fn joined_start_s(now_ms: i64, started_at_ms: Option<i64>, duration_ms: Option<i64>) -> u64 {
    let Some(started_at_ms) = started_at_ms else {
        return 0;
    };
    let elapsed_ms = now_ms.saturating_sub(started_at_ms);
    if elapsed_ms <= 0 {
        return 0;
    }
    match duration_ms.filter(|duration| *duration > 0) {
        Some(duration) if elapsed_ms >= duration - JOIN_END_MARGIN_MS => 0,
        Some(_) | None => (elapsed_ms / 1_000) as u64,
    }
}

/// What the session is doing, as far as the queue's play cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct House {
    /// YouTube is the user's source.
    pub(super) on_youtube: bool,
    /// The house mute.
    pub(super) muted: bool,
    /// A video plays, or a stream plays its own sound (`silence_for_video`).
    pub(super) silenced: bool,
    /// The video player holds a play, so the terminal's picture is its.
    pub(super) video_up: bool,
    /// Where the TUI seated the queue's picture (`queue_place`).
    pub(super) seat: Option<VideoRect>,
}

/// Whether the queue plays, and with what picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Run {
    /// Nothing runs: another source, muted (nothing is downloaded for a
    /// muted session), or silenced under a video.
    Silent,
    Playing {
        picture: Option<VideoRect>,
    },
}

pub(super) fn run(house: &House) -> Run {
    if !house.on_youtube || house.muted || house.silenced {
        return Run::Silent;
    }
    Run::Playing {
        picture: match house.video_up {
            true => None,
            false => house.seat,
        },
    }
}

/// How an mpv went away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Exit {
    /// Status zero: mpv reached the end of its input.
    Clean,
    /// Any other status, a socket that never came up, or one that broke.
    Broken,
}

/// What follows an mpv going away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterExit {
    /// The track is over; the server's next `load_video` brings the next.
    Done,
    /// The same item again after [`RESTART_PAUSE`].
    RestartLater,
    /// The start failed on the audio format: once more with the muxed one.
    RetryMuxed,
    /// The item is given up on.
    TrackFailed,
}

/// `played`: mpv reported a position. `restarts`: the item is live or the
/// fallback (`QueueFollower::restarts`). `recent_restarts`: restarts of
/// this item inside [`RESTART_WINDOW`].
pub(super) fn after_exit(
    exit: Exit,
    played: bool,
    restarts: bool,
    rung: Rung,
    recent_restarts: usize,
) -> AfterExit {
    match (exit, played, restarts) {
        (Exit::Clean, _, false) => AfterExit::Done,
        (Exit::Clean, _, true) | (Exit::Broken, true, _) => {
            match recent_restarts + 1 >= RESTART_LIMIT {
                true => AfterExit::TrackFailed,
                false => AfterExit::RestartLater,
            }
        }
        (Exit::Broken, false, _) => match rung {
            Rung::Audio => AfterExit::RetryMuxed,
            Rung::Muxed => AfterExit::TrackFailed,
        },
    }
}

/// Where to move a track that just reported its first position, when it
/// is behind where the queue wants it by more than the slack.
pub(super) fn catch_up_target(position_s: f64, wanted_s: u64) -> Option<u64> {
    match wanted_s as f64 - position_s > CATCH_UP_SLACK_S {
        true => Some(wanted_s),
        false => None,
    }
}

/// The URL mpv is handed for `video_id`, or nothing for a string that is
/// not a video id. The server is trusted, but this is the one string of the
/// queue's that ends up on a command line.
pub(super) fn watch_url(video_id: &str) -> Option<String> {
    let well_formed = video_id.len() == 11
        && video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    match well_formed {
        true => Some(format!("https://www.youtube.com/watch?v={video_id}")),
        false => None,
    }
}

/// mpv's `--volume` for the house volume. The native output squares the
/// percentage and mpv cubes its own, so the same number would play the
/// queue far quieter than the radio.
pub(super) fn mpv_volume(volume_percent: u8) -> u8 {
    let linear = f64::from(volume_percent.min(100)) / 100.0;
    (linear.powf(2.0 / 3.0) * 100.0).round() as u8
}

/// Everything on the queue's mpv command line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct QueueLaunch<'a> {
    pub(super) url: &'a str,
    pub(super) rung: Rung,
    pub(super) start_s: u64,
    pub(super) volume_percent: u8,
    pub(super) use_shm: bool,
    pub(super) ytdlp_override: Option<&'a Path>,
    pub(super) ipc_path: &'a Path,
    pub(super) log_path: &'a Path,
}

/// The queue's whole mpv command line. It starts heard and not seen
/// (`--vo=null --vid=no`), with no geometry: a terminal without a pixel
/// size still plays the sound, and the picture's rectangle arrives over the
/// socket when the TUI seats it (`show_commands`). The kitty options that
/// cannot change later are set here, for the reasons `video::mpv_args`
/// gives.
pub(super) fn queue_mpv_args(launch: &QueueLaunch<'_>) -> Vec<OsString> {
    let shm = match launch.use_shm {
        true => "yes",
        false => "no",
    };
    let mut args: Vec<OsString> = vec![
        "--no-config".into(),
        "--really-quiet".into(),
        "--terminal=no".into(),
        video::path_arg("--log-file=", launch.log_path),
        "--vo=null".into(),
        "--vid=no".into(),
        format!("--vo-kitty-use-shm={shm}").into(),
        "--vo-kitty-alt-screen=no".into(),
        "--vo-kitty-config-clear=no".into(),
        "--ytdl=yes".into(),
        format!("--ytdl-format={}", launch.rung.format()).into(),
    ];
    if launch.start_s > 0 {
        args.push(format!("--start={}", launch.start_s).into());
    }
    if let Some(ytdlp) = launch.ytdlp_override {
        args.push(video::path_arg("--script-opts=ytdl_hook-ytdl_path=", ytdlp));
    }
    args.extend([
        format!("--volume={}", mpv_volume(launch.volume_percent)).into(),
        "--keep-open=no".into(),
        video::path_arg("--input-ipc-server=", launch.ipc_path),
        "--".into(),
        launch.url.into(),
    ]);
    args
}

/// The socket commands that bring the picture up in `rect`, or move it
/// there: the video track on, then the geometry and the output swap
/// (`video::place_commands`).
pub(super) fn show_commands(rect: VideoRect, tty: TtySize) -> Vec<Value> {
    let mut commands = vec![json!({ "command": ["set_property", "vid", "auto"] })];
    commands.extend(video::place_commands(rect, tty));
    commands
}

/// The socket commands that take the picture down and leave the sound: the
/// output goes first, so mpv's teardown delete reaches the relay, then the
/// video track, so nothing is decoded for nobody.
pub(super) fn hide_commands() -> Vec<Value> {
    vec![
        json!({ "command": ["set_property", "vo", "null"] }),
        json!({ "command": ["set_property", "vid", "no"] }),
    ]
}

/// What the queue's play did, for the pair loop's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum QueueOutcome {
    Started {
        video_id: String,
        start_s: u64,
        rung: Rung,
    },
    /// mpv reported its first position; `caught_up_to_s` when the start
    /// took long enough that the track was moved up to the queue.
    Playing {
        video_id: String,
        caught_up_to_s: Option<u64>,
    },
    Ended {
        video_id: String,
    },
    /// A live item or the fallback stopped, or a play broke mid-track: it
    /// starts again after [`RESTART_PAUSE`].
    Restarting {
        video_id: String,
        cause: String,
    },
    /// The start failed on the audio format; the muxed one is next.
    Retrying {
        video_id: String,
        cause: String,
    },
    TrackFailed {
        video_id: String,
        cause: String,
    },
    /// mpv is given up on for this process: the webview plays from here.
    Demoted,
    /// The server named something that is not a video id.
    Refused {
        video_id: String,
    },
    /// The picture did not go where it was sent. It is not asked for again
    /// on this item; the sound plays on, from a fresh mpv when nobody
    /// could say what the old one was drawing.
    PictureFailed {
        cause: String,
    },
}

/// What this pairing learned about the item it is on. Forgotten when
/// another item is wanted, so the fallback source, which comes back under
/// the same key after every queue, starts fresh each time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ItemNotes {
    key: ItemKey,
    /// It ended or was given up on: not started again.
    pub(super) over: bool,
    /// Its next start uses the muxed format.
    pub(super) retry_muxed: bool,
    /// Its picture failed: its mpv is not asked to draw.
    pub(super) no_picture: bool,
    /// When each restart was.
    restarted: Vec<Instant>,
    /// When the next start may go.
    not_before: Option<Instant>,
}

impl ItemNotes {
    fn new(key: ItemKey) -> Self {
        Self {
            key,
            over: false,
            retry_muxed: false,
            no_picture: false,
            restarted: Vec::new(),
            not_before: None,
        }
    }

    /// Restarts inside [`RESTART_WINDOW`].
    pub(super) fn recent_restarts(&self, now: Instant) -> usize {
        self.restarted
            .iter()
            .filter(|at| now.saturating_duration_since(**at) < RESTART_WINDOW)
            .count()
    }

    pub(super) fn note_restart(&mut self, now: Instant) {
        self.restarted
            .retain(|at| now.saturating_duration_since(*at) < RESTART_WINDOW);
        self.restarted.push(now);
        self.not_before = Some(now + RESTART_PAUSE);
    }

    /// Whether a start may go now: the item is not over, and not waiting
    /// out a restart.
    pub(super) fn may_start(&self, now: Instant) -> bool {
        !self.over && self.not_before.is_none_or(|not_before| now >= not_before)
    }
}

/// The notes on `key`: the ones held when they are on it, fresh ones when
/// they were on another item.
pub(super) fn notes_on<'a>(notes: &'a mut Option<ItemNotes>, key: &ItemKey) -> &'a mut ItemNotes {
    if notes.as_ref().is_some_and(|held| held.key != *key) {
        *notes = None;
    }
    notes.get_or_insert_with(|| ItemNotes::new(key.clone()))
}

/// Where an mpv's picture is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Picture {
    Down,
    Up(VideoRect),
    /// A move is on the wire: a frame may sit in either rectangle.
    Moving {
        from: Option<VideoRect>,
        to: VideoRect,
    },
    /// It failed here: this mpv is not asked to draw again.
    Refused,
}

impl Picture {
    /// Every rectangle a frame of it may be sitting in.
    pub(super) fn left_in(self) -> [Option<VideoRect>; 2] {
        match self {
            Self::Down | Self::Refused => [None, None],
            Self::Up(at) => [Some(at), None],
            Self::Moving { from, to } => [from, Some(to)],
        }
    }
}

/// A picture that did not go where it was sent.
enum PictureFailure {
    /// mpv would not draw it and it is down: the sound plays on.
    Refused(String),
    /// Nobody can say what mpv draws now: it has to go.
    Unknown(String),
}

/// How mpv took a batch of commands.
enum Sent {
    Accepted,
    /// mpv answered one of them with an error; the rest were not sent.
    Refused,
}

/// Remove the frames left in `rects`. The write's error goes nowhere: a
/// tty that cannot be written has no frame anybody sees.
fn settle_all(rects: [Option<VideoRect>; 2]) {
    for rect in rects.into_iter().flatten() {
        let _ = video::settle_terminal(rect);
    }
}

/// One mpv on one track.
struct QueueMpv {
    key: ItemKey,
    rung: Rung,
    child: Child,
    /// Ends when mpv's stdout closes; joined after the kill so the settle
    /// delete follows the last frame.
    relay: Option<JoinHandle<()>>,
    ipc: IpcLink,
    picture: Picture,
    started: Instant,
    /// mpv reported a position at least once.
    played: bool,
    /// The house volume mpv was last told.
    volume_percent: u8,
}

/// What a poll of the running mpv found.
enum MpvEvent {
    /// The first position: the track plays.
    Playing {
        position_s: f64,
    },
    Gone {
        exit: Exit,
        cause: String,
    },
}

impl QueueMpv {
    /// Notice an exit, finish connecting the socket, and ask for the
    /// position: the first one says the track plays, and every later ask
    /// is how a socket that broke under a playing track is found.
    async fn poll(&mut self, tools: &VideoTools, now: Instant) -> Option<MpvEvent> {
        match self.child.try_wait() {
            Ok(Some(status)) => {
                return Some(match status.code() {
                    Some(0) => MpvEvent::Gone {
                        exit: Exit::Clean,
                        cause: "mpv reached the end".to_string(),
                    },
                    code => MpvEvent::Gone {
                        exit: Exit::Broken,
                        cause: exit_cause(code, &tools.log_path),
                    },
                });
            }
            Ok(None) => {}
            Err(error) => {
                return Some(MpvEvent::Gone {
                    exit: Exit::Broken,
                    cause: format!("failed to inspect mpv: {error}"),
                });
            }
        }
        if let IpcLink::Waiting { since } = self.ipc {
            match MpvIpc::connect(&tools.ipc_path).await {
                Ok(ipc) => self.ipc = IpcLink::Connected(ipc),
                Err(_) if since.elapsed() < IPC_CONNECT_DEADLINE => return None,
                Err(_) => {
                    return Some(MpvEvent::Gone {
                        exit: Exit::Broken,
                        cause: "mpv never opened its ipc socket".to_string(),
                    });
                }
            }
        }
        let IpcLink::Connected(ipc) = &mut self.ipc else {
            unreachable!("the ipc link was connected just above");
        };
        match ipc.property("time-pos").await {
            Ok(position) => match (self.played, position.as_ref().and_then(Value::as_f64)) {
                (false, Some(position_s)) => {
                    self.played = true;
                    Some(MpvEvent::Playing { position_s })
                }
                (false, None) if now.saturating_duration_since(self.started) >= START_DEADLINE => {
                    Some(MpvEvent::Gone {
                        exit: Exit::Broken,
                        cause: "mpv never started playing".to_string(),
                    })
                }
                (false, None) | (true, _) => None,
            },
            Err(error) => Some(MpvEvent::Gone {
                exit: Exit::Broken,
                cause: format!("mpv ipc failed: {error}"),
            }),
        }
    }

    /// Send `commands` over the socket, stopping at the first mpv refuses.
    /// The error is a broken socket.
    async fn send(&mut self, commands: Vec<Value>) -> io::Result<Sent> {
        let IpcLink::Connected(ipc) = &mut self.ipc else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "mpv ipc socket is not up",
            ));
        };
        for command in commands {
            match ipc.request(command).await? {
                IpcReply::Success(_) => {}
                IpcReply::Error => return Ok(Sent::Refused),
            }
        }
        Ok(Sent::Accepted)
    }

    /// Bring the picture up in `rect`, from `from` when it is up already.
    /// The move is recorded before it is sent, so an mpv killed in the
    /// middle of it has both rectangles settled.
    async fn show(
        &mut self,
        from: Option<VideoRect>,
        rect: VideoRect,
        tty: Option<TtySize>,
    ) -> std::result::Result<(), PictureFailure> {
        let Some(tty) = tty else {
            return self
                .take_down("the terminal reports no pixel size".to_string())
                .await;
        };
        self.picture = Picture::Moving { from, to: rect };
        // The old frame goes first: its delete targets its origin cell,
        // which the new frame may cover.
        if let Some(old) = from
            && let Err(error) = video::settle_terminal(old)
        {
            return Err(PictureFailure::Unknown(format!(
                "settling the old frame: {error}"
            )));
        }
        match self.send(show_commands(rect, tty)).await {
            Ok(Sent::Accepted) => {
                self.picture = Picture::Up(rect);
                Ok(())
            }
            Ok(Sent::Refused) => self.take_down("mpv refused the picture".to_string()).await,
            Err(error) => Err(PictureFailure::Unknown(format!(
                "showing the picture: {error}"
            ))),
        }
    }

    /// Take down a picture mpv would not draw where it was sent, and stop
    /// asking this mpv for one.
    async fn take_down(&mut self, cause: String) -> std::result::Result<(), PictureFailure> {
        match self.send(hide_commands()).await {
            Ok(Sent::Accepted) => {
                settle_all(std::mem::replace(&mut self.picture, Picture::Refused).left_in());
                Err(PictureFailure::Refused(cause))
            }
            Ok(Sent::Refused) => Err(PictureFailure::Unknown(format!(
                "{cause}, and mpv refused to hide it"
            ))),
            Err(error) => Err(PictureFailure::Unknown(format!(
                "{cause}, and hiding it failed: {error}"
            ))),
        }
    }

    async fn hide(&mut self) -> std::result::Result<(), PictureFailure> {
        match self.send(hide_commands()).await {
            Ok(Sent::Accepted) => {
                settle_all(std::mem::replace(&mut self.picture, Picture::Down).left_in());
                Ok(())
            }
            Ok(Sent::Refused) => Err(PictureFailure::Unknown(
                "mpv refused to hide the picture".to_string(),
            )),
            Err(error) => Err(PictureFailure::Unknown(format!(
                "hiding the picture: {error}"
            ))),
        }
    }

    fn connected(&self) -> bool {
        match self.ipc {
            IpcLink::Connected(_) => true,
            IpcLink::Waiting { .. } => false,
        }
    }

    /// Kill mpv and wait for its last bytes to reach the tty. Returns the
    /// rectangles its last frame may still be sitting in.
    fn kill(mut self, ipc_path: &Path) -> [Option<VideoRect>; 2] {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(relay) = self.relay.take() {
            let _ = relay.join();
        }
        let _ = fs::remove_file(ipc_path);
        self.picture.left_in()
    }
}

/// Why mpv exited, from the last error line of its log: with
/// `--terminal=no` that file is the only place it says.
fn exit_cause(code: Option<i32>, log_path: &Path) -> String {
    let reason = fs::read_to_string(log_path)
        .ok()
        .and_then(|log| video::mpv_log_reason(&log));
    match (code, reason) {
        (Some(code), Some(reason)) => format!("mpv exited with status {code}: {reason}"),
        (Some(code), None) => format!("mpv exited with status {code}"),
        (None, Some(reason)) => format!("mpv was killed by a signal: {reason}"),
        (None, None) => "mpv was killed by a signal".to_string(),
    }
}

/// The house mute and volume, read from the audio runtime's atoms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct HouseAudio {
    pub(super) muted: bool,
    pub(super) volume_percent: u8,
}

/// The YouTube source's playback for one pairing: the follower, the queue's
/// mpv, and the webview helper behind it. Owned by the pair loop, so it
/// outlives a reconnect; dropping it kills mpv, so none outlives `late`.
pub(super) struct YoutubePlayback {
    choice: YoutubePlayerChoice,
    /// mpv and yt-dlp are on this machine (`video::can_play_queue`).
    tools_found: bool,
    /// This terminal can draw the picture (the `video` capability).
    can_draw: bool,
    tools: VideoTools,
    latch: SharedLatch,
    webview: WebviewPlaybackController,
    follower: QueueFollower,
    on_youtube: bool,
    silenced: bool,
    seat: Option<VideoRect>,
    mpv: Option<QueueMpv>,
    notes: Option<ItemNotes>,
    last_audio_control: Option<Instant>,
    /// The player the server was last told on this socket.
    reported: Option<YoutubePlayer>,
    #[cfg(target_os = "linux")]
    analyzer_tx: tokio::sync::broadcast::Sender<VizSample>,
    /// The capture feeding mpv's sound to the equalizer, while the queue
    /// may be heard. Not one per track: a dropped capture's worker lingers
    /// for a second.
    #[cfg(target_os = "linux")]
    capture: Option<HelperAudioCapture>,
}

/// What a pairing's playback is built from.
pub(super) struct YoutubeSetup {
    pub(super) choice: YoutubePlayerChoice,
    pub(super) tools_found: bool,
    pub(super) can_draw: bool,
    /// The queue's own tools (`VideoTools::for_queue`).
    pub(super) tools: VideoTools,
    pub(super) latch: SharedLatch,
    pub(super) webview: WebviewPlaybackController,
    #[cfg(target_os = "linux")]
    pub(super) analyzer_tx: tokio::sync::broadcast::Sender<VizSample>,
}

impl YoutubePlayback {
    pub(super) fn new(setup: YoutubeSetup) -> Self {
        Self {
            choice: setup.choice,
            tools_found: setup.tools_found,
            can_draw: setup.can_draw,
            tools: setup.tools,
            latch: setup.latch,
            webview: setup.webview,
            follower: QueueFollower::default(),
            on_youtube: false,
            silenced: false,
            seat: None,
            mpv: None,
            notes: None,
            last_audio_control: None,
            reported: None,
            #[cfg(target_os = "linux")]
            analyzer_tx: setup.analyzer_tx,
            #[cfg(target_os = "linux")]
            capture: None,
        }
    }

    /// The player the queue goes through right now.
    pub(super) fn player(&self) -> YoutubePlayer {
        choose_player(self.choice, self.tools_found, &self.lock_latch())
    }

    fn lock_latch(&self) -> std::sync::MutexGuard<'_, Latch> {
        // The latch is plain data: a holder that panicked left it readable.
        self.latch
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The player to tell the server about, when it is not the one this
    /// socket was last told.
    pub(super) fn player_to_report(&mut self) -> Option<YoutubePlayer> {
        let player = self.player();
        match self.reported == Some(player) {
            true => None,
            false => {
                self.reported = Some(player);
                Some(player)
            }
        }
    }

    /// A pair socket came up: the server knows nothing of this client yet.
    pub(super) fn socket_up(&mut self) {
        self.follower.socket_up();
        self.reported = None;
    }

    /// The pair socket went away: the queue's mpv goes with it, as a
    /// video's does, and the seat with it. The reconnect's catch-up burst
    /// brings the track back where the queue is by then. The helper keeps
    /// its own socket and plays on.
    pub(super) fn socket_down(&mut self) {
        self.seat = None;
        self.stop_mpv();
    }

    pub(super) fn load_video(&mut self, key: ItemKey, is_stream: bool, now: Instant) {
        self.follower.load_video(key, is_stream, now);
    }

    pub(super) fn queue_update(&mut self, current: Option<Snapshot>) {
        self.follower.queue_update(current);
    }

    pub(super) fn source_changed(&mut self, mode: QueueMode) {
        self.follower.source_changed(mode);
    }

    /// `set_playback_source`. Leaving YouTube stops whatever plays it at
    /// once; arriving starts the helper here and mpv on the next tick.
    pub(super) fn apply_playback_source(
        &mut self,
        source: PairAudioSource,
        audio: HouseAudio,
    ) -> Result<()> {
        self.on_youtube = match source {
            PairAudioSource::Youtube => true,
            PairAudioSource::Icecast | PairAudioSource::Radio => false,
        };
        match (source, self.player()) {
            (PairAudioSource::Youtube, YoutubePlayer::Mpv) => Ok(()),
            (PairAudioSource::Youtube, YoutubePlayer::Webview(_)) => self
                .webview
                .apply_playback_source(source, audio.muted, audio.volume_percent),
            (PairAudioSource::Icecast | PairAudioSource::Radio, _) => {
                self.stop_mpv();
                self.webview
                    .apply_playback_source(source, audio.muted, audio.volume_percent)
            }
        }
    }

    /// A video plays, or a stream plays its own sound: the queue is silent
    /// until it lifts, whichever player it is on.
    pub(super) fn suspend_for_video(&mut self) {
        self.silenced = true;
        self.stop_mpv();
        self.webview.suspend_for_video();
    }

    pub(super) fn resume_after_video(&mut self) {
        self.silenced = false;
        self.webview.resume_after_video();
    }

    /// A mute or volume control landed. A mute stops mpv at once; a volume
    /// goes to it; an unmute waits for the tick.
    pub(super) async fn audio_changed(&mut self, audio: HouseAudio, now: Instant) {
        self.last_audio_control = Some(now);
        match audio.muted {
            true => self.stop_mpv(),
            false => self.apply_volume(audio.volume_percent).await,
        }
    }

    /// `queue_place` and `queue_hide`: where the TUI seats the picture, or
    /// nowhere. Kept while a video holds the terminal, and applied once it
    /// is gone (the server sends a seat once).
    pub(super) async fn set_seat(
        &mut self,
        seat: Option<VideoRect>,
        video_up: bool,
    ) -> Vec<QueueOutcome> {
        self.seat = seat;
        let mut outcomes = Vec::new();
        let picture = match video_up {
            true => None,
            false => self.seat,
        };
        self.apply_picture(picture, &mut outcomes).await;
        outcomes
    }

    /// The video player is about to draw: the queue's picture comes down
    /// first, and its sound plays on. The seat is kept for after.
    pub(super) async fn yield_screen(&mut self) -> Vec<QueueOutcome> {
        let mut outcomes = Vec::new();
        self.apply_picture(None, &mut outcomes).await;
        outcomes
    }

    /// The pair loop's 1 s tick: notice what mpv did, and bring what runs
    /// in line with what should. The only place a play starts.
    pub(super) async fn tick(
        &mut self,
        audio: HouseAudio,
        video_up: bool,
        now: Instant,
        now_ms: i64,
    ) -> Vec<QueueOutcome> {
        let mut outcomes = Vec::new();
        if let YoutubePlayer::Mpv = self.player() {
            self.poll_mpv(now, now_ms, &mut outcomes).await;
        }
        match self.player() {
            YoutubePlayer::Webview(_) => {
                self.stop_mpv();
                self.keep_capture(false);
                self.keep_webview(audio);
                return outcomes;
            }
            YoutubePlayer::Mpv => {}
        }
        let plays = run(&House {
            on_youtube: self.on_youtube,
            muted: audio.muted,
            silenced: self.silenced,
            video_up,
            seat: self.seat,
        });
        self.keep_capture(match plays {
            Run::Silent => false,
            Run::Playing { .. } => true,
        });
        match (plays, self.follower.wanted(now, now_ms)) {
            (Run::Silent, _) | (Run::Playing { .. }, None) => self.stop_mpv(),
            (Run::Playing { picture }, Some(track)) => {
                // Another item is wanted: what was learned about the last
                // one goes.
                notes_on(&mut self.notes, &track.key);
                if self.mpv.as_ref().is_some_and(|mpv| mpv.key != track.key) {
                    self.stop_mpv();
                }
                if self.mpv.is_none() {
                    self.start(track, audio, now, &mut outcomes);
                }
                self.apply_volume(audio.volume_percent).await;
                self.apply_picture(picture, &mut outcomes).await;
            }
        }
        outcomes
    }

    /// The helper plays the queue: it follows the source, and the watchdog
    /// respawns it when it died.
    fn keep_webview(&mut self, audio: HouseAudio) {
        if self.on_youtube && !self.webview.wants_youtube() {
            // Every failure inside is logged and counted by the helper's own
            // crash guard; the `Result` only ever carries `Ok`.
            let _ = self.webview.apply_playback_source(
                PairAudioSource::Youtube,
                audio.muted,
                audio.volume_percent,
            );
        }
        self.webview
            .maintain_helper(audio.muted, audio.volume_percent);
    }

    #[cfg(target_os = "linux")]
    fn keep_capture(&mut self, wanted: bool) {
        match (wanted, self.capture.is_some()) {
            (true, false) => {
                self.capture = Some(HelperAudioCapture::start(
                    std::process::id(),
                    self.analyzer_tx.clone(),
                ));
            }
            (false, true) => self.capture = None,
            (true, true) | (false, false) => {}
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn keep_capture(&mut self, _wanted: bool) {}

    async fn poll_mpv(&mut self, now: Instant, now_ms: i64, outcomes: &mut Vec<QueueOutcome>) {
        let Some(mpv) = self.mpv.as_mut() else {
            return;
        };
        let (exit, cause) = match mpv.poll(&self.tools, now).await {
            None => return,
            Some(MpvEvent::Playing { position_s }) => {
                let (rung, video_id) = (mpv.rung, mpv.key.video_id.clone());
                // The start took a while: move up to where the queue is
                // now. A seek that fails broke the socket, which the next
                // poll finds.
                let target_s = self
                    .follower
                    .wanted(now, now_ms)
                    .filter(|track| track.key == mpv.key)
                    .and_then(|track| catch_up_target(position_s, track.start_s));
                let caught_up_to_s = match target_s {
                    Some(target_s) => {
                        let seek = json!({ "command": ["seek", target_s, "absolute"] });
                        match mpv.send(vec![seek]).await {
                            Ok(Sent::Accepted) => Some(target_s),
                            Ok(Sent::Refused) | Err(_) => None,
                        }
                    }
                    None => None,
                };
                self.lock_latch().played(rung);
                outcomes.push(QueueOutcome::Playing {
                    video_id,
                    caught_up_to_s,
                });
                return;
            }
            Some(MpvEvent::Gone { exit, cause }) => (exit, cause),
        };
        let Some(gone) = self.mpv.take() else {
            unreachable!("the mpv polled just above is still held");
        };
        let (key, rung, played) = (gone.key.clone(), gone.rung, gone.played);
        settle_all(gone.kill(&self.tools.ipc_path));
        let video_id = key.video_id.clone();
        let restarts = self.follower.restarts(&key);
        let notes = notes_on(&mut self.notes, &key);
        match after_exit(exit, played, restarts, rung, notes.recent_restarts(now)) {
            AfterExit::Done => {
                notes.over = true;
                outcomes.push(QueueOutcome::Ended { video_id });
            }
            AfterExit::RestartLater => {
                notes.note_restart(now);
                outcomes.push(QueueOutcome::Restarting { video_id, cause });
            }
            AfterExit::RetryMuxed => {
                notes.retry_muxed = true;
                outcomes.push(QueueOutcome::Retrying { video_id, cause });
            }
            AfterExit::TrackFailed => {
                notes.over = true;
                outcomes.push(QueueOutcome::TrackFailed { video_id, cause });
                let fate = self.lock_latch().track_failed(&key);
                self.note_fate(fate, outcomes);
            }
        }
    }

    /// A demotion only counts when it changes the player: a user who forced
    /// mpv keeps it.
    fn note_fate(&mut self, fate: TrackFate, outcomes: &mut Vec<QueueOutcome>) {
        match (fate, self.player()) {
            (TrackFate::Demoted, YoutubePlayer::Webview(_)) => outcomes.push(QueueOutcome::Demoted),
            (TrackFate::Demoted, YoutubePlayer::Mpv) | (TrackFate::Skipped, _) => {}
        }
    }

    /// Start `track`, unless it is over, waiting out a restart, or a mute
    /// or volume control only just landed.
    fn start(
        &mut self,
        track: Track,
        audio: HouseAudio,
        now: Instant,
        outcomes: &mut Vec<QueueOutcome>,
    ) {
        let notes = notes_on(&mut self.notes, &track.key);
        if !notes.may_start(now) {
            return;
        }
        let (retry_muxed, no_picture) = (notes.retry_muxed, notes.no_picture);
        if self
            .last_audio_control
            .is_some_and(|at| now.saturating_duration_since(at) < AUDIO_CONTROL_SETTLE)
        {
            return;
        }
        let video_id = track.key.video_id.clone();
        let Some(url) = watch_url(&video_id) else {
            notes_on(&mut self.notes, &track.key).over = true;
            outcomes.push(QueueOutcome::Refused { video_id });
            return;
        };
        let rung = match retry_muxed {
            true => Rung::Muxed,
            false => self.lock_latch().first_rung(self.can_draw),
        };
        let args = queue_mpv_args(&QueueLaunch {
            url: &url,
            rung,
            start_s: track.start_s,
            volume_percent: audio.volume_percent,
            use_shm: self.tools.use_shm,
            ytdlp_override: self.tools.ytdlp_override.as_deref(),
            ipc_path: &self.tools.ipc_path,
            log_path: &self.tools.log_path,
        });
        match spawn_mpv(&self.tools, args) {
            Ok((child, relay)) => {
                self.mpv = Some(QueueMpv {
                    key: track.key,
                    rung,
                    child,
                    relay: Some(relay),
                    ipc: IpcLink::Waiting { since: now },
                    picture: match no_picture {
                        true => Picture::Refused,
                        false => Picture::Down,
                    },
                    started: now,
                    played: false,
                    volume_percent: audio.volume_percent,
                });
                outcomes.push(QueueOutcome::Started {
                    video_id,
                    start_s: track.start_s,
                    rung,
                });
            }
            Err(cause) => {
                // mpv will not start for any track: nothing to retry.
                notes_on(&mut self.notes, &track.key).over = true;
                outcomes.push(QueueOutcome::TrackFailed { video_id, cause });
                self.lock_latch().spawn_failed();
                self.note_fate(TrackFate::Demoted, outcomes);
            }
        }
    }

    /// Tell a running mpv the house volume, when it is not the one it has.
    /// Before its socket is up the tick tries again.
    async fn apply_volume(&mut self, volume_percent: u8) {
        let Some(mpv) = self.mpv.as_mut() else {
            return;
        };
        if mpv.volume_percent == volume_percent || !mpv.connected() {
            return;
        }
        let command = json!({
            "command": ["set_property", "volume", mpv_volume(volume_percent)]
        });
        match mpv.send(vec![command]).await {
            Ok(Sent::Accepted) => mpv.volume_percent = volume_percent,
            // Refused, the tick says it again; a broken socket is the next
            // poll's to notice and report.
            Ok(Sent::Refused) | Err(_) => {}
        }
    }

    /// Bring the picture to `want`: up, moved, or down. Nothing before mpv
    /// reports a position; the tick tries again. A picture nobody can
    /// vouch for takes its mpv with it, so a wedged mpv never draws over
    /// whatever needed the terminal: the tick starts the track again, with
    /// no picture this time.
    async fn apply_picture(&mut self, want: Option<VideoRect>, outcomes: &mut Vec<QueueOutcome>) {
        let Some(mpv) = self.mpv.as_mut() else {
            return;
        };
        if !mpv.played {
            return;
        }
        let tty = || TtySize::read().or(self.tools.startup_tty);
        let done = match (mpv.picture, want) {
            (Picture::Down, None) | (Picture::Refused, _) => return,
            (Picture::Up(at), Some(rect)) if at == rect => return,
            (Picture::Down, Some(rect)) => mpv.show(None, rect, tty()).await,
            (Picture::Up(old), Some(rect)) => mpv.show(Some(old), rect, tty()).await,
            (Picture::Up(_), None) => mpv.hide().await,
            (Picture::Moving { .. }, _) => Err(PictureFailure::Unknown(
                "a move of the picture was cut short".to_string(),
            )),
        };
        let key = mpv.key.clone();
        match done {
            Ok(()) => {}
            Err(PictureFailure::Refused(cause)) => {
                notes_on(&mut self.notes, &key).no_picture = true;
                outcomes.push(QueueOutcome::PictureFailed { cause });
            }
            Err(PictureFailure::Unknown(cause)) => {
                notes_on(&mut self.notes, &key).no_picture = true;
                outcomes.push(QueueOutcome::PictureFailed { cause });
                self.stop_mpv();
            }
        }
    }

    /// Kill the queue's mpv, if one runs, and clear what it left on screen.
    fn stop_mpv(&mut self) {
        let Some(mpv) = self.mpv.take() else {
            return;
        };
        settle_all(mpv.kill(&self.tools.ipc_path));
    }
}

impl Drop for YoutubePlayback {
    /// The pairing ended under a play (the session's end, or a drain
    /// handoff dropping the old pairing): no mpv outlives it, and its last
    /// frame does not sit over whatever comes next.
    fn drop(&mut self) {
        self.stop_mpv();
    }
}

/// Start mpv on `args`: stdin null, stdout the relay's pipe (it writes
/// nothing there until its picture is shown), stderr the queue's log.
fn spawn_mpv(
    tools: &VideoTools,
    args: Vec<OsString>,
) -> std::result::Result<(Child, JoinHandle<()>), String> {
    match fs::remove_file(&tools.ipc_path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("removing stale ipc socket: {error}")),
    }
    let log = match open_state_log(&tools.log_path) {
        Ok(log) => log,
        Err(error) => return Err(format!("{error:#}")),
    };
    let mut command = Command::new(&tools.mpv);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log));
    // Tag mpv's audio stream with this process as its owner, the way the
    // helper's is, so the capture finds it for the equalizer.
    #[cfg(target_os = "linux")]
    command.envs(helper_stream_env(std::process::id()));
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Err(format!("failed to start mpv: {error}")),
    };
    let Some(from_mpv) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("mpv has no stdout pipe".to_string());
    };
    Ok((child, video::spawn_relay(from_mpv)))
}

#[cfg(test)]
#[path = "youtube_test.rs"]
mod youtube_test;
