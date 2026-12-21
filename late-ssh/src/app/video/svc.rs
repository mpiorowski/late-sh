//! The watch modal's orchestration: the gate deciding player or setup box,
//! the pair sends to the paired CLI, where each source's position comes
//! from and goes back to, and the one place a watch's story is logged and
//! counted. The modal itself (`state.rs`) is pure; everything that leaves
//! the session goes through here.

use std::time::Instant;

use chrono::Utc;
use late_core::models::user::TerminalImagesMode;
use uuid::Uuid;

use super::state::{
    LiveTicket, Player, SetupInputs, StreamAsk, StreamKeys, StreamSwitch, WatchOutcome,
    WatchRequest, WatchSource,
};
use crate::app::audio::client_state::Capability;
use crate::app::common::primitives::Banner;
use crate::app::files::terminal_image::TerminalImageProtocol;
use crate::app::state::App;
use crate::metrics;
use crate::paired_clients::{PairControlMessage, StreamSound, VideoControl, VideoReport};

/// Why a live play was given up on.
#[derive(Clone, Copy, Debug)]
enum LostCause {
    /// No `video_state` for `WATCH_LOST_AFTER`.
    Silent,
    /// A send reached no paired CLI advertising `video`.
    Unreachable,
}

/// What a watch press opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Watched {
    Player,
    /// This session cannot play it: the setup box naming what is missing.
    Setup,
}

/// A watch press (`w` on a News story, Enter or a click on a YouTube link
/// in chat): the player when this session can play (`can_play`), the
/// setup box naming what is missing otherwise.
pub(crate) fn watch(app: &mut App, request: WatchRequest) -> Watched {
    match can_play(app) {
        true => {
            play(app, request);
            Watched::Player
        }
        false => {
            close(app);
            let inputs = setup_inputs(app);
            app.video.open_setup(&request.url, &inputs);
            record(app, &request.source, None, WatchOutcome::Setup);
            Watched::Setup
        }
    }
}

/// Who asked for a stream: the user (a command is told when it cannot
/// play, a key stays quiet), or the room coming on screen, which stays
/// quiet about it too.
#[derive(Clone, Copy)]
enum Asked {
    By(StreamAsk),
    Auto,
}

/// A bare `/watch`, the session's stream switch by its older name; F4 and
/// F5 do the same and more. While a stream plays (seen in a chat pane, or
/// only heard) it stops it and turns the switch off: no stream room plays
/// by itself until one is asked for again. Typed in a live stream's room
/// with nothing playing, it plays that stream now, with a picture.
pub(crate) fn toggle_stream(app: &mut App, room_here: Option<Uuid>) {
    match (app.video.playing_stream_room(), room_here) {
        (Some(_), _) => stop_stream(app),
        (None, Some(room_id)) => start_stream(app, room_id, Asked::By(StreamAsk::Command)),
        (None, None) => {
            app.banner = Some(Banner::error(
                "Usage: /watch @user, or /watch inside a live stream room",
            ));
        }
    }
}

/// The stream is stopped: the player goes, and no stream room plays by
/// itself until one is asked for (F4, F5 or `/watch` in a live stream's
/// room).
fn stop_stream(app: &mut App) {
    close(app);
    app.video.set_streams(StreamSwitch::Off);
    app.banner = Some(Banner::info(
        "Stream off. F4 or F5 in a live stream room brings it back.",
    ));
}

/// What the stream row tells this session about F4 and F5: the same
/// reading of the player and the gate that the two keys act on.
pub(crate) fn stream_keys(app: &App) -> StreamKeys {
    match (app.video.playing_stream_room(), can_play_stream(app)) {
        (Some(_), _) => StreamKeys::Playing(sound_switch(app)),
        (None, true) => StreamKeys::Stopped,
        (None, false) => StreamKeys::Unavailable,
    }
}

/// F4. On a stream the chat pane seated last frame, its picture there
/// takes the next step: small, mid, full, off (`State::cycle_picture`). A
/// stream left with its picture off and the house music for sound, in its
/// own room, is stopped: nothing of it reaches the user (`stop_unreached`).
/// With no stream playing, in a live stream's room, it plays that one
/// with a picture.
pub(crate) fn cycle_picture(app: &mut App) {
    match (
        app.video.playing_stream_room(),
        app.video.stream_row_drawn().get(),
    ) {
        (Some(_), _) => {
            let Some((place, picture)) = app.video.cycle_picture() else {
                return;
            };
            metrics::record_stream_picture_switch(place, picture);
            tracing::info!(?place, ?picture, "stream picture switched");
            stop_unreached(app);
        }
        (None, Some(room_id)) => start_stream(app, room_id, Asked::By(StreamAsk::Picture)),
        (None, None) => {}
    }
}

/// F4 or F5 left the stream out of sight and out of hearing in its own
/// room: that is leaving it, so it stops like a `/watch` would stop it.
/// True when it did.
fn stop_unreached(app: &mut App) -> bool {
    let unreached = app.video.unreached_stream();
    if unreached {
        stop_stream(app);
    }
    unreached
}

/// What a stream playing here sounds like, when F5 can switch it: a
/// stream plays, seen or only heard, and the paired CLI advertises
/// `stream_sound`. `None` otherwise, and the hints say nothing about F5.
pub(crate) fn sound_switch(app: &App) -> Option<StreamSound> {
    app.video.playing_stream_room()?;
    let switchable = app
        .paired_client_registry
        .as_ref()
        .is_some_and(|registry| registry.has_cli_with(&app.session_token, Capability::StreamSound));
    match switchable {
        true => Some(app.video.sound()),
        false => None,
    }
}

/// F5, from any page while a stream plays here: its own audio, or the
/// house music instead (`sound_switch`). The choice lasts for the session.
/// The house music over a stream whose picture is off in its own room
/// stops it (`stop_unreached`). With no stream playing, in a live stream's
/// room, it plays that one with its own sound.
pub(crate) fn toggle_sound(app: &mut App) {
    match (
        app.video.playing_stream_room(),
        app.video.stream_row_drawn().get(),
    ) {
        (Some(_), _) => switch_sound(app),
        (None, Some(room_id)) => start_stream(app, room_id, Asked::By(StreamAsk::Sound)),
        (None, None) => {}
    }
}

fn switch_sound(app: &mut App) {
    if sound_switch(app).is_none() {
        return;
    }
    let message = app.video.toggle_sound();
    let sound = app.video.sound();
    metrics::record_stream_sound_switch(sound);
    tracing::info!(?sound, "stream sound switched");
    if stop_unreached(app) {
        return;
    }
    let Some(message) = message else {
        return;
    };
    let delivered = app.paired_client_registry.as_ref().is_some_and(|registry| {
        registry.send_control_to_stream_sound_cli(&app.session_token, message)
    });
    lose_unless(app, delivered);
}

/// Every tick: the live stream room on screen (the one whose stream row
/// the chat pane's last frame drew) plays its stream by itself, taking
/// over from the stream of another room. Not with the switch off, not under a modal
/// (a video, a setup box, help), not twice for a stream that is already
/// open here, and not for a session that cannot play one.
pub(crate) fn auto_watch(app: &mut App) {
    let drawn = app.video.stream_row_drawn().get();
    let Some(room_id) = app.video.may_auto_start(drawn) else {
        return;
    };
    if app.video.stream_room() == Some(room_id)
        || app.foreground_overlay_open()
        || !can_play_stream(app)
    {
        return;
    }
    start_stream(app, room_id, Asked::Auto);
    if app.video.stream_room() != Some(room_id) {
        app.video.decline_auto(room_id);
    }
}

/// Play `room_id`'s stream in the player, received by the paired CLI
/// itself. The one place a stream starts, so every way of asking for one
/// meets the same rules. A session whose CLI cannot play it gets one line
/// pointing at the browser when it typed the command, and nothing else: it
/// either plays here or it does not. A key says nothing when it cannot,
/// and does nothing under a modal: the room behind a video or the help is
/// not the page the key was pressed on. An ask that passes turns the
/// session's switch on and brings back what it asked for
/// (`State::asked`).
fn start_stream(app: &mut App, room_id: Uuid, asked: Asked) {
    let refuse = |app: &mut App, message: &str| match asked {
        Asked::By(StreamAsk::Command) => app.banner = Some(Banner::error(message)),
        Asked::By(StreamAsk::Picture | StreamAsk::Sound) | Asked::Auto => {}
    };
    match (asked, app.foreground_overlay_open()) {
        (Asked::By(StreamAsk::Picture | StreamAsk::Sound), true) => return,
        (Asked::By(StreamAsk::Picture | StreamAsk::Sound), false)
        | (Asked::By(StreamAsk::Command) | Asked::Auto, _) => {}
    }
    if !can_play_stream(app) {
        refuse(
            app,
            "Can't play streams in this terminal. Watch in your browser with /watch @user.",
        );
        return;
    }
    match asked {
        Asked::By(ask) => app.video.asked(ask),
        Asked::Auto => {}
    }
    let watcher_id = format!("cli-{}", app.presence.session_id());
    let viewer_voice_channel = app.voice.current_room(app.user_id);
    let watch = match app
        .stream_service
        .cli_watch(room_id, &watcher_id, viewer_voice_channel)
    {
        Ok(Some(watch)) => watch,
        Ok(None) => {
            refuse(app, "This stream is not live right now.");
            return;
        }
        Err(error) => {
            late_core::error_span!(
                "stream_watch_ticket_failed",
                error = ?error,
                room_id = %room_id,
                "failed to mint a stream watch ticket for the paired cli"
            );
            refuse(app, "Couldn't open the stream.");
            return;
        }
    };
    // A streamer in their own room is not played their own stream back
    // unasked: it would be their sound again, a moment late.
    match (asked, watch.streamer_id == app.user_id) {
        (Asked::Auto, true) => return,
        (Asked::Auto, false) | (Asked::By(_), _) => {}
    }
    app.stream_service
        .note_viewer_in_room(room_id, app.user_id, &app.username);
    play(
        app,
        WatchRequest {
            source: WatchSource::LiveStream(LiveTicket {
                room_id,
                stream_id: watch.stream_id,
                watcher_id,
                livekit_url: watch.livekit_url,
                token: watch.token,
                voices: watch.voices,
            }),
            url: watch.watch_url,
            title: watch.title,
            author: watch.streamer_username,
            shared_at: Utc::now(),
        },
    );
}

/// Open the player on `request`, for a caller that checked `can_play`. It
/// resumes where the video's source last left it: a News story on the
/// reader's row, a chat link where this session left it.
pub(crate) fn play(app: &mut App, request: WatchRequest) {
    close(app);
    let resume_from = match &request.source {
        WatchSource::NewsArticle(article_id) => app.chat.news.watch_position(*article_id),
        WatchSource::ChatLink => app.video.link_position(&request.url),
        WatchSource::LiveStream(_) => None,
    };
    let source = request.source.clone();
    let play_id = app.video.open_player(request, resume_from, Instant::now());
    record(app, &source, Some(play_id), WatchOutcome::Opened);
}

/// Both gates: a paired CLI that can play (it sits in the terminal and
/// already checked it, tmux included; the server's image detection maps
/// WezTerm to iTerm2 and is no witness here), and the Tweaks "Terminal
/// images" row not `Off`, the user's one way to keep graphics out.
pub(crate) fn can_play(app: &App) -> bool {
    let video_cli = app
        .paired_client_registry
        .as_ref()
        .is_some_and(|registry| registry.has_cli_with(&app.session_token, Capability::Video));
    let images_on = match app.profile_state.profile().terminal_images {
        TerminalImagesMode::Auto | TerminalImagesMode::Sixel => true,
        TerminalImagesMode::Off => false,
    };
    video_cli && images_on
}

/// The same two gates for a live stream, against the `video_stream`
/// capability: a CLI new enough to receive a stream itself, with everything
/// a video needs but yt-dlp.
fn can_play_stream(app: &App) -> bool {
    let stream_cli = app
        .paired_client_registry
        .as_ref()
        .is_some_and(|registry| registry.has_cli_with(&app.session_token, Capability::VideoStream));
    let images_on = match app.profile_state.profile().terminal_images {
        TerminalImagesMode::Auto | TerminalImagesMode::Sixel => true,
        TerminalImagesMode::Off => false,
    };
    stream_cli && images_on
}

fn setup_inputs(app: &App) -> SetupInputs {
    let images = app.profile_state.profile().terminal_images;
    SetupInputs {
        cli: app
            .paired_client_registry
            .as_ref()
            .and_then(|registry| registry.cli_state(&app.session_token)),
        protocol: match images {
            TerminalImagesMode::Auto | TerminalImagesMode::Off => app.detected_image_protocol,
            TerminalImagesMode::Sixel => Some(TerminalImageProtocol::Sixel),
        },
        multiplexer_term: app.multiplexer_term,
        windows_terminal: app.windows_terminal,
        images_off: match images {
            TerminalImagesMode::Off => true,
            TerminalImagesMode::Auto | TerminalImagesMode::Sixel => false,
        },
    }
}

/// Close the modal (Esc, `[x]`, a page change, another modal, the
/// session's end). What a closing player leaves goes back to its source:
/// News stores it on the reader's row, a chat link keeps it for the
/// session. Closing is state only: the next draw's `sync` sends the stop.
pub(crate) fn close(app: &mut App) {
    let Some(closed) = app.video.close() else {
        return;
    };
    match closed.source {
        WatchSource::NewsArticle(article_id) => {
            app.chat.news.remember_watch(article_id, closed.memory);
        }
        WatchSource::ChatLink => app.video.remember_link(closed.url, closed.memory),
        WatchSource::LiveStream(_) => {}
    }
}

/// Take the player off the page: Esc and `[x]` in it, a page change,
/// another modal opening. A full-screen stream goes back to the chat pane
/// and plays on (F4 and F5 are what stop a stream), and one already there
/// is left alone; anything else closes.
pub(crate) fn dismiss(app: &mut App) {
    let back_in_room = app.video.player_mut().is_some_and(Player::back_inline);
    if !back_in_room && app.video.modal().is_some() {
        close(app);
    }
}

/// A key in the player, relayed to mpv while it is up.
pub(crate) fn send_control(app: &mut App, control: VideoControl) {
    let Some(message) = app
        .video
        .player_mut()
        .and_then(|player| player.control(control))
    else {
        return;
    };
    deliver(app, message);
}

/// After every draw: tell the CLI what the drawn player wants (a play, a
/// move after `f` or a resize, a stop once it closed).
pub(crate) fn sync(app: &mut App) {
    // A stream that stopped playing and is not on screen has nothing left
    // to say. One that plays stays: its picture is hidden instead.
    if app.video.unseen_dead_stream() {
        close(app);
    }
    for message in app.video.cli_messages() {
        deliver(app, message);
    }
}

/// The SSH session is ending: stop whatever the CLI is playing for it.
pub(crate) fn end_session(app: &mut App) {
    close(app);
    sync(app);
}

/// One `video_state` from the paired CLI. A report for any play but the
/// open one is late and dropped. Every fifteen seconds of a News story's
/// play the position is saved (`Player::checkpoint`), so a session that
/// drops still resumes close to where it was.
pub(crate) fn apply_report(app: &mut App, play_id: u64, report: &VideoReport) {
    let now = Instant::now();
    let Some(player) = app
        .video
        .player_mut()
        .filter(|player| player.play_id() == play_id)
    else {
        tracing::debug!(play_id, "dropping video state for a play no longer open");
        return;
    };
    let source = player.source().clone();
    let outcome = player.apply(report, now);
    match (&source, player.checkpoint(now)) {
        (WatchSource::NewsArticle(article_id), Some(position)) => {
            app.chat.news.save_watch_position(*article_id, position);
        }
        // A chat link's position lives as long as the session; the close
        // keeps it. A live stream has none.
        (WatchSource::ChatLink | WatchSource::LiveStream(_), Some(_))
        | (
            WatchSource::NewsArticle(_) | WatchSource::ChatLink | WatchSource::LiveStream(_),
            None,
        ) => {}
    }
    let Some(outcome) = outcome else {
        return;
    };
    // The CLI's reason is for the log only, never shown raw.
    if let VideoReport::Failed { message } = report {
        late_core::error_span!(
            "video_watch_failed",
            play_id,
            ?source,
            message = %message,
            "paired cli could not play the video"
        );
    }
    record(app, &source, Some(play_id), outcome);
}

/// The world tick: a play the CLI went quiet on is lost, and a live
/// stream's player heartbeats once a second, which keeps this viewer in the
/// stream's watcher count and is how the player learns the stream is over.
/// The same second tells the CLI when the viewer joined or left the
/// stream's voice channel, so the room's voices never play twice or not at
/// all. True while a player is up, once a second, so a status that changed
/// outside a draw (a send that reached nobody) repaints.
pub(crate) fn tick(app: &mut App, now: Instant, one_hz: bool) -> bool {
    let Some(player) = app.video.player_mut() else {
        return false;
    };
    // The source is cloned only for an outcome to log and count: this runs
    // at the world tick's rate, and a live stream's source carries its
    // ticket.
    let play_id = player.play_id();
    if let Some(outcome) = player.expire(now) {
        let source = player.source().clone();
        lost(&source, play_id, LostCause::Silent);
        record(app, &source, Some(play_id), outcome);
        return true;
    }
    match (player.source(), one_hz) {
        (WatchSource::LiveStream(ticket), true) => {
            let live = app
                .stream_service
                .watch_heartbeat(&ticket.stream_id, &ticket.watcher_id);
            let voices = app
                .stream_service
                .cli_voices(ticket.room_id, app.voice.current_room(app.user_id));
            match (live, voices) {
                (true, Some(voices)) => {
                    if let Some(message) = player.set_voices(voices) {
                        deliver(app, message);
                    }
                }
                (true, None) => {}
                // A stream that is over leaves nothing to look at: the
                // player goes, inline or full screen, and one line says why.
                (false, _) => {
                    if let Some(outcome) = player.end() {
                        let source = player.source().clone();
                        record(app, &source, Some(play_id), outcome);
                        close(app);
                        app.banner = Some(Banner::info("The stream ended."));
                    }
                }
            }
        }
        (WatchSource::LiveStream(_), false)
        | (WatchSource::NewsArticle(_) | WatchSource::ChatLink, _) => {}
    }
    one_hz
}

fn deliver(app: &mut App, message: PairControlMessage) {
    let delivered = app
        .paired_client_registry
        .as_ref()
        .is_some_and(|registry| registry.send_control_to_video_cli(&app.session_token, message));
    lose_unless(app, delivered);
}

/// A control no CLI took means the pairing is gone: the play is lost at
/// once, not when the silence deadline finds it.
fn lose_unless(app: &mut App, delivered: bool) {
    if delivered {
        return;
    }
    let Some(player) = app.video.player_mut() else {
        return;
    };
    let (source, play_id) = (player.source().clone(), player.play_id());
    if let Some(outcome) = player.lose() {
        lost(&source, play_id, LostCause::Unreachable);
        record(app, &source, Some(play_id), outcome);
    }
}

fn lost(source: &WatchSource, play_id: u64, cause: LostCause) {
    match cause {
        LostCause::Silent => late_core::error_span!(
            "video_watch_lost",
            play_id,
            ?source,
            "no video state from the paired cli for 10s"
        ),
        LostCause::Unreachable => late_core::error_span!(
            "video_watch_lost",
            play_id,
            ?source,
            "no paired cli with video took the video control"
        ),
    }
}

/// Count an outcome and log the ones without a cause of their own.
fn record(app: &mut App, source: &WatchSource, play_id: Option<u64>, outcome: WatchOutcome) {
    metrics::record_video_watch(source, outcome);
    match outcome {
        WatchOutcome::Opened => tracing::info!(?play_id, ?source, "video opened"),
        WatchOutcome::Setup => tracing::info!(?source, "video watch opened the setup box"),
        WatchOutcome::Played => tracing::info!(?play_id, ?source, "video playing"),
        WatchOutcome::Ended => tracing::info!(?play_id, ?source, "video ended"),
        // Logged with the CLI's reason by `apply_report`.
        WatchOutcome::Failed => {
            app.banner = Some(Banner::error("Couldn't play the video."));
        }
        // Logged with its cause by `lost`.
        WatchOutcome::Lost => {}
    }
}
