# Plan: retiring the webview from CLI YouTube

Status: the first step is shipped, the rest is open. The paired CLI plays the YouTube queue through the user's own `mpv` and `yt-dlp` by default and keeps the `late-webview` helper as the fallback (`late-cli/CONTEXT.md`, "YouTube queue"; `late-ssh/src/app/audio/CONTEXT.md` §17). This file holds what is left. Delete it when the webview is gone or the decision is made to keep it for good.

## Goal

YouTube in the CLI should not need WebKitGTK. The webview is where most "YouTube does not work" reports come from on Linux, and it is the only reason `late` ships a second binary there.

## Why the webview is the weak path

- WebKitGTK has no decoders of its own on Linux. All media goes through GStreamer, and the decoding and output plugins are optional distro packages. Users have to install `webkit2gtk-4.1 gst-plugins-good gst-libav`. Windows (WebView2/Edge) and macOS (WKWebView) do not have this problem.
- On Arch, `webkit2gtk-4.1` hard-depends only on `gst-plugins-base-libs` and `gst-plugins-bad-libs`; `gst-plugins-good`, `gst-plugins-bad`, and `gst-libav` are optional. The Nix build works only because the flake bundles plugins and sets `GST_PLUGIN_SYSTEM_PATH_1_0`.
- What YouTube needs from GStreamer (package ownership checked on Arch):

| Need | Plugin | Arch package |
|---|---|---|
| WebM container | `matroska` | gst-plugins-good |
| VP9 video | `vpx` | gst-plugins-good |
| MP4 container (fallback) | `isomp4` | gst-plugins-good |
| Audio output | `autodetect` + `pulseaudio` | gst-plugins-good |
| Opus audio | `opus` | gst-plugins-base (not base-libs) |
| H.264 / AAC | `libav` | gst-libav |

- `libwebkit2gtk-4.1.so` references `autoaudiosink` and `webkitaudiosink`, so without `gst-plugins-good` YouTube is silent even with every codec present.

## What the mpv path costs, stated plainly

- It is the user's own `mpv` and `yt-dlp`, never bundled and never run on the server: the server still routes only a `video_id`. That is the same shape as News video and chat links (`late-cli/VIDEO.md`).
- It is not the official player. yt-dlp plays no ads and shows no YouTube branding, which YouTube's terms do not allow for; the owner accepted that for a client-side, user-installed player. The lever YouTube holds is the Data API key booth submissions need (`LATE_YOUTUBE_API_KEY`).
- yt-dlp goes stale. When YouTube changes its checks an old yt-dlp gets HTTP 403 and the CLI falls back to the webview for that run (`webview_after_failure`). Measured on one machine: a nine-month-old yt-dlp failed every start, a five-week-old one played.
- mpv takes about eight seconds to start a track with a current yt-dlp (three for yt-dlp, five that mpv's hook waits for a fresh YouTube URL to become valid), so the CLI moves a late start up to the queue's position once.

## What is left

1. **Decide when the webview goes.** `late_ssh_youtube_player_reports_total{player}` counts each session's player and each change: `mpv`, `webview_no_tools`, `webview_after_failure`, `webview_forced`. `webview_no_tools` is how many people would lose YouTube in the CLI without the helper; `webview_after_failure` is how often mpv breaks in the field. Retiring it removes `late-webview`, its release artifacts and installer steps (`late-cli/DISTRIBUTION.md`), the flake's WebKitGTK and GStreamer inputs, and `WebviewPlaybackController`.
2. **Say why mpv failed, in the TUI.** A fallback is silent today: the reason is in `queue.log` and the server's `warn`. The watch setup box already names missing pieces for a video (`late-ssh/src/app/video/`); the music dock could say "update yt-dlp" the same way.
3. **A setting in the TUI.** The player is chosen per machine by `youtube-player` in the CLI config (`auto`, `mpv`, `webview`). A per-device setting would live with mute and volume on `user_ssh_keys.settings` and go to the CLI over the pair socket.
4. **A way back from the fallback without restarting `late`.** The CLI gives up on mpv for the rest of the process, so a user who updates yt-dlp has to restart. A timed retry was left out on purpose: with a stale yt-dlp it would open and close the webview window over and over.
5. **Windows.** mpv's IPC there is a named pipe, which `video.rs` does not speak (`IpcStream` is unix only), so Windows stays on the webview (`can_play_queue` refuses `Platform`).

## Rejected

- **A browser chain** (the user's Chromium or Firefox in app mode running the IFrame player, then the webview). ToS-clean, but another window, profile directories, snap and Flatpak lookups and a per-browser crash guard. The owner turned it down in favor of mpv.
- **Native audio extraction in the CLI** (resolve an audio itag and decode it with symphonia). The same terms problem as yt-dlp with none of its upkeep: extraction breaks every few weeks as YouTube changes signature and PO-token checks, and the fixes would have to ship in `late`.
- **A server-side proxy.** Redistribution plus copyright exposure, bandwidth cost, and datacenter IP blocks.
- **Bundled GStreamer codec pack** for the webview. It would remove `gst-plugins-good` and `gst-libav` but not `webkit2gtk-4.1` (about 130 MB, a system engine that cannot be vendored small).
- **AppImage of WebKitGTK plus GStreamer**: 150 to 250 MB; WebKit helper processes, the bubblewrap sandbox, and mesa/GPU ABI make it fragile.
- **CEF or Electron**: a 100 MB+ download, a rewrite, and Chromium's sandbox is blocked by AppArmor unprivileged-userns restrictions on Ubuntu 24.04+ without a shipped profile.
- **Qt WebEngine** (needs the Qt stack), **Servo** (uses GStreamer on Linux, not production-ready), **Ultralight / Sciter** (cannot play YouTube).
