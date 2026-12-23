# Leaderboard Context

## Metadata
- Scope: `late-ssh/src/app/leaderboard`, the top-level Leaderboards page (screen `6`) and `LeaderboardService`, plus the roster-generated data model in `late-core/src/models/leaderboard.rs` and the monthly `profile_awards` snapshot machinery it drives (`AWARDS.md`).
- Purpose: local working context for everything leaderboard: the refresh service and its cost rules, the board rosters and queries, the page, and the local seed script.
- Parent context: `../../../../CONTEXT.md`

## Scope

This slice owns the Leaderboards page and the service feeding it. It reads
fact tables other domains own (daily-win tables, score tables, `chip_ledger`,
`mud_characters`, the door log-pipe tables `door_runs`/`door_milestones`) but
must not own those runtimes or write paths. The Shop/quest/aquarium surfaces
stay with `app/hub` (`hub/CONTEXT.md`); chip primitives stay in
`late-core/src/models/chips.rs`.

The door log pipe that writes those two fact tables lives in
`app/door/ingest/` and has its own context there. Monthly awards and milestone
badges are in [`AWARDS.md`](AWARDS.md).

## Source Map

- `state.rs`: `Board` (page order: Top Chips, Arcade Wins, Top Chat, Late Time, then the games and daily/score rosters), `Standings` (including the four-panel `TopChat` shape), titles/hints/value formatting, and the selection state.
- `input.rs`: rail navigation keys/clicks and pointer-targeted wheel scrolling; Ctrl+J/K scrolls the detail pane.
- `ui.rs`: the board rail (Boards group leading, then Games, Daily Wins, High Scores) and the detail pane with per-window standings columns and the around-you ellipsis tail.
- `svc.rs`: `LeaderboardService`: the refresh loop, subscriber gate, connect-triggered top-up, active-time accumulator (wall-clock spans)/five-minute batch writer, and the rollover-aware `profile_awards` snapshot loop.
- Data model: `late-core/src/models/leaderboard.rs` (rosters, queries, `LeaderboardData`); awards in `late-core/src/models/profile_award.rs`.
- Read-only from here: `app/door/ingest/` (the pipe filling `door_runs`/`door_milestones`; `door/ingest/CONTEXT.md`).

## Page navigation

- `j/k` and arrows select boards with keyboard wraparound. Clicking a visible board row selects it; headings, separators, and the rail divider are inert. The wheel over the rail selects one board per event and stops at either end.
- `Ctrl+J`/`Ctrl+K` scroll the detail pane down/up one row; the wheel over that pane scrolls three rows. All windows share an offset, including Top Chat's four panels, with each stopping at its own bottom. Titles and window headings stay fixed. Divider rows and columns are inert. The Badge Guide scrolls by wrapped rows.
- Offset zero retains the leaders-and-your-rank summary when at least three rows fit; scrolling shows loaded ranks in order. Column widths and the value alignment inside them come from the whole loaded snapshot, so nothing shifts sideways while scrolling. Changing boards resets the offset; clicking the current board preserves it. No extra queries: the existing 500-rank snapshot depth and refresh cadence still apply.
- Hit regions come from the rendered rail lines, including its viewport offset. Resize and page rendering invalidate stale targets. Keyboard-only mode and overlying modals block page mouse actions.

## Refresh model

`LeaderboardService` refreshes `LeaderboardData` from DB every 5 minutes, and
only while at least one session is subscribed, publishing it through a
`watch::Receiver<Arc<LeaderboardData>>`. The cadence is deliberately coarse:
a 30s pass measured 13% of all DB execution time (SCALE.md, DB Cost
Ranking). The pass is **sixteen queries**: the day's rung stars are one
(`daily_rung::starred_on`); each board family is
one union query ranked with `PARTITION BY game`; the Lateania boards add two
(both O(players) over `mud_characters`) and the roguelike-door boards two
(one query per window over `door_runs`/`door_milestones`, all three families
ranked `PARTITION BY (family, game)`), Late Time adds one query over its
indexed all-time and current-month O(users) rollups, and Top Chat one
bounded current-month read over messages and News. Do not make it hot again
without re-reading that ranking.

Two rules keep the coarse cadence from reading as a broken screen:

- **Sessions seed, they do not wait.** `App::new` copies the currently published snapshot out of the receiver with `borrow()`. `watch::Sender::subscribe` marks the current value as already seen, so the `has_changed()` gate in `app/tick.rs` is false against a snapshot that is sitting right there — a session that only waited for the gate would render empty panels for up to a full `REFRESH_INTERVAL`. The seed deliberately does not touch `chip_balance`, which is loaded accurately at login and may be newer than the snapshot.
- **A connect can buy one refresh.** `subscribe` wakes the refresh loop through a `Notify`, and `should_refresh` (a pure function, unit-tested in `svc_test.rs`) grants the pass only when the published snapshot is already older than `REFRESH_INTERVAL`. This covers the quiet-server case, where the subscriber gate skipped every pass and the first session back would otherwise seed from whatever the last session left behind. The age bound is what keeps a connect storm on a busy server from putting the pass back on the hot path.

Refresh is polling-based, so Activity events can appear before the page
catches up: a score set at minute 0 shows on the board within 5 minutes, not
at once. The boards are never *empty*, just up to one interval behind, with
one exception: at a UTC month change Top Chat hides last month's snapshot
until a refresh for the new month lands (see its bullet below); there
is no leaderboard notify path (quest/shop snapshots have one, this does not).
The one surface that does not wait is the Arcade lobby card's own-user
✓/✗ tier marks: `App.session_daily_wins` (`arcade/daily.rs::SessionDailyWins`)
is marked from the session's own `GameWon` Activity events, which the daily
services publish only after the win row commits, and the card ORs it with the
snapshot's `user_daily_statuses`, which also feeds the Arcade card's `N solved`
count and its `o` roster (`arcade/solvers.rs`, named through the app's username
directory). Other players' standings still wait. The statuses carry the UTC
day they were read for (`DailyStatuses`), with the day's rung stars beside
them (`daily_rung::starred_on`, the only read of `daily_rung_stars` the
leaderboard makes, for the week's count in the Arcade), and every reader goes
through `DailyStatuses::on(today)` or `starred_on(today)`, which are empty once
the day has moved on: for the few minutes after midnight before the next
pass, every card shows today's puzzles open rather than yesterday's ticks.

### Late Time persistence

Late Time counts time at the keys, never time left connected. A session is
active for `ATTENTION_ACTIVE_WINDOW` (5 min, `app/common/away.rs`) after input
from a person, the same split as the attention metrics:

- SSH: `App::record_attention` reports each active second on the 1 Hz edge.
  Keys, clicks, scrolls and pastes count, in doors too; a bare mouse move or a
  focus report does not. Connecting counts as input. Listening, voice and
  watching a stream send no input, so they go idle.
- IRC: a PRIVMSG, a NOTICE or a bare `AWAY` (`Session::note_spoke`) counts the
  whole window from that moment, even if the client leaves inside it.
  Connecting, pings and other client traffic count nothing.

Both call `LeaderboardService::note_active(user_id, span_start, span_end)`.
Overlapping reports from a user's sessions on one process merge, in whichever
order they arrive, so a moment counts once. Ghost users never enter this path.

The accumulator keeps wall-clock spans: each closed or checkpointed stretch
is one span of activity, cut at a UTC month start so each month is credited
its own time. It checkpoints on the same
five-minute timer as the leaderboard, performs no DB work when activity is
reported, and hands every span to `apply_online_time_batch`
(`late-core/src/models/leaderboard.rs`) in one transaction; no pending time
means no transaction. Shutdown performs a final serialized flush.

Every pod counts its own sessions, and a deploy keeps the old pod's sessions
up for hours (the 6 h grace) beside the new pod's, so two pods report the same
minutes for one user. The flush dedupes in the database: it locks the user's
`user_online_time` row, credits only the part of each span outside the row's
`counted_spans` (`fold_online_time_credits`, the pure rule), then joins the
span into them. Whichever pod lands second earns only what the first did not
cover, in whatever order the batches arrive: the old pod's last minutes still
count when they land after the new pod's first. A user's credited time never
exceeds the wall clock, and a resent batch earns nothing its first attempt
committed. Counted spans are kept for a day and merged when they touch, so a
row holds a handful; a batch older than a day is past deduplication.

Tracking starts with migrations 142-143, the counted spans with 274; neither
has an invented backfill. The tables hold no line between active time and the
idle time counted before Late Time left it out, so all-time totals keep that
older idle time, and the totals counted before 274 keep the old overlap
overcount. A flush lands up to one checkpoint after the time it carries
(later from a draining pod), so last month's total can still grow for a few
minutes past a rollover. A hard process crash can lose the current
interval since the last checkpoint.

## Data model (roster-generated)

`late-core/src/models/leaderboard.rs`: the `DailyPuzzle`, `ScoreGame`, and
`DoorGame` closed enums drive every derived surface, so a new game added to a
roster automatically joins its boards without a page change (the `roster!`
macro guarantees an `ALL` entry per variant, and `Board::all()` iterates the
rosters).

- `DailyPuzzle` (declared in the Arcade lobby's order, so the per-game boards on this page, the week card's Arcade section and the paper's tie-breaks follow the lobby): iterating `ALL` generates the per-puzzle monthly/all-time win-count boards, Arcade Wins points, today's champions, per-user daily completion statuses, and the month-end `arcade_wins` profile award snapshot (`profile_award.rs::snapshot_previous_month_profile_awards` builds its union from the roster with `points_sql`, so the persisted award scores the same games as the page). The one thing the roster cannot enforce: a new game's win-insert statement must compose `bump_daily_win_total_sql`, or its all-time board stays empty. Monthly boards count win rows in the month window; all-time reads the `daily_win_totals` rollup (migration 131; the bump rides the win insert's own statement, gated to fresh inserts, so same-day replays never double-count and the refresh stays O(players)).
- `ScoreGame` (TwentyFortyEight, Lateris, Snake, Traffic, the lobby's order too): monthly boards union `game_score_events` with legacy best-score rows whose best was set this month (`updated`); all-time boards read only the legacy tables of record. `updated` is when the best was set, not when the player last played: `HighScore::update_score_if_higher` (Lateris, 2048, Snake) moves it only when the submitted score beats the stored one, otherwise anyone who played this month would carry their all-time best onto the monthly board and into the month's awards. A best that no score event reached (one set before score events existed) has nothing to date it by, so its `updated` can be later than when it was set. Traffic is the exception: every track finish rewrites `traffic_high_scores` and records the aggregate total as the score event, so its monthly board lists the all-time total of whoever finished a track this month.
- `DoorGame` (Dcss, Nethack, Brogue): the uniform board triple over the log-pipe fact tables — Wins (all-time count of `DoorRunResult::WINS` results, single window by design, `Standings::AllTimeOnly`), Deepest Dive, and Top Score (monthly + all-time). `WINS` is win + mastery, so a Brogue escape and a Brogue mastery both count once each on its wins board. The dive board unions end-of-run depth with the depth snapshot on every tracked milestone line, because crawl stamps the *final* place on the logfile line and a winner ends at the surface; NetHack's `maxlvl` and Brogue's `deepestLevel` are already run maximums, so their milestone rows contribute nothing to the union (Brogue writes no milestone rows at all: it logs only at end of game).
- `dopewars` (`DOPEWARS_GAME_KEY`) is the one door off the roguelike roster, with a single board instead of the triple: Top Score only, monthly + all-time, each player's best single run (`MAX(score)`) of final net worth (Cash + Bank - Debt), rendered as cash (`$1,250,000`, `-$500`). Its runs never win and carry no depth, so the wins/depth families produce no rows for it, and `fetch_door_boards` splits the key out of the same one query (the refresh stays at sixteen queries). Its rows come from the host's append-only run log of every finished game, not from a shared in-game table: see the pipe section.
- `LobbyGame` (the Lobby's thirteen correspondence games, by `daily_matches.game_kind`): no board of its own; it names the Lobby's games for the week. It mirrors late-ssh's `DailyGame`, and `lobby/daily/games_test.rs` fails until the two agree on kind and name.
- The week (`week_tallies`, `WEEK_DAYS`): outside the page, everyone's plays per game over the seven UTC days ending on a day, added up: the same query as `day_tallies` over a wider span (every daily solve by finish time, every finished score run, every finished Lobby match, every hub card opening), a game without plays in the week left off. Totals, never anyone's best and never who, since the card is public and nobody opted into being posted; `DayTally::shown_plays` prints them (`1 play`, `1,234 plays`). Read by late-web's `/games/week/{last}/image.png` card, the herald's Sunday post (`late-ssh/src/app/herald/CONTEXT.md`).
- The day (`day_tallies`, `DayGame`, `DayTally`): one tally per game anyone played on a UTC day, plays and wins, from the same rosters counted instead of ranked: the daily puzzles' finishes, the score games' runs, the Lobby's finished matches, and the hub's doors by openings (`door_openings`, every `DoorCard`, with the roguelikes' won runs beside them; `DoorGame::card` ties the three to their cards). Beside it, `day_lobby_starts` (`LobbyStarts`): the Lobby's matches started on the day, per game, by `daily_matches.started_at` (stamped by the claim, migration 272). Both read by the paper's YESTERDAY column (`late-ssh/src/app/paper/CONTEXT.md`).
- `Shelf` (Arcade, Lobby, Doors) is the one grouping of the rosters, `DayGame::shelf`: the sections of the week's card and the lines of the paper's column.
- `Top Chips` (monthly sum over `chip_ledger` of the moves whose `ChipMove::counts_as_earnings` is true, exclusions derived from `ChipMove::excluded_earning_reasons()`: only credits count, and of those the house tables (bets, payouts, floor restores), rug bout payouts (fixed odds, so backing the stronger style mints chips), gifts, the starting stipend, the two referral payouts and every monthly prize (the gallery's `ArtboardPrize`, and any month-end prize added later) are out, so a colluding table cannot fold one seat to the top, nobody can be funnelled up, nobody is on the board for signing up, and no single invite or month-end win decides the board; gilds received, the pot, the bonsai drip, Super Snake winnings and every game prize count as they land; no debit ever counts, so spending cannot lower a place or push a player off the board; admin `/grant` chips never reach the ledger; the rule and its reasoning live on `counts_as_earnings` in `late-core/src/models/chips.rs`) and `Arcade Wins` are bespoke monthly-only boards. Arcade Wins weights come from `Difficulty::points` over each board's tier in `DailyPuzzle::tiers` (easy = 1, medium/draw-1 = 3, hard/draw-3 = 5; the three-tier games use all three, Le Word is a single Easy board, Rubik's a single Medium one), the same tier whose `chips()` is the daily-win payout, so points and payouts cannot drift apart. `points_sql` is generated from the tiers and pinned whole by `leaderboard_test.rs::points_sql_follows_each_puzzles_tiers`. Unknown difficulty keys score 0, never a default.
- `Late Time` is a bespoke paired board over the current-month and all-time active-time rollups. It ranks exact milliseconds and renders the largest two useful units. Last month's first place gets the rankless `LATE` badge (see Monthly profile awards); no chips are attached.
- The two Lateania boards are snapshot boards over the game-owned `mud_characters` JSONB blobs, not event tables: `lateania_adventurers` ranks living characters by level with experience as the tiebreak and carries the class in `RankedEntry.note` (the one board note in the system; the page renders it dim after the username and drops it when width runs short). Experience keeps accruing at the level cap, so past 100 the value keeps counting **paragon levels**, one per 75k xp beyond the cap's threshold (the summit's own per-level price), rendered `lvl 100 +37`; the curve numbers are restated in `leaderboard.rs` (`LATEANIA_LEVEL_CAP`, `LATEANIA_XP_AT_LEVEL_CAP`, `LATEANIA_XP_PER_PARAGON_LEVEL`) and pinned to the game's `xp_for_level` by `lateania/classes_test.rs`, so a rebalance that forgets them fails there. `lateania_pvp` ranks the blob's lifetime `pvp_kills` (rivals slain in the Wildbound Waste); characters with no kills stay off it. A reset character leaves both boards; the page shows one "right now" window (`Standings::Snapshot`).
- **There is no drinking board.** Do not add a ranking of drinks or buzz (`drink_pours`): it turns the bar into a grind, where patrons talk to the bartender only to climb it. The `DRNK` badges already granted stay (see Monthly profile awards).
- `Top Chat` contains four UTC-month races: all public-room messages, public-room messages outside #lounge, the longest consecutive run of chat days achieved within the month (`daily streak (days)`), and News items posted. The first three exclude bot/system authors, complete case-insensitive `@bartender` mentions anywhere in the stored body, and generated News cards. A day counts once across all public rooms; gaps end a run but keep that month's best. News counts `articles`, once per item, whether its lounge card succeeds or not, independently of chip rewards. Private rooms and DMs never count. Deleting source rows changes the next refresh's totals. No badges or prizes. `TopChatBoards` carries its UTC month: the page hides a previous-month snapshot and resets scrolling at rollover. Chat first reduces to one row per user/day before finding runs; nothing scans chat history outside the month.
- There is no Le Word win-streak board, by decision: its gaps-and-islands query was the most expensive in the pass.

Monthly windows use UTC calendar months. No refresh query scans full history.

## The door log pipe (what fills `door_runs`/`door_milestones`)

The roguelike-door boards read `door_runs`/`door_milestones`, which the door
log pipe in `app/door/ingest/` fills from host-written log files, never from
the terminal. Its contract (transport, cursors and idempotency, handle
identity, grant gates, feed gating, deploy order) and the settled badge
decisions are in `late-ssh/src/app/door/ingest/CONTEXT.md`.

The dopewars door joins the same pipe with a host-written file of its own:
`late-dopewars` gives every game session its own empty binary top-18 score
file, so every game the session plays lands in it, folds that table into an
append-only `dopewars.sco.runs.log` (`late-dopewars/src/scorelog.rs`) every 30
seconds and at the session's end, and streams the log as the single `runs`
file. Its playname is the
account's `late.sh` username, not an arcade handle, so the pipe resolves it
through `users` (`User::find_by_username`). dopewars runs carry no badges and
post nothing to #lounge.

## The page

Screen `6`, board rail + detail view. The rail leads with the Boards group
(Top Chips, Arcade Wins, Top Chat, Late Time), then the Games group (the Lateania boards,
then each roguelike door's board triple, then dopewars Top Score), Daily Wins,
and High Scores, in roster order.
The first board, and the one selected when the page opens, is Top Chips. The detail pane shows
the selected board's window(s) with an around-you tail (the viewer's row
replaces the last two rows below the fold). Ctrl+J/K and the wheel scroll the
standings through every loaded rank (see Page navigation).
Top Chat uses a fixed 2×2 grid with equal columns and rows; its detail area
needs 25×9 cells, otherwise a size message leaves the rail and footer usable.
Every board has a full-width divider above the controls footer, joined to
the frame and rail, and to Top Chat's central rule when that grid is visible.

## Monthly profile awards

`LeaderboardService::start_profile_award_snapshot_loop` freezes last UTC
month's top 3 per awarded board into `profile_awards` (migrations 077, 081),
and every board is settled by the first pass that writes a row for it. The
gallery award pays chips; Late Time is
single-holder and rankless, like the retired Top Drinkers; one-time milestone badges share the table; the roll
is announced in #lounge once per month at 18:00 UTC on the 1st. **A new badge has to be added to the
Leaderboards guide (`app/profile_modal/badges.rs::guide_lines`) and the help
modal (`app/help_modal/data.rs`) by hand.** The full rules are in
[`AWARDS.md`](AWARDS.md).

## Local seed data

An empty local database renders every panel as "no scores yet".
`make seed-leaderboard` (`scripts/seed_leaderboard_test_data.{sh,sql}`) fills
the Compose database with 48 synthetic players spread across every board,
including distinct monthly chat/streak/News rankings and marked lounge cards,
online-time totals, `mud_characters` blobs for the Lateania boards,
and per-door `door_runs`/`door_milestones` rows for the three roguelike doors
(winners, quits, spread depths, DCSS Orb milestones carrying the dive depth,
Brogue escapes and masteries) plus dopewars score runs under `seed:dopewars`; each door's block is offset from the others so no two boards
mirror each other, and `seed:`-prefixed source files keep the idempotency key
from ever colliding with real ingested lines). Local
development only: it owns the `seed:leaderboard:` fingerprints, prefixes
usernames with `lb_`, and rewrites their stats on every rerun. With no
argument it also gives the most recently active real user a representative
deep-rank row on the game and economy boards without lowering or overwriting real state;
pass a username to target that enrichment explicitly.

## Testing guidance

- Board/rail/window layout: `state_test.rs`, `ui_test.rs` (pure).
- The refresh gate (`should_refresh`, pure channel state): `svc_test.rs` — the one sanctioned inert-`Db` test (it makes no DB calls; see the root Test Strategy exception).
- Query behavior: `late-core/src/models/leaderboard_test.rs` (DB-backed, fixtures through production constructors).
- Late Time accumulator/retry behavior: `svc_test.rs`; what counts as active: `app/tick_test.rs` (SSH) and `ircd/serve_test.rs` (IRC).
- The pipe behind the door boards: `app/door/ingest/` tests (`door/ingest/CONTEXT.md`).
- Seed-on-connect behavior: `app/state_test.rs::leaderboard_seeds_from_the_already_published_snapshot`.

## Known gaps

- No notify-driven refresh; up to one `REFRESH_INTERVAL` of staleness by design (see Refresh model).
- Online-time crash loss is bounded by the last successful five-minute checkpoint while the DB is healthy. Totals written before migration 274 include the old cross-pod overcount.
