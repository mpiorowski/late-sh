use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::{
    env,
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{sync::broadcast, time::interval};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, info, warn};

#[cfg(target_os = "linux")]
use super::audio::loopback::{HelperAudioCapture, helper_stream_env};
use super::{
    audio::VizSample,
    clipboard,
    config::{open_state_log, state_log_path},
    latency::LatencySample,
    mpris::{DesktopCommand, DesktopMedia, IcecastTrack, MediaSource, RadioTrack, YoutubeTrack},
    stream_view::{StreamSound, StreamTicket},
    video::{
        self, PlaceOutcome, VideoBlocker, VideoControl, VideoPlayer, VideoRect, VideoSource,
        VideoState, VideoUpdate,
    },
    voice::VoiceRuntimeState,
    youtube::{
        HouseAudio, ItemKey, QueueMode, QueueOutcome, Snapshot, YoutubePlayback, YoutubePlayer,
    },
};

pub(super) struct PairClientInfo {
    pub(super) ssh_mode: &'static str,
    pub(super) platform: &'static str,
    /// Empty when this CLI can play video (`video` is advertised).
    pub(super) video_blockers: Vec<VideoBlocker>,
    /// This CLI can take a drain handoff (`reconnect` is advertised): native
    /// mode dials the new server itself (`main.rs`), the other modes cannot.
    pub(super) reconnect: bool,
}

pub(super) struct PlaybackState<'a> {
    pub(super) played_samples: &'a AtomicU64,
    pub(super) sample_rate: u32,
    pub(super) muted: &'a AtomicBool,
    pub(super) volume_percent: &'a AtomicU8,
    pub(super) source_is_icecast: &'a AtomicBool,
    pub(super) native_source_selected: &'a AtomicBool,
    pub(super) stream_url: &'a Arc<Mutex<String>>,
    pub(super) stream_generation: &'a AtomicU64,
    pub(super) stream_flushed_generation: &'a AtomicU64,
    pub(super) icecast_stream_url: &'a str,
    /// Native output held silent while a video plays, without touching the
    /// user's `muted`, which `client_state` reports and the server persists.
    pub(super) silenced_for_video: &'a AtomicBool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum PairControlMessage {
    ToggleMute,
    VolumeUp,
    VolumeDown,
    /// Absolute mute/volume fan-out. The server relays a paired client's own
    /// `set_muted`/`set_volume` event (this CLI's MPRIS surface) to everyone
    /// on the token, so the command that started at a desktop widget comes
    /// back here as the state to apply.
    SetMuted {
        muted: bool,
    },
    SetVolume {
        volume_percent: u8,
    },
    RequestClipboardImage {
        /// Echoed back in the clipboard payload so the server can match the
        /// response to this exact request. None from older servers.
        #[serde(default)]
        request_id: Option<u64>,
    },
    SetPlaybackSource {
        source: PairAudioSource,
        #[serde(default)]
        stream_url: Option<String>,
        #[serde(default)]
        station: Option<String>,
    },
    QueueUpdate {
        #[serde(default)]
        current: Option<YoutubeTrack>,
    },
    /// The queue's track change, and the same again every ten seconds as
    /// the server's heartbeat. Broadcast to every paired socket; the queue
    /// is played from it here (`youtube.rs`).
    LoadVideo {
        item_id: String,
        video_id: String,
        #[serde(default)]
        is_stream: bool,
    },
    /// Whether anything plays on YouTube at all.
    SourceChanged {
        audio_mode: QueueMode,
    },
    /// Where the TUI seats the queue's picture: the music tile. Advertised
    /// via the `queue_picture` capability. No `play_id`: the play is this
    /// CLI's own, the server only owns where its picture may be.
    QueuePlace {
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
    },
    /// The queue's picture has no seat: sound only.
    QueueHide,
    NowPlayingUpdate {
        #[serde(default)]
        mounts: HashMap<String, IcecastTrack>,
    },
    RadioMetaUpdate {
        #[serde(default)]
        stations: HashMap<String, RadioTrack>,
    },
    VoiceJoin {
        room: String,
        url: String,
        token: String,
        muted: bool,
        deafened: bool,
    },
    VoiceLeave,
    VoiceSetMuted {
        muted: bool,
    },
    VoiceSetDeafened {
        deafened: bool,
    },
    /// Open a URL in the user's default browser (stream watch/go-live
    /// pages). Advertised via the `open_url` capability.
    OpenUrl {
        url: String,
    },
    /// Play a News video in the TUI's reserved rectangle. Advertised via the
    /// `video` capability; `play_id` ties every later message to this play.
    /// `start_s` is where to begin; a server from before resumes sends
    /// none, which is the top.
    VideoPlay {
        play_id: u64,
        url: String,
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
        #[serde(default)]
        start_s: u64,
    },
    /// Play a live stream in the TUI's reserved rectangle: the CLI joins the
    /// stream's LiveKit room with this subscribe-only ticket and shows what
    /// it receives. Advertised via the `video_stream` capability; the later
    /// `video_place`, `video_control` and `video_stop` are the same ones.
    VideoPlayStream {
        play_id: u64,
        livekit_url: String,
        token: String,
        /// Whether the room's voices play here too; false when the viewer
        /// already hears them in the voice channel.
        voices: bool,
        /// The stream's own audio or the house music; a server from before
        /// the switch sends none, which is the stream's.
        #[serde(default)]
        sound: StreamSound,
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
    },
    VideoPlace {
        play_id: u64,
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
    },
    VideoControl {
        play_id: u64,
        control: VideoControl,
    },
    /// Take a live stream's picture off the terminal and keep the stream:
    /// its sound plays on. A later `video_place` brings the picture back.
    VideoHide {
        play_id: u64,
    },
    /// Whether a playing live stream plays the room's voices too: the
    /// viewer left (`true`) or joined (`false`) the stream's voice channel.
    VideoVoices {
        play_id: u64,
        voices: bool,
    },
    /// Whether a playing live stream plays its own audio or the house
    /// music (the server's F5). Advertised via the `stream_sound`
    /// capability.
    VideoSound {
        play_id: u64,
        sound: StreamSound,
    },
    VideoStop {
        play_id: u64,
    },
    /// Drain handoff: the server is going away. Dial the new one and send
    /// `resume` back verbatim as the `LATE_RESUME` env; only the server
    /// reads it. Advertised via the `reconnect` capability.
    Reconnect {
        resume: String,
    },
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum PairAudioSource {
    Icecast,
    Youtube,
    Radio,
}

impl From<PairAudioSource> for MediaSource {
    fn from(source: PairAudioSource) -> Self {
        match source {
            PairAudioSource::Icecast => Self::Icecast,
            PairAudioSource::Youtube => Self::Youtube,
            PairAudioSource::Radio => Self::Radio,
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
const BASE_CAPABILITIES: &[&str] = &["clipboard_image", "youtube", "voice", "open_url"];

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const BASE_CAPABILITIES: &[&str] = &[];

/// `video` and `queue_picture` (the queue's picture in the music tile,
/// `queue_place`) join the base list only when nothing blocks a video,
/// `video_stream` and `stream_sound` (`video_sound`) when nothing but a
/// missing yt-dlp does (a stream never calls it), and `reconnect` only in a
/// mode that can redial.
fn client_capabilities(client: &PairClientInfo) -> Vec<&'static str> {
    let mut capabilities = BASE_CAPABILITIES.to_vec();
    if client.video_blockers.is_empty() {
        capabilities.push("video");
        capabilities.push("queue_picture");
    }
    if video::can_play_streams(&client.video_blockers) {
        capabilities.push("video_stream");
        capabilities.push("stream_sound");
    }
    if client.reconnect {
        capabilities.push("reconnect");
    }
    capabilities
}

const WEBVIEW_CRASH_WINDOW: Duration = Duration::from_secs(60);
const WEBVIEW_CRASH_LIMIT: u8 = 3;
const WEBVIEW_CRASH_BACKOFF: Duration = Duration::from_secs(5 * 60);
pub(super) struct WebviewPlaybackController {
    api_base_url: String,
    token: String,
    child: Option<RunningHelper>,
    /// Where the helper's captured audio sends its spectrum (Linux only).
    #[cfg(target_os = "linux")]
    analyzer_tx: broadcast::Sender<VizSample>,
    wants_youtube: bool,
    /// A video is playing: the helper stays down and is not respawned, and
    /// the heartbeat brings it back once the video ends.
    suspended_for_video: bool,
    helper_log_path: Option<PathBuf>,
    crash_window_started: Option<Instant>,
    crash_count: u8,
    disabled_until: Option<Instant>,
}

/// The helper process and, on Linux, the capture feeding its audio to the
/// equalizer. One value, so the capture can never outlive the helper.
struct RunningHelper {
    child: Child,
    #[cfg(target_os = "linux")]
    _audio_capture: HelperAudioCapture,
}

impl WebviewPlaybackController {
    pub(super) fn new(
        api_base_url: String,
        token: String,
        analyzer_tx: broadcast::Sender<VizSample>,
    ) -> Self {
        // Only Linux can capture the helper's audio today.
        #[cfg(not(target_os = "linux"))]
        drop(analyzer_tx);
        Self {
            api_base_url,
            token,
            child: None,
            #[cfg(target_os = "linux")]
            analyzer_tx,
            wants_youtube: false,
            suspended_for_video: false,
            helper_log_path: None,
            crash_window_started: None,
            crash_count: 0,
            disabled_until: None,
        }
    }

    pub(super) fn apply_playback_source(
        &mut self,
        source: PairAudioSource,
        muted: bool,
        volume_percent: u8,
    ) -> Result<()> {
        match source {
            PairAudioSource::Youtube => self.enter_youtube(muted, volume_percent),
            PairAudioSource::Icecast => self.enter_icecast(),
            PairAudioSource::Radio => self.enter_radio(),
        }
    }

    /// Whether the helper was last told the source is YouTube.
    pub(super) fn wants_youtube(&self) -> bool {
        self.wants_youtube
    }

    /// Heartbeat-tick watchdog: respawn the helper when the user is on
    /// YouTube and the child died. Without this the parent only notices a
    /// dead helper on the next SetPlaybackSource, which may never arrive
    /// (the server can miss the helper's disconnect entirely on a half-open
    /// TCP drop and then never replays the playback source).
    pub(super) fn maintain_helper(&mut self, muted: bool, volume_percent: u8) {
        if !self.wants_youtube || self.suspended_for_video || self.helper_is_running() {
            return;
        }
        // Quiet backoff pre-check: enter_youtube's backoff probe warns on
        // every call, which is too loud at a 1s cadence.
        if let Some(until) = self.disabled_until
            && Instant::now() < until
        {
            return;
        }
        if let Err(err) = self.enter_youtube(muted, volume_percent) {
            warn!(error = %err, "failed to respawn embedded YouTube webview helper");
        }
    }

    fn enter_youtube(&mut self, muted: bool, volume_percent: u8) -> Result<()> {
        self.wants_youtube = true;
        if self.suspended_for_video || self.helper_is_running() {
            return Ok(());
        }
        if self.helper_backoff_active() {
            return Ok(());
        }

        let helper_stderr = match webview_helper_stderr() {
            Ok(stderr) => stderr,
            Err(err) => {
                warn!(error = %err, "failed to open embedded YouTube webview helper log");
                self.record_helper_start_failure();
                return Ok(());
            }
        };
        match &helper_stderr.destination {
            WebviewHelperStderrDestination::Inherit => {
                self.helper_log_path = None;
                info!("embedded YouTube webview helper stderr inherited from parent process");
            }
            WebviewHelperStderrDestination::LogFile(path) => {
                self.helper_log_path = Some(path.clone());
                info!(
                    path = %path.display(),
                    "embedded YouTube webview helper stderr redirected to log file"
                );
            }
        }
        // Windows/macOS run the webview in-process via the `webview-pair`
        // subcommand. Everywhere else it is the standalone `late-webview`
        // binary, so `late` itself never links WebKitGTK/GTK: a missing
        // webview stack must degrade to "no embedded YouTube", never to
        // "late does not start".
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        let mut command = {
            let exe = match std::env::current_exe() {
                Ok(exe) => exe,
                Err(err) => {
                    warn!(error = %err, "failed to locate current late executable for webview helper");
                    self.record_helper_start_failure();
                    return Ok(());
                }
            };
            let mut command = Command::new(exe);
            command.arg("webview-pair");
            command
        };
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut command = Command::new(webview_helper_program());
        command
            .env("LATE_API_BASE_URL", &self.api_base_url)
            // Hand the session's current mute/volume to the helper so a
            // respawn mid-session comes back muted if the user muted, instead
            // of the helper's unmuted default. The parent tracks the same
            // toggle_mute/volume controls the helper receives, so these
            // atomics mirror the helper's last state.
            .env("LATE_WEBVIEW_INITIAL_MUTED", if muted { "1" } else { "0" })
            .env("LATE_WEBVIEW_INITIAL_VOLUME", volume_percent.to_string())
            // The helper is an undecorated media surface, not an accessibility
            // target. Opting out avoids host AT-SPI bridge crashes from stale
            // at-spi-bus-launcher/dbus state while leaving the terminal app's
            // own environment untouched.
            .env("NO_AT_BRIDGE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(helper_stderr.stdio);
        #[cfg(target_os = "linux")]
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            command.env("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
        // Tag WebKit's audio streams with this process as owner, so the
        // capture can find and record them for the equalizer.
        #[cfg(target_os = "linux")]
        command.envs(helper_stream_env(std::process::id()));
        #[cfg(unix)]
        {
            // Keep WebKitGTK media subprocesses in the helper's process group
            // so switching away from YouTube can terminate the whole helper
            // tree on Linux setups where playback outlives the direct child.
            command.process_group(0);
        }

        let child = match command.spawn() {
            Ok(child) => child,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                warn!(
                    error = %err,
                    "late-webview helper binary not found; embedded YouTube playback is \
                     unavailable (reinstall the CLI or set LATE_WEBVIEW_BIN); radio and \
                     icecast still work, and the queue is listenable at late.sh/listen"
                );
                self.record_helper_start_failure();
                return Ok(());
            }
            Err(err) => {
                warn!(error = %err, "failed to spawn embedded YouTube webview helper");
                self.record_helper_start_failure();
                return Ok(());
            }
        };
        let mut child = child;
        if let Err(err) = write_helper_token(&mut child, &self.token) {
            warn!(error = %err, "failed to pass token to embedded YouTube webview helper");
            let _ = child.kill();
            let _ = child.wait();
            self.record_helper_start_failure();
            return Ok(());
        }
        self.child = Some(RunningHelper {
            child,
            #[cfg(target_os = "linux")]
            _audio_capture: HelperAudioCapture::start(std::process::id(), self.analyzer_tx.clone()),
        });
        info!("started embedded YouTube webview helper");
        Ok(())
    }

    fn enter_icecast(&mut self) -> Result<()> {
        if !self.wants_youtube && self.child.is_none() {
            return Ok(());
        }
        self.wants_youtube = false;
        self.stop_helper();
        info!("resumed native Icecast playback");
        Ok(())
    }

    fn enter_radio(&mut self) -> Result<()> {
        if !self.wants_youtube && self.child.is_none() {
            return Ok(());
        }
        self.wants_youtube = false;
        self.stop_helper();
        info!("using native direct radio playback");
        Ok(())
    }

    fn helper_is_running(&mut self) -> bool {
        let Some(helper) = self.child.as_mut() else {
            return false;
        };
        match helper.child.try_wait() {
            Ok(Some(status)) => {
                warn!(
                    ?status,
                    signal = ?exit_signal(&status),
                    signal_name = exit_signal_name(&status),
                    log_path = ?self.helper_log_path.as_deref(),
                    "embedded YouTube webview helper exited"
                );
                self.child = None;
                self.record_helper_exit();
                false
            }
            Ok(None) => true,
            Err(err) => {
                warn!(error = %err, "failed to inspect embedded YouTube webview helper");
                self.child = None;
                self.record_helper_start_failure();
                false
            }
        }
    }

    fn helper_backoff_active(&mut self) -> bool {
        let Some(until) = self.disabled_until else {
            return false;
        };
        let now = Instant::now();
        if now < until {
            let retry_in = until.saturating_duration_since(now).as_secs();
            warn!(
                retry_in_secs = retry_in,
                log_path = ?self.helper_log_path.as_deref(),
                "embedded YouTube webview helper is temporarily disabled after repeated startup failures"
            );
            return true;
        }
        self.disabled_until = None;
        self.crash_window_started = None;
        self.crash_count = 0;
        false
    }

    fn record_helper_start_failure(&mut self) {
        self.record_helper_failure("embedded YouTube webview helper failed to start repeatedly");
    }

    fn record_helper_exit(&mut self) {
        self.record_helper_failure("embedded YouTube webview helper crashed repeatedly");
    }

    fn record_helper_failure(&mut self, message: &'static str) {
        let now = Instant::now();
        match self.crash_window_started {
            Some(started) if now.duration_since(started) <= WEBVIEW_CRASH_WINDOW => {
                self.crash_count = self.crash_count.saturating_add(1);
            }
            _ => {
                self.crash_window_started = Some(now);
                self.crash_count = 1;
            }
        }

        if self.crash_count >= WEBVIEW_CRASH_LIMIT {
            self.disabled_until = Some(now + WEBVIEW_CRASH_BACKOFF);
            // Nothing takes over when the helper is disabled. Browser pairing
            // used to hand YouTube off automatically; now the user has to go
            // listen elsewhere, so the message has to say so rather than imply
            // a fallback kicked in.
            warn!(
                crash_count = self.crash_count,
                backoff_secs = WEBVIEW_CRASH_BACKOFF.as_secs(),
                log_path = ?self.helper_log_path.as_deref(),
                "{message}; pausing embedded YouTube playback, listen at late.sh/listen meanwhile"
            );
        }
    }

    /// Silence YouTube for a video. The helper has no command channel from
    /// this process (its audio follows the server's fan-out on its own pair
    /// socket), so it is stopped, and `maintain_helper` respawns it after.
    pub(super) fn suspend_for_video(&mut self) {
        self.suspended_for_video = true;
        self.stop_helper();
    }

    pub(super) fn resume_after_video(&mut self) {
        self.suspended_for_video = false;
    }

    fn stop_helper(&mut self) {
        let Some(mut helper) = self.child.take() else {
            return;
        };
        if let Err(err) = kill_webview_helper(&mut helper.child) {
            warn!(error = %err, "failed to stop embedded YouTube webview helper");
            return;
        }
        let _ = helper.child.wait();
        info!("stopped embedded YouTube webview helper");
    }
}

/// Resolve the standalone `late-webview` helper binary on platforms where
/// the webview is not compiled into `late`: explicit `LATE_WEBVIEW_BIN`
/// override, then a sibling of the current executable (the installer places
/// both binaries in the same directory), then a bare name for `$PATH`.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(super) fn webview_helper_program() -> PathBuf {
    if let Some(path) = super::config::nonempty_os_env("LATE_WEBVIEW_BIN") {
        return PathBuf::from(path);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("late-webview");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from("late-webview")
}

#[cfg(unix)]
fn kill_webview_helper(child: &mut Child) -> Result<()> {
    let pid = child.id() as i32;
    nix::sys::signal::kill(
        nix::unistd::Pid::from_raw(-pid),
        nix::sys::signal::Signal::SIGKILL,
    )
    .with_context(|| format!("failed to kill webview helper process group {pid}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn kill_webview_helper(child: &mut Child) -> Result<()> {
    child.kill().context("failed to kill webview helper")
}

struct WebviewHelperStderr {
    stdio: Stdio,
    destination: WebviewHelperStderrDestination,
}

enum WebviewHelperStderrDestination {
    Inherit,
    LogFile(PathBuf),
}

fn webview_helper_stderr() -> Result<WebviewHelperStderr> {
    if env_flag("LATE_WEBVIEW_DEBUG_STDERR") {
        return Ok(WebviewHelperStderr {
            stdio: Stdio::inherit(),
            destination: WebviewHelperStderrDestination::Inherit,
        });
    }

    let path = state_log_path("LATE_WEBVIEW_LOG", "webview.log");
    let file = open_state_log(&path)?;
    Ok(WebviewHelperStderr {
        stdio: Stdio::from(file),
        destination: WebviewHelperStderrDestination::LogFile(path),
    })
}

fn write_helper_token(child: &mut Child, token: &str) -> Result<()> {
    let mut stdin = child
        .stdin
        .take()
        .context("webview helper stdin pipe was not available")?;
    stdin
        .write_all(token.as_bytes())
        .context("failed to write webview helper token")?;
    stdin
        .write_all(b"\n")
        .context("failed to terminate webview helper token")?;
    Ok(())
}

fn env_flag(key: &str) -> bool {
    let Some(value) = env::var_os(key) else {
        return false;
    };
    let value = value.to_string_lossy();
    let normalized = value.trim().to_ascii_lowercase();
    !matches!(normalized.as_str(), "" | "0" | "false" | "no" | "off")
}

#[cfg(unix)]
fn exit_signal(status: &std::process::ExitStatus) -> Option<i32> {
    status.signal()
}

#[cfg(not(unix))]
fn exit_signal(_status: &std::process::ExitStatus) -> Option<i32> {
    None
}

#[cfg(unix)]
fn exit_signal_name(status: &std::process::ExitStatus) -> Option<&'static str> {
    match status.signal()? {
        6 => Some("SIGABRT"),
        9 => Some("SIGKILL"),
        11 => Some("SIGSEGV"),
        15 => Some("SIGTERM"),
        _ => None,
    }
}

#[cfg(not(unix))]
fn exit_signal_name(_status: &std::process::ExitStatus) -> Option<&'static str> {
    None
}

impl Drop for WebviewPlaybackController {
    fn drop(&mut self) {
        self.stop_helper();
    }
}

/// Mutable client-side runtime driven by the pair websocket loop: the YouTube
/// queue's playback, the video player, voice state, the desktop media surface with its
/// command feed, the playback analyzer's spectrum frames, and the round trips
/// the SSH side timed (`latency.rs`).
pub(super) struct PairRuntime<'a> {
    pub(super) youtube: &'a mut YoutubePlayback,
    pub(super) video: &'a mut VideoPlayer,
    pub(super) voice: &'a mut VoiceRuntimeState,
    pub(super) desktop_media: &'a mut DesktopMedia,
    pub(super) desktop_commands: &'a mut tokio::sync::mpsc::Receiver<DesktopCommand>,
    pub(super) viz_frames: &'a mut broadcast::Receiver<VizSample>,
    pub(super) latency_samples: &'a mut tokio::sync::mpsc::Receiver<LatencySample>,
    /// Where a drain handoff's resume point goes: the SSH loop in `main.rs`
    /// dials the new server when one arrives.
    pub(super) handoff: &'a tokio::sync::mpsc::Sender<String>,
}

/// How long a pair connection has to hold before the retry loop treats it as
/// a healthy session rather than one more failure.
pub(super) const STABLE_CONNECTION: Duration = Duration::from_secs(60);
/// Delay between reconnects while the retry budget lasts.
pub(super) const PAIR_RECONNECT_DELAY: Duration = Duration::from_secs(2);
/// Delay between reconnects once the budget is spent. Pairing is never
/// abandoned: a server that comes back still gets this session back.
pub(super) const PAIR_SLOW_RECONNECT_DELAY: Duration = Duration::from_secs(60);
pub(super) const MAX_CONSECUTIVE_FAILURES: u32 = 10;

/// How one pair-websocket attempt ended, from the retry loop's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PairAttempt {
    /// The socket never came up, or the server accepted it and dropped it
    /// without ever registering this client. This session is still running
    /// on its own boot defaults.
    NotEstablished,
    /// The server registered this client and the session then ended after
    /// `lived`, cleanly or with an error.
    Ended { lived: Duration },
}

/// What the pair loop does after one attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReconnectPlan {
    /// Reconnect after the short delay.
    Soon,
    /// The retry budget is spent. Keep reconnecting, slowly.
    Slow,
    /// The retry budget is spent and the server never saw this session, so
    /// the stored device mute is never arriving. Release the boot mute, then
    /// keep reconnecting slowly.
    ReleaseStartupMuteThenSlow,
}

/// Reconnect policy for the pair websocket. Pure so the mute decision is
/// testable; `main` owns the sleeping, logging, and the mute write.
pub(super) struct PairRetryPolicy {
    consecutive_failures: u32,
    /// The server has registered this session at least once, so it read the
    /// `client_state` that was waiting for it and applied the stored device
    /// audio, or deliberately applied nothing because the session already
    /// matched. Either way the answer arrived and the boot mute is no longer
    /// this session's own guess.
    server_saw_session: bool,
    startup_mute_released: bool,
}

impl PairRetryPolicy {
    pub(super) fn new() -> Self {
        Self {
            consecutive_failures: 0,
            server_saw_session: false,
            startup_mute_released: false,
        }
    }

    /// The policy for the session a drain handoff moved this CLI onto. The
    /// process is already running the user's audio, which the old server
    /// aligned, so the boot mute is long gone and must never be released.
    pub(super) fn after_handoff() -> Self {
        Self {
            consecutive_failures: 0,
            server_saw_session: true,
            startup_mute_released: false,
        }
    }

    pub(super) fn note_attempt(&mut self, attempt: PairAttempt) -> ReconnectPlan {
        match attempt {
            PairAttempt::NotEstablished => {}
            PairAttempt::Ended { lived } => {
                self.server_saw_session = true;
                if lived >= STABLE_CONNECTION {
                    self.consecutive_failures = 0;
                }
            }
        }
        self.consecutive_failures += 1;

        if self.consecutive_failures <= MAX_CONSECUTIVE_FAILURES {
            return ReconnectPlan::Soon;
        }
        // Silence is the safe failure mode. Only a session the server never
        // saw is still on its own boot mute, and only that session may drop
        // it; anything else is already running what the user chose. The slow
        // retry keeps running either way, so a session that released the mute
        // still gets the stored value applied when the server comes back.
        if self.server_saw_session || self.startup_mute_released {
            return ReconnectPlan::Slow;
        }
        self.startup_mute_released = true;
        ReconnectPlan::ReleaseStartupMuteThenSlow
    }
}

/// Open the pair socket and hand the server this client's state.
///
/// Returning `Ok` only means the `client_state` that triggers the server's
/// device-audio alignment is on the wire. Whether the server ever read it is
/// [`PairSessionEnd::server_frame_received`]'s call: the server accepts the
/// upgrade before it checks the per-IP pair limit and the per-token capacity,
/// so a rejected socket still takes this write and then dies unread.
pub(super) async fn establish_pair_session(
    api_base_url: &str,
    token: &str,
    client: &PairClientInfo,
    playback: &PlaybackState<'_>,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
> {
    let ws_url = pair_ws_url(api_base_url, token)?;
    debug!("connecting pair websocket");
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(10), connect_async(&ws_url))
        .await
        .context("timed out connecting to pair websocket")?
        .context("failed to connect to pair websocket")?;
    info!("pair websocket established");
    send_client_state(&mut ws, client, playback).await?;
    Ok(ws)
}

/// How a pair session ended, from [`run_pair_session`].
pub(super) struct PairSessionEnd {
    /// At least one frame arrived from the server. The server sends
    /// `set_playback_source` right after registering a client and before it
    /// reads anything, so one frame proves the registration happened and the
    /// `client_state` waiting in its buffer was read. A socket the server
    /// accepted and then dropped unread never sends one.
    pub(super) server_frame_received: bool,
    pub(super) result: Result<()>,
}

impl PairSessionEnd {
    /// What this session was, from the retry loop's point of view. Only a
    /// session the server registered may count as `Ended`; anything else is
    /// still running on its boot defaults and must keep the release path open.
    pub(super) fn attempt(&self, lived: Duration) -> PairAttempt {
        if self.server_frame_received {
            PairAttempt::Ended { lived }
        } else {
            PairAttempt::NotEstablished
        }
    }
}

pub(super) async fn run_pair_session(
    mut ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    client: &PairClientInfo,
    playback: &PlaybackState<'_>,
    runtime: PairRuntime<'_>,
) -> PairSessionEnd {
    let mut server_frame_received = false;
    let result = pair_session_loop(
        &mut ws,
        client,
        playback,
        runtime,
        &mut server_frame_received,
    )
    .await;
    PairSessionEnd {
        server_frame_received,
        result,
    }
}

/// The message loop proper. Split out so every `?` exit still reports
/// `server_frame_received` through [`run_pair_session`].
async fn pair_session_loop(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    client: &PairClientInfo,
    playback: &PlaybackState<'_>,
    runtime: PairRuntime<'_>,
    server_frame_received: &mut bool,
) -> Result<()> {
    let mut heartbeat = interval(Duration::from_secs(1));
    let mut voice_state_heartbeat = interval(Duration::from_secs(15));
    let mut voice_speaking_poll = interval(Duration::from_millis(250));
    if runtime.voice.joined {
        send_voice_state(ws, runtime.voice).await?;
    }
    runtime.youtube.socket_up();

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if runtime.voice.joined && runtime.voice.media_disconnected() {
                    warn!("voice media disconnected; leaving voice state");
                    runtime.voice.leave().await;
                    send_voice_state(ws, runtime.voice).await?;
                }
                let payload = json!({
                    "event": "heartbeat",
                    "position_ms": playback_position_ms(playback.played_samples, playback.sample_rate),
                });
                ws.send(Message::Text(payload.to_string().into())).await?;
                // Video position rides this tick; no second timer.
                if let Some(update) = runtime.video.poll().await {
                    report_video(ws, update).await?;
                }
                silence_for_video(runtime.video.silences_house(), playback, runtime.youtube);
                // The queue's plays start here and nowhere else.
                let outcomes = runtime
                    .youtube
                    .tick(
                        house_audio(playback),
                        runtime.video.holds_play(),
                        Instant::now(),
                        wall_clock_ms(),
                    )
                    .await;
                log_queue_outcomes(outcomes);
                if let Some(player) = runtime.youtube.player_to_report() {
                    info!(player = player.wire_name(), "youtube queue player");
                    let payload = youtube_player_payload(player);
                    ws.send(Message::Text(payload.to_string().into())).await?;
                }
            }
            // A desktop media client (widget play/pause, a media key, the
            // volume slider) issued a control. It is not applied locally: the
            // server fans the resulting set_muted/set_volume back to every
            // paired client, this CLI and the webview helper alike, which is
            // what lets a widget press mute YouTube too.
            Some(command) = runtime.desktop_commands.recv() => {
                send_desktop_command(ws, command).await?;
            }
            // The spectrum of what this CLI just played, for the TUI's
            // equalizer. Lagging only means the socket was slower than the
            // analyzer; the next frame supersedes the skipped ones.
            recv = runtime.viz_frames.recv() => {
                match recv {
                    Ok(frame) => {
                        let payload = json!({
                            "event": "viz",
                            "position_ms": playback_position_ms(playback.played_samples, playback.sample_rate),
                            "bands": frame.bands,
                            "rms": frame.rms,
                        });
                        ws.send(Message::Text(payload.to_string().into())).await?;
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => {
                        unreachable!("the audio runtime holds the analyzer sender for the whole pair loop")
                    }
                }
            }
            Some(sample) = runtime.latency_samples.recv() => {
                ws.send(Message::Text(sample.payload().to_string().into())).await?;
            }
            _ = voice_state_heartbeat.tick(), if runtime.voice.joined => {
                send_voice_state(ws, runtime.voice).await?;
            }
            _ = voice_speaking_poll.tick(), if runtime.voice.joined => {
                if runtime.voice.sync_speaking_from_media() {
                    send_voice_state(ws, runtime.voice).await?;
                }
            }
            maybe_msg = ws.next() => {
                let Some(msg) = maybe_msg else {
                    break;
                };
                *server_frame_received = true;
                match msg? {
                    Message::Text(text) => {
                        let should_send_state =
                            handle_pair_control(
                                &text,
                                ws,
                                playback,
                                runtime.youtube,
                                runtime.video,
                                runtime.voice,
                                runtime.desktop_media,
                                runtime.handoff,
                            )
                            .await?;
                        // Whatever the message did to the player, the house
                        // audio follows it here, once, for every control.
                        silence_for_video(
                            runtime.video.silences_house(),
                            playback,
                            runtime.youtube,
                        );
                        if should_send_state {
                            send_client_state(ws, client, playback).await?;
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }

    Ok(())
}

async fn send_client_state(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    client: &PairClientInfo,
    playback: &PlaybackState<'_>,
) -> Result<()> {
    let payload = client_state_payload(
        client,
        playback.muted.load(Ordering::Relaxed),
        playback.volume_percent.load(Ordering::Relaxed),
    );
    ws.send(Message::Text(payload.to_string().into())).await?;
    Ok(())
}

/// `video_blockers` is present exactly when `video` is not in
/// `capabilities`, so the server's setup box can say which rows fail.
fn client_state_payload(
    client: &PairClientInfo,
    muted: bool,
    volume_percent: u8,
) -> serde_json::Value {
    let mut payload = json!({
        "event": "client_state",
        "client_kind": "cli",
        "ssh_mode": client.ssh_mode,
        "platform": client.platform,
        "capabilities": client_capabilities(client),
        "muted": muted,
        "volume_percent": volume_percent,
    });
    match client.video_blockers.as_slice() {
        [] => {}
        blockers => {
            payload["video_blockers"] = blockers
                .iter()
                .map(|blocker| blocker.wire_name())
                .collect::<Vec<_>>()
                .into();
        }
    }
    payload
}

#[allow(clippy::too_many_arguments)]
async fn handle_pair_control(
    text: &str,
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    playback: &PlaybackState<'_>,
    youtube: &mut YoutubePlayback,
    video: &mut VideoPlayer,
    voice: &mut VoiceRuntimeState,
    desktop_media: &mut DesktopMedia,
    handoff: &tokio::sync::mpsc::Sender<String>,
) -> Result<bool> {
    let control = match serde_json::from_str::<PairControlMessage>(text) {
        Ok(control) => control,
        // The reason, never the payload: a stream's play carries a
        // credential (`StreamTicket`), and serde names the event or the
        // field it could not read.
        Err(error) => {
            warn!(error = %error, "ignoring unsupported pair websocket event");
            return Ok(false);
        }
    };
    match control {
        audio_control @ (PairControlMessage::ToggleMute
        | PairControlMessage::VolumeUp
        | PairControlMessage::VolumeDown
        | PairControlMessage::SetMuted { .. }
        | PairControlMessage::SetVolume { .. }) => {
            apply_audio_pair_control(audio_control, playback.muted, playback.volume_percent);
            youtube
                .audio_changed(house_audio(playback), Instant::now())
                .await;
            desktop_media.republish_audio_state();
            Ok(true)
        }
        PairControlMessage::SetPlaybackSource {
            source,
            stream_url: server_stream_url,
            station,
        } => {
            // Only reachable against an old server that omits stream_url for
            // radio; current servers resolve URLs in late-ssh stations.rs.
            // Keep this in sync with the Chillsynth entry there.
            let legacy_radio_url = "https://stream.nightride.fm/chillsynth.mp3";
            let fallback_stream_url = match source {
                PairAudioSource::Icecast => Some(playback.icecast_stream_url),
                PairAudioSource::Radio => Some(legacy_radio_url),
                PairAudioSource::Youtube => None,
            };
            let local_stream_url = server_stream_url.as_deref().or(fallback_stream_url);
            let emits_native_audio = local_stream_url.is_some();
            // Record intent before bumping the stream generation so a
            // decoder switch finishing mid-handler reads the fresh value;
            // the decoder only re-enables output while this is true.
            playback
                .native_source_selected
                .store(emits_native_audio, Ordering::Relaxed);
            let stream_changed = if let Some(url) = local_stream_url {
                if set_stream_url(playback.stream_url, playback.stream_generation, url) {
                    playback.source_is_icecast.store(false, Ordering::Relaxed);
                    info!(
                        source = ?source,
                        station = station.as_deref().unwrap_or(""),
                        "retargeting native audio stream"
                    );
                    true
                } else {
                    false
                }
            } else {
                false
            };
            let previous = if emits_native_audio && !stream_changed {
                if playback.stream_flushed_generation.load(Ordering::SeqCst)
                    >= playback.stream_generation.load(Ordering::SeqCst)
                {
                    playback.source_is_icecast.swap(true, Ordering::Relaxed)
                } else {
                    false
                }
            } else if emits_native_audio {
                false
            } else {
                playback.source_is_icecast.swap(false, Ordering::Relaxed)
            };
            if previous != emits_native_audio && !stream_changed {
                info!(
                    source = ?source,
                    "applied playback source change"
                );
            }
            youtube.apply_playback_source(source, house_audio(playback))?;
            desktop_media.select_source(
                source.into(),
                station,
                local_stream_url.map(str::to_string),
            );
            Ok(false)
        }
        PairControlMessage::QueueUpdate { current } => {
            youtube.queue_update(current.as_ref().map(queue_snapshot));
            desktop_media.update_youtube(current);
            Ok(false)
        }
        PairControlMessage::LoadVideo {
            item_id,
            video_id,
            is_stream,
        } => {
            youtube.load_video(ItemKey { item_id, video_id }, is_stream, Instant::now());
            Ok(false)
        }
        PairControlMessage::SourceChanged { audio_mode } => {
            youtube.source_changed(audio_mode);
            Ok(false)
        }
        PairControlMessage::QueuePlace {
            left,
            top,
            cols,
            rows,
        } => {
            let rect = VideoRect {
                left,
                top,
                cols,
                rows,
            };
            log_queue_outcomes(
                youtube
                    .set_seat(Some(rect), video.holds_play(), Instant::now())
                    .await,
            );
            Ok(false)
        }
        PairControlMessage::QueueHide => {
            log_queue_outcomes(
                youtube
                    .set_seat(None, video.holds_play(), Instant::now())
                    .await,
            );
            Ok(false)
        }
        PairControlMessage::NowPlayingUpdate { mounts } => {
            desktop_media.update_icecast(mounts);
            Ok(false)
        }
        PairControlMessage::RadioMetaUpdate { stations } => {
            desktop_media.update_radio(stations);
            Ok(false)
        }
        PairControlMessage::RequestClipboardImage { request_id } => {
            send_clipboard_image(ws, request_id).await?;
            Ok(false)
        }
        PairControlMessage::VoiceJoin {
            room,
            url,
            token,
            muted,
            deafened,
        } => {
            match voice
                .join(room.clone(), url.clone(), token, muted, deafened)
                .await
            {
                Ok(()) => {
                    info!(
                        room = %room,
                        url = %url,
                        muted,
                        deafened,
                        "joined voice room from CLI"
                    );
                }
                Err(err) => {
                    warn!(
                        room = %room,
                        url = %url,
                        error = ?err,
                        "failed to join voice room from CLI"
                    );
                }
            }
            send_voice_state(ws, voice).await?;
            Ok(false)
        }
        PairControlMessage::VoiceLeave => {
            voice.leave().await;
            info!("left voice room from CLI");
            send_voice_state(ws, voice).await?;
            Ok(false)
        }
        PairControlMessage::VoiceSetMuted { muted } => {
            voice.set_muted(muted);
            info!(muted, "updated voice microphone mute");
            send_voice_state(ws, voice).await?;
            Ok(false)
        }
        PairControlMessage::VoiceSetDeafened { deafened } => {
            voice.set_deafened(deafened);
            info!(deafened, "updated voice deafen state");
            send_voice_state(ws, voice).await?;
            Ok(false)
        }
        PairControlMessage::OpenUrl { url } => {
            open_url_in_browser(&url);
            Ok(false)
        }
        PairControlMessage::VideoPlay {
            play_id,
            url,
            left,
            top,
            cols,
            rows,
            start_s,
        } => {
            let rect = VideoRect {
                left,
                top,
                cols,
                rows,
            };
            info!(play_id, url = %url, ?rect, start_s, "starting video");
            // A video owns the speakers and the terminal's picture: the
            // queue's play goes before the video's mpv can draw.
            silence_for_video(true, playback, youtube);
            let update = video.play(play_id, VideoSource::Url { url, start_s }, rect);
            report_video(ws, update).await?;
            Ok(false)
        }
        PairControlMessage::VideoPlayStream {
            play_id,
            livekit_url,
            token,
            voices,
            sound,
            left,
            top,
            cols,
            rows,
        } => {
            let rect = VideoRect {
                left,
                top,
                cols,
                rows,
            };
            info!(play_id, livekit_url = %livekit_url, voices, ?sound, ?rect, "starting stream");
            // The queue's picture comes down before the stream's can go up.
            // With the stream's own sound the queue stops; switched to the
            // music it plays on, unseen.
            match sound {
                StreamSound::Stream => silence_for_video(true, playback, youtube),
                StreamSound::Music => {
                    log_queue_outcomes(youtube.yield_screen(Instant::now()).await)
                }
            }
            let ticket = StreamTicket {
                livekit_url,
                token,
                voices,
                sound,
            };
            let update = video.play(play_id, VideoSource::Stream(ticket), rect);
            report_video(ws, update).await?;
            Ok(false)
        }
        PairControlMessage::VideoPlace {
            play_id,
            left,
            top,
            cols,
            rows,
        } => {
            let rect = VideoRect {
                left,
                top,
                cols,
                rows,
            };
            match video.place(play_id, rect).await {
                PlaceOutcome::Moved => info!(play_id, ?rect, "moved video"),
                PlaceOutcome::Shown => info!(play_id, ?rect, "drawing the stream in a fresh mpv"),
                PlaceOutcome::Deferred => info!(play_id, ?rect, "video move waits for mpv"),
                PlaceOutcome::Unchanged => {}
                PlaceOutcome::Failed(update) => report_video(ws, update).await?,
            }
            Ok(false)
        }
        PairControlMessage::VideoControl { play_id, control } => {
            if let Some(update) = video.control(play_id, control).await {
                report_video(ws, update).await?;
            }
            Ok(false)
        }
        PairControlMessage::VideoHide { play_id } => {
            if let Some(rect) = video.hide(play_id) {
                info!(play_id, "hid the stream's picture; the stream plays on");
                if let Err(err) = video::settle_terminal(rect) {
                    warn!(play_id, error = %err, "failed to clear the last video frame");
                }
            }
            Ok(false)
        }
        PairControlMessage::VideoVoices { play_id, voices } => {
            info!(play_id, voices, "stream voices changed");
            video.set_voices(play_id, voices);
            Ok(false)
        }
        PairControlMessage::VideoSound { play_id, sound } => {
            info!(play_id, ?sound, "stream sound changed");
            video.set_sound(play_id, sound);
            Ok(false)
        }
        PairControlMessage::VideoStop { play_id } => {
            if let Some(update) = video.stop(play_id).await {
                report_video(ws, update).await?;
            }
            Ok(false)
        }
        PairControlMessage::Reconnect { resume } => {
            match handoff.try_send(resume) {
                Ok(()) => info!("server asked this session to move to its new pod"),
                Err(_) => debug!("ignoring a second handoff request; one is underway"),
            }
            Ok(false)
        }
    }
}

/// Send one `video_state`, clearing the frame a gone mpv left behind first.
/// The one place a video's story is logged.
async fn report_video(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    update: VideoUpdate,
) -> Result<()> {
    log_and_settle_video_update(&update);
    let payload = video::video_state_payload(update.play_id, &update.state);
    ws.send(Message::Text(payload.to_string().into())).await?;
    Ok(())
}

/// Log the update's outcome, then clear the frame a gone mpv left behind.
fn log_and_settle_video_update(update: &VideoUpdate) {
    let play_id = update.play_id;
    match &update.state {
        VideoState::Starting => info!(play_id, "video starting"),
        VideoState::Playing { .. } | VideoState::Paused { .. } => {}
        VideoState::Ended => info!(play_id, "video ended"),
        VideoState::Stopped => info!(play_id, "video stopped"),
        VideoState::Failed(failure) => {
            warn!(play_id, error = %failure.message(), "video failed");
        }
    }
    if let Some(rect) = update.residue
        && let Err(err) = video::settle_terminal(rect)
    {
        warn!(play_id, error = %err, "failed to clear the last video frame");
    }
}

/// Hold the house audio silent while a video plays, or a stream plays its
/// own audio (`VideoPlayer::silences_house`), and bring it back after.
/// Local and temporary: nothing goes to the server, so the user's stored
/// mute and the music dock stay as they were.
fn silence_for_video(silence: bool, playback: &PlaybackState<'_>, youtube: &mut YoutubePlayback) {
    let was_silenced = playback.silenced_for_video.swap(silence, Ordering::Relaxed);
    match (was_silenced, silence) {
        (false, true) => {
            youtube.suspend_for_video();
            info!("silenced local audio for video");
        }
        (true, false) => {
            youtube.resume_after_video();
            info!("restored local audio after video");
        }
        (false, false) | (true, true) => {}
    }
}

/// The house mute and volume as the audio runtime holds them now.
fn house_audio(playback: &PlaybackState<'_>) -> HouseAudio {
    HouseAudio {
        muted: playback.muted.load(Ordering::Relaxed),
        volume_percent: playback.volume_percent.load(Ordering::Relaxed),
    }
}

/// This machine's wall clock in unix milliseconds, for joining a track the
/// server started (`youtube::QueueFollower`).
fn wall_clock_ms() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(since_epoch) => i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX),
        // A clock set before 1970: every join then starts from the top.
        Err(_) => 0,
    }
}

/// The queue's current item as the follower needs it.
fn queue_snapshot(track: &YoutubeTrack) -> Snapshot {
    Snapshot {
        key: ItemKey {
            item_id: track.id.clone(),
            video_id: track.video_id.clone(),
        },
        started_at_ms: track.started_at_ms,
        duration_ms: track.duration_ms,
        is_stream: track.is_stream,
    }
}

/// The `youtube_player` pair event: which player the queue goes through
/// here. Its own event and not a field of `client_state`, which the server
/// reads as the answer to its audio alignment.
fn youtube_player_payload(player: YoutubePlayer) -> serde_json::Value {
    json!({ "event": "youtube_player", "player": player.wire_name() })
}

/// The one place the queue's own play is logged.
fn log_queue_outcomes(outcomes: Vec<QueueOutcome>) {
    for outcome in outcomes {
        match outcome {
            QueueOutcome::Started {
                video_id,
                start_s,
                rung,
            } => info!(video_id = %video_id, start_s, ?rung, "starting queue track in mpv"),
            QueueOutcome::Playing {
                video_id,
                caught_up_to_s,
            } => info!(video_id = %video_id, ?caught_up_to_s, "queue track playing"),
            QueueOutcome::Ended { video_id } => info!(video_id = %video_id, "queue track ended"),
            QueueOutcome::Restarting { video_id, cause } => {
                warn!(video_id = %video_id, cause = %cause, "queue track stopped; restarting it")
            }
            QueueOutcome::Retrying { video_id, cause } => {
                warn!(video_id = %video_id, cause = %cause, "queue track failed to start; retrying with the muxed format")
            }
            QueueOutcome::TrackFailed { video_id, cause } => {
                warn!(video_id = %video_id, cause = %cause, "queue track failed; skipping it")
            }
            QueueOutcome::Demoted => {
                warn!(
                    "mpv cannot play the youtube queue here; using the webview helper until late restarts"
                )
            }
            QueueOutcome::Refused { video_id } => {
                warn!(video_id = %video_id, "refused a queue item that is not a youtube video id")
            }
            QueueOutcome::PictureFailed { cause } => {
                warn!(cause = %cause, "queue picture failed")
            }
        }
    }
}

/// The pair socket is gone, so nobody can drive the video: kill mpv and
/// bring the house audio back. The queue's mpv goes too; the reconnect's
/// catch-up brings its track back. Called by the reconnect loop.
pub(super) fn end_video_without_socket(
    video: &mut VideoPlayer,
    playback: &PlaybackState<'_>,
    youtube: &mut YoutubePlayback,
) {
    if let Some(update) = video.abandon() {
        info!(
            play_id = update.play_id,
            "pair socket closed; stopping video"
        );
        log_and_settle_video_update(&update);
    }
    silence_for_video(false, playback, youtube);
    youtube.socket_down();
}

/// Open a server-sent URL in the default browser. Only `https://`/`http://`
/// pass: the server is trusted, but a URL is the one string here that ends
/// up as a command argument, so the scheme gate stays.
fn open_url_in_browser(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        warn!(url = %url, "refusing to open non-http url");
        return;
    }
    #[cfg(target_os = "linux")]
    let result = std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let result: std::io::Result<std::process::Child> =
        Err(std::io::Error::other("no browser opener on this platform"));
    match result {
        Ok(_) => info!(url = %url, "opened url in browser"),
        Err(err) => warn!(url = %url, error = ?err, "failed to open url in browser"),
    }
}

/// Forward a desktop media command (MPRIS play/pause, media keys, the volume
/// slider) to the server as its pair-WS event. The server fans the result
/// back to every paired client; nothing is applied locally here.
#[cfg(target_os = "linux")]
async fn send_desktop_command(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    command: DesktopCommand,
) -> Result<()> {
    let payload = match command {
        DesktopCommand::SetMuted { muted } => json!({
            "event": "set_muted",
            "muted": muted,
        }),
        DesktopCommand::SetVolume { volume_percent } => json!({
            "event": "set_volume",
            "volume_percent": volume_percent,
        }),
    };
    ws.send(Message::Text(payload.to_string().into())).await?;
    Ok(())
}

/// Off-Linux `DesktopCommand` is uninhabited, so this can never be reached;
/// the empty match proves it to the compiler and keeps the pair loop cfg-free.
#[cfg(not(target_os = "linux"))]
fn send_desktop_command(
    _ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    command: DesktopCommand,
) -> std::future::Ready<Result<()>> {
    match command {}
}

fn set_stream_url(stream_url: &Mutex<String>, stream_generation: &AtomicU64, url: &str) -> bool {
    let mut current = stream_url
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if current.as_str() != url {
        *current = url.to_string();
        stream_generation.fetch_add(1, Ordering::SeqCst);
        return true;
    }
    false
}

async fn send_voice_state(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    voice: &VoiceRuntimeState,
) -> Result<()> {
    let payload = json!({
        "event": "voice_state",
        "joined": voice.joined,
        "room": voice.room,
        "muted": voice.muted,
        "deafened": voice.deafened,
        "speaking": voice.speaking,
    });
    ws.send(Message::Text(payload.to_string().into())).await?;
    Ok(())
}

fn apply_audio_pair_control(
    control: PairControlMessage,
    muted: &AtomicBool,
    volume_percent: &AtomicU8,
) {
    match control {
        PairControlMessage::ToggleMute => {
            let now_muted = muted.fetch_xor(true, Ordering::Relaxed) ^ true;
            info!(muted = now_muted, "applied paired mute toggle");
        }
        PairControlMessage::VolumeUp => {
            let new_volume = bump_volume(volume_percent, 5);
            info!(volume_percent = new_volume, "applied paired volume up");
        }
        PairControlMessage::VolumeDown => {
            let new_volume = bump_volume(volume_percent, -5);
            info!(volume_percent = new_volume, "applied paired volume down");
        }
        PairControlMessage::SetMuted { muted: new_muted } => {
            muted.store(new_muted, Ordering::Relaxed);
            info!(muted = new_muted, "applied paired mute set");
        }
        PairControlMessage::SetVolume {
            volume_percent: new_volume,
        } => {
            volume_percent.store(new_volume, Ordering::Relaxed);
            // A slider dragged off zero is a widget's only way back from
            // pause, so a non-zero volume also unmutes; the webview helper
            // applies the same rule to its own fan-out copy.
            if new_volume > 0 {
                muted.store(false, Ordering::Relaxed);
            }
            info!(volume_percent = new_volume, "applied paired volume set");
        }
        PairControlMessage::SetPlaybackSource { .. }
        | PairControlMessage::QueueUpdate { .. }
        | PairControlMessage::LoadVideo { .. }
        | PairControlMessage::SourceChanged { .. }
        | PairControlMessage::QueuePlace { .. }
        | PairControlMessage::QueueHide
        | PairControlMessage::NowPlayingUpdate { .. }
        | PairControlMessage::RadioMetaUpdate { .. }
        | PairControlMessage::RequestClipboardImage { .. }
        | PairControlMessage::VoiceJoin { .. }
        | PairControlMessage::VoiceLeave
        | PairControlMessage::VoiceSetMuted { .. }
        | PairControlMessage::VoiceSetDeafened { .. }
        | PairControlMessage::OpenUrl { .. }
        | PairControlMessage::VideoPlay { .. }
        | PairControlMessage::VideoPlayStream { .. }
        | PairControlMessage::VideoPlace { .. }
        | PairControlMessage::VideoControl { .. }
        | PairControlMessage::VideoHide { .. }
        | PairControlMessage::VideoVoices { .. }
        | PairControlMessage::VideoSound { .. }
        | PairControlMessage::VideoStop { .. }
        | PairControlMessage::Reconnect { .. } => {}
    }
}

async fn send_clipboard_image(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    request_id: Option<u64>,
) -> Result<()> {
    let image_result = tokio::task::spawn_blocking(clipboard::image_png_bytes)
        .await
        .map_err(|err| anyhow::anyhow!("clipboard image task failed: {err}"))?;
    let payload = match image_result {
        Ok(bytes) => json!({
            "event": "clipboard_image",
            "data_base64": STANDARD.encode(bytes),
            "request_id": request_id,
        }),
        Err(err) => json!({
            "event": "clipboard_image_failed",
            "message": err.to_string(),
            "request_id": request_id,
        }),
    };
    ws.send(Message::Text(payload.to_string().into())).await?;
    Ok(())
}

fn bump_volume(volume_percent: &AtomicU8, delta: i16) -> u8 {
    let current = volume_percent.load(Ordering::Relaxed) as i16;
    let next = (current + delta).clamp(0, 100) as u8;
    volume_percent.store(next, Ordering::Relaxed);
    next
}

fn playback_position_ms(played_samples: &AtomicU64, sample_rate: u32) -> u64 {
    played_samples.load(Ordering::Relaxed) * 1000 / sample_rate as u64
}

pub(super) const fn client_platform_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "android",
        target_os = "linux"
    )))]
    {
        "unknown"
    }
}

fn pair_ws_url(api_base_url: &str, token: &str) -> Result<String> {
    let base = api_base_url.trim_end_matches('/');
    let scheme_fixed = if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if base.starts_with("ws://") || base.starts_with("wss://") {
        base.to_string()
    } else {
        anyhow::bail!("api base url must start with http://, https://, ws://, or wss://");
    };

    Ok(format!(
        "{}/api/ws/pair?token={token}",
        scheme_fixed.trim_end_matches('/')
    ))
}

#[cfg(test)]
#[path = "ws_test.rs"]
mod ws_test;
