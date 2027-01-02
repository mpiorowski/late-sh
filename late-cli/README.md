# late

Companion CLI for [late.sh](https://late.sh) — a cozy command-line clubhouse for computer people.

Connects to the SSH session and streams lofi audio locally with a live visualizer synced to your terminal.

## Install

macOS / Linux / Termux:

```bash
curl -fsSL https://cli.late.sh/install.sh | bash
```

On Termux, the installer detects the environment and downloads the Android build. On NixOS, use the flake below; the installer warns that the prebuilt binaries need nix-ld.

Windows PowerShell (x64):

```powershell
irm https://cli.late.sh/install.ps1 | iex
```

The PowerShell installer places `late.exe` in `%LOCALAPPDATA%\Programs\late` and prints a PATH hint if that directory is not available in the current shell.

Nix / NixOS:

```bash
nix run github:mpiorowski/late-sh#late
```

## Verifying downloads

Every release binary ships with a Sigstore build-provenance attestation, produced keylessly by the GitHub Actions release workflow. It proves the exact file was built by this repository's workflow at the tagged commit; there is no long-lived signing key anywhere. The bundle is published next to each binary as `<binary>.sigstore.json`.

The installers also verify each download against `sha256sums.txt` served from the [GitHub Release](https://github.com/mpiorowski/late-sh/releases) rather than from `cli.late.sh`, and fail closed if the checksum file is unavailable or does not match. A tampered download host cannot swap the binary under a trusted copy of the installer. The installer itself is served from the same host, so `curl ... | sh` still trusts `cli.late.sh` for the script; to remove that trust, run the installer from a checkout of this repository, or verify the provenance bundle by hand as below.

To verify a binary yourself with the GitHub CLI:

```bash
gh attestation verify late --repo mpiorowski/late-sh
```

Or offline with [cosign](https://github.com/sigstore/cosign) v3, using the published bundle:

```bash
tag=v0.27.11-cli
target=x86_64-unknown-linux-gnu
curl -fsSLO "https://cli.late.sh/releases/${tag}/${target}/late"
curl -fsSLO "https://cli.late.sh/releases/${tag}/${target}/late.sigstore.json"
cosign verify-blob-attestation late \
  --bundle late.sigstore.json \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  --certificate-identity-regexp '^https://github\.com/mpiorowski/late-sh/\.github/workflows/deploy_cli\.yml@refs/tags/'
```

The identity is always `deploy_cli.yml`, the workflow that runs the build. On a tagged release it is called from `release.yml`, and Sigstore names the called workflow, not the caller. The build always runs on the release tag itself, so the ref is `refs/tags/<tag>` for normal releases and manual redeploys alike. Pin the regexp to `@refs/tags/<tag>$` to check a specific version. cosign v2 needs `--new-bundle-format` added to the command.

## Build from source

```bash
git clone https://github.com/mpiorowski/late-sh
cd late-sh
cargo build --release --bin late
# binary at target/release/late (late.exe on Windows)
```

To install from the checkout, run `cargo install --locked --path late-cli`.
On Windows x64 MSVC, the repository's `.cargo/config.toml` enables the static
C runtime required by LiveKit's bundled WebRTC. If you override `RUSTFLAGS`,
include `-C target-feature=+crt-static` to keep the runtimes consistent.

## What it does

1. Opens an SSH session to `late.sh`
2. Streams audio (lofi/ambient/jazz/classical) to your local speakers
3. Runs a real-time FFT audio analyzer
4. Sends visualizer data back to the TUI over WebSocket
5. Syncs mute/volume controls between terminal and audio
6. Publishes the active track to Linux desktop media integrations through MPRIS

## Usage

```
late
```

That's it. On first run it will generate a dedicated SSH key at `~/.ssh/id_late_sh_ed25519`.
If you want to use a different key, pass `--key /path/to/key`.
For YubiKey/FIDO security-key identities, use `--ssh-mode openssh` so OpenSSH
handles PIN and touch prompts. In openssh mode, omitting `--key` lets OpenSSH
use your normal `~/.ssh/config`, agent, and default identity discovery.

### Options

```
--config <path>           Config file override (default: ~/.config/late/config.toml)
--ssh-target <host>        SSH target (default: late.sh)
--ssh-port <port>          SSH port override
--ssh-user <user>          SSH username override
--key <path>               SSH identity file override
--ssh-mode <mode>          SSH transport: native (default), openssh, or old
--ssh-bin <command>        SSH client command for openssh/old modes (default: ssh)
--audio-base-url <url>     Audio stream URL
--audio-output-device <n>  Audio output device name (default: system default)
--api-base-url <url>       API URL for WebSocket pairing
--youtube-player <player>  YouTube queue player: auto (default), mpv, or webview
--no-mpris                 Don't publish playback to Linux desktop media (MPRIS)
-v, --verbose              Debug logging (file-backed on interactive terminals)
```

### Config File

`late` also reads a flat TOML config file from `$XDG_CONFIG_HOME/late/config.toml`
or `~/.config/late/config.toml`. Use `--config <path>` to point at another file.
Precedence is: CLI args, env vars, config file, built-in defaults.

Example:

```toml
ssh-mode = "openssh"
key = "/home/alice/.ssh/id_ed25519_sk"
audio-output-device = "Built-in Audio"
verbose = false
```

Supported file keys are `ssh-target`, `ssh-port`, `ssh-user`, `ssh-mode`, `key`,
`audio-base-url`, `api-base-url`, `audio-output-device`, `youtube-player`,
`mpris`, and `verbose`.
TUI keybinds, themes, layouts, and other in-app preferences are saved
server-side, not in the CLI config file.

## Requirements

- Linux, macOS, or Windows x64 (WSL works too)
- Working audio output device
- Rust toolchain (if building from source)

On Linux desktops, `late` publishes the selected YouTube, Icecast, or radio
track over MPRIS, including title, artist, duration, and source details when the
server provides them. Play/pause and the volume slider map to the session's
mute and volume, routed through the server like the TUI's own keys. If no desktop D-Bus session is available (for example, in a
headless shell), the CLI continues normally without MPRIS. To keep media keys
and widgets for another player, turn it off with `--no-mpris`, `LATE_NO_MPRIS=1`,
or `mpris = false` in the config file.

`--ssh-mode openssh` uses a system OpenSSH client with an internal ControlMaster
connection. It is the recommended mode for YubiKey/FIDO security-key identities
and other OpenSSH-managed auth flows because OpenSSH owns the PIN/passphrase,
touch prompt, terminal echo, agent, and `~/.ssh/config` handling.

`--ssh-mode old` keeps the legacy OpenSSH-through-PTY behavior and still depends on a system `ssh` binary.
`--ssh-mode native` uses an embedded `russh` client, records host keys in `~/.ssh/known_hosts`
with accept-new semantics, fetches the pairing token over a dedicated SSH exec handshake, and
does not require OpenSSH on `$PATH`. Native mode intentionally does not fall back to the legacy
`LATE_SESSION_TOKEN=` banner protocol, so it will fail fast against an older server.

If your audio device does not support the stream's native `44.1 kHz` output rate, the CLI now falls back to a supported device rate such as `48 kHz` and resamples locally. Native `44.1 kHz` playback is still preferred when available.

By default, the CLI uses the system default output device. If CPAL resolves that to the wrong sink, pass `--audio-output-device "<device name>"` or set `LATE_AUDIO_OUTPUT_DEVICE`.

On WSL, audio startup failures now include a targeted hint covering `DISPLAY`, `WAYLAND_DISPLAY`, and `PULSE_SERVER` so users get an actionable fix path instead of only raw ALSA errors.

For debugging, `late --verbose` writes parent CLI logs to a file when stderr is
an interactive terminal, so debug output does not corrupt the TUI. The startup
notice prints the path. Set `LATE_LOG_STDERR=1` to log to stderr anyway,
or redirect stderr with `late -v 2>late-debug.log`.

The shared YouTube queue plays through your own `mpv` (0.36 or newer) and
`yt-dlp` when both are installed, with no extra window; in a Kitty-graphics
terminal outside tmux/screen the track's video shows in Home's music tile
(`v` then `p` swaps it for the queue list). Without them, `late` uses its
embedded webview helper. It also falls back to the helper for the rest of that
run when mpv cannot play the first track it tries or fails two different tracks
in a row; one bad track among good ones is only skipped. `--youtube-player mpv|webview|auto` (or
`LATE_YOUTUBE_PLAYER`, or `youtube-player` in the config file) picks one
yourself. The queue's sound is one mpv and its picture another, so showing or
hiding the picture never touches what you hear. They log to `queue.log` and
`queue-picture.log` in `$XDG_STATE_HOME/late/` or `~/.local/state/late/`
(override with `LATE_QUEUE_LOG` and `LATE_QUEUE_PICTURE_LOG`). A stale
`yt-dlp` is the usual reason mpv stops playing YouTube: update it, and make
sure the new one is the first on your `PATH`.

The embedded YouTube helper writes WebKit/GStreamer stderr to
`$XDG_STATE_HOME/late/webview.log` or `~/.local/state/late/webview.log` by
default. Override it with `LATE_WEBVIEW_LOG`; set `LATE_WEBVIEW_DEBUG_STDERR=1`
to combine helper stderr with the parent debug stream. On Linux the CLI sets
`WEBKIT_DISABLE_DMABUF_RENDERER=1` for the helper unless you already provided a
value.

YouTube links shared to News can play right in the terminal (`w` on the card)
when `late` runs in native mode on Linux or macOS, in a Kitty-graphics terminal
(kitty, Ghostty, WezTerm, Konsole, Rio) outside tmux/screen, with `mpv` 0.36 or
newer and `yt-dlp` installed. `LATE_MPV_BIN` and `LATE_YTDLP_BIN` point at
specific binaries; mpv's stderr goes to `$XDG_STATE_HOME/late/video.log` or
`~/.local/state/late/video.log` (override with `LATE_VIDEO_LOG`). The radio and
the YouTube booth go quiet while a video plays and come back after.

## Privacy

The CLI connects to `late.sh` using your SSH key. Only your key **fingerprint** is stored — not the full public key. No IP logging, no tracking.

To spot lag, the CLI times two round trips every few seconds (the SSH connection, and how fast your terminal answers) and sends them to the server, which keeps them only as fleet-wide histograms by operating system, never per user.

If you'd rather not use your real key:

```bash
ssh-keygen -t ed25519 -f ~/.ssh/late_throwaway
late --key ~/.ssh/late_throwaway
```

## License

This repo is source-available under [`FSL-1.1-MIT`](../LICENSE). See
[`LICENSING.md`](../LICENSING.md) for the plain-English usage policy.
