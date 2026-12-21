# late.sh Stream Context

## Metadata
- Domain: "watch me" streaming rooms (the `/golive` screen-share broadcast, the in-process stream registry, stream rooms, publisher/watch capability URLs, and the rail's `stream` section)
- Primary audience: LLM agents working in `late-ssh/src/app/stream`, the `/golive`/`/watch` commands, the `/api/stream/*` routes, or `late-web/src/pages/live`
- Status: Active (v1)
- Parent context: `../../../../CONTEXT.md`
- Related context: `../voice/CONTEXT.md` (LiveKit grants, the ONE-room audio model), `../../../../late-web/CONTEXT.md` (watch + go-live pages)

---

## 1. Scope and the core decision

A stream is **a video track published into a standard room's LiveKit voice
channel**. No second media room, no bridging: CLI voice participants talk
with the streamer through the normal voice path, the go-live page publishes
the screen share into the same LiveKit room, and watch pages subscribe to
all of it. All talking is CLI voice; the pages publish no mic. late-ssh
never touches a media byte; it moves capability ids, registry state, and
one activity line.

Owned by this domain:
- `registry.rs`: the process-global `StreamRegistry`: one stream per user,
  phase machine (`Pending -> Live -> Grace`), watcher heartbeats, publisher
  heartbeats/grace, capability ids (`capability_id()`: base64url over a v4
  UUID's 16 bytes: 122 bits in 22 characters. Unguessable *is* the access
  model, so the entropy is non-negotiable; the encoding is not, and the short
  form exists because a 32-char hex id made the watch link too wide for the
  chat room header to render at all. The alphabet is `[A-Za-z0-9_-]`, which
  `late-web`'s `valid_capability_id` gate must keep accepting: dropping `_`
  would 404 roughly half of all streams), and the `StreamPublisher` kind
  (`Console` vs `Obs(ObsIngress)`: the publisher kinds conflict instead of
  silently rewiring; `/golive stop` switches). In-memory only, single
  replica, dies with the process (scratchpad-registry tier).
- `svc.rs`: `StreamService` orchestration: lazy stream-room creation,
  ticket minting via `VoiceService`, WHIP ingress create/reuse/delete, the
  `WentLive` announcement, the event channel back to sessions, the ingress
  status poll, the sweeper.
- `ui.rs`: the OBS handoff overlay (`/golive obs`: WHIP server URL +
  bearer token + watch link, hand-copied into OBS). **Esc is the only way
  out**, for it and for the `/golive`/`/watch` QR modal alike: the values
  are read off the screen and typed elsewhere, so a stray keystroke must not
  take them away. Every other event is swallowed while either is up
  (`app/input.rs`, the gate above everything but the announcements).
- The `/golive [title|stop]`, `/golive obs [title]`, and `/watch @user`
  composer commands (parsed in `chat/state.rs`, drained by
  `App::tick_stream` in `app/state.rs`).
- The `/api/stream/*` routes in `api.rs` and their late-web proxies/pages.

Out of scope (deliberate v1 boundaries):
- Viewer talk-back / viewer mics, general browser voice rooms, recording,
  past-streams pages, quality settings, multi-presenter, web-side chat.
- Mixing stream media into CLI voice: the voice runtime plays human mics
  only. A stream's picture and program audio play on the watch page, or in
  the terminal through the paired CLI's own stream viewer (item 3 below).
- A public `late.sh/live` index. Access is **unlisted, not public, not
  authed**: watch URLs carry a random per-stream id, shown only in-app,
  dead when the stream ends.

## 2. File map and touchpoints

```text
late-ssh/src/app/stream/
├── mod.rs        # declarations only
├── registry.rs   # StreamRegistry state machine + snapshot watch
├── svc.rs        # StreamService: DB, VoiceService tickets, ingress, events
├── live.rs       # the stream as a live strip source: candidates, view, body
└── ui.rs         # OBS handoff overlay (WHIP URL + bearer token modal)
```

Cross-domain touchpoints:
- `late-core/src/models/chat_room.rs::get_or_create_stream_room`: the
  permanent per-streamer room: `kind='game'`, `game_kind='stream'`, slug
  `{username}-live`, public. Chat history persists between streams; `kind='game'`
  keeps it out of the normal rail/IRC surfaces (unless the viewer favorites
  it), and the public game-room
  join path (`ChatService::join_game_room_task`) lets anyone enter from the
  rail. `game_kind` is free-form TEXT, so the kind needs no migration. The room
  follows the **account**, not the name: lookup is by `created_by` first, so
  a renamed streamer keeps their room (old slug) and a freed-and-reclaimed
  username never inherits another account's room; a squatted slug falls back
  to `{username}-live-{id-suffix}`.
- `app/voice/svc.rs`: `stream_publish_ticket` (publish restricted at the
  SFU grant level to `screen_share`/`screen_share_audio` only: no browser
  mic exists, voice is CLI-only with zero exceptions; identity
  `stream-{user_id}` so it never collides with the CLI voice identity) and
  `stream_watch_ticket` (`canPublish=false`, `hidden=true`).
  For OBS: the LiveKit Ingress API client (`create_whip_ingress`,
  `delete_ingress`, `ingress_publishing`; `ingressAdmin` Twirp calls). The
  ingress participant identity is also `stream-{user_id}`, so teardown and
  moderation reach an OBS publisher through the exact same paths; see
  `../voice/CONTEXT.md` §7.
- Infra: `infra/redis.tf` (LiveKit<->ingress bus; the server refuses
  Ingress API calls without redis), `infra/livekit-ingress.tf`
  (`whip.<domain>`, WHIP only: no RTMP ingest is ever minted), the
  `redis`/`livekit-ingress` docker-compose services with
  `infra/livekit/dev-config.yaml` + `infra/livekit-ingress/dev-config.yaml`
  (dev OBS pushes to `http://localhost:7888/w`).
- `api.rs`: `/api/stream/publish/{token}`, `/api/stream/publish/{token}/state`,
  `/api/stream/watch/{id}`, `/api/stream/watch/{id}/grant`,
  `/api/stream/watch/{id}/heartbeat`. Capability id in the URL is the whole
  auth; everything is served from registry memory. The publish token is
  additionally **claim-once**: the first grant fetch locks it to that
  console (secret minted registry-side, carried as the
  `x-late-publish-claim` header between API and proxy, stored as an
  HttpOnly path-scoped cookie in the console's browser). A leaked publish
  URL cannot fetch a grant or forge state reports from any other browser
  (403); leaked *before* the console opens, the intruder claims first and
  the real console fails loudly instead of silently losing its stream.
  Claims die with the stream; fresh `/golive` = fresh unclaimed token.
- `late-web/src/pages/live/`: `/live/{id}` (watch page) and
  `/golive/{token}` (broadcast console), plus same-origin proxies of the
  API routes above. Pages are thin LiveKit browser clients.
- `app/activity/`: `ActivityKind::WentLive`; the lounge line fires only on
  the `Pending -> Live` transition (first media report), repeat-throttled by
  the standard 30-minute window (`went-live` shape key). No "ended" line.
  `ActivityKind::WatchingStream { streamer }` is the audience half: "bob is
  watching mat's stream", attributed to the viewer, `watching:{streamer}`
  shape key. See §3b.
- `app/live/`: a stream is a live strip source (`LiveSource::Stream`, by
  the streamer's user id). `live.rs` offers every stream that has gone live,
  stamped with `LiveStreamView::went_live_at`, which the registry sets once
  on the `Pending -> Live` edge (a stop and resume through grace keeps it),
  so the strip inherits "never before media flows" and a page refresh never
  queues the stream twice. It stays up at least `LIVE_STREAM_MIN` (2 min);
  `s` and the row's digit on Home's `now` tile, or a click walks into the stream room on
  Home, the path the rail row takes (lazy join, named-viewer note). The
  `now` tile's live rows (`live/panel.rs`) list every live stream as
  a row for as long as it runs (streamer, `⦿ title`, viewers), ahead of
  the door games, and a click on the row takes the same path. The
  streamer's own tile leaves their stream out of both (`live::pick::Viewer`).
  See `../live/CONTEXT.md`.
- `app/notify/`: `Notification::friend_live` and
  `Notification::stream_viewer`, both on `Kind::Streams` behind one
  "Streams (friends live, your viewers)" settings row. `friend_live` is the
  one friend-shaped notification NOT on the always-on `Friends` kind: a
  nightly streamer would otherwise cost you their login pings. Opt-in
  therefore, and off for existing accounts until they toggle it; the in-app
  banners fire either way.
- `app/chat/state.rs` / `app/chat/ui.rs`: `ChatState::live_streams` (copied
  from the registry watch ~1/s in `App::tick_stream`, epoch-bumped on
  change), the rail's `RoomSection::Stream` (under Core, above
  Cyberspace/Channels, live streams only: a pending stream has no row, and a
  stream room the viewer favorited (`f` on its row, or `/fav` inside it)
  rides in Favorites instead, where it stays after the stream ends; the
  `Ctrl+/` room picker lists the same live streams as `#{username}-live`,
  pickable before joining), the `▶LIVE` author
  presence badge (live streams only), the stream header block above the
  room's chat (title, watcher count, the F4 and F5 hints for a session
  that can play it in the terminal, watch-URL
  nudge; the URL carries a
  trailing space so it never lands in the last column, where terminal link
  detection swallows the pane border `│` or the `────` rule below it and
  hands the clicker a 404), and the stream-room arm in `select_room_slot`
  (lazy join on first open). The header also records the room whose live
  stream row it drew in the cell the video state owns
  (`video::state::State::stream_row_drawn`, reset every frame), which is
  where a stream starts, by itself or by F4 and F5. A bare
  `/watch` records `StreamWatchRequest::Toggle` (carrying the selected
  room when its stream is live), `/watch @user` records
  `StreamWatchRequest::User`, and `App::tick_stream` consumes either. The
  rail row of the stream this session is playing leads with `♪`.
- `app/voice/ui.rs::OnAirView`: the ⦿ ON AIR strip marker while the
  room's stream is live. The CLI voice roster is the complete speaker
  list: no browser mic exists, so there is no separate on-air roster line.
- `app/state.rs`: `App::tick_stream` (commands, events, snapshot),
  `open_stream_url` (paired-CLI `OpenUrl` control or the QR modal),
  `voice_toggle_join`'s one-time ON AIR confirm, `StreamQrModal`.
- `paired_clients.rs` / `late-cli/src/ws.rs`: `PairControlMessage::OpenUrl`
  + the `open_url` capability (xdg-open/open/cmd start: the browser, for
  `/watch @user` and the `/golive` console, whose `getDisplayMedia` needs a
  real one).
- `app/video` (`video::svc::auto_watch`, `cycle_picture`, `toggle_sound`,
  `toggle_stream`): a live stream room on screen plays its stream by itself
  in the terminal, inline in the chat pane, between the header and the
  messages, so the chat stays usable, and the picture follows the user into
  every other Home room. F4 sizes the picture (small, mid, full, off, kept
  apart for the stream's own room and the rest), F5 plays the house music
  instead of the stream's own audio (and back), and a click on the picture
  takes it full screen. The picture off with the house music, in the
  stream's own room, stops the stream and keeps stream rooms quiet until F4
  or F5 asks for one again; a bare `/watch` does the same stop and start
  (`video/CONTEXT.md`, "Live streams"). It is the News
  video player underneath. `StreamService::cli_watch` hands it
  what the paired CLI needs: the watch page's subscribe-only ticket
  (`watch_grant`, under a `cli-{session}` watcher id), the title and
  streamer for the player's header (and the streamer's id, so a streamer
  is not played their own stream unasked), the watch URL for a failed
  play, and the voices rule below. The CLI receives the stream itself with the
  LiveKit SDK it links for voice and feeds its mpv
  (`PairControlMessage::VideoPlayStream`, the `video_stream` capability;
  `late-cli/VIDEO.md`, "Live streams"): no browser, and no webview, since
  WebKitGTK ships without WebRTC. While the player is up `video::svc::tick`
  calls `watch_heartbeat` once a second, which keeps the viewer in the
  watcher count and closes the player when the stream is gone. The same
  second asks `cli_voices` whether the room's voices still belong in the
  stream: a viewer who joins or leaves the stream's voice channel mid-play
  gets `PairControlMessage::VideoVoices`, so they never hear the room twice
  or not at all. Leaving for a
  page with no chat, opening a modal over the pane, or F4's `off` only
  hides the picture (`PairControlMessage::VideoHide`): the stream plays on,
  heard, and the viewer still counts as watching. A session whose CLI cannot play it (no
  CLI, an older one, no kitty-graphics terminal, tmux, no mpv) sees
  nothing start, and one banner pointing at `/watch @user` if it types
  `/watch`: there is no fallback.
- `late-cli/src/voice.rs`: the audio-only voice runtime unsubscribes from
  any remote video track (`publication.set_subscribed(false)`), so a CLI
  voice participant in a stream room never downloads the screen share. Same
  rule for audio (`keep_remote_audio`): only microphone-source tracks from
  non-`stream-*` identities play. Any `stream-*` publisher (OBS ingress,
  go-live console) is program audio whatever source label it carries, since
  the ingress label may not survive transcoding-off passthrough. One audio
  path per sound: program audio lives on the watch page or in the CLI's
  stream viewer (`late-cli/src/stream_view.rs`, which shares the
  `stream-` prefix constant with this rule); CLI voice carries human
  voices; a streamer talks through CLI voice like everyone else.
- `main.rs`: service construction and the 5s sweeper task.

## 3. Lifecycle

1. `/golive <title>` → `StreamService::go_live_task`: ensure room + enabled
   voice channel + streamer membership, `registry.begin` (idempotent per
   user: re-running updates the title and re-shows the modal), event back to
   the session → streamer lands in their stream room, publisher URL opens in
   the paired CLI's browser and/or shows as a QR modal.
2. The go-live page fetches its grant, the human picks a window
   (`getDisplayMedia` runs in the real browser, never in wry), and the page
   reports `publishing=true` → `Pending -> Live`, the one #lounge line
   fires. **The announcement never fires at command time**: no line ever
   points at a black screen. The share publishes under an explicit ceiling
   (`screenShareEncoding` 1.5 Mbps at 15fps, `contentHint: 'detail'`), not
   the SDK's 2.5 Mbps screen-share default: the SFU re-sends that bitrate
   once per viewer, so the publish ceiling *is* the fan-out cost. Simulcast
   stays on so a weak viewer steps down a layer instead of dropping
   packets. See §7 and `SCALE.md` Pain Point 8.
3. Watch pages resolve `/live/{id}`, poll state (10s), heartbeat (15s;
   45s TTL drives the "N watching" count), and subscribe with an anonymous
   hidden grant. Playback defaults on (autoplay permitting, see §4.1);
   publishing from a page is impossible by grant. The page's `watcher_id`
   (a random per-page-load browser UUID) is both the heartbeat key and,
   as `viewer-{watcher_id}`, the viewer's LiveKit identity: the grant fetch
   carries it and `StreamService::watch_grant` requires it. One identity per
   page means a viewer whose media path keeps failing cannot leave a new ghost
   participant in the room every 10 seconds, and a reconnect *replaces* the
   stale participant instead of racing it. The id is
   shape-checked (`registry::valid_watcher_id`, alnum + dash, <= 64) at both
   the late-web proxy and the late-ssh API, since it reaches a LiveKit
   identity. Connect failures back off (10s, 20s, 40s, capped at 60s,
   reset on success) and a dropped connection clears the room so the state
   poll reconnects in place, never stranding a viewer on "reload to retry". Note the two halves take different network paths
   (the page over HTTPS to `late.sh`, media over WebRTC to `rtc.late.sh`),
   so a working page with no picture is a normal failure mode and the status
   line says so after three failures. `/watch @user` composes the URL with
   `StreamService::watch_url_for_username`, which appends `?voices=off`
   when the viewer sits in that stream room's voice channel: they already
   hear the voices through the terminal, so the page starts with its voices
   toggle off (one audio path per sound); the toggle still works. Every
   other watch URL (the room header's nudge, the rail) is bare, except the
   one a stream played in the terminal offers when its play fails:
   `cli_watch` applies the same rule to that URL and tells the CLI whether
   to play the room's voices (`voices`). The rule is written once
   (`watch_voices`), and `cli_voices` reads it again every second of a
   play, since the viewer can join or leave voice while watching.
3a. OBS variant: `/golive obs [title]` runs the same registration but mints
   a WHIP ingress (reused on re-runs; a same-user race deletes the loser)
   and shows a modal with the WHIP server URL + bearer token to paste into
   OBS (Settings → Stream → Service: WHIP). There is no console page, so
   liveness comes from `StreamService::poll_obs_publishers` (the 5s sweeper
   task): `ENDPOINT_PUBLISHING` synthesizes the publisher reports the phase
   machine already understands and fires the same one #lounge line on the
   first hit. A failed poll call skips the report (never forges a stop);
   a truly dead ingress falls to grace via the publisher TTL.
3b. Audience signals, both alerting a person, both once-per-edge:
   - **A friend went live.** `App::tick` already subscribes to the global
     activity broadcast to edge-detect friend logins; the `WentLive` arm
     rides the same drain into `ChatState::note_friend_went_live` (banner +
     `Streams` notification, skipped for non-friends and for yourself).
     Nothing stream-side is involved: the feed event *is* the edge, so this
     inherits the "never before media flows" guarantee for free.
   - **A named viewer arrived.** Watch pages are anonymous by design (§4),
     so the "N watching" count can never be named. The two identified ways
     in are `/watch @user` and opening the streamer's stream room from the
     rail; both funnel into `StreamService::note_viewer`, which asks
     `StreamRegistry::note_viewer` (a per-stream `viewers: HashSet<Uuid>`,
     separate from the anonymous `watchers` heartbeat map) whether this is a
     first arrival. On a first arrival: the `WatchingStream` #lounge line,
     plus a `StreamEvent::ViewerJoined` broadcast that only the streamer's
     own session acts on (banner + `Streams` notification). Quiet while
     the stream is `Pending` (same no-black-screen rule), on a re-open, and
     for the streamer's own room; the set dies with the stream, so a regular
     is announced again at the next broadcast. `ChatState` records the room
     open as `opened_stream_room` and `App::tick_stream` consumes it,
     matching the `/golive` and `/watch` command plumbing: the composer and
     the rail record intent, `App` owns the service.
4. Ending: `/golive stop`, or close the tab / stop sharing → grace
   (~30s, survives a refresh) → the registry sweeps the stream, watch and
   publisher URLs die, the stream-section row disappears (a favorited
   stream room keeps its Favorites row). A registered stream whose
   page never reports media is swept after 5 minutes. **Teardown kills the
   media, not just the URLs**: every path out of the registry (`stop`, a
   moderation voice kick, grace/pending sweep) also force-disconnects the
   go-live console from LiveKit (`VoiceService::remove_stream_publisher`,
   identity `stream-{user_id}`), and the console itself treats a 404 on its
   state report as stream-over (unpublish + disconnect), so neither side
   can keep broadcasting into the voice channel after the stream is gone.
   Every one of those paths funnels through `StreamService::end_stream_task`,
   which logs one `stream ended` line before the disconnect: `reason` (the
   `EndReason` enum: `command`, `moderation`, `pending_expired`,
   `grace_expired`), `phase`, `went_live`, `watching`, and
   `since_publisher_report_ms`. That last field is the diagnostic one: a
   console that reported a stop shows a fresh report age, a console that went
   silent shows a stale one. Without it a streamer's "it just ended" is
   unanswerable after the fact. An OBS stream's `EndedStream` additionally
   carries the ingress id and the same funnel deletes the ingress:
   participant removal alone leaves the stream key valid and OBS
   auto-reconnects through it. The delete retries with backoff (an ingress
   is a LiveKit-side resource; a failed delete is a still-valid stream key
   with no page to stop itself), and `reconcile_ingresses` runs at boot to
   delete every ingress the registry does not know, since a restart wipes
   the registry while LiveKit keeps the keys.

## 4. Consent invariants (non-negotiable)

1. **No server-side client detection.** The *publishing* direction is born
   silent (the human clicks share; the go-live page's room audio starts
   muted), and the page reports its own state. The watch page (ears only,
   `canPublish=false`) defaults audio ON, falling back to the unmute click
   when browser autoplay blocks it; it splits audio by track source
   (mic = voices, everything else = stream) behind a voices on/off toggle,
   so a CLI viewer keeps the game audio without hearing the room's voices
   twice, plus a volume slider and fullscreen.
2. **ON AIR is loud.** The voice strip in a live room leads with ⦿ ON AIR,
   and the first Ctrl+V there demands a second Ctrl+V to confirm you are
   audible to anonymous link-holders. The confirm arms at **registration**
   (a pending stream warns too, with softer wording), and a session already
   sitting in the voice channel gets a banner on the Pending → Live edge:
   the channel persists between streams, so a co-host can predate `/golive`.
3. **Nobody subscribes before media flows.** The watch grant is withheld
   while the stream is pending (grace still counts as live so refreshes
   reconnect); the watch page connects off the state poll's `live` flag,
   never on load. A pending stream's voice channel is not listenable.
4. **No invisible speaker.** Every mouth in the room is a CLI voice
   participant on the strip's roster: no browser mic exists, so the roster
   is complete by construction. Anonymous *ears* are expected (the count is
   shown); anonymous *mouths* are forbidden: watch grants are
   `canPublish=false` at the SFU level, so a tampered page still cannot
   open a mic.
5. **Voice is CLI-only, zero exceptions.** The publish grant carries
   `screen_share`/`screen_share_audio` only; a streamer talks through CLI
   voice like everyone else (macOS included). One audio path per sound:
   program audio lives on the watch page or in the CLI's stream viewer,
   voices live in CLI voice; see `../voice/CONTEXT.md` §7/§10.

## 5. Testing

- `registry_test.rs`: the phase machine: one-stream-per-user, pending
  visibility, the exactly-once `went_live` transition and its
  `went_live_at` stamp (set on the first media report, kept through a stop
  and resume), grace on stop,
  heartbeat counting (including the `WATCHERS_MAX` cap),
  teardown, username lookup, the claim-once publisher lock, and all four
  TTL transitions via the clock-injected `sweep_at` (pending expiry,
  live → grace, grace teardown, watcher pruning). The teardown tests pin
  the `EndReason` and the report age each path hands the log line. OBS
  side: ingress stored/reused on re-runs, publisher-kind conflicts both
  ways, `report_obs` phase transitions, and
  `EndedStream.ingress_id` on stop and sweep. Audience side: `note_viewer`
  announces each named viewer once per stream (repeat visits, the streamer's
  own room, and an unknown streamer stay quiet; a fresh stream re-announces
  the same regular) and stays quiet while pending without burning the
  announcement.
- `live_test.rs`: the live strip source: a pending stream is not offered,
  a live one is stamped with when it went live, and its body names the
  title, the watcher count, the streamer and the key.
- `ui_test.rs`: the OBS overlay renders every hand-copied value unclipped
  and survives a tiny terminal.
- `input_flow_test.rs::only_esc_closes_the_stream_modal`: keys, Enter, and
  a left click all leave the handoff modal up; Esc closes it.
- `chat/ui_test.rs::stream_header_never_lets_the_watch_url_touch_the_right_edge`:
  the header row's watch URL always ends one column short of the edge.
- `chat/state_internal_test.rs`: `/golive` parse routing (console vs `obs`
  vs `stop`) and the title clamp.
- `activity/filter_test.rs`: the `is watching` line ships to #lounge and
  reads `bob is watching mat's stream`.
- `activity/event_test.rs`: feed titles are mention-safe: `@` is stripped
  before a `/golive` or cyberspace title lands in a #lounge body (the
  lounge feed's "bodies never contain `@`" contract).
- `chat_room_test.rs` (late-core): the stream room follows the account
  through a rename; a reclaimed username does not inherit the old room.
- `svc_test.rs`: the stream-ban gate on `go_live`: a banned user is refused
  with no half-registered stream left behind, an expired row does not block
  (expiry is read-time only), and lifting the ban restores `/golive`; the
  watch URL carries `?voices=off` only when asked.
- `chat/ui_test.rs::stream_header_says_what_the_keys_do_for_a_session_that_can_play`:
  a live stream's row leads its right side with the state of F4 and F5
  while one plays (`/watch to stop` for a CLI with no F5) or `F4 watch · F5
  listen`, keeps the keys over the link in a row too tight for both, and
  says nothing about them while pending.
- `chat/state_internal_test.rs::bare_watch_toggles_streams_with_the_selected_rooms_live_stream`:
  a bare `/watch` always records the toggle, carrying the selected room
  only while its stream is live, and `/watch @user` stays the browser
  request.
- `video/state_test.rs`: a live stream sits in a chat pane until taken
  full screen, follows into any room's pane while it plays, hides its
  picture and plays on when no pane seats it, stops when F4 and F5 leave
  nothing of it in its own room and comes back seen or heard when asked
  for again,
  starts by itself while the switch is on, plays from its ticket
  (`video_play_stream`), has no pause, seek or position, ends when the
  stream does, offers its watch page when it fails, and never prints its
  token.
- `chat/ui_test.rs::room_header_seats_an_inline_stream_above_the_messages`
  and `room_header_gives_a_stream_no_rows_in_a_pane_too_short_for_it`: the
  picture's rows, the rectangle reported to the player, the drawn-room
  cell, and a short pane that draws no picture;
  `stream_rail_label_is_the_username_and_a_bracketed_watcher_count` covers
  the `♪` marker.
- `stream/svc_test.rs::a_viewer_in_the_streams_voice_channel_gets_no_voices_with_the_stream`:
  the one voices rule, for the page and the CLI.
- `late-cli/src/ws_test.rs`: `video_play_stream`, `video_hide`,
  `video_voices` and `video_sound` deserialize from their wire names. `late-cli/src/video_test.rs`: the mpv command line for a stream,
  and `video_stream` needing everything but yt-dlp.
  `late-cli/src/stream_view_test.rs`: the canvas, the fit, the composed
  frame, and which audio plays (the voices rule and the sound switch).
- `chat/svc_test.rs::mod_stream_ban_ends_the_live_stream_and_persists_the_block`:
  `/mod ban stream` tears a live stream out of the registry and writes the
  row; `/mod unban stream` clears it.
- Stream-owner moderation: `MODERATION.md`, Tests.
- `api_test.rs::stream_endpoints_serve_the_watch_and_publish_flow`: the
  whole HTTP flow end to end against a real registry + DB, including the
  404s for dead capability ids and the watch grant's identity contract:
  the token's `sub` is `viewer-{watcher_id}`, a retry with the same watcher
  id reuses it, a different watcher is a different participant, and a
  missing or off-shape watcher id is a 400 (asserted by decoding the JWT,
  since the identity is what LiveKit dedupes participants by).
- `late-web/src/pages/live/live_test.rs`: capability-id validation (the
  proxy-path injection gate), page rendering (audio-on defaults, voices
  toggle, volume, fullscreen pinned; the grant fetch carries the watcher id;
  no "reload to retry" dead end; the go-live page has no browser mic),
  the watcher-id gate on the grant proxy, upstream-status forwarding, and
  the claim cookie exchange.
- `late-cli/src/voice_test.rs`: the `keep_remote_audio` policy: other
  users' mics play; `stream-*` publishers (any source label) and all
  program audio never do.
- LLM agents run targeted tests via `make test ARGS="-p late-ssh --lib -E
  'test(stream)'"`; never raw cargo test.

## 6. Moderation

Every staff path (`/mod kick stream`, `/mod ban stream` with its persisted
`stream_bans` row, `/mod kick voice`, `/mod kick|ban server`) runs through
`StreamService::stop`, which drops the URLs **and** force-disconnects the
`stream-{user_id}` publisher; room tools alone never touch the media. A
streamer bans and unbans in their own room through `STREAM_OWNER` caps,
granted from `created_by` (never the derived `ChatRoom::owner_id`) on
`game_kind='stream'` rooms only, with no rank and no power over a staff ban. A
room ban also refuses the voice ticket. The full rules and their tests are in
[`MODERATION.md`](MODERATION.md).

## 7. Known gaps / follow-ups

- Metrics: no `record_stream_*` telemetry yet (streams started, watcher
  peaks: the experiment's own metrics, streams started per week, peak
  concurrent watchers per stream, and chat/voice joins during a stream, are
  currently only readable from logs/registry; the kill condition was nobody
  streaming for a month, shelving the surface and keeping the token plumbing
  and web viewer for arena spectators). The `stream ended` line carries the fields a
  teardown-reason counter would want. This is the first thing to build if
  streams get a regular audience: it is the prerequisite for measuring
  anything in the bandwidth note below.
- Bandwidth is the one cost that scales with *viewers* rather than sessions:
  the SFU re-sends the publisher's bitrate once per subscriber, so node
  egress is roughly `publisher_bitrate × viewers`. The console path is
  capped (`golive.html` pins `screenShareEncoding` to 1.5 Mbps at 15fps,
  see §3.2); the **OBS path is uncapped by construction**, since
  `enable_transcoding: false` leaves no encoder to clamp the bitrate or
  build simulcast layers, so a 20 Mbps OBS profile is a 20 Mbps per-viewer
  bill and a slow viewer just loses packets. Enabling transcoding is the
  wrong trade (it buys a bandwidth saving we are not yet paying for with
  CPU the node needs for sessions); the cheap fix is bitrate guidance in
  the `/golive obs` handoff modal, which nobody has written yet. Full
  capacity analysis in `SCALE.md` Pain Point 8.
- A renamed streamer keeps their room under the old `{username}-live` slug
  (cosmetic only: the slug is not shown anywhere user-facing).
- Splash tips carry no `/golive` line yet.
- "N watching" counts heartbeats, which are page presence, not media. A
  viewer stuck on "could not connect" still counts, so the streamer's number
  can overstate who is actually seeing the picture. Deliberate for now (the
  page is the audience signal, and watch pages are anonymous by design), but
  it is why a broken viewer is invisible from the streamer's side.
- The node's UDP receive buffer is the kernel default and LiveKit says so at
  every boot: `UDP receive buffer is too small for a production set-up
  {current: 425984, suggested: 5000000}`. A screen share fanned out to
  several subscribers overruns it, which reads as sustained loss on *every*
  viewer (nack ratios around 0.4-0.5 in the congestion logs), not just the
  one with a bad link. Fix is `net.core.rmem_max`/`rmem_default` on the
  host; it cannot come from the pod, since a hostNetwork pod may not set
  `net.*` sysctls, and it has no home in this repo (the RKE2 script is
  one-shot bootstrap, not a reconciler). This is the symptom the bandwidth
  note above predicts: the node's packet path gives out well before the
  bandwidth bill does, and it is already visible at today's traffic.
- TURN is enabled (`infra/livekit.tf`: UDP 3478, TLS 5349, relay range
  30000-40000) and clients do allocate relay candidates, but there is no
  TURN on 443: nginx owns that port. A viewer behind a firewall that permits
  only 443 has no path. Separately, ICE prefers a direct host pair, so a
  path that comes up and *then* dies is not rescued by TURN without an ICE
  restart; the page's reconnect covers that.
- The tavern TV prop, arena spectator reuse, and a public `late.sh/live`
  stay future work.
