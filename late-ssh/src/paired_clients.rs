use late_core::MutexRecover;
use late_core::models::user::{AudioSource, RadioStation};
use late_core::models::user_ssh_key::KeyAudio;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::mpsc::Sender;
use uuid::Uuid;

use crate::app::audio::client_state::{Capability, ClientAudioState, ClientKind, YoutubePlayer};
use crate::app::audio::stations;
use crate::metrics;

// Multiplexed outbound channel to every paired client for a given SSH session
// token. Carries audio control (mute/volume/source) and clipboard fan-out.
//
// Paired clients are the native CLI and the CLI's own embedded webview helper.
// Browser pairing is gone, so there is no surface arbitration left: the source
// alone decides who is audible.
// - CLI plays a direct stream when the user's source is Icecast or Radio.
// - The webview helper plays YouTube when the user's source is YouTube.

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum PairControlMessage {
    ToggleMute,
    VolumeUp,
    VolumeDown,
    /// Absolute mute/volume writes, relayed from a paired client's own
    /// `set_muted`/`set_volume` pair-WS events (a desktop MPRIS widget, media
    /// keys). Absolute rather than a toggle so every paired client converges
    /// on the same state even if one of them had drifted.
    SetMuted {
        muted: bool,
    },
    SetVolume {
        volume_percent: u8,
    },
    /// Ask a capable CLI to read its clipboard image. `request_id` is echoed
    /// back in the `clipboard_image`/`clipboard_image_failed` payload so a
    /// late response to a timed-out request can't satisfy a newer one. Old
    /// CLIs ignore the field and echo nothing; the server then falls back to
    /// token-level matching.
    RequestClipboardImage {
        request_id: u64,
    },
    /// Per-user setting: tell paired clients which audio source the user wants
    /// to hear. Server is the source of truth (persisted in
    /// `users.settings.audio_source`). The CLI gates its direct-stream decoder
    /// on this and starts or stops its embedded webview helper for YouTube.
    ///
    /// There is no surface-arbitration flag here anymore. Browser pairing is
    /// gone, so the audible surface follows straight from the source: the CLI
    /// owns direct streams, the webview helper owns YouTube.
    SetPlaybackSource {
        source: AudioSource,
        #[serde(skip_serializing_if = "Option::is_none")]
        stream_url: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        station: Option<String>,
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
    /// Ask a capable CLI to open a URL in the user's default browser. Sent
    /// for `/watch @user` and `/golive` so the stream page lands where the
    /// browser already is; raw SSH sessions get a QR modal instead.
    OpenUrl {
        url: String,
    },
    /// Play a News video in the rectangle the TUI reserved, in 0-based
    /// terminal cells. Only CLIs advertising `video` get it. `play_id` is a
    /// per-session counter tying every later message to this play, so a
    /// stale one on either side is dropped. `start_s` is where to begin:
    /// zero for the top, the saved position for a resume.
    VideoPlay {
        play_id: u64,
        url: String,
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
        start_s: u64,
    },
    /// Play a live stream in the rectangle the TUI reserved: the CLI joins
    /// the stream's LiveKit room with this subscribe-only ticket and shows
    /// what it receives. Only CLIs advertising `video_stream` get it; the
    /// play's later `video_place`, `video_control` and `video_stop` are the
    /// same ones a video uses. `voices` is whether the CLI plays the room's
    /// voices too (false when the viewer already hears them in voice).
    /// `sound` is what plays besides them: the stream's own audio, or the
    /// house music with the stream's audio dropped.
    VideoPlayStream {
        play_id: u64,
        livekit_url: String,
        token: String,
        voices: bool,
        sound: StreamSound,
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
    },
    /// The play's rectangle moved (Window/Full, a resize).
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
    /// A live stream's picture comes off the terminal and the stream plays
    /// on, heard and not seen; the next `VideoPlace` brings it back.
    VideoHide {
        play_id: u64,
    },
    /// Whether a playing live stream plays the room's voices changed: the
    /// viewer joined (`false`) or left (`true`) the stream's voice channel.
    VideoVoices {
        play_id: u64,
        voices: bool,
    },
    /// F5 switched what a playing live stream sounds like. Only CLIs
    /// advertising `stream_sound` get it.
    VideoSound {
        play_id: u64,
        sound: StreamSound,
    },
    VideoStop {
        play_id: u64,
    },
    /// Where the YouTube queue's picture goes: the music tile's seat, in
    /// 0-based terminal cells (`audio/picture.rs`). The play is the CLI's
    /// own, so there is no `play_id`; only the one CLI that plays the queue
    /// through mpv and advertises `queue_picture` gets it.
    QueuePlace {
        left: u16,
        top: u16,
        cols: u16,
        rows: u16,
    },
    /// The queue's picture has no seat any more; its sound plays on.
    QueueHide,
    /// Drain handoff (`app/handoff`): this pod is going away, so the CLI
    /// dials the new one and sends `resume` back verbatim as the
    /// `LATE_RESUME` env. Only CLIs advertising `reconnect` get it.
    Reconnect {
        resume: String,
    },
}

/// A key the watch modal relays to the CLI's mpv.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VideoControl {
    TogglePause,
    SeekBack,
    SeekForward,
    /// Shift and the arrows: a minute.
    SeekBackFar,
    SeekForwardFar,
    /// `0` or Home: back to the top, for a resumed play the user would
    /// rather rewatch.
    Restart,
    /// mpv's own mute, not the house mute.
    ToggleMute,
}

/// What a live stream playing in the terminal sounds like, besides the
/// room's voices, which follow their own rule (`voices`). F5 switches it.
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StreamSound {
    /// The stream's own audio; the house music is silenced.
    #[default]
    Stream,
    /// The house music plays on; the stream's own audio is dropped.
    Music,
}

/// One `video_state` a paired CLI reported, parsed from the wire's
/// `state` tag. `Ended`, `Failed` and `Stopped` are final: mpv is gone.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum VideoReport {
    Starting,
    Playing {
        position_s: u64,
        /// `None` for a live stream.
        duration_s: Option<u64>,
    },
    Paused {
        position_s: u64,
        duration_s: Option<u64>,
    },
    Ended,
    /// The reason is for the log only, never shown to the user.
    Failed {
        message: String,
    },
    /// Answers a `video_stop` once mpv is gone.
    Stopped,
}

/// Capacity of each paired client's outbound control queue. Control messages
/// are small state replays; a client that stops reading gets newest-dropped
/// behavior instead of an unbounded queue and re-syncs on reconnect.
pub const PAIR_CONTROL_QUEUE_CAP: usize = 64;
/// Max concurrent paired sockets per session token. A legitimate pairing is a
/// CLI plus its webview helper, with headroom for a reconnect overlapping a
/// stale entry; anything past this is a leak or an amplifier (one free SSH
/// token used to be an unbounded socket mint).
pub const MAX_PAIRED_CLIENTS_PER_TOKEN: usize = 8;

/// What became of a control sent to one registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlDelivery {
    Sent,
    /// The socket's control channel is full: worth saying again.
    Full,
    /// No such registration, or its socket closed.
    Gone,
}

/// The CLI socket that draws the queue's picture (`queue_picture_cli`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueuePictureCli {
    pub registration_id: u64,
    pub muted: bool,
}

#[derive(Clone)]
pub struct PairedClientRegistry {
    clients: Arc<Mutex<HashMap<String, Vec<PairControlEntry>>>>,
    next_id: Arc<AtomicU64>,
    icecast_base_url: Arc<String>,
    /// Tokens with an outstanding `RequestClipboardImage`, mapped to that
    /// request's id. Inbound clipboard payloads are dropped unless their
    /// token holds a slot here (so a rogue paired client cannot queue
    /// multi-MB images into the session channel), and an echoed id that
    /// doesn't match the slot is a late answer to an older, timed-out
    /// request and is dropped too.
    clipboard_requests: Arc<Mutex<HashMap<String, u64>>>,
    next_clipboard_request_id: Arc<AtomicU64>,
    /// Per-session audio bookkeeping that has to outlive the individual
    /// sockets. Retired by `forget_session` when the SSH session ends.
    session_audio: Arc<Mutex<HashMap<String, SessionAudio>>>,
}

/// What the server remembers about one SSH session's audio, across pair-WS
/// reconnects.
#[derive(Default)]
struct SessionAudio {
    /// True once the session's stored device audio has been pushed at a
    /// paired client. The stored value describes what the CLI *process*
    /// should start with, and one SSH session token is one CLI process, so it
    /// is applied once per token and never again: a pair-WS reconnect
    /// mid-session (a network change, an ingress restart) reports the state
    /// the session is already running with, and re-aligning it there is how a
    /// muted session used to get unmuted behind the user's back.
    alignment_applied: bool,
    /// Last mute/volume written to this device's key row. Kept so the
    /// periodic `client_state` reports do not rewrite an unchanged value on
    /// every heartbeat; only a real change costs a DB write.
    persisted: Option<KeyAudio>,
    /// The YouTube player the session's CLI last reported. Kept here so a
    /// pair-WS reconnect saying the same again is not counted as a change.
    youtube_player: Option<YoutubePlayer>,
}

#[derive(Clone)]
struct PairControlEntry {
    registration_id: u64,
    tx: Sender<PairControlMessage>,
    state: ClientAudioState,
    usage_total_recorded: bool,
    user_id: Uuid,
    audio_source: AudioSource,
    radio_station: RadioStation,
    /// What this socket's CLI plays the YouTube queue through, from its
    /// `youtube_player` event. On the entry and not in `state`: every
    /// `client_state` report replaces `state` whole.
    youtube_player: Option<YoutubePlayer>,
}

impl PairedClientRegistry {
    pub fn new(icecast_base_url: impl Into<String>) -> Self {
        Self {
            clients: Arc::default(),
            next_id: Arc::default(),
            icecast_base_url: Arc::new(icecast_base_url.into()),
            clipboard_requests: Arc::default(),
            next_clipboard_request_id: Arc::default(),
            session_audio: Arc::default(),
        }
    }

    /// Returns `None` when the token already holds
    /// [`MAX_PAIRED_CLIENTS_PER_TOKEN`] live entries; the caller must close
    /// the socket instead of pairing it.
    pub fn register(
        &self,
        token: String,
        tx: Sender<PairControlMessage>,
        user_id: Uuid,
        audio_source: AudioSource,
    ) -> Option<u64> {
        let registration_id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let mut clients = self.clients.lock_recover();
        let entries = clients.entry(token.clone()).or_default();
        if entries.len() >= MAX_PAIRED_CLIENTS_PER_TOKEN {
            return None;
        }
        tracing::info!(
            token_hint = %token_hint(&token),
            registration_id,
            prior_entries = entries.len(),
            "registered paired client session"
        );
        entries.push(PairControlEntry {
            registration_id,
            tx,
            state: ClientAudioState::default(),
            usage_total_recorded: false,
            user_id,
            audio_source,
            radio_station: RadioStation::default(),
            youtube_player: None,
        });
        Some(registration_id)
    }

    /// Remove the matching entry. The API disconnect path replays playback
    /// source afterward so remaining clients react to CLI presence changes.
    pub fn unregister_if_match(&self, token: &str, registration_id: u64) {
        let mut clients = self.clients.lock_recover();
        let Some(entries) = clients.get_mut(token) else {
            return;
        };
        let Some(position) = entries
            .iter()
            .position(|entry| entry.registration_id == registration_id)
        else {
            return;
        };
        let removed = entries.remove(position);
        if let Some((ssh_mode, platform)) = removed.state.cli_usage_labels() {
            metrics::add_cli_pair_active(-1, ssh_mode, platform);
        }
        tracing::info!(
            token_hint = %token_hint(token),
            registration_id,
            removed_kind = ?removed.state.client_kind,
            "unregistered paired client session"
        );
        if entries.is_empty() {
            clients.remove(token);
            self.clipboard_requests.lock_recover().remove(token);
        }
    }

    /// Broadcast a control message to every paired client of `token`. Returns
    /// the number of entries that accepted the message.
    pub fn send_control(&self, token: &str, msg: PairControlMessage) -> bool {
        self.send_control_filter(token, msg, |_| true) > 0
    }

    /// Send a voice control message to native CLIs on `token` that advertise
    /// voice support. The webview helper and older CLIs are skipped.
    pub fn send_control_to_voice_cli(&self, token: &str, msg: PairControlMessage) -> bool {
        self.send_control_filter(token, msg, |state| state.supports(Capability::Voice)) > 0
    }

    /// Deliver to the first paired CLI advertising the `open_url`
    /// capability. Returns whether anyone got it, so callers can fall back
    /// to a QR modal for raw SSH sessions.
    pub fn send_control_to_open_url_cli(&self, token: &str, msg: PairControlMessage) -> bool {
        self.send_control_filter(token, msg, |state| state.supports(Capability::OpenUrl)) > 0
    }

    /// Deliver a video control to the paired CLIs on `token` advertising
    /// `video` or `video_stream` (the player's gate already checked the one
    /// its source needs). The webview helper never gets one. Returns
    /// whether anyone did, so the watch modal can tell a dead pairing at
    /// once.
    pub fn send_control_to_video_cli(&self, token: &str, msg: PairControlMessage) -> bool {
        self.send_control_filter(token, msg, |state| {
            state.supports(Capability::Video) || state.supports(Capability::VideoStream)
        }) > 0
    }

    /// Deliver a stream's sound switch (`VideoSound`) to the paired CLIs
    /// on `token` advertising `stream_sound`: the ones F5's gate counted.
    /// An older CLI playing the same stream cannot act on it, so it is
    /// neither sent one nor counted. Returns whether anyone got it.
    pub fn send_control_to_stream_sound_cli(&self, token: &str, msg: PairControlMessage) -> bool {
        self.send_control_filter(token, msg, |state| state.supports(Capability::StreamSound)) > 0
    }

    /// Deliver a drain handoff to the paired CLIs on `token` advertising
    /// `reconnect`. Returns whether anyone got it; `false` leaves the session
    /// on the update banner, the path plain SSH and older CLIs take.
    pub fn send_control_to_reconnect_cli(&self, token: &str, msg: PairControlMessage) -> bool {
        self.send_control_filter(token, msg, |state| state.supports(Capability::Reconnect)) > 0
    }

    /// Deliver to one paired socket of `token`, by its registration: the
    /// queue's picture seat belongs to exactly the CLI `queue_picture_cli`
    /// named. Logs nothing: the caller knows whether a miss is worth a line
    /// and whether it says it again.
    pub fn send_control_to_registration(
        &self,
        token: &str,
        registration_id: u64,
        msg: PairControlMessage,
    ) -> ControlDelivery {
        let tx = {
            let clients = self.clients.lock_recover();
            clients.get(token).and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.registration_id == registration_id)
                    .map(|entry| entry.tx.clone())
            })
        };
        let Some(tx) = tx else {
            return ControlDelivery::Gone;
        };
        match tx.try_send(msg) {
            Ok(()) => ControlDelivery::Sent,
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => ControlDelivery::Full,
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => ControlDelivery::Gone,
        }
    }

    /// Record the YouTube player a paired CLI reported. Returns whether it
    /// is news for the session: a reconnect repeating the last report is
    /// not. `false` too when the socket is already gone.
    pub fn set_youtube_player(
        &self,
        token: &str,
        registration_id: u64,
        player: YoutubePlayer,
    ) -> bool {
        {
            let mut clients = self.clients.lock_recover();
            let Some(entry) = clients.get_mut(token).and_then(|entries| {
                entries
                    .iter_mut()
                    .find(|entry| entry.registration_id == registration_id)
            }) else {
                return false;
            };
            entry.youtube_player = Some(player);
        }
        let mut sessions = self.session_audio.lock_recover();
        let session = sessions.entry(token.to_string()).or_default();
        let changed = session.youtube_player != Some(player);
        session.youtube_player = Some(player);
        changed
    }

    /// The paired socket the queue's picture belongs to: the session's
    /// latest CLI entry, when it advertises `queue_picture` and plays the
    /// queue through mpv. With its mute, since a muted CLI runs no mpv and
    /// draws nothing until it unmutes. Its `registration_id`, so the seat
    /// goes to that socket alone and a re-registered CLI reads as a new
    /// one. Never an older socket behind it, and never `snapshot`, which
    /// prefers a webview entry.
    pub fn queue_picture_cli(&self, token: &str) -> Option<QueuePictureCli> {
        let clients = self.clients.lock_recover();
        let entry = clients
            .get(token)?
            .iter()
            .rev()
            .find(|entry| entry.state.client_kind == ClientKind::Cli)?;
        let draws = entry.state.supports(Capability::QueuePicture)
            && entry.youtube_player == Some(YoutubePlayer::Mpv);
        draws.then_some(QueuePictureCli {
            registration_id: entry.registration_id,
            muted: entry.state.muted,
        })
    }

    /// Re-send each paired entry's cached playback source for `token`.
    pub fn broadcast_playback_source_for_token(&self, token: &str) -> bool {
        let targets: Vec<_> = {
            let clients = self.clients.lock_recover();
            let Some(entries) = clients.get(token) else {
                return false;
            };
            entries
                .iter()
                .map(|entry| playback_target(entry, &self.icecast_base_url))
                .collect()
        };

        let mut delivered = 0;
        for (tx, msg) in targets {
            match tx.try_send(msg) {
                Ok(()) => delivered += 1,
                Err(err) => {
                    tracing::warn!(
                        token_hint = %token_hint(token),
                        error = %try_send_reason(&err),
                        "failed to replay paired playback source"
                    );
                }
            }
        }
        delivered > 0
    }

    /// Send a control message to the paired entries a predicate accepts, e.g.
    /// only those advertising voice support.
    /// Returns the number of entries that accepted the message.
    fn send_control_filter<F>(&self, token: &str, msg: PairControlMessage, mut matches: F) -> usize
    where
        F: FnMut(&ClientAudioState) -> bool,
    {
        let targets: Vec<Sender<PairControlMessage>> = {
            let clients = self.clients.lock_recover();
            clients
                .get(token)
                .map(|entries| {
                    entries
                        .iter()
                        .filter(|entry| matches(&entry.state))
                        .map(|entry| entry.tx.clone())
                        .collect()
                })
                .unwrap_or_default()
        };

        if targets.is_empty() {
            return 0;
        }

        let mut delivered = 0;
        for tx in targets {
            match tx.try_send(msg.clone()) {
                Ok(()) => delivered += 1,
                Err(err) => {
                    tracing::warn!(
                        token_hint = %token_hint(token),
                        error = %try_send_reason(&err),
                        "failed to send paired client control message"
                    );
                }
            }
        }
        delivered
    }

    /// Record a state update for an entry and return its new kind. Pure state
    /// bookkeeping — playback gating lives on the client side (CLI gates on
    /// `audio_source`, the webview helper swaps its player on
    /// `SetPlaybackSource`), so nothing here needs to rebroadcast a source.
    pub fn update_state_and_enforce_mute_policy(
        &self,
        token: &str,
        registration_id: u64,
        new_state: ClientAudioState,
    ) -> Option<ClientKind> {
        let mut clients = self.clients.lock_recover();
        let entries = clients.get_mut(token)?;
        let entry = entries
            .iter_mut()
            .find(|entry| entry.registration_id == registration_id)?;

        let previous_labels = entry.state.cli_usage_labels();
        let new_labels = new_state.cli_usage_labels();

        if previous_labels != new_labels {
            if let Some((ssh_mode, platform)) = previous_labels {
                metrics::add_cli_pair_active(-1, ssh_mode, platform);
            }
            if let Some((ssh_mode, platform)) = new_labels {
                metrics::add_cli_pair_active(1, ssh_mode, platform);
            }
        }

        if !entry.usage_total_recorded
            && let Some((ssh_mode, platform)) = new_labels
        {
            metrics::record_cli_pair_usage(ssh_mode, platform);
            entry.usage_total_recorded = true;
        }

        let new_kind = new_state.client_kind;
        entry.state = new_state;
        Some(new_kind)
    }

    /// Snapshot the state of the most recently registered entry, preferring
    /// the webview helper when one is present. The helper only runs while the
    /// user is on YouTube, and it is then the audible surface, so its
    /// mute/volume is what the music dock should report.
    pub fn snapshot(&self, token: &str) -> Option<ClientAudioState> {
        let clients = self.clients.lock_recover();
        let entries = clients.get(token)?;
        entries
            .iter()
            .rev()
            .find(|entry| entry.state.client_kind == ClientKind::Webview)
            .or_else(|| entries.last())
            .map(|entry| entry.state.clone())
    }

    /// Muted state of the most recently registered CLI entry on `token`, if
    /// any. Used to align a connecting webview helper to the session's
    /// current runtime mute instead of the boot preference: helper respawns
    /// and pair-WS reconnects mid-session must not unmute a muted session.
    pub fn cli_muted(&self, token: &str) -> Option<bool> {
        let clients = self.clients.lock_recover();
        clients
            .get(token)?
            .iter()
            .rev()
            .find(|entry| entry.state.client_kind == ClientKind::Cli)
            .map(|entry| entry.state.muted)
    }

    /// True while this session has never been handed its stored device audio.
    /// The first paired client of the session consumes it (see
    /// `note_alignment_applied`); every later connection on the same token is
    /// a reconnect or a second surface and keeps whatever mute and volume the
    /// session is already running with.
    pub fn audio_alignment_pending(&self, token: &str) -> bool {
        !self
            .session_audio
            .lock_recover()
            .get(token)
            .is_some_and(|audio| audio.alignment_applied)
    }

    /// Record that the stored device audio reached a paired client of `token`.
    /// Called only once the alignment was actually delivered: a failed send
    /// means the socket is dying and the CLI's next attempt still needs it,
    /// otherwise a session that boots silent stays silent.
    pub fn note_alignment_applied(&self, token: &str) {
        self.session_audio
            .lock_recover()
            .entry(token.to_string())
            .or_default()
            .alignment_applied = true;
    }

    /// Claim a device-audio write for `token`, or decline it because the same
    /// value is already stored. Reserving the value under the same lock that
    /// reads it keeps two concurrent reports from both firing a write, and
    /// keeps the CLI's periodic `client_state` heartbeats from rewriting an
    /// unchanged row. Seed with [`note_persisted_audio`] at connect so the
    /// value just read out of the DB is not immediately written back.
    pub fn claim_audio_write(&self, token: &str, audio: KeyAudio) -> bool {
        let mut sessions = self.session_audio.lock_recover();
        let entry = sessions.entry(token.to_string()).or_default();
        if entry.persisted == Some(audio) {
            return false;
        }
        entry.persisted = Some(audio);
        true
    }

    /// Seed what this session believes is already stored, without claiming a
    /// write. Used right after the connect-time read.
    pub fn note_persisted_audio(&self, token: &str, audio: Option<KeyAudio>) {
        self.session_audio
            .lock_recover()
            .entry(token.to_string())
            .or_default()
            .persisted = audio;
    }

    /// Drop everything this registry remembers about a finished SSH session.
    /// Paired-client entries retire themselves when their sockets close;
    /// this covers the token-scoped state that outlives them by design.
    pub fn forget_session(&self, token: &str) {
        self.session_audio.lock_recover().remove(token);
    }

    /// True when a paired CLI on `token` advertises `capability`. Scans
    /// every paired entry, because `snapshot` prefers webview entries for
    /// music UI state.
    pub fn has_cli_with(&self, token: &str, capability: Capability) -> bool {
        let clients = self.clients.lock_recover();
        clients
            .get(token)
            .is_some_and(|entries| entries.iter().any(|entry| entry.state.supports(capability)))
    }

    /// The most recently registered CLI's reported state on `token`, if a
    /// CLI is paired: the watch setup box reads its mode, platform, and
    /// `video_blockers` from it. `None` is a plain SSH session.
    pub fn cli_state(&self, token: &str) -> Option<ClientAudioState> {
        let clients = self.clients.lock_recover();
        clients
            .get(token)?
            .iter()
            .rev()
            .find(|entry| entry.state.client_kind == ClientKind::Cli)
            .map(|entry| entry.state.clone())
    }

    /// Send a clipboard-image request to a paired CLI on `token` that
    /// advertises the capability. Webview entries and capability-less CLIs
    /// are skipped — only one CLI per token can serve the clipboard.
    /// Returns true iff a capable CLI was found and the message queued.
    /// Distinct from `send_control` because the audio-priority `snapshot`
    /// would shadow the CLI entry once the webview helper is paired.
    pub fn request_clipboard_image(&self, token: &str) -> bool {
        let tx = {
            let clients = self.clients.lock_recover();
            clients.get(token).and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry.state.supports(Capability::ClipboardImage))
                    .map(|entry| entry.tx.clone())
            })
        };
        let Some(tx) = tx else {
            return false;
        };
        let request_id = self
            .next_clipboard_request_id
            .fetch_add(1, Ordering::Relaxed)
            + 1;
        if let Err(err) = tx.try_send(PairControlMessage::RequestClipboardImage { request_id }) {
            tracing::warn!(
                token_hint = %token_hint(token),
                error = %try_send_reason(&err),
                "failed to send paired clipboard image request"
            );
            return false;
        }
        self.clipboard_requests
            .lock_recover()
            .insert(token.to_string(), request_id);
        true
    }

    /// Consume the outstanding clipboard request for `token`, if any. Called
    /// by the pair WS handler before it accepts an inbound clipboard image or
    /// failure payload; a `false` return means the payload is unsolicited and
    /// must be dropped. `request_id` is the id the client echoed back (None
    /// from older CLIs that don't echo). An echo for a different id is a late
    /// answer to an already-replaced request: it is refused and the slot
    /// stays armed for the response still owed.
    pub fn take_clipboard_request(&self, token: &str, request_id: Option<u64>) -> bool {
        let mut requests = self.clipboard_requests.lock_recover();
        let Some(&outstanding) = requests.get(token) else {
            return false;
        };
        match request_id {
            Some(echoed) if echoed != outstanding => false,
            _ => {
                requests.remove(token);
                true
            }
        }
    }

    /// Drop the outstanding clipboard request for `token`. Called when the
    /// session-side wait times out, so the slot doesn't stay armed forever
    /// and a late response can't be accepted as if it were fresh.
    pub fn cancel_clipboard_request(&self, token: &str) {
        self.clipboard_requests.lock_recover().remove(token);
    }

    /// Update every entry for `user_id` to the new audio source and push
    /// `SetPlaybackSource` to each. The CLI uses it to gate its direct-stream
    /// decoder and to start or stop its embedded webview helper.
    /// The users who can hear something right now: everyone with at least
    /// one paired client that is not muted. The roll call counts only these
    /// (`app/audio/svc.rs`), since an account with no client, or a muted
    /// one, is on its source and hears nothing.
    pub fn hearing_user_ids(&self) -> HashSet<Uuid> {
        let clients = self.clients.lock_recover();
        clients
            .values()
            .flatten()
            .filter(|entry| !entry.state.muted)
            .map(|entry| entry.user_id)
            .collect()
    }

    pub fn set_audio_source(&self, user_id: Uuid, source: AudioSource) {
        let mut targets = Vec::new();
        {
            let mut clients = self.clients.lock_recover();
            for entries in clients.values_mut() {
                for entry in entries.iter_mut() {
                    if entry.user_id != user_id {
                        continue;
                    }
                    entry.audio_source = source;
                    targets.push(playback_target(entry, &self.icecast_base_url));
                }
            }
        }

        for (tx, msg) in targets {
            if let Err(err) = tx.try_send(msg) {
                tracing::warn!(
                    error = %try_send_reason(&err),
                    "failed to push SetPlaybackSource after audio source change"
                );
            }
        }
    }

    /// Record the user's station on every entry without pushing anything;
    /// the connect path sends the initial `SetPlaybackSource` itself.
    pub fn set_stream_preferences(&self, user_id: Uuid, radio_station: RadioStation) {
        let mut clients = self.clients.lock_recover();
        for entries in clients.values_mut() {
            for entry in entries.iter_mut() {
                if entry.user_id == user_id {
                    entry.radio_station = radio_station;
                }
            }
        }
    }

    /// Update every entry for `user_id` to the new station and push
    /// `SetPlaybackSource` to each, so a radio listener retunes at once.
    pub fn set_radio_station(&self, user_id: Uuid, station: RadioStation) {
        let mut targets = Vec::new();
        {
            let mut clients = self.clients.lock_recover();
            for entries in clients.values_mut() {
                for entry in entries.iter_mut() {
                    if entry.user_id != user_id {
                        continue;
                    }
                    entry.radio_station = station;
                    targets.push(playback_target(entry, &self.icecast_base_url));
                }
            }
        }

        for (tx, msg) in targets {
            if let Err(err) = tx.try_send(msg) {
                tracing::warn!(
                    error = %try_send_reason(&err),
                    "failed to push SetPlaybackSource after stream choice change"
                );
            }
        }
    }
}

fn playback_target(
    entry: &PairControlEntry,
    icecast_base_url: &str,
) -> (Sender<PairControlMessage>, PairControlMessage) {
    (
        entry.tx.clone(),
        playback_message(icecast_base_url, entry.audio_source, entry.radio_station),
    )
}

pub fn playback_message(
    icecast_base_url: &str,
    source: AudioSource,
    radio_station: RadioStation,
) -> PairControlMessage {
    let selection = stations::resolve_stream_selection(icecast_base_url, source, radio_station);
    PairControlMessage::SetPlaybackSource {
        source,
        stream_url: selection.as_ref().map(|selection| selection.url.clone()),
        station: selection.map(|selection| selection.station.to_string()),
    }
}

fn try_send_reason(
    err: &tokio::sync::mpsc::error::TrySendError<PairControlMessage>,
) -> &'static str {
    match err {
        tokio::sync::mpsc::error::TrySendError::Full(_) => "queue full",
        tokio::sync::mpsc::error::TrySendError::Closed(_) => "receiver closed",
    }
}

fn token_hint(token: &str) -> String {
    let prefix: String = token.chars().take(8).collect();
    format!("{prefix}..({})", token.len())
}

#[cfg(test)]
#[path = "paired_clients_test.rs"]
mod paired_clients_test;
