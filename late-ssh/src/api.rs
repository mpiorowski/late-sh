use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{
        ConnectInfo, Path, Query, State as AxumState, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::HeaderMap,
    http::StatusCode,
    middleware::{self},
    response::IntoResponse,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use late_core::api_types::{NowPlayingResponse, StatusResponse, Track};
use late_core::models::user::RadioStation;
use late_core::models::user_ssh_key::{KeyAudio, UserSshKey};
use late_core::telemetry::http_telemetry_middleware;
use late_core::{
    MutexRecover,
    audio::{VIZ_BANDS, VizFrame},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{net::TcpListener, sync::broadcast};
use uuid::Uuid;

use crate::{
    app::audio::{
        client_state::{
            Capability, ClientAudioState, ClientKind, ClientPlatform, ClientSshMode, VideoBlocker,
            YoutubePlayer,
        },
        svc::{AudioMode, PlayerStateReport, QueueItemView},
    },
    app::voice::svc::VoiceClientState,
    metrics,
    paired_clients::VideoReport,
    session::SessionMessage,
    state::{ActiveUsers, State},
};

#[derive(Deserialize)]
struct PairParams {
    token: String,
}

const PAIR_WS_MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const PAIR_SESSION_MESSAGE_TIMEOUT: Duration = Duration::from_millis(250);

/// The spectrum bands a pair client sends. CLIs from before the 16-band
/// analyzer send 8; any other count fails the parse.
#[derive(Deserialize)]
#[serde(untagged)]
enum WireBands {
    Eight([f32; 8]),
    Sixteen([f32; VIZ_BANDS]),
}

/// Stretches an older CLI's 8 bands across [`VIZ_BANDS`], interpolating
/// between neighbours with both ends pinned, so everything past the socket
/// handles one shape.
fn bands_from_wire(bands: WireBands) -> [f32; VIZ_BANDS] {
    match bands {
        WireBands::Sixteen(bands) => bands,
        WireBands::Eight(bands) => std::array::from_fn(|i| {
            let last = bands.len() - 1;
            let position = i as f32 * last as f32 / (VIZ_BANDS - 1) as f32;
            let low = (position.floor() as usize).min(last);
            let high = (low + 1).min(last);
            let t = position - low as f32;
            bands[low] + (bands[high] - bands[low]) * t
        }),
    }
}

/// What a paired CLI's `latency` sample timed. Wire names match
/// `late-cli/src/latency.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireLatencyKind {
    SshRtt,
    Terminal,
}

impl From<WireLatencyKind> for metrics::CliLatencyKind {
    fn from(kind: WireLatencyKind) -> Self {
        match kind {
            WireLatencyKind::SshRtt => Self::SshRtt,
            WireLatencyKind::Terminal => Self::Terminal,
        }
    }
}

/// A CLI latency sample past this is a broken clock or a forged report, not
/// a round trip: the server's own probe gives up at 30 s.
const CLI_LATENCY_MAX: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
#[serde(tag = "event")]
enum WsPayload {
    #[serde(rename = "heartbeat")]
    Heartbeat {},
    #[serde(rename = "viz")]
    Viz {
        position_ms: u64,
        bands: WireBands,
        rms: f32,
    },
    #[serde(rename = "client_state")]
    ClientState {
        client_kind: ClientKind,
        #[serde(default)]
        ssh_mode: ClientSshMode,
        #[serde(default)]
        platform: ClientPlatform,
        /// Wire strings, like `video_blockers` below: `parse_capabilities`
        /// and `parse_video_blockers` read them, so one this server does
        /// not know cannot fail the whole report.
        #[serde(default)]
        capabilities: Vec<String>,
        #[serde(default)]
        video_blockers: Vec<String>,
        muted: bool,
        volume_percent: u8,
    },
    /// Audio control initiated on a paired client (the CLI's desktop MPRIS
    /// surface: a widget's play/pause, media keys, a volume slider). The
    /// server fans it back out to every paired client on the token, exactly
    /// like a TUI keypress, so the CLI, the webview helper, and the music dock
    /// all converge on the same state.
    #[serde(rename = "set_muted")]
    SetMuted { muted: bool },
    #[serde(rename = "set_volume")]
    SetVolume { volume_percent: u8 },
    #[serde(rename = "clipboard_image")]
    ClipboardImage {
        data_base64: String,
        /// Echo of the `request_id` this payload answers. None from older
        /// CLIs that predate the field.
        #[serde(default)]
        request_id: Option<u64>,
    },
    #[serde(rename = "clipboard_image_failed")]
    ClipboardImageFailed {
        message: String,
        #[serde(default)]
        request_id: Option<u64>,
    },
    #[serde(rename = "player_state")]
    PlayerState(PlayerStateReport),
    /// The paired CLI's News video, routed to the session's watch modal.
    #[serde(rename = "video_state")]
    VideoState {
        play_id: u64,
        #[serde(flatten)]
        report: VideoReport,
    },
    #[serde(rename = "voice_state")]
    VoiceState {
        joined: bool,
        #[serde(default)]
        room: Option<String>,
        muted: bool,
        deafened: bool,
        speaking: bool,
    },
    /// One round trip the CLI timed; telemetry only, never routed to the
    /// session.
    #[serde(rename = "latency")]
    Latency { kind: WireLatencyKind, micros: u64 },
    /// Which player the CLI plays the YouTube queue through. Its own event
    /// and not a field of `client_state`, whose reports `PairAudioFlow`
    /// counts as the answers to its alignment. A wire string, so a player
    /// this server does not know cannot fail the parse.
    #[serde(rename = "youtube_player")]
    YoutubePlayer { player: String },
}

/// How many upcoming tracks `/api/listen` exposes. The listen page shows a
/// short "up next" list, not the whole 50-item snapshot.
const PUBLIC_QUEUE_LIMIT: usize = 10;

/// One YouTube track on the public listen route. Deliberately a separate type
/// from `QueueItemView`: this is a published contract, so internal fields
/// (`submitter_id`, vote score, unskippable) stay out of it and in-app churn
/// cannot silently reshape the response.
#[derive(Serialize)]
struct PublicTrack {
    video_id: String,
    title: Option<String>,
    channel: Option<String>,
    duration_ms: Option<i32>,
    /// Wall-clock start of the current track, so a listener joining mid-song
    /// seeks into it instead of restarting it.
    started_at_ms: Option<i64>,
    is_stream: bool,
    /// The username who queued it. Drives the credit line on the listen page.
    submitter: String,
}

impl From<QueueItemView> for PublicTrack {
    fn from(item: QueueItemView) -> Self {
        Self {
            video_id: item.video_id,
            title: item.title,
            channel: item.channel,
            duration_ms: item.duration_ms,
            started_at_ms: item.started_at_ms,
            is_stream: item.is_stream,
            submitter: item.submitter,
        }
    }
}

/// What is currently on air for one house Icecast mount. The audio is
/// served through late-web's own `/stream` proxy, so that URL belongs to
/// late-web, not here.
#[derive(Serialize)]
struct PublicAir {
    artist: Option<String>,
    title: String,
}

/// One third-party catalogue station on air: the track, the provider's own
/// stream URL (the client fetches that audio directly), and the credit the
/// page owes the provider.
#[derive(Serialize)]
struct PublicStation {
    label: &'static str,
    artist: String,
    title: String,
    stream_url: String,
    provider: &'static str,
    provider_url: &'static str,
}

#[derive(Serialize)]
struct PublicYoutube {
    current: Option<PublicTrack>,
    queue: Vec<PublicTrack>,
}

/// Everything the public listen page renders, in one in-memory read. Serving
/// this as a single route keeps the page to one poll instead of fanning out
/// across now-playing, radio-meta, and queue.
#[derive(Serialize)]
struct ListenResponse {
    listeners: usize,
    audio_mode: AudioMode,
    /// Icecast mounts, keyed by mount name (`chill`, `classical`).
    streams: BTreeMap<String, PublicAir>,
    /// Third-party stations with live metadata, keyed by catalogue key.
    stations: BTreeMap<String, PublicStation>,
    youtube: PublicYoutube,
}

pub async fn run_api_server(
    port: u16,
    state: State,
    shutdown: Option<late_core::shutdown::CancellationToken>,
) -> Result<()> {
    let addr = format!("0.0.0.0:{}", port);
    let listener = TcpListener::bind(&addr)
        .await
        .context("failed to bind API server")?;
    tracing::info!(address = %addr, "api server listening");

    run_api_server_with_listener(listener, state, shutdown).await
}

pub async fn run_api_server_with_listener(
    listener: TcpListener,
    state: State,
    shutdown: Option<late_core::shutdown::CancellationToken>,
) -> Result<()> {
    // No CORS layer: the only browser that ever called this API directly was
    // the connect page, and browser pairing is gone. late-web reaches these
    // routes server-side over the internal URL, and the CLI and webview helper
    // are not subject to CORS.
    let app = Router::new()
        .route("/api/health", get(get_health))
        .route("/api/now-playing", get(get_now_playing))
        .route("/api/radio-meta", get(get_radio_meta))
        .route("/api/listen", get(get_listen))
        .route("/api/status", get(get_status))
        .route("/api/stream/publish/{token}", get(get_stream_publish_grant))
        .route(
            "/api/stream/publish/{token}/state",
            post(post_stream_publish_state),
        )
        .route("/api/stream/watch/{stream_id}", get(get_stream_watch_state))
        .route(
            "/api/stream/watch/{stream_id}/grant",
            get(get_stream_watch_grant),
        )
        .route(
            "/api/stream/watch/{stream_id}/heartbeat",
            post(post_stream_watch_heartbeat),
        )
        .route("/api/ws/pair", get(ws_handler))
        .layer(middleware::from_fn(http_telemetry_middleware))
        .with_state(state);

    let shutdown = shutdown.unwrap_or_default();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.cancelled().await;
    })
    .await
    .context("API server failed")?;

    Ok(())
}

#[derive(Deserialize)]
struct NowPlayingParams {
    mount: Option<String>,
}

async fn get_now_playing(
    Query(params): Query<NowPlayingParams>,
    AxumState(state): AxumState<State>,
) -> Json<NowPlayingResponse> {
    tracing::debug!("received request for now playing");
    let mount = params.mount.as_deref().unwrap_or("chill");
    let now_playing = state.now_playing_rx.borrow().get(mount).cloned();
    let listeners_count = active_user_count(&state.active_users);

    let (current_track, started_at_ts) = match now_playing {
        Some(np) => {
            let elapsed = np.started_at.elapsed().as_secs() as i64;
            let started_at_ts = chrono::Utc::now().timestamp() - elapsed;
            (np.track, started_at_ts)
        }
        None => (
            Track {
                title: "Unknown".to_string(),
                artist: None,
                duration_seconds: None,
            },
            chrono::Utc::now().timestamp(),
        ),
    };

    Json(NowPlayingResponse {
        current_track,
        listeners_count,
        started_at_ts,
    })
}

/// Live third-party station metadata as `station key -> { artist, title }`.
/// A station is absent while its provider's feed is down; consumers fall
/// back to station display names.
async fn get_radio_meta(
    AxumState(state): AxumState<State>,
) -> Json<std::collections::HashMap<String, crate::app::audio::radio_meta::svc::ArtistTitle>> {
    Json(state.radio_meta_rx.borrow().clone())
}

/// Everything the public listen page needs, for listeners who are not paired
/// to an SSH session. Every field is read from an in-memory watch, so polling
/// this route costs no DB work.
async fn get_listen(AxumState(state): AxumState<State>) -> Json<ListenResponse> {
    let snapshot = state.audio_service.current_snapshot();

    let streams = state
        .now_playing_rx
        .borrow()
        .iter()
        .map(|(mount, np)| {
            (
                mount.clone(),
                PublicAir {
                    artist: np.track.artist.clone(),
                    title: np.track.title.clone(),
                },
            )
        })
        .collect();

    // The Nightride feed carries more stations than late.sh offers; the
    // strict lookup drops the rest rather than listing a station with no way
    // to play it.
    let public_stream_base_url = format!("{}/stream", state.config.web_url.trim_end_matches('/'));
    let stations = state
        .radio_meta_rx
        .borrow()
        .iter()
        .filter_map(|(key, meta)| {
            let station = RadioStation::from_key(key)?;
            let provider = station.provider();
            Some((
                key.clone(),
                PublicStation {
                    label: station.label(),
                    artist: meta.artist.clone(),
                    title: meta.title.clone(),
                    stream_url: station.stream_url(&public_stream_base_url),
                    provider: provider.label(),
                    provider_url: provider.home_url(),
                },
            ))
        })
        .collect();

    Json(ListenResponse {
        listeners: active_user_count(&state.active_users),
        audio_mode: snapshot.audio_mode,
        streams,
        stations,
        youtube: PublicYoutube {
            current: snapshot.current.map(PublicTrack::from),
            queue: snapshot
                .queue
                .into_iter()
                .take(PUBLIC_QUEUE_LIMIT)
                .map(PublicTrack::from)
                .collect(),
        },
    })
}

/// What the go-live console page needs to start publishing. The publish
/// token in the URL is the whole capability: it is minted per stream from
/// the TUI, shown only to the streamer, and dies with the stream.
#[derive(Serialize)]
struct StreamPublishGrantResponse {
    livekit_url: String,
    room: String,
    token: String,
    title: String,
    streamer: String,
    stream_id: String,
    watch_url: String,
}

/// Go-live page state report: `publishing` is whether media is flowing
/// right now. Sent on every transition and as a periodic heartbeat.
/// (Unknown fields are ignored, so an older cached page still sending
/// `mic_live` keeps working.)
#[derive(Deserialize)]
struct StreamPublishStateBody {
    publishing: bool,
}

/// Everything the watch page polls: liveness, title, and the count. The
/// LiveKit grant is fetched once, separately.
#[derive(Serialize)]
struct StreamWatchStateResponse {
    live: bool,
    title: String,
    streamer: String,
    watching: usize,
}

#[derive(Serialize)]
struct StreamWatchGrantResponse {
    livekit_url: String,
    room: String,
    token: String,
}

#[derive(Deserialize)]
struct StreamWatchHeartbeatBody {
    watcher_id: String,
}

/// The watch page's stable per-page-load id, carried on the grant fetch so
/// every retry from one viewer joins LiveKit under the same identity.
#[derive(Deserialize)]
struct StreamWatchGrantParams {
    watcher_id: String,
}

/// Header carrying the publish-token claim secret between the late-web
/// proxy (where it lives as an HttpOnly cookie on the console's browser)
/// and this API.
pub const PUBLISH_CLAIM_HEADER: &str = "x-late-publish-claim";

fn publish_claim_from_headers(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get(PUBLISH_CLAIM_HEADER)
        .and_then(|value| value.to_str().ok())
}

async fn get_stream_publish_grant(
    Path(token): Path<String>,
    headers: axum::http::HeaderMap,
    AxumState(state): AxumState<State>,
) -> impl IntoResponse {
    use crate::app::stream::svc::PublishGrantAccess;
    let claim = publish_claim_from_headers(&headers);
    match state.stream_service.publisher_grant(&token, claim) {
        Ok(PublishGrantAccess::Granted { grant, new_claim }) => {
            let mut response = Json(StreamPublishGrantResponse {
                livekit_url: grant.ticket.url,
                room: grant.ticket.room,
                token: grant.ticket.token,
                title: grant.title,
                streamer: grant.username,
                stream_id: grant.stream_id,
                watch_url: grant.watch_url,
            })
            .into_response();
            // The claiming fetch hands the minted secret back in a header;
            // the late-web proxy turns it into the console's cookie.
            if let Some(secret) = new_claim
                && let Ok(value) = axum::http::HeaderValue::from_str(&secret)
            {
                response.headers_mut().insert(PUBLISH_CLAIM_HEADER, value);
            }
            response
        }
        Ok(PublishGrantAccess::Denied) => StatusCode::FORBIDDEN.into_response(),
        Ok(PublishGrantAccess::Gone) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(error = ?error, "failed to mint stream publish grant");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn post_stream_publish_state(
    Path(token): Path<String>,
    headers: axum::http::HeaderMap,
    AxumState(state): AxumState<State>,
    Json(body): Json<StreamPublishStateBody>,
) -> StatusCode {
    use crate::app::stream::registry::PublisherReport;
    let claim = publish_claim_from_headers(&headers);
    match state
        .stream_service
        .report_publisher(&token, body.publishing, claim)
    {
        PublisherReport::Gone => StatusCode::NOT_FOUND,
        PublisherReport::Denied => StatusCode::FORBIDDEN,
        PublisherReport::Live { .. } | PublisherReport::Stopped => StatusCode::NO_CONTENT,
    }
}

async fn get_stream_watch_state(
    Path(stream_id): Path<String>,
    AxumState(state): AxumState<State>,
) -> impl IntoResponse {
    match state.stream_service.watch_view(&stream_id) {
        Some(view) => Json(StreamWatchStateResponse {
            live: view.live,
            title: view.title,
            streamer: view.username,
            watching: view.watching,
        })
        .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn get_stream_watch_grant(
    Path(stream_id): Path<String>,
    Query(params): Query<StreamWatchGrantParams>,
    AxumState(state): AxumState<State>,
) -> impl IntoResponse {
    // The watcher id becomes this viewer's LiveKit identity, so it is
    // required and shape-checked here rather than trusted downstream.
    if !crate::app::stream::registry::valid_watcher_id(&params.watcher_id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match state
        .stream_service
        .watch_grant(&stream_id, &params.watcher_id)
    {
        Ok(Some(ticket)) => Json(StreamWatchGrantResponse {
            livekit_url: ticket.url,
            room: ticket.room,
            token: ticket.token,
        })
        .into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(error = ?error, "failed to mint stream watch grant");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn post_stream_watch_heartbeat(
    Path(stream_id): Path<String>,
    AxumState(state): AxumState<State>,
    Json(body): Json<StreamWatchHeartbeatBody>,
) -> StatusCode {
    // The endpoint is unauthenticated (the watch URL is the auth) and the
    // watcher id is client-generated (a browser UUID, 36 chars). Anything
    // off-shape is junk from a tampered client; reject it at the boundary
    // so the registry only ever stores well-formed ids.
    if !crate::app::stream::registry::valid_watcher_id(&body.watcher_id) {
        return StatusCode::BAD_REQUEST;
    }
    if state
        .stream_service
        .watch_heartbeat(&stream_id, &body.watcher_id)
    {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn get_health(AxumState(state): AxumState<State>) -> (StatusCode, &'static str) {
    if state.is_draining.load(std::sync::atomic::Ordering::Relaxed) {
        return (StatusCode::SERVICE_UNAVAILABLE, "draining");
    }

    // Short timeout so pool starvation fails fast instead of hanging k8s probes
    match tokio::time::timeout(std::time::Duration::from_secs(3), state.db.health()).await {
        Ok(Ok(())) => (StatusCode::OK, "ok"),
        Ok(Err(err)) => {
            tracing::warn!(error = ?err, "health check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "db unavailable")
        }
        Err(_) => {
            tracing::warn!("health check timed out (pool likely exhausted)");
            (StatusCode::SERVICE_UNAVAILABLE, "db timeout")
        }
    }
}

async fn get_status(AxumState(state): AxumState<State>) -> Json<StatusResponse> {
    tracing::info!("received request for status");
    let active = active_user_count(&state.active_users);
    Json(StatusResponse {
        online: true,
        message: format!("{} users online", active),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

fn active_user_count(active_users: &ActiveUsers) -> usize {
    let users = active_users.lock_recover();
    users.len()
}

fn username_for_user(active_users: &ActiveUsers, user_id: uuid::Uuid) -> String {
    active_users
        .lock_recover()
        .get(&user_id)
        .map(|active| active.username.clone())
        .filter(|username| !username.trim().is_empty())
        .unwrap_or_else(|| short_user_id(user_id))
}

fn short_user_id(user_id: uuid::Uuid) -> String {
    user_id.to_string().chars().take(8).collect()
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(params): Query<PairParams>,
    AxumState(state): AxumState<State>,
    headers: HeaderMap,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let client_ip = effective_client_ip(&headers, peer_addr, &state);
    let token_hint = token_hint(&params.token);
    tracing::info!(
        ip = %client_ip,
        peer_ip = %peer_addr.ip(),
        token_hint = %token_hint,
        "ws pair request received"
    );
    if !state.ws_pair_limiter.allow(client_ip) {
        tracing::warn!(
            ip = %client_ip,
            peer_ip = %peer_addr.ip(),
            max_attempts = state.ws_pair_limiter.max_attempts(),
            window_secs = state.ws_pair_limiter.window_secs(),
            "ws pair rate limit exceeded for peer ip"
        );
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    if !state.session_registry.has_session(&params.token).await {
        tracing::info!(
            ip = %client_ip,
            peer_ip = %peer_addr.ip(),
            token_hint = %token_hint,
            "ws pair rejected: no live session for token"
        );
        metrics::record_ws_pair_rejected_unknown_token();
        return StatusCode::NOT_FOUND.into_response();
    }
    ws.max_message_size(PAIR_WS_MAX_MESSAGE_BYTES)
        .max_frame_size(PAIR_WS_MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| async move {
            handle_socket(socket, params.token, state, client_ip).await
        })
}

/// Decrements the per-IP pair socket count on drop, covering every exit path
/// out of `handle_socket`.
struct PairWsIpGuard {
    state: State,
    ip: IpAddr,
}

impl Drop for PairWsIpGuard {
    fn drop(&mut self) {
        let mut counts = self.state.pair_ws_counts.lock_recover();
        if let Some(count) = counts.get_mut(&self.ip) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.remove(&self.ip);
            }
        }
    }
}

fn try_acquire_pair_ws_slot(state: &State, ip: IpAddr) -> Option<PairWsIpGuard> {
    {
        let mut counts = state.pair_ws_counts.lock_recover();
        let count = counts.entry(ip).or_insert(0);
        if *count >= state.config.max_conns_per_ip {
            return None;
        }
        *count += 1;
    }
    Some(PairWsIpGuard {
        state: state.clone(),
        ip,
    })
}

async fn handle_socket(mut socket: WebSocket, token: String, state: State, client_ip: IpAddr) {
    let token_hint = token_hint(&token);
    let Some(_ip_guard) = try_acquire_pair_ws_slot(&state, client_ip) else {
        tracing::warn!(
            ip = %client_ip,
            token_hint = %token_hint,
            limit = state.config.max_conns_per_ip,
            "ws pair rejected: per-ip pair socket limit reached"
        );
        return;
    };
    let (control_tx, mut control_rx) =
        tokio::sync::mpsc::channel(crate::paired_clients::PAIR_CONTROL_QUEUE_CAP);
    // The session must still be live (we just checked `has_session`). The
    // race window where the SSH session disconnects between the check and
    // this lookup is closed by giving up the WS upgrade if user_for returns
    // None — we don't want a paired entry with no owning user.
    let Some(user_id) = state.session_registry.user_for(&token).await else {
        tracing::warn!(
            token_hint = %token_hint,
            "ws pair aborted: session disappeared before user lookup"
        );
        return;
    };
    let audio_source = state
        .audio_service
        .read_audio_source(user_id)
        .await
        .unwrap_or_default();
    let radio_station = state
        .audio_service
        .read_radio_station(user_id)
        .await
        .unwrap_or_default();
    // This device's stored mute/volume is the only source of truth for both.
    // The pair WS knows a session token, so the device identity has to come
    // from the session; a session with no known key simply cannot store audio
    // and runs entirely in memory.
    let fingerprint = state.session_registry.fingerprint_for(&token).await;
    let mut audio_flow = match read_device_audio(&state, user_id, fingerprint.as_deref()).await {
        Ok(device_audio) => {
            state
                .paired_client_registry
                .note_persisted_audio(&token, device_audio.stored);
            PairAudioFlow::new(Some(device_audio.target))
        }
        Err(err) => {
            // A failed read is not an empty one: alignment and persistence
            // stay off for this whole connection so the session keeps its own
            // state, and the next connection retries the read. Aligning to
            // fresh-boot defaults here would end with the client's echo
            // overwriting the real stored value.
            tracing::warn!(token_hint = %token_hint, error = ?err, "device audio read failed");
            PairAudioFlow::new(None)
        }
    };
    let Some(registration_id) =
        state
            .paired_client_registry
            .register(token.clone(), control_tx, user_id, audio_source)
    else {
        tracing::warn!(
            token_hint = %token_hint,
            "ws pair rejected: token at paired-client capacity"
        );
        return;
    };
    state
        .paired_client_registry
        .set_stream_preferences(user_id, radio_station);
    let mut audio_rx = state.audio_service.subscribe_ws();
    let mut last_client_kind = ClientKind::Unknown;
    // Labels this socket's latency samples; `client_state` arrives first.
    let mut client_platform = ClientPlatform::Unknown;
    metrics::record_ws_pair_success();
    tracing::info!(token_hint = %token_hint, "ws pair websocket established");

    let public_stream_base_url = format!("{}/stream", state.config.web_url.trim_end_matches('/'));
    let stream_selection = crate::app::audio::stations::resolve_stream_selection(
        &public_stream_base_url,
        audio_source,
        radio_station,
    );

    if send_json_ws(
        &mut socket,
        &crate::paired_clients::PairControlMessage::SetPlaybackSource {
            source: audio_source,
            stream_url: stream_selection
                .as_ref()
                .map(|selection| selection.url.clone()),
            station: stream_selection.map(|selection| selection.station.to_string()),
        },
        &token_hint,
        "initial playback source",
    )
    .await
    .is_err()
    {
        release_pair_registration(&state, &token, registration_id);
        return;
    }

    match state.audio_service.initial_ws_messages().await {
        Ok(messages) => {
            for msg in messages {
                if send_json_ws(&mut socket, &msg, &token_hint, "audio initial message")
                    .await
                    .is_err()
                {
                    release_pair_registration(&state, &token, registration_id);
                    return;
                }
            }
        }
        Err(err) => {
            tracing::warn!(token_hint = %token_hint, error = ?err, "failed to load initial audio messages");
        }
    }

    // Catch-up snapshots for the push-only metadata feeds: later changes
    // arrive via the meta forward task's broadcasts.
    let meta_catch_up = [
        crate::app::audio::svc::AudioWsMessage::NowPlayingUpdate {
            mounts: crate::app::audio::svc::now_playing_tracks(&state.now_playing_rx.borrow()),
        },
        crate::app::audio::svc::AudioWsMessage::RadioMetaUpdate {
            stations: crate::app::audio::svc::pair_radio_tracks(
                &state.radio_meta_rx.borrow(),
                &state.now_playing_rx.borrow(),
            ),
        },
    ];
    for msg in meta_catch_up {
        if send_json_ws(&mut socket, &msg, &token_hint, "meta initial message")
            .await
            .is_err()
        {
            release_pair_registration(&state, &token, registration_id);
            return;
        }
    }

    loop {
        tokio::select! {
            maybe_msg = socket.recv() => {
                let Some(msg) = maybe_msg else {
                    break;
                };

                let msg = match msg {
                    Ok(m) => m,
                    Err(e) => {
                        tracing::info!(token_hint = %token_hint, error = ?e, "websocket dirty close or error");
                        break;
                    }
                };

                match msg {
                    Message::Text(text) => {
                        let payload = match serde_json::from_str::<WsPayload>(&text) {
                            Ok(payload) => payload,
                            Err(e) => {
                                tracing::error!(
                                    token_hint = %token_hint,
                                    error = ?e,
                                    "failed to parse ws payload"
                                );
                                continue;
                            }
                        };

                        let msg = match payload {
                            WsPayload::Heartbeat { .. } => SessionMessage::Heartbeat,
                            WsPayload::Viz {
                                position_ms,
                                bands,
                                rms,
                            } => {
                                let wire_bands = match &bands {
                                    WireBands::Eight(_) => metrics::VizWireBands::Eight,
                                    WireBands::Sixteen(_) => metrics::VizWireBands::Sixteen,
                                };
                                metrics::record_pair_viz_frame(wire_bands);
                                SessionMessage::Viz(VizFrame {
                                    track_pos_ms: position_ms,
                                    bands: bands_from_wire(bands),
                                    rms,
                                })
                            }
                            WsPayload::ClientState {
                                client_kind,
                                ssh_mode,
                                platform,
                                capabilities,
                                video_blockers,
                                muted,
                                volume_percent,
                            } => {
                                // No source rebroadcast here. `SetPlaybackSource`
                                // depends only on the user's persisted source, so
                                // who else is paired cannot change what this
                                // client should be playing.
                                client_platform = platform;
                                if let Some(kind) = state.paired_client_registry.update_state_and_enforce_mute_policy(
                                    &token,
                                    registration_id,
                                    ClientAudioState {
                                        client_kind,
                                        ssh_mode,
                                        platform,
                                        capabilities: parse_capabilities(
                                            &capabilities,
                                            &token_hint,
                                        ),
                                        video_blockers: parse_video_blockers(
                                            &video_blockers,
                                            &token_hint,
                                        ),
                                        muted,
                                        volume_percent,
                                    },
                                ) {
                                    last_client_kind = kind;
                                }
                                let reported = KeyAudio { muted, volume_percent };
                                match audio_flow.on_report(client_kind, reported) {
                                    ReportAction::Align { target } => {
                                        let plan = align_paired_audio(
                                            client_kind,
                                            reported,
                                            state.paired_client_registry.cli_muted(&token),
                                            state
                                                .paired_client_registry
                                                .audio_alignment_pending(&token),
                                            target,
                                        );
                                        if send_audio_alignment(&mut socket, plan, &token_hint)
                                            .await
                                            .is_ok()
                                        {
                                            audio_flow.note_alignment_sent(plan);
                                            state
                                                .paired_client_registry
                                                .note_alignment_applied(&token);
                                        }
                                    }
                                    ReportAction::Persist => {
                                        persist_device_audio(
                                            &state,
                                            &token,
                                            user_id,
                                            fingerprint.as_deref(),
                                            reported,
                                        )
                                        .await;
                                    }
                                    ReportAction::Ignore => {}
                                }
                                continue;
                            }
                            WsPayload::SetMuted { muted } => {
                                state.paired_client_registry.send_control(
                                    &token,
                                    crate::paired_clients::PairControlMessage::SetMuted { muted },
                                );
                                continue;
                            }
                            WsPayload::SetVolume { volume_percent } => {
                                state.paired_client_registry.send_control(
                                    &token,
                                    crate::paired_clients::PairControlMessage::SetVolume {
                                        volume_percent: volume_percent.min(100),
                                    },
                                );
                                continue;
                            }
                            WsPayload::ClipboardImage {
                                data_base64,
                                request_id,
                            } => {
                                if !state
                                    .paired_client_registry
                                    .take_clipboard_request(&token, request_id)
                                {
                                    tracing::warn!(
                                        token_hint = %token_hint,
                                        "dropping unsolicited or stale clipboard image payload"
                                    );
                                    continue;
                                }
                                decode_clipboard_image_message(data_base64)
                            }
                            WsPayload::ClipboardImageFailed {
                                message,
                                request_id,
                            } => {
                                if !state
                                    .paired_client_registry
                                    .take_clipboard_request(&token, request_id)
                                {
                                    tracing::warn!(
                                        token_hint = %token_hint,
                                        "dropping unsolicited or stale clipboard image failure"
                                    );
                                    continue;
                                }
                                SessionMessage::ClipboardImageFailed {
                                    message: truncate_ws_error_message(&message),
                                }
                            }
                            WsPayload::PlayerState(report) => {
                                state.audio_service.report_player_state_task(report);
                                continue;
                            }
                            WsPayload::VideoState { play_id, report } => {
                                SessionMessage::VideoState { play_id, report }
                            }
                            WsPayload::VoiceState {
                                joined,
                                room,
                                muted,
                                deafened,
                                speaking,
                            } => {
                                let username = username_for_user(&state.active_users, user_id);
                                state.voice_service.apply_client_state(
                                    user_id,
                                    username,
                                    VoiceClientState {
                                        joined,
                                        room,
                                        muted,
                                        deafened,
                                        speaking,
                                    },
                                );
                                continue;
                            }
                            WsPayload::Latency { kind, micros } => {
                                match Duration::from_micros(micros) {
                                    elapsed if elapsed > CLI_LATENCY_MAX => {
                                        tracing::warn!(
                                            token_hint = %token_hint,
                                            micros,
                                            "dropping out-of-range cli latency sample"
                                        );
                                    }
                                    elapsed => metrics::record_cli_latency(
                                        kind.into(),
                                        client_platform,
                                        elapsed.as_secs_f64(),
                                    ),
                                }
                                continue;
                            }
                            WsPayload::YoutubePlayer { player } => {
                                note_youtube_player(
                                    &state,
                                    &token,
                                    &token_hint,
                                    registration_id,
                                    client_platform,
                                    &player,
                                );
                                continue;
                            }
                        };

                        if !route_session_message(&state, &token, &token_hint, msg, "ws payload")
                            .await
                        {
                            break;
                        }
                    }
                    Message::Close(_) => {
                        tracing::info!(token_hint = %token_hint, "websocket close received");
                        break;
                    }
                    _ => {}
                }
            }
            maybe_control = control_rx.recv() => {
                let Some(control) = maybe_control else {
                    break;
                };

                if send_json_ws(&mut socket, &control, &token_hint, "browser control payload")
                    .await
                    .is_err()
                {
                    break;
                }
            }
            audio_event = audio_rx.recv() => {
                match audio_event {
                    Ok(event) => {
                        if send_json_ws(&mut socket, &event, &token_hint, "audio event")
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        tracing::warn!(token_hint = %token_hint, skipped, "ws pair audio event receiver lagged");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }

    release_pair_registration(&state, &token, registration_id);
    if last_client_kind == ClientKind::Cli {
        state.voice_service.leave(user_id);
    }
    tracing::info!(token_hint = %token_hint, "websocket connection closed");
}

/// Volume a device that has never stored one starts at. Mirrors the CLI's own
/// `AudioRuntime` default (`late-cli/src/audio/mod.rs`); the two must agree or
/// every fresh session would open with a pointless volume alignment.
const DEFAULT_VOLUME_PERCENT: u8 = 30;

/// This device's stored audio plus the target a connecting client is aligned
/// to. `stored` is `None` when the key has never reported any; the target then
/// seeds from the legacy account-wide `start_with_music_muted` so an upgrade
/// keeps the mute people had already configured. Once a device has reported
/// anything, that account value is never read again.
struct DeviceAudio {
    stored: Option<KeyAudio>,
    target: KeyAudio,
}

/// Read the connecting device's stored audio. `Err` is a failed read, not an
/// empty one: the caller must skip alignment and persistence for the whole
/// connection, because treating a transient DB error as "never stored" would
/// align the client to fresh-boot defaults and then persist the client's echo
/// of those over the user's real preference.
async fn read_device_audio(
    state: &State,
    user_id: Uuid,
    fingerprint: Option<&str>,
) -> Result<DeviceAudio> {
    let client = state.db.get().await.context("no db client")?;
    let stored = match fingerprint {
        Some(fingerprint) => UserSshKey::audio_for(&client, user_id, fingerprint)
            .await
            .context("reading device audio")?,
        None => None,
    };
    let target = match stored {
        Some(audio) => audio,
        None => KeyAudio {
            muted: late_core::models::user::User::start_with_music_muted(&client, user_id)
                .await
                .context("reading account mute seed")?,
            volume_percent: DEFAULT_VOLUME_PERCENT,
        },
    };
    Ok(DeviceAudio { stored, target })
}

/// What the server must push at a connecting paired client to bring it in
/// line with the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct AudioAlignment {
    /// Sent first, because a non-zero `SetVolume` also clears mute on both
    /// clients; deciding the mute half against the state *after* it is the
    /// only way a stored (muted, 60%) survives the pair.
    volume_percent: Option<u8>,
    toggle_mute: bool,
}

impl AudioAlignment {
    /// How many control messages [`send_audio_alignment`] emits for this
    /// plan. The client re-reports `client_state` once per control it
    /// applies, so this is also the number of echo reports to expect back.
    fn control_count(self) -> usize {
        usize::from(self.volume_percent.is_some()) + usize::from(self.toggle_mute)
    }
}

/// Decide that push.
///
/// The stored device audio describes what the CLI *process* should start
/// with, and one SSH session token is one CLI process, so only the session's
/// first paired client consumes it (`alignment_pending`). A pair-WS reconnect
/// mid-session (a network change, an ingress restart, a webview helper
/// respawn) reports the state the session is already running with, and that
/// is the answer: re-imposing the stored value there is what used to turn a
/// muted user's music back on behind their back.
///
/// A webview helper additionally prefers the live CLI entry's mute, since the
/// CLI receives the same mute controls and is the session's audio surface of
/// record while YouTube plays.
fn align_paired_audio(
    client_kind: ClientKind,
    reported: KeyAudio,
    session_cli_muted: Option<bool>,
    alignment_pending: bool,
    target: KeyAudio,
) -> AudioAlignment {
    let session = if alignment_pending { target } else { reported };
    let desired_muted = match client_kind {
        ClientKind::Webview => session_cli_muted.unwrap_or(session.muted),
        ClientKind::Cli | ClientKind::Unknown => session.muted,
    };
    let volume_percent =
        (session.volume_percent != reported.volume_percent).then_some(session.volume_percent);
    // Only a non-zero volume write clears mute on the client; a `SetVolume(0)`
    // leaves it exactly as it was.
    let muted_after_volume = match volume_percent {
        Some(volume) if volume > 0 => false,
        Some(_) | None => reported.muted,
    };
    AudioAlignment {
        volume_percent,
        toggle_mute: desired_muted != muted_after_volume,
    }
}

/// Deliver an [`AudioAlignment`], volume first. Returns `Err` only when the
/// socket is dying, which is what keeps the alignment unclaimed so the
/// client's next attempt still gets it: a session that boots silent must
/// never stay silent because one send failed.
async fn send_audio_alignment(
    socket: &mut WebSocket,
    plan: AudioAlignment,
    token_hint: &str,
) -> std::result::Result<(), ()> {
    if let Some(volume_percent) = plan.volume_percent {
        send_json_ws(
            socket,
            &crate::paired_clients::PairControlMessage::SetVolume { volume_percent },
            token_hint,
            "initial volume alignment",
        )
        .await?;
    }
    if plan.toggle_mute {
        send_json_ws(
            socket,
            &crate::paired_clients::PairControlMessage::ToggleMute,
            token_hint,
            "initial mute alignment",
        )
        .await?;
    }
    Ok(())
}

/// What to do with one `client_state` report from a paired client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReportAction {
    /// First report of the connection: align the client to `target`, the
    /// stored device audio.
    Align { target: KeyAudio },
    /// The report is user intent (`m`, `+`/`-`, a media key): write it to
    /// the device row. Persisting here rather than at each keybind is what
    /// keeps one source of truth.
    Persist,
    /// Nothing to do: an echo of our own alignment, a non-CLI surface, or a
    /// connection whose stored-audio read failed.
    Ignore,
}

/// Per-connection state machine deciding what each `client_state` report
/// means. Pure so the persist gating is testable; the ws loop owns the I/O.
///
/// Three rules, each closing a way the device row gets corrupted:
/// - A connection whose stored-audio read failed (`target: None`) neither
///   aligns nor persists. The session keeps its own state and the next
///   connection retries the read.
/// - The reports echoing our own alignment are boot defaults being brought in
///   line, not intent, and are never persisted; a stored (muted, 60%) restore
///   would otherwise write (unmuted, 60) and then (muted, 60), with the row
///   wrong in between.
/// - Only the CLI persists. The webview helper diverges from the CLI on mute
///   (its volume-up unmutes, the CLI's does not), and the CLI is the
///   session's audio surface of record (see [`align_paired_audio`]), so a
///   helper report must never overwrite what the CLI said. `Unknown` is an
///   older CLI that predates `client_kind` and persists like one.
struct PairAudioFlow {
    target: Option<KeyAudio>,
    aligned: bool,
    pending_alignment_echoes: usize,
}

impl PairAudioFlow {
    fn new(target: Option<KeyAudio>) -> Self {
        Self {
            target,
            aligned: false,
            pending_alignment_echoes: 0,
        }
    }

    fn on_report(&mut self, client_kind: ClientKind, reported: KeyAudio) -> ReportAction {
        let Some(target) = self.target else {
            return ReportAction::Ignore;
        };
        if !self.aligned {
            return ReportAction::Align { target };
        }
        if self.pending_alignment_echoes > 0 {
            // A report matching the target means the alignment has fully
            // landed whatever the exact echo count was; anything after it is
            // intent.
            if reported == target {
                self.pending_alignment_echoes = 0;
            } else {
                self.pending_alignment_echoes -= 1;
            }
            return ReportAction::Ignore;
        }
        match client_kind {
            ClientKind::Cli | ClientKind::Unknown => ReportAction::Persist,
            ClientKind::Webview => ReportAction::Ignore,
        }
    }

    /// Record that an alignment reached the socket; the next
    /// [`AudioAlignment::control_count`] reports are its echoes.
    fn note_alignment_sent(&mut self, plan: AudioAlignment) {
        self.aligned = true;
        self.pending_alignment_echoes = plan.control_count();
    }
}

/// Write a paired client's reported mute/volume to its device row, unless the
/// same value is already stored. Awaited on the socket task rather than
/// spawned so a token's writes land in report order; a spawned write that
/// completed out of order could leave the row on a stale value while the
/// cache believes the newest one is stored. A failed write clears the cached
/// value so the next report retries.
async fn persist_device_audio(
    state: &State,
    token: &str,
    user_id: Uuid,
    fingerprint: Option<&str>,
    audio: KeyAudio,
) {
    let Some(fingerprint) = fingerprint else {
        return;
    };
    if !state.paired_client_registry.claim_audio_write(token, audio) {
        return;
    }
    let result = match state.db.get().await {
        Ok(client) => UserSshKey::set_audio(&client, user_id, fingerprint, audio).await,
        Err(err) => Err(anyhow::anyhow!("no db client: {err}")),
    };
    if let Err(err) = result {
        tracing::warn!(token_hint = %token_hint(token), error = ?err, "failed to persist device audio");
        state
            .paired_client_registry
            .note_persisted_audio(token, None);
    }
}

/// The capabilities this server knows. An unknown one comes from a client
/// newer than the server and is dropped with a warn, like a blocker below.
/// A CLI said which player its YouTube queue goes through. Counted and
/// logged once per session and once more per change, so the counter reads
/// as sessions per player plus fallbacks, not as reconnects. A fallback
/// after a failure is the line to watch: mpv or yt-dlp broke on that
/// machine.
fn note_youtube_player(
    state: &State,
    token: &str,
    token_hint: &str,
    registration_id: u64,
    platform: ClientPlatform,
    wire: &str,
) {
    let Some(player) = YoutubePlayer::parse(wire) else {
        tracing::warn!(token_hint = %token_hint, player = %wire, "dropping unknown youtube player");
        return;
    };
    if !state
        .paired_client_registry
        .set_youtube_player(token, registration_id, player)
    {
        return;
    }
    metrics::record_youtube_player(player);
    match player {
        YoutubePlayer::WebviewAfterFailure => tracing::warn!(
            token_hint = %token_hint,
            player = player.label(),
            platform = ?platform,
            "paired cli gave up on mpv for the youtube queue"
        ),
        YoutubePlayer::Mpv | YoutubePlayer::WebviewNoTools | YoutubePlayer::WebviewForced => {
            tracing::info!(
                token_hint = %token_hint,
                player = player.label(),
                platform = ?platform,
                "paired cli youtube player"
            )
        }
    }
}

fn parse_capabilities(wire: &[String], token_hint: &str) -> Vec<Capability> {
    let mut capabilities = Vec::new();
    for name in wire {
        match Capability::parse(name) {
            Some(capability) => capabilities.push(capability),
            None => {
                tracing::warn!(token_hint = %token_hint, capability = %name, "dropping unknown client capability");
            }
        }
    }
    capabilities
}

/// The blockers this server knows. An unknown one comes from a CLI newer
/// than the server and is dropped with a warn: the two binaries release on
/// their own schedules, and the rest of the report must still land.
fn parse_video_blockers(wire: &[String], token_hint: &str) -> Vec<VideoBlocker> {
    let mut blockers = Vec::new();
    for name in wire {
        match VideoBlocker::parse(name) {
            Some(blocker) => blockers.push(blocker),
            None => {
                tracing::warn!(token_hint = %token_hint, blocker = %name, "dropping unknown video blocker");
            }
        }
    }
    blockers
}

/// Drop a paired-client registration and refresh the remaining clients'
/// playback-source view.
fn release_pair_registration(state: &State, token: &str, registration_id: u64) {
    state
        .paired_client_registry
        .unregister_if_match(token, registration_id);
    state
        .paired_client_registry
        .broadcast_playback_source_for_token(token);
}

async fn route_session_message(
    state: &State,
    token: &str,
    token_hint: &str,
    msg: SessionMessage,
    label: &'static str,
) -> bool {
    match tokio::time::timeout(
        PAIR_SESSION_MESSAGE_TIMEOUT,
        state.session_registry.send_message(token, msg),
    )
    .await
    {
        Ok(true) => true,
        Ok(false) => {
            tracing::warn!(
                token_hint = %token_hint,
                label,
                "ws pair message could not be routed to a live session"
            );
            false
        }
        Err(_) => {
            tracing::warn!(
                token_hint = %token_hint,
                label,
                timeout_ms = PAIR_SESSION_MESSAGE_TIMEOUT.as_millis() as u64,
                "ws pair message routing timed out"
            );
            false
        }
    }
}

async fn send_json_ws<T: serde::Serialize>(
    socket: &mut WebSocket,
    value: &T,
    token_hint: &str,
    label: &'static str,
) -> std::result::Result<(), ()> {
    let payload = match serde_json::to_string(value) {
        Ok(payload) => payload,
        Err(err) => {
            tracing::error!(token_hint = %token_hint, error = ?err, "failed to serialize {label}");
            return Ok(());
        }
    };

    if let Err(err) = socket.send(Message::Text(payload.into())).await {
        tracing::warn!(token_hint = %token_hint, error = ?err, "failed to send {label}");
        return Err(());
    }

    Ok(())
}

fn decode_clipboard_image_message(data_base64: String) -> SessionMessage {
    let max_bytes = crate::config::MAX_IMAGE_BYTES;
    decode_clipboard_image_message_with_max(data_base64, max_bytes)
}

fn decode_clipboard_image_message_with_max(
    data_base64: String,
    max_bytes: usize,
) -> SessionMessage {
    let max_base64_len = max_bytes.saturating_mul(4).div_ceil(3).saturating_add(8);
    if data_base64.len() > max_base64_len {
        return SessionMessage::ClipboardImageFailed {
            message: "Clipboard image is too large".to_string(),
        };
    }

    match STANDARD.decode(data_base64.as_bytes()) {
        Ok(data) if crate::app::files::image_upload::detect_image_mime(&data).is_some() => {
            SessionMessage::ClipboardImage { data }
        }
        Ok(_) => SessionMessage::ClipboardImageFailed {
            message: "Clipboard image is not a supported PNG/JPEG/GIF/WebP image".to_string(),
        },
        Err(_) => SessionMessage::ClipboardImageFailed {
            message: "Clipboard image payload was invalid".to_string(),
        },
    }
}

fn truncate_ws_error_message(message: &str) -> String {
    let message = message.trim();
    if message.is_empty() {
        return "Clipboard image upload failed".to_string();
    }
    message.chars().take(160).collect()
}

fn token_hint(token: &str) -> String {
    let prefix: String = token.chars().take(8).collect();
    format!("{prefix}..({})", token.len())
}

fn effective_client_ip(headers: &HeaderMap, peer_addr: SocketAddr, state: &State) -> IpAddr {
    if is_trusted_proxy_peer(peer_addr.ip(), &state.config.ssh_proxy_trusted_cidrs)
        && let Some(ip) = forwarded_for_ip(headers)
    {
        return ip;
    }

    peer_addr.ip()
}

fn is_trusted_proxy_peer(ip: IpAddr, trusted_cidrs: &[ipnet::IpNet]) -> bool {
    trusted_cidrs.iter().any(|cidr| cidr.contains(&ip))
}

fn forwarded_for_ip(headers: &HeaderMap) -> Option<IpAddr> {
    let value = headers.get("x-forwarded-for")?.to_str().ok()?;
    let first = value.split(',').next()?.trim();
    first.parse().ok()
}

#[cfg(test)]
#[path = "api_internal_test.rs"]
mod api_internal_test;
