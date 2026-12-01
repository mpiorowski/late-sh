# late-ssh Live Strip Context

## Metadata
- Domain: the live strip, one thing happening in the house, headlined on Home's `now` tile with keys to join it, and the live rows, the list of everything joinable, listed under it on the same tile
- Primary audience: LLM agents working in `late-ssh/src/app/live` and the sources that feed it
- Status: Active
- Parent context: `../../../../CONTEXT.md`

---

## 0. The rules at a glance

One queue and one overlay. Every clock is a database stamp or the wall clock, so every session on every replica sees the same thing in the same order (the aim is one exception, §8; the viewer's own stream and game the other, below).

**Never yourself to watch.** A source's candidates never depend on the viewer, but the strip and the live rows leave out the viewer's own stream and own door game (`pick::Viewer::owns`, one exhaustive match over `LiveSource`): opening either would watch yourself, which shows nothing you are not already doing, and your own running game is already a backtick stop. A stream is yours by its user id; a door game by the late.sh username the roster names (`LiveRow::username`), so a game whose player the roster could not look up is offered like anyone's. Your own match, its result and your own booth track stay: opening those gives you your board and the booth. So while you stream or play, the house's tiles headline it and yours shows the next thing. The Games hub rail's `live` rows stay unfiltered (`LiveGamesService::live_rows`: every roster entry whose name is a handle, which is what a late.sh player's always is), a list of everyone. Otherwise a candidate drops out only because the thing itself is not live (a pending stream, a match result past its horizon).

**The queue** (`pick_queued`, `replay`):
1. One queue, first come first served: match moves, match results, booth tracks, streams going live, door games starting, realm moments. When the strip hands over, it takes the oldest entry waiting. A News share is never on the strip: it is its card in #lounge (`../chat/news/CONTEXT.md`).
2. Whatever is up stays **at least its minimum**, counted from when it went up.
3. After its minimum it hands over as soon as anything is waiting. With **nothing waiting it stays up to `LIVE_MAX_UP` (5 min)** from when it went up, then the strip comes down.
4. Anything that waited in the queue longer than **`LIVE_MAX_WAIT` (10 min)** is dropped, so a busy evening never builds a backlog.

**The overlay** (`aim_overlay`): while a pool shooter moves the cue (an aim inside `LIVE_AIM_WINDOW`, 8s), that table is drawn over whatever the queue has up, or over an empty strip. It does not touch the queue: the clock of what it covers keeps running, and the queue carries on when the cue is still.

| Source | Joins the queue | Minimum | Glows | Its row's `s` digit / click |
|---|---|---|---|---|
| `DailyMatch` | the claim, and again on every move (`updated`) | `LIVE_MATCH_MIN` (1 min) | while aimed | the board |
| `DailyResult` | the finish (`finished_at`) | `LIVE_MATCH_MIN` (1 min) | yes | nothing (the board left the lobby) |
| `BoothTrack` | when it was queued, not when it starts playing | `LIVE_TRACK_MIN` (2 min) | while it is the one playing | tune in to YouTube, or the booth if already there |
| `Stream` | when its media first flowed (`went_live_at`), never at `/golive` | `LIVE_STREAM_MIN` (2 min) | yes | the streamer's room on Home |
| `DoorGame` | when the game started on its door host (`started_unix` on the roster) | `LIVE_DOOR_GAME_MIN` (2 min) | yes | the open watch on the Games screen |
| `Realm` | each moment the row's `news` records (a world rising, an arrival, a take, a fall, the end), at the instant the write stamped it | `LIVE_MATCH_MIN` (1 min) | while the world is being fought over | the realm board, to play or to watch |

The cases, in words:
- **A match moves again.** Its entry is its newest move, so it joins the back of the queue again; with nothing waiting, it goes straight back up and its five minutes restart. A session showing it keeps it for its minimum even though the replay's history moved (`pick_queued`).
- **A YouTube track.** Every track playing or waiting in the booth is an entry, stamped when it was queued. Queue three and each takes at least two minutes in order, reading "#3 in line", "up next" or "playing now" as it stands. A track that starts playing long after it was queued does not join again.
- **A door game starts.** Somebody launches DCSS, NetHack or Brogue: it joins the queue once, stamped with the host's start time, and takes at least two minutes like a stream. It is a candidate until the game ends, so with nothing waiting it stays its five minutes. The player's own tile leaves it out (§0).
- **A stream goes live.** It joins the queue once, at the `Pending -> Live` edge, and takes at least two minutes like a track. A refresh through grace keeps its stamp, so it does not join again; it is a candidate until the stream ends, so with nothing waiting it stays its five minutes.
- **A match ends.** Its move leaves with the active row and its result joins the queue, showing the final board and the result line.
- **Something disappears** (a track skipped, a stream ended): if it was up, the strip moves on at once; if it was waiting, it leaves the queue.
- **Fresh.** What just went up is fresh for its minimum, and a table whose cue is moving is fresh while it moves (`LiveState::fresh`): the `now` tile draws its picture then, and its one row after. The flip is a `changed` tick.

## 1. What it is

A window onto what the house is doing right now, for discovery: the headline of Home's `now` tile (`../zen/CONTEXT.md`), in every room. It is up only while something just happened, so it appearing is the news. While it is fresh the tile draws its picture over its one row (the words beside the picture in a tile `MIN_FULL_WIDTH` wide), then the row alone; the row ends in the `s` digit the tile counts down to it, the key that opens it. On screen it is under the tile's `── now ──` rule and is the `now` segment of the status line (`Now` in its customizer). `live` is the domain's name in the code.

The live rows (`panel.rs`) are the list to the strip's headline, on the same tile under it: one per thing the house can still join or read for as long as that is true (a live stream, a live door game, a News share under an hour old), the headline's own stream or game left out, shared by **the floor rule** (`panel::arrange`: every kind with something gets a row first) and opened with `s` then the row's digit or a click. The rows, the floor rule and the keys are in [`PANEL.md`](PANEL.md).

A News share is not on the strip: it posts its card into #lounge, which is how the room sees a link (`../chat/news/CONTEXT.md`). The live rows list it for an hour.

## 2. File map

| File | Role |
|---|---|
| `mod.rs` | Declarations only. |
| `pick.rs` | Pure rules: `LiveSource` (the closed enum of what the strip can show), `Viewer` (who is looking, and `owns`: their own stream and door game, left out of the strip and the live rows), `min_for`, `LiveCandidate`, `Featured`, `pick_queued` over `replay`, `aim_overlay`, and the clocks `LIVE_AIM_WINDOW` (8s), `LIVE_MATCH_MIN` (1 min), `LIVE_TRACK_MIN` (2 min), `LIVE_STREAM_MIN` (2 min), `LIVE_DOOR_GAME_MIN` (2 min), `LIVE_MAX_UP` (5 min), `LIVE_MAX_WAIT` (10 min), `LIVE_STAMP_HORIZON` (the two added: the oldest stamp the strip can still show). |
| `state.rs` | Per-session `LiveState`: what the queue has up (`queued`), what the strip shows (`shown`: the overlay, else the queue), whether it is `fresh` (§0). `refresh` is the pure rule over candidates and clocks; `tick` and `view` are the glue that reads `DailyState`, `AudioState`, the session's copy of the stream registry (`chat.live_streams`), the watchable doors' live games (`LiveGamesService::live_rows`) and the realm snapshot (`RealmState`); `tick` drops what the `Viewer` owns before the queue sees it. `tick` also keeps the featured booth track's thumbnail rendered for this session's terminal (`TrackPicture`), so the frame never renders an image. `LiveStripView` is what gets painted, one variant per kind of body. |
| `ui.rs` | What the `now` tile draws of the strip: `headline_line` (the row, wearing the key the tile hands it), `picture_lines` over `PictureForm` (`Wide`, `Tall`), `wide_lines`, `glows` (whether the source asks the tile's rule to light), `PICTURE_ROWS` (8), `PICTURE_COLS` (21), `MIN_FULL_WIDTH` (56), `EVENT_MARK` (the `•` the headline row and the live rows lead with), `StripBody` (what a source hands the frame: picture and words), `key_hint_spans` over `HintPart` (a key hint in words: keys in amber, words faint; Home's board-day row uses it), `status_text` (the one-row form laid out for the status line's one title cap, `statusline::data::TITLE_COLS`, 20, for its Live segment). |
| `input.rs` | `open_from_status_line` (the status line's Live click), `open_source` (what a source opens, the `now` tile's headline row by its digit or click), `open_panel_target` (a live row's key or click): exhaustive matches on `LiveSource` that say what each key does to each source, and on `panel::PanelTarget` for a live row (a stream or a game opens as the strip opens it, a News share opens the reader). Which row is where is the `now` tile's (`../zen/now.rs`). |
| `panel.rs` | The live rows: `LivePanelRow` (the closed enum of what a row lists: a stream, a door game, a News share) and `PanelTarget` (what each row opens, one per kind), `rows` from the stream registry's copy, the doors' live games and their open-watch counts, and the News snapshot under `NEWS_LIFETIME`, through the floor rule `arrange`, the headline's own left out; `panel_lines`, the rows in the slots the tile gives them with their keys counted on from the tile's. |

## 3. Sources

| `LiveSource` | Candidates | Body |
|---|---|---|
| `DailyMatch(match id)` | `DailyState::live_candidates`: every active match, the viewer's own included, plus the shooter's aim while fresh | `lobby/daily/live_strip.rs` over `live_board.rs`: the board, the players, where the match stands, what just happened |
| `DailyResult(match id)` | `DailyState::live_candidates`: every match that ended inside `LIVE_STAMP_HORIZON` (`note_results`) | the same body with the final board and the result line (`live_result_view`) |
| `BoothTrack(queue item id)` | `AudioState::live_candidates`: every track playing or queued in the YouTube booth | `audio/booth/live.rs`: the thumbnail, the title, channel and length, who queued it and where it stands |
| `Stream(streamer's user id)` | `stream/live.rs::candidates`: every stream in `ChatState::live_streams` that has gone live (`went_live_at`); a pending one is never offered, and the viewer's own is left out by the strip (`Viewer::owns`) | `stream/live.rs`: the `⦿ LIVE` mark, the title, how many are watching, who went live |
| `DoorGame(LiveGameKey)` | `door/spectate/live.rs::candidates`: every game on the watchable doors' rosters (DCSS, NetHack, Brogue, Zork; `LiveGamesService::live_rows`), the viewer's own left out by the strip (`Viewer::owns`). The key is the door plus the player's handle held inline (`spectate::state::LiveGameKey`, handles being ASCII and at most 20 bytes), so the source stays `Copy` | `door/spectate/live.rs`: the door's own dungeon drawn in its ASCII (a `#`-walled crawl room, a NetHack room with its little dog and fountain, a Brogue cavern with grass and water, the white house with its mailbox), the door, where the player is (`XL3 Lair:2`, or the time in) and who is watching, who is playing |
| `Realm(game id)` | `door/realm/live.rs::candidates`: the standing world and the last finished one while it is listed (`RealmSnapshot`), each stamped with its `news.at`, the instant of its last moment as the write that made it recorded it in the row; a claim on empty land is not a moment, so it never knocks one off | `door/realm/live.rs`: a drawn scrap of coastline, `Realm · Season N`, the moment (`mat took France from odolha`, `mat marched in as Crimson`, `a new world rises, the gates open in 23h`, `the world fell to mat`), who is alive and how much is claimed |

What opening it does (`input.rs`): the headline row's `s` digit and a click on the headline alike (`open_source`), and the status line's Live click (`open_from_status_line`).
- A match: `open_board` with `BoardEntry::LoungeStrip`, then `Screen::DailyMatch`. The return screen is `lobby/modal_input.rs::return_screen_for_opening`, not the raw current page: the status line's Live segment reaches this from a board or a house table, and the new board keeps the page that one was opened from. On the match's own board the click opens nothing, so the cursor and a pending move stay. On a result: nothing, `LiveState::opens` never offers it.
- A track: on another source, switch to YouTube (`App::set_paired_playback_source`); already on YouTube, open the booth modal. Nothing if the track left the booth since the last tick (`AudioState::in_booth`).
- A stream: `select_room_slot` on the stream's room, then `Screen::Dashboard`, the path its rail row takes: joined lazily on the first visit, counted as a named viewer (`opened_stream_room`), and the room header carries the watch link. Nothing if the stream ended since the last tick.
- A door game: `spectate::input::open_live_game`, the open watch on `Screen::Games` (the game across the page, its watch chat beside it), starting the stream unless this session already watches that game. The open watch is the last stop on the backtick cycle, so `` ` `` hops straight back to Home. Nothing if the game left the roster since the last tick.
- The realm: the board of that world, as the Games hub card opens it (Realm's own `door/realm/input.rs::open_from_live`, handed the return screen from `return_screen_for_opening`; it owns the "already on that board" and "left the listing" checks), read-only unless the viewer plays in it; a board already open on it is resumed. On that board already there is nothing to open. Nothing if the world left the listing since the last tick.

Sources are state, not events: a candidate exists while the thing is still going on (the match is active, the track is in the booth, the stream is live), so the strip never advertises something that is over. A result is the exception that proves it: the finished list (the unseen-result part of `DailyMatch::list_lobby`) drops a row once both players have seen it, which in a live pool game is a second after the finish, so `DailyState` keeps each result it saw, stamped with the shared `finished_at`, for `LIVE_STAMP_HORIZON`: long enough to wait its longest and then stay up its longest. A result both players saw before this session's first snapshot is never noted.

### Adding a source
1. Add a variant to `LiveSource`. The build breaks at `pick.rs::min_for`, `state.rs::view` and `opens`, `input.rs`, and wherever a body is matched.
2. In the source's own domain, offer candidates (a stamp every replica shares) and a view, and paint a `StripBody` (the picture and the words beside it) plus the one-row form.
3. Add a `LiveStripView` variant if the body is a new kind, and extend `LiveState::tick`.
4. Say what opening it does in `input.rs`.
5. Add its row to §0.

## 4. The pick (`pick.rs`)

`replay` runs the queue from the candidates' stamps up to now. It walks from one moment that matters to the next (a stamp joining the queue, the end of the up source's minimum, the end of its `LIVE_MAX_UP`), dropping entries past `LIVE_MAX_WAIT` and handing over to the oldest entry waiting. A stamp ahead of the clock has not happened yet. `LiveSource`'s ordering only breaks a tie between two equal stamps.

The replay reads only each candidate's latest stamp, so a match that moves again rewrites the history. `pick_queued` is the replay plus one session rule: what this session has up keeps it for its minimum from when this session put it up, as long as it is still a candidate. A session with nothing up takes the replay's pick as it stands, so one that connects mid-queue sees what the room sees.

`aim_overlay` is separate on purpose: it reads the aims and what the queue has up, and nothing else reads it back.

## 5. What the strip shows (`state.rs::refresh`)

Run each tick after the chat, daily and audio ticks (`app/tick.rs`): `pick_queued`, then `aim_overlay` over its result, then whether it is fresh (§0, `pick::within_minimum`). A change of what the strip shows or of its freshness is a `changed` tick; the aim animation rides the half-tick (`LiveState::aiming`).

## 6. The headline row and the picture (`ui.rs`)

The `now` tile (`../zen/now_ui.rs`) always draws the headline row (`headline_line`): the event mark (`EVENT_MARK`, `•`, lit), the source's one-row form, and the key the tile hands it at the right edge, the next `s` digit down the tile (`• 8ball eggy v weslin s1`, `• booth mat · Naima s2`), blank for a result, which opens nothing. The live rows lead with the same mark (`PANEL.md`), so every event on the tile starts on one column, as the tables' markers do.

While the strip is fresh the picture stands over the row, in the form the tile's width picks (`PictureForm`), never by what is shown:
- `Wide`, on a tile at least `MIN_FULL_WIDTH` (56) wide: the picture in a `PICTURE_COLS` column, centred in `PICTURE_ROWS`, with the words to its right. The frame cuts every picture row to its column (`frame_lines`), so nothing a source draws can run into the words.
- `Tall`, narrower: the picture's own rows, each centred in the tile and cut to it.

No body carries a key hint: the row's digit is the one key, so a source never needs to know it.

No source frames its picture: the tile is the frame, so a picture spends its rows on what it shows. A door's dungeon or the realm's coastline is its drawing a column in from each edge; a stream is its `⦿ LIVE` mark alone and a booth track without its thumbnail yet its `▶` alone, one row each.

The tile's rule glows when the source says so (`glows`, §0). Which rows the tile drew, and what each opens, is the tile's own record (`ZenState::now_hits`).

## 7. Wiring outside this directory

- `app/state.rs`: `App::live`; `App::home_shows_now` gates everything Home reads for the tile.
- `app/tick.rs`: `self.live.tick(&self.daily, &self.audio, &self.chat.live_streams, &self.live_games.live_rows(), &self.realm, picture_settings)` on every tick whatever the page, after `tick_stream` has copied the stream registry, the settings being the session's `inline_image_render_settings`; `App::home_shows_now` gates the aim's half-tick repaint and the wake hint's half tier.
- `app/render.rs`: builds the view and the live rows (`panel::rows`, from `chat.live_streams`, the hub's live rows, `chat.news.all_articles()` and `LiveGamesService::open_watches`, the strip's `showing` left out, at one `Utc::now()` the draw ages the rows by) only while a page shows the `now` tile, into `zen::now_ui::NowView`. It also builds the view on any page while the status line carries the Live segment, for `status_text`.
- `app/input.rs`: the `s` prefix is Home's own (`handle_byte_event`, spent ahead of the slash composer and the page keys) and hands its digit to the `now` tile (`zen::input::open_now_key`); the click on a `now` row (`zen::input::open_now_click`) under `chat_scroll_clicks_blocked`, taken before a click focuses a Home tile.
- `app/statusline`: the Live segment (`StatusComponent::Live`, `now` on the bar) reads `status_text` and its click is `open_from_status_line`, so the strip's reading and its opening reach every page (`../statusline/CONTEXT.md`).
- `app/zen`: `TileKind::Now` draws the headline and the live rows among its sections (`now_ui.rs`), and its rows' keys and clicks call `open_source` and `open_panel_target`.

## 8. Across replicas

The pick reads only stamps that live in the database, so it is as shared as the snapshot that carries them.
- Daily matches and results: every write fires `daily_match_changed` and every replica re-reads (`../lobby/daily/CONTEXT.md`). The aim stays on the writer's replica by choice.
- News articles (the panel only): every `articles` write fires `articles_changed` and every replica re-reads its snapshot (`../chat/news/CONTEXT.md`), so a share reaches every panel.
- Door games: the rosters come from the door hosts, which every replica follows (`LiveGamesService`), and the stamp is the host's start time, so a game reaches every strip.
- Streams: the registry is in-process by design (`../stream/CONTEXT.md`), so a stream and its `went_live_at` exist only on the replica that hosts it.
- Booth tracks: the queue snapshot is published by the replica that handled the write and by its own reconcile; `../audio/CONTEXT.md` documents audio as single-replica. A track queued on another replica reaches this one's strip only when this one next publishes.
- The realm: every `realm_games` write fires `realm_game_changed` and every replica re-reads its snapshot (`../door/realm/CONTEXT.md`); the stamp is the `news.at` the writing replica put in the row, so a moment reaches every strip at the same instant.

## 9. Tests

- `pick_test.rs`: the queue handing over at each minimum, oldest first, and the strip coming down at the max; a stream queuing behind a track and keeping its two minutes; a burst of booth tracks with one dropped past `LIVE_MAX_WAIT`; a session keeping its minimum when a match moves again, and not when its source is gone; the aim drawn over whatever is up and an empty strip, and not past its window.
- `state_test.rs`: a track holding its two minutes, a move, the match's result joining in its place and opening nothing, and the strip coming down, asserted as the whole of what the strip shows, opens and whether it is fresh at each step; a shot being aimed fresh until the cue is still.
- `ui_test.rs`: a picture wider than its column cut clear of the words; the tall picture fitting the tile and the headline row wearing the key it is handed, blank without one; every key in a hint lit, one faint run once it no longer fits.
- Bodies are tested with their source: `../lobby/daily/live_strip_test.rs`, `../audio/booth/live_test.rs`, `../stream/live_test.rs` (only a stream that went live offered, its words), `../door/spectate/live_test.rs` (every game offered at its start, its words and one-row form, the time in until the host read a status); results in `../lobby/daily/state_test.rs` (offered on a replica that wrote nothing, outliving their row once both players saw them).
- The `now` tile: its rows, keys and targets in `../zen/now_ui_test.rs`, `s1` opening a shared article from it on Home's `zen` layout in `../input_flow_test.rs`.
- End to end in `../dashboard_flow_test.rs`: the headline's digit opening a match, closing back to Home, on a booth track tuning in then opening the booth, on a track that left the booth changing nothing, `Enter` on a News card opening it and `c` copying the link, `r` on one sending a reply that quotes its title, `Enter` on a share's #lounge card opening the reader, `s` and its digit on the newer of two unread shares clearing its dot alone (and still read in a later session), a click and `s` and its digit on a live row opening the watch, a click on the headline opening the watch without the #lounge draft, your own stream on neither the headline nor a live row while another's is, and the headline's digit on a live door game opening the watch, which `` ` `` then toggles with Home (the roster published through `LiveGamesService::publish_roster_for_tests`).
