# late.sh

A cozy command-line clubhouse for computer people: chat, music, games, art,
news and profiles over SSH. `ssh late.sh` and you are in.

This file is the map. It says what the project is, where each domain lives,
the rules that cross domains, and how to build and test. Detail lives in the
`CONTEXT.md` next to the code it describes; read the matching one before
changing a domain.

## 1. Keeping the docs honest

- A context file says what is true now. No `Last updated` line, no dated
  entries, no "used to", "no longer", "since <date>": git log says when. The
  one running log is the incident log in `infra/RUNBOOK.md`.
- Ideas, roadmaps and parked designs go to a design doc (`SCALE.md`,
  `AUDIENCE.md`, `devdocs/`, a domain's own design file such as
  `deadchannel/GAME.md`), never to a context file. An open gap is a fact ("X does not do Y").
- A change that makes a doc wrong updates it in the same change. Update the
  local context for behavior inside a domain; update this file when a page,
  a domain, a cross-domain rule or a command changes. If code and a doc
  disagree, trust the code and fix the doc.
- A feature, key or screen change also updates
  `late-ssh/src/app/help_modal/data.rs` (it feeds the `?` guide and the bots'
  app context) and the splash tips in `late-ssh/assets/splash_tips/`.
- Keep this file under 500 lines. Past that, move detail into a seed doc next
  to the code and link it.

## 2. Workspace

| Crate | What it is | Context |
|-------|-----------|---------|
| `late-ssh` | SSH server (russh, port 2222), the TUI, HTTP API (4000), embedded IRC (6667 dev, 6697 TLS prod) | `late-ssh/CONTEXT.md` |
| `late-core` | Models, migrations, DB pool, shared helpers | `late-core/CONTEXT.md` |
| `late-web` | Web pages (axum, port 3000): landing, `/listen`, gallery, profiles, The Late Edition (`/paper`, with RSS), the atlas (`/atlas`), `/stream` proxy, `/live` | `late-web/CONTEXT.md` |
| `late-cli` | The `late` companion: launches SSH, plays audio locally, pairs over WS, voice | `late-cli/CONTEXT.md` |
| `late-webview` | The CLI's YouTube helper process (keeps WebKitGTK out of `late`) | `late-webview/CONTEXT.md` |
| `late-{nethack,dcss,brogue,usurper,dopewars,bashquest,codekeep,zork}` | Standalone door hosts, one pod each | the door's context under `late-ssh/src/app/door/` |
| `infra/` | Terraform for the RKE2 cluster, Liquidsoap/Icecast config | `infra/README.md`, `infra/RUNBOOK.md` |

Backing services: PostgreSQL (CloudNativePG), Icecast + Liquidsoap (house
radio), LiveKit (voice and streams), the OTLP collector with
VictoriaMetrics/Logs/Traces and Grafana (`monitoring/`).

```mermaid
flowchart LR
    Terminal["SSH client"] <-->|"SSH"| SSH["late-ssh<br/>TUI + API + IRC"]
    CLI["late CLI"] <-->|"pair WS"| SSH
    CLI -->|"audio"| IC["Icecast / third-party stations"]
    Browser -->|"pages, /listen"| WEB["late-web"]
    WEB -->|"/stream proxy"| IC
    LS["Liquidsoap"] --> IC
    SSH --> PG[(PostgreSQL)]
    WEB --> PG
    SSH -->|"tokens"| LK["LiveKit"]
    CLI <-->|"voice"| LK
```

Highest-risk areas: the SSH render loop under backpressure, connection
admission, chat sync consistency, pair-WS routing and state drift.

## 3. Rules that cross domains

### Sync render, async services

Rendering and the tick never do I/O: services own the DB and publish `watch`
snapshots and `broadcast` events; UI state drains them on tick and the UI
draws from local memory. The render loop, its dirty contract ("prove clean,
never prove dirty") and terminal output rules are in `late-ssh/CONTEXT.md`.

### The multi-replica rule

late.sh runs one SSH replica and is built as if several were already running
behind sticky sessions:

- **Truth lives in Postgres.** No process-global source of truth: no
  `Arc<Mutex<..>>` registry, `AtomicBool` switch, or per-process counter or
  daily cap another replica cannot see. A per-session mirror of DB state is a
  cache and fine.
- **Once-only actions are claimed in the DB.** Anything that must happen once
  per user or per world (a DM, a payout, a paid API call) wins a conditional
  `UPDATE ... WHERE <not yet> RETURNING` or a `pg_advisory_xact_lock` first and
  acts only on the win. Copy `User::claim_first_contact_invitation`,
  `Pot::lock_open`, `GamePayout::grant_multi`.
- **Cross-session fan-out goes through `LISTEN/NOTIFY`.** One LISTEN
  connection per process (`late-ssh/src/pg_listener.rs`): add the channel to
  its closed `Channel` enum, subscribe it in `main.rs`, run
  `start_notify_worker` over the queue. The worker gets `Signal::Resync` once
  the LISTEN is live (re-read there: it is the seed and the reconnect
  catch-up) and `Signal::Notify` per notify, and re-reads into a
  process-shared `watch`. Never open a domain-owned LISTEN connection. Copy news,
  daily matches, the field and the atlas (re-read only), the pot (payload applied
  in order), shop (several channels). Payloads carry ids, never state.
- **Background work dedupes through the DB**: claim a row first, or be
  idempotent and cheap enough to run on every replica.
- **Switches and fuses are rows**, never memory.
- **Presence goes through `app/presence`** (`late-ssh/CONTEXT.md`): rooms add
  a part to the per-session record, never a local registry. `active_users` and
  `SessionRegistry` stay local by design; add nothing to them.

Replica-ready, not over-engineered: one user's sessions on two replicas need
not sync live; a list that refreshes when its page opens is replica-ready;
only surfaces people sit and watch while others change them (News, chat, the
pot) get a NOTIFY-fed shared `watch`. Pick the cheapest correct
shape: read on open, then a notify, then anything more.

**Per-user state** (the bonsai, the pet, the tank, per-account settings)
follows one shape, worked in `late-ssh/src/app/bonsai/CONTEXT.md`: a pure
`state.rs`, one writer in `svc.rs` that locks the row, applies one rule,
stores it and notifies with the owner's id in one transaction, and a
`session.rs` render mirror that never decides or writes. It is for low-write
state; high-frequency shared surfaces (Artboard, house tables) need their own.

A design that cannot meet the rule says so in its local context and adds a row
to the ledger in `SCALE.md`, Pain Point 2, which also holds the rework plan.

### Security and scoping

- Every query over user-owned data filters by `user_id` in SQL
  (`user_scoped_model!`, `_by_user` methods). SQL lives in `late-core` models.
- Connection admission (per-IP rate limit, per-IP count, global permit) runs
  before the SSH handshake; the client IP comes from PROXY protocol behind the
  edge. Only public-key auth is accepted.
- Chat rooms are visible through membership only (`ChatRoom::list_for_user`).
  DM rooms canonicalize the pair (`dm_user_a < dm_user_b`) and keep durable
  endpoints. `#announcements` is admin-post-only, enforced in the send path.
  Message deletes are hard deletes.
- A server-side fetch of a user-supplied URL connects to public addresses only,
  by the one rule in `late-ssh/src/app/common/public_net.rs` (Files' downloader
  or the News reader's `PublicOnlyResolver`; never a new address list).
- IRC tokens and similar secrets are stored hashed; plaintext is shown once.

### Data

UUID v7 ids, `ON DELETE CASCADE` everywhere, forward-only migrations, change
notices in triggers. Rules and shared tables: `late-core/CONTEXT.md`.

### Chips

Every chip movement is a `ChipMove` variant written through
`UserChips::apply` with a `source_ref`; repeatable game prizes go through
`GamePayout::grant_multi`. `late-core/CONTEXT.md` has the ledger rules,
`app/leaderboard/CONTEXT.md` what counts on Top Chips,
`app/door/ingest/CONTEXT.md` the door milestone prizes, `app/hub/CONTEXT.md` the quest amounts, `app/hub/shop/CONTEXT.md`
the Shop prices, and each mechanic's own context its numbers (gilds, the
round, the pot, invites).

## 4. Pages

| Key | Page | Lives in |
|-----|------|----------|
| `0` | Clubhouse, the walkable tavern; the default landing page. `0` again goes down to the undercity (runners only) | `app/clubhouse`, `app/deadchannel` |
| `1` | Home: room rail, chat (rooms plus News, Mentions, RSS, Voice, Discover; more chat tiles for more rooms), music, the `now` tile (what waits on you, the live strip, the tables) and the things you keep alive; all tiles of one tree, arranged with `Ctrl+E` | `app/chat`, `app/live`, `app/zen` (the tree) |
| `2` | The Arcade: solo games, daily puzzles, the quest strip | `app/arcade`, `app/hub` |
| `3` | Games hub: door games, servers, live games to watch | `app/door` |
| `4` | Artboard: the shared ASCII canvas and its gallery | `app/artboard` |
| `5` | People: map, profiles, jobs | `app/directory`, `app/usermap`, `app/jobs` |
| `6` | Leaderboards | `app/leaderboard` |
| `7` | Calendars: the events board | `app/calendar` |

`Tab`/`Shift+Tab` cycle the numbered pages. `users.settings.landing_page`
picks Clubhouse or Home for returning sessions; a session with the tour
still to walk always lands in the Clubhouse, and one a drain handoff moved
off an updating pod lands on the page it left (`handoff`).

Not in the cycle: the door screens (from the hub), the daily match board and
house tables (from the Lobby), the Realm board, the atlas, the paired Scratchpad, the
Nightcap (behind the Clubhouse) and the undercity street. Overlays: Settings
`Ctrl+O`, Lobby `Ctrl+G`, Home's layouts `Ctrl+E`, Shop `Ctrl+S`, the guide `?`, the
bonsai `w`, the pet's care box `p` and the reef full screen `a` (Home's keys), the profile modal, The Late Edition `/paper`. Global keys and the
keybinding change checklist: `late-ssh/CONTEXT.md`.

## 5. Domains

Each row is a `CONTEXT.md` under `late-ssh/src/app/` unless the path says
otherwise.

| Context | Covers |
|---------|--------|
| `late-ssh/CONTEXT.md` | Session shell: SSH lifecycle, render loop, terminal output, pair WS, per-device settings, config, activity feed, notifications, presence, global keys |
| `late-core/CONTEXT.md` | Model rules, migrations, users and keys, the chip ledger, test DB helpers |
| `late-web/CONTEXT.md` | Web routes, templates, `/listen`, stream proxy, gallery and profile pages |
| `late-cli/CONTEXT.md` | The `late` binary: SSH modes, token handshake, audio pipeline, voice (the pair protocol in `PAIRING.md`, installers in `DISTRIBUTION.md`, terminal video in `VIDEO.md`) |
| `late-webview/CONTEXT.md` | The YouTube helper process: lifecycle, mute/volume, troubleshooting, the Linux spectrum capture |
| `late-ssh/src/ircd/CONTEXT.md` | Embedded IRC server: token auth, room/DM projection, IRCv3 caps, history, moderation |
| `DESIGN_GUIDE.md` | TUI conventions: layout, spacing, text roles, palette, modals, forms, hit geometry |
| `chat` | Rooms, DMs, composer, message actions, Showcase/Work feeds, the house's headlines and their two hour pin on the room's title (`headline.rs` lists every one); the composer, every slash command and key in `COMMANDS.md`, rendering in `RENDERING.md`, read marks in `MARKS.md`, room data and the rail in `ROOMS.md` |
| `ai` | The model calls: ghost bots (@bot, @graybeard, @bartender), the round (`ROUND.md`) and bartender memory (`MEMORY.md`), text screening, translation, `/summary`, the line on what a chat YouTube link is about |
| `chat/gild` | Gilds: chips paid to mark another user's message |
| `chat/news` | Shared links, the News room, the reader, where a story's watch position is kept |
| `chat/cyberspace` | The cyberspace.online client and its rail entry |
| `video` | The watch player: a News story, a chat YouTube link or a live stream played in the terminal by the paired CLI's mpv, the setup box, the session's one play on the CLI, a stream's picture and sound (F4, F5) |
| `audio` | Radio, YouTube queue and booth, source selection, `/listen` snapshot; the queue service in `QUEUE.md`, the equalizer in `VIZ.md`, the music dock in `STAGE.md`, the stations in `STATIONS.md` |
| `voice` | LiveKit voice rooms, TUI voice controls, pair-WS voice messages |
| `stream` | `/golive` and `/watch` streams, the stream registry, the late-web live pages (staff and streamer tools in `MODERATION.md`) |
| `live` | The live strip (`now`), the headline of Home's `now` tile, and the live rows under it (rows and keys in `PANEL.md`) |
| `paper` | The Late Edition: the daily paper and its print sweeper |
| `jobs` | The job feed: nightly press, posts, tags, matches |
| `herald` | The herald: two posts a day on the Fediverse and Bluesky, words and art, each slot's claim and post |
| `usermap` | The People map |
| `directory` | The People page and the profile editor |
| `profile_modal` | The read-only profile modal and the chips ledger |
| `settings_modal` | Settings (`Ctrl+O`): tabs, pickers, mouse, save rules |
| `handoff` | Drain handoff: a quiet native-CLI session moved off an updating pod onto its page, the "Auto restart on update" tweak |
| `statusline` | The frame status bars and their customizer |
| `zen` | The tile tree behind Home (`Ctrl+E` or `/edit` arranges it, `O` keeps a tile to one room, and it switches its nine named layouts) and its stock layouts, `home` and `street` (layout 2), the pet and tank tiles, the `now` tile (the backtick stops, what waits on you, the live strip's headline, the live rows and the tables in one list, each row with its key) |
| `ascii` | The animated ascii pieces, the Home ascii tile, the away screensaver |
| `artboard` | The Artboard: the shared canvas, its editor and input model, the board server and persistence (hung pieces, applause, the monthly award, the closing week's vote calls and the splash wall in `gallery/CONTEXT.md`) |
| `bonsai` | The bonsai: branch graph, care modal, daily chips; the per-user state reference |
| `pet` | The Pet Companion, an egg for every account: the animal picked at the hatch and a drawing picked at each stage after, hatched by days together and grown by treats, one treat a day from a win in any game shown as that day's title, restless on the profile after three days together without play, free-roaming across chat and app pages when no `pet` tile is placed, social pats and calls (`/pet @user`, `/visit @user`, `P` on chat messages), rug bouts (`/spar` challenges the holder of the house's one rug for a 1,000 chip stake on the challenger's own pet, `/spar @user`, a style that is the first treat the pet ate that day, a card in `#lounge` that weighs in then plays out live, sides the room picks from the card, each pick a 1,000 chip stake paid double on a win and a small edge for its pet, a three hour rest after a spar; the rules, rows and invariants in `spar/CONTEXT.md`), the care box (`p`), house pets (`@bartender`, `@bot`, `@graybeard`), and public web profile cards |
| `hub` | The Shop (`Ctrl+S`), quests (the marketplace, rentals and flair in `shop/CONTEXT.md`, the reef in `aquarium/CONTEXT.md`) |
| `games` | Shared game primitives: cards, the chips service, `chess_core`, `pool_core` (each kernel has its own `CONTEXT.md`) |
| `arcade` | The Arcade: solo games, daily puzzles, high scores (per-game notes, controls and adding a game in `GAMES.md`) |
| `leaderboard` | Leaderboards page, board rosters, the refresh service (monthly awards and milestone badges in `AWARDS.md`) |
| `lobby` | The `Ctrl+G` Lobby modal |
| `lobby/daily` | Daily correspondence games: roster, matches, boards, deadlines (per-game rules and adding a game in `GAMES.md`, surfaces in `UI.md`, pool in `POOL.md`) |
| `lobby/house` | House tables: poker, blackjack, Asterion, Tron, Super Snake |
| `workspace` | The backtick cycle across live games |
| `pot` | The weekly pot |
| `field` | The shared board: one the whole house clears together, a few moves a day each, a minefield, a mural (a hidden picture in nonogram panels) or a quilt (sudokus joined at the corners), with a vote on the next one in between; the first card of the Arcade, and a backtick stop while it holds moves for a player. The pictures are in the database, never the repo (`scripts/murals.sh`) |
| `atlas` | The shared dark map the house lights up together, each player the captain of one small ship: trips by hand with fights on a clock that stops, expeditions that come home by the clock whoever is watching, finds named by their finder, outposts built and held in common; the map and every named find on the public web |
| `referral` | Invites and their payouts |
| `calendar` | The events board |
| `clubhouse` | The tavern: crowd, seating, bubbles, the tour, the floor plan |
| `clubhouse/nightcap` | The Nightcap bar out back |
| `comeback` | The comeback moments: one box on a newcomer's return day, three in all |
| `scratchpad` | `/pair` shared scratchpad |
| `deadchannel` | The character game: the map of its slices, persistence; design in `GAME.md`; the diagnosis it rests on in the root `AUDIENCE.md`, the #lounge valve it waits on in `devdocs/FEED-BUDGET.md` |
| `deadchannel/runner` | The runner: the look, the directory, the face in #deadchannel, the runner row |
| `deadchannel/haunt` | First contact: the haunting ladder that brings staff in, `/haunt` |
| `deadchannel/city` | The night city under `0`: map, shops, panels, art |
| `deadchannel/fight` | The day's road, the cards, the round, the crossing; money, crystals and balance in `fight/*.md` |
| `deadchannel/lounge` | The #lounge spawns |
| `deadchannel/ring` | The ring: live 1v1 card duels between marked runners, bets in bits, the gate at the draft levels |
| `door` | The Games hub and the door family; each door has its own context below it |
| `door/lateania` | Lateania, the shared world RPG (the lands and content in `WORLD.md`, combat and items in `COMBAT.md`, keys and panels in `UI.md`, land numbers and the balance audit in `PROGRESSION.md`, the maps in `WORLDMAP.md`) |
| `door/realm` | The Realm, the standing conquest world (rules and payouts in `RULES.md`, Earth and drawn worlds in `MAPS.md`, screens in `UI.md`) |
| `door/greendragon`, `door/darkroom` | Native remakes (LoGD-style RPG with its systems in `MECHANICS.md` and support digest in `PLAYERS.md`; A Dark Room, its scope, endings and battleship in `GAME.md`) |
| `door/nethack`, `door/dcss`, `door/brogue`, `door/usurper`, `door/dopewars`, `door/bashquest`, `door/codekeep`, `door/zork` | PTY doors and their host crates (build and deploy in `DEPLOY.md` for NetHack, DCSS, Brogue, dopewars and BashQuest; DCSS's public crawl files in `dcss/PUBLISH.md`, Brogue's grid fixes in `brogue/RENDER.md`, BashQuest's graduation pipeline in `bashquest/CERTIFICATE.md`) |
| `door/spectate` | Watching live door games |
| `door/ingest` | The door log pipe: host log files into `door_runs`/`door_milestones`, door badges and payouts |
| `door/minecraft`, `door/vintagestory` | Info-only cards for the game servers, and the servers' operations (every Vintage Story world option in `vintagestory/WORLDCONFIG.md`) |

No context of its own (read `late-ssh/CONTEXT.md` and the code): `activity`,
`common`, `dashboard`, `files`, `help_modal`,
`icon_picker`, `notify`, `presence`, `profile`, `ultimates` and the
small modals.

## 6. Other docs

- `SCALE.md`: capacity, measured costs, the multi-replica ledger and the
  scaling plan, small debts.
- `AUDIENCE.md`: who comes and what they do, measured: where attention goes,
  what the numbers say, the ideas that follow, and how to query it.
- `infra/README.md`: cluster setup, nodes, game servers, Terraform variables.
  `infra/RUNBOOK.md`: prod DB access, triage, deploys, the incident log.
- `MUSIC.md`: the house music library and its licenses (linked from `/listen`).
- `THEME.md`: adding a theme. `CONTRIBUTING.md`, `LICENSING.md`: for
  contributors.
- `devdocs/`: research and design notes (door candidates, the parked feed
  budget, the IRC design, the parked audio leader, the CLI YouTube backend
  plan, the rest of the Artboard hot-worker plan, the proposed browser
  terminal, what is left of pet growth).

## 7. Telemetry

OTLP traces, logs and metrics through the collector into VictoriaMetrics,
VictoriaLogs and VictoriaTraces; Grafana dashboards are provisioned from
`monitoring/`. Metrics are typed `record_*` functions in each crate's
`metrics.rs`, with a no-op twin when built without the `otel` feature; labels
come from closed enums. Logs, metrics and spans belong to the orchestration
layer (services, the render loop), never to state or UI code. Dashboard and
query gotchas: `infra/RUNBOOK.md`.

## 8. Build, run, test

- `mise install` sets up `rust`, `mold` (Linux only) and `cargo-nextest`
  (`.mise.toml`).
- `make start` runs the stack in Docker Compose (it copies `.env.dev` to
  `.env`; personal keys go in the gitignored `.env.local`; `make
  start-instance2` runs a second instance from `.env.dev2`). Connect with `ssh
  localhost -p 2222`. The dev profiles pin compose hostnames, so the apps run
  only inside compose. Config is compiled per profile (`late-ssh/CONTEXT.md`,
  Config).
- `make start-barebones` runs a barebones multi-arch (`arm64` + `amd64`) compose
  stack with only `postgres` and `late-ssh` (`cargo-watch`) from
  `docker-compose.barebones.yml` (`make barebones-up`, `barebones-stop`,
  `barebones-down`, `barebones-logs`, `barebones-ps`). It is its own compose
  project with its own empty database, so `make test-db-clean` and the seed
  scripts, which call plain `docker compose`, still reach the full stack's. It
  binds the same ports as the full stack, so stop one before starting the
  other, and a code change restarts the process and drops open sessions.
- Under `make start`, late-ssh runs locally the way prod runs it: pods behind
  a local copy of the
  prod SSH edge (`docker-compose.yml` `service-ssh` and `ssh-pod`,
  `scripts/fleet.sh`). `make start` builds the working tree as a generation,
  then watches `late-ssh`, `late-core`, `assets` and the Cargo files: a
  change that rebuilds the binary rolls out a new generation as a deploy
  does, the new pod ready and routed by the edge before the old one gets
  SIGTERM and drains, and a build, start or edge pickup that fails leaves the
  old pod serving. An open session stays on the old code behind the update
  banner until you reconnect, or until the native CLI moves it after 30 s
  without input (`late-ssh/src/app/handoff/CONTEXT.md`). From another
  terminal, `make fleet-rollout` rolls out even an unchanged binary, and
  `make fleet-ps`, `fleet-logs` and `fleet-expire` (the 6 h grace deadline)
  work the pods; `make stop` and `make down` refuse while a `make start`
  runs, whose Ctrl-C stops the stack. `REPLICAS=2` reproduces the pair websocket misrouting in
  `SCALE.md`, Pain Point 2.
- Fixtures: `make seed-artboard`, `seed-calendar`, `seed-paper`,
  `seed-irc-history`, `seed-leaderboard`, each described in its domain's
  context. Chips for a local account come from the admin `/grant` command.
- **Agents run targeted tests only:** `make test ARGS="-p <crate> --lib -E
  'test(<filter>)'"` starts the check DB and runs nextest. It limits neither
  cpu nor memory: a ceiling on a build is the machine's to set. It builds
  incrementally, so a rerun after a small edit takes about 25s; keep the
  `-p` set the same between runs, since a new set rebuilds `late-ssh` cold. `--lib` is for a crate with both a lib and a main
  (`late-ssh`, `late-web`, `late-core`, `late-webview`): without it the lib
  compiles twice.
  A main-only crate (`late-cli`, the game doors) drops it. Never raw `cargo test`, `cargo nextest` or `cargo clippy`, and never a
  full suite. `cargo check`, `cargo build` and `cargo fmt` are fine.
- **`make check` is the human gate:** `cargo fmt --check` on first-party
  packages only (never `cargo fmt --all`, which would reformat vendored crates),
  then clippy over the workspace with `--features otel` (the only place the
  otel build is compiled) and `make test` over the workspace without it. It
  builds incrementally, so a rerun after a fix is mostly warm.
  It runs its own Postgres from
  `docker-compose.check.yml` (`late-check`, port 55433), never the app's.
- Tests live next to the code they test (`foo_test.rs` beside `foo.rs`, or a
  small inline `mod tests`); no crate has a `tests/` directory. Harnesses:
  `late-ssh/CONTEXT.md` (Tests), `late-core/CONTEXT.md` (Tests).
- Infra PRs run credential-free `terraform fmt`/`validate`; the live plan runs
  for same-repository PRs only.
- `mod.rs` files hold module declarations only, never `pub use`.
