# late-cli video watch

A YouTube News story, or a YouTube link in chat, played in the user's own terminal through `mpv` (`src/video.rs`): the protocol, the mpv child, and what the CLI owns. Part of the CLI's pairing protocol (`PAIRING.md`); the server side is `late-ssh/src/app/video/CONTEXT.md`, one player for both. The CLI cannot tell them apart: each is a rectangle and a URL. A live stream plays through the same player from a ticket instead of a URL ("Live streams" below).

A YouTube story in News, or a link in chat, plays in the user's own terminal through their `mpv` (kitty graphics output, shared-memory frames) and the `yt-dlp` mpv's ytdl hook calls. No media crosses SSH. The TUI decides the rectangle, paints it black, and keeps every key; `src/video.rs` owns the mpv child and its IPC socket.

Server to client, only to a CLI that advertised `video` (`left`/`top` are 0-based cells, `cols`/`rows` the size, `start_s` where to begin: 0 for the top, the position the server saved for a resume, absent from a server that predates resumes; `control` is `toggle_pause`, `seek_back`, `seek_forward` (10 s), `seek_back_far`, `seek_forward_far` (60 s), `restart` (back to the top), or `toggle_mute`):

```json
{ "event": "video_play",    "play_id": 7, "url": "https://www.youtube.com/watch?v=...", "left": 10, "top": 3, "cols": 100, "rows": 28, "start_s": 1391 }
{ "event": "video_place",   "play_id": 7, "left": 0, "top": 0, "cols": 180, "rows": 44 }
{ "event": "video_control", "play_id": 7, "control": "toggle_pause" }
{ "event": "video_stop",    "play_id": 7 }
```

Client to server, on every state change and once a second while playing or paused (riding the 1 s heartbeat tick). `duration_s` is `null` for a live stream:

```json
{ "event": "video_state", "play_id": 7, "state": "starting" }
{ "event": "video_state", "play_id": 7, "state": "playing", "position_s": 83, "duration_s": 724 }
{ "event": "video_state", "play_id": 7, "state": "paused",  "position_s": 83, "duration_s": 724 }
{ "event": "video_state", "play_id": 7, "state": "ended" }
{ "event": "video_state", "play_id": 7, "state": "failed", "message": "mpv exited with status 2" }
{ "event": "video_state", "play_id": 7, "state": "stopped" }
```

Live streams. A live stream's room plays the stream through the same mpv, in a rectangle the server places inside the room's pane (or over the whole terminal, full screen; the CLI cannot tell and does not care), with no browser and no webview (WebKitGTK ships without WebRTC on Arch and the other distros checked, so a webview window can never show it). Only to a CLI that advertised `video_stream`:

```json
{ "event": "video_play_stream", "play_id": 8, "livekit_url": "wss://rtc.late.sh", "token": "<jwt>", "voices": true, "sound": "stream", "left": 10, "top": 3, "cols": 100, "rows": 28 }
```

- The ticket is the web watch page's: subscribe-only, hidden from rosters, for the stream's LiveKit room. `src/stream_view.rs` (`StreamFeed`) joins with the LiveKit SDK the CLI already links for voice, so the WebRTC stack is libwebrtc on every platform.
- Video: every decoded frame is scaled to fit a fixed canvas, centered on black, and written to mpv's stdin as raw I420 (`--demuxer=rawvideo`, the canvas's size on the command line, `--untimed --profile=low-latency --cache=no`: each frame is shown as it arrives). The canvas (`Canvas::for_pixels`) is the rectangle's own pixel size at spawn, capped at 1920x1080 and made even; it is fixed because raw video carries no size and a WebRTC sender changes resolution whenever it likes. A frame that arrives while mpv is still taking the last one is dropped, never queued. A later `video_place` to a rectangle of the same size in cells moves mpv's output as for a video. One to another size (inline to full screen, a resized terminal) replaces mpv: the old one is killed and its frame settled, and a fresh one draws on a canvas cut for the new rectangle (`VideoPlayer::show_picture`, `PlaceOutcome::Shown`), since mpv would only stretch the old canvas. The viewer never leaves the room, so the sound does not break.
- Audio never passes through mpv. The viewer holds a `PlatformAudio` (shared with the voice runtime's when one is up), so the tracks it stays subscribed to play through the SDK's audio device: the stream's own audio (a `stream-*` publisher: the go-live console or the OBS ingress) while `sound` is `stream`, the room's microphones only when `voices` is true. The server sends `voices: false` to a viewer sitting in the stream's voice channel, who already hears them through `voice.rs` (one audio path per sound; `keep_audio`, on the `stream-` prefix both modules share, `voice::STREAM_PUBLISHER_PREFIX`). A viewer who joins or leaves that channel while the stream plays gets

  ```json
  { "event": "video_voices", "play_id": 8, "voices": false }
  ```

  and the viewer drops or takes back the room's microphones on the spot (`StreamFeed::set_voices`).
- Sound. `sound` is what plays besides the voices: `stream`, the stream's own audio with the house audio silenced as for any play, or `music`, the house audio left on and the stream's own audio dropped (disabled, then unsubscribed). A server from before the switch sends none, which is `stream`. The server's F5 switches it on a playing stream, only to a CLI that advertised `stream_sound` (sent with `video_stream`):

  ```json
  { "event": "video_sound", "play_id": 8, "sound": "music" }
  ```

  The viewer drops or takes back the stream's own audio on the spot (`StreamFeed::set_sound`; one `keep_audio` rule decides every track by `voices` and `sound`), and the house audio follows at once (`VideoPlayer::silences_house`).
- `video_control` carries only `toggle_mute` for a stream (the server sends nothing else), and the mute is the viewer's, not mpv's; any other control is dropped. There is no pause, seek or resume.
- `video_state` is the same: `starting` until mpv has a first frame, then `playing` once a second with a `position_s` that counts frames at a nominal 30 fps and a `duration_s` that grows with it (mpv's view of a pipe), neither of which the server shows. A viewer that cannot join its room, or loses it, reports `failed` (`VideoFailure::Stream`, checked before mpv's own exit, since the viewer closing stdin is what ends mpv); the viewer's task stores the reason and logs nothing, so the pair loop's one `match` is where it is logged. The stream ending is the server's to notice (its registry); it sends `video_stop`.
- Hiding. A stream outlives its picture: when its room leaves the screen the server sends

  ```json
  { "event": "video_hide", "play_id": 8 }
  ```

  and the play carries on with no mpv (`Show::Stream { screen: None }`): mpv is killed and its last frame settled, the viewer stays in the room and its sound plays on, and it unsubscribes from the video track, so a stream only listened to costs no video bandwidth or decoding (`StreamFeed::hide_picture`). While hidden the CLI still reports `playing` once a second (position 0), which is what keeps the server from counting the play lost. The next `video_place` brings the picture back the way a new size does: a fresh mpv in that rectangle, on a canvas sized for it, fed by the same viewer (`StreamFeed::show_picture` resubscribes). `video_hide` for a URL play is dropped: a video has no life without its mpv. The house audio stays as `sound` has it for as long as the play exists, hidden or not.
- Leaving: dropping the play drops the `StreamFeed`, which closes its room connection.

`ended`, `failed`, and `stopped` are final: mpv is gone and whatever it left in the terminal is settled, so the server can re-assert its own terminal modes (see "Terminal residue"). `message` is for the server's log, never shown raw.

Capability. `video::probe` runs once at startup and `video::blockers` (pure) returns every failing precondition: native SSH mode (`not_native`), Linux or macOS (`platform`), no `TMUX`/`STY` and a `TERM` not starting with `tmux`/`screen` (`multiplexer`), a Kitty-family env hint, the same ones the CLI forwards for images (`not_kitty`), nonzero `TIOCGWINSZ` pixel size on stdout (`no_pixel_size`), `mpv --version` parsing to 0.36 or newer (`no_mpv`, `mpv_too_old`; an unparseable version counts as too old), and `yt-dlp` on `PATH` or at `LATE_YTDLP_BIN` (`no_ytdlp`). Empty appends `video` to `capabilities`; otherwise `client_state.video_blockers` lists them. `video::can_play_streams` appends `video_stream` when nothing but `no_ytdlp` fails, since a stream never calls yt-dlp. The probe result is logged once at `info`.

Lifecycle invariants:
- At most one mpv per CLI. `video_play` while one runs kills the old one first, unreported. Any message whose `play_id` is not the running play is dropped, as are controls before mpv's IPC socket is up.
- Only `http://`/`https://` URLs reach mpv (`failed` otherwise), the same gate as `open_url`.
- mpv args are built whole by `mpv_args` (pure, tested as a full vector): `--no-config --really-quiet --terminal=no --log-file=<video.log> --vo=kitty --vo-kitty-use-shm=<yes|no> --vo-kitty-alt-screen=no --vo-kitty-config-clear=no`, the six geometry numbers, `--ytdl=yes`, a 720p format cap that asks for the HLS variants first (`protocol^=m3u8`; YouTube serves ffmpeg's open-ended range request at playback speed, so a direct stream never caches ahead and every seek stalls for seconds, while HLS segments are bounded requests at full speed; the direct streams remain the fallback), `--start=<start_s>` when it is not zero (the resume; HLS seeks instantly, so a resumed play opens as fast as a fresh one), `--volume=100` (full level, as any video player opens; the house volume is for the radio, which is silenced while a video plays), `--keep-open=no`, `--input-ipc-server=<XDG_RUNTIME_DIR or temp>/late-video-<pid>.sock`. `--vo-kitty-left/top` are 1-based, so the CLI adds one to the TUI's cells; `--vo-kitty-width/height` come from the tty's pixel-per-cell ratio at spawn. `use-shm` is `yes` only on kitty and Ghostty (`KittyTerminal::supports_shm`, from the env hint that identified the terminal): mpv does not fall back when a terminal cannot read shared-memory frames, so WezTerm, Konsole and Rio get escape-coded frames. `alt-screen=no` is load-bearing: `yes` switches screens and wipes the TUI on exit. `config-clear=no` only keeps mpv from clearing on a reconfigure; what mpv writes around the frames regardless is handled by the relay (below).
- mpv's stdout is a pipe, not the tty. A relay thread (`spawn_relay`) reads it and writes what each read completes to the tty as one write, under the same stdout lock the SSH forwarder uses. `TtyFilter` holds a sequence a read cut in half, so a graphics command can never have the TUI's bytes land inside its payload. The forwarder still writes between any two relay writes (each SSH packet is its own write, and a big TUI draw spans several), so every relay write is self-contained: it is wrapped in `ESC 7` / `ESC 8` (cursor save and restore; the TUI never uses them), so a TUI draw split around it finds the cursor where it left it, and mpv's cursor moves never go out alone but in front of each graphics command they position, so a frame lands where mpv put it (the terminal places an image at the cursor when its last chunk lands, and an escape-coded frame is hundreds of chunks across many reads). The filter drops what mpv 0.41's `vo_kitty` writes besides frames (captured with stdout on a pipe): `ESC[?25l` and `ESC[?1003h` on start, `ESC[?25h` and `ESC[?1003l` on exit, plus `?1049` defensively; each would change state the TUI owns, so they are dropped rather than restored. mpv's `ESC_Ga=d;ESC\` (delete every image on screen), written at both ends of an output, would take the TUI's images too, so it becomes `settle_sequence`'s delete for each cell the relay placed frames at since the last one; written as mpv tears its output down, it lands after that output's last frame. mpv draws with all six geometry options given and needs no tty of its own.
- `video_place` moves mpv's output in place (`place_commands`, pure, tested as a whole vector): the six geometry options are set over the socket, then `vo` is set to `null` and back to `kitty` so mpv rebuilds the output with them (mpv 0.41 reads them only when it configures the output, and setting `vo` to its current value is a no-op). The stream, position, pause and mute carry on; nothing is reported. The old frame is settled before the swap, since the delete targets its origin cell and the new frame may cover it; frames mpv drew at the old geometry that were still in the pipe go when mpv's teardown delete reaches the relay (above). A place that arrives before the socket is up waits on `Screen::pending_place` and goes out from the first connected `poll`. The outcome is the closed `PlaceOutcome` (`Moved`, `Shown`, `Deferred`, `Unchanged`, `Failed`), logged in `ws.rs`.
- `video_stop` sends `quit` over IPC, waits up to 500 ms, then kills. A dropped pair socket kills mpv from the reconnect loop (`end_video_without_socket`); the SSH session ending drops the `VideoPlayer`, whose `Drop` kills it and settles its rectangle (the CLI never leaves the alternate screen on its own, so the frame would otherwise sit over the shell). No mpv outlives `late`.
- mpv exiting 0 is `ended` (`--keep-open=no` quits at end of file). Any other exit, an IPC socket that never appears within 5 s, or a broken socket is `failed` with a `VideoFailure` (`UnsupportedUrl`, `NoPixelSize`, `RectTooSmall`, `Stream`, `Spawn`, `Inspect`, `IpcTimeout`, `Ipc`, `Exited`). The pair loop logs every outcome in one `match` (`log_and_settle_video_update`); `video.rs` never logs.
- stdin is null for a URL and the frame pipe for a live stream, stdout is the relay's pipe (above), stderr goes to the video log.

Terminal residue. A killed mpv writes no delete of its own, so its last frame stays on screen. After every final state (the relay joined first, so this follows the last frame) the CLI writes `settle_sequence`: a kitty `a=d,d=P` delete at the rectangle's top-left cell with `q=2` (no reply on stdin, which would be forwarded as keys). mpv moves the cursor to that cell and places every frame there with no centering, so the cell is under the image whatever its aspect; `P` frees the image data too, so a long video does not fill the terminal's image store. Only placements under that cell go, so the TUI's own images elsewhere survive. The server has nothing to restore: the TUI's mouse mode, cursor and images never change during a video.

Audio while watching. `silence_for_video` in `ws.rs` sets `PlaybackState::silenced_for_video` while `VideoPlayer::silences_house` holds (a video, or a stream whose `sound` is `stream`): the output callback emits silence and the decoder parks its stream, without touching `muted`, so nothing reaches the server and the stored mute stays as it was. The YouTube webview helper has no command channel from this process, so it is stopped (`suspend_for_video`) and not respawned until the silence lifts (the play ends, or a stream switches to `music`); then the heartbeat watchdog brings it back and it resyncs to the booth's current track.
