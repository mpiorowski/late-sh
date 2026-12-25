# Clubhouse Context (late-ssh/src/app/clubhouse)

## Metadata
- Domain: the Late Lounge tavern, top-level screen `0`, the default landing screen (always the landing for a first-ever session)
- Status: Active

## 1. Summary

A full-bleed walkable ASCII tavern rendered over the whole content area with a
one-line #lounge composer pinned to the bottom. The crowd is real: every
logged-in human on every replica holds a seat they picked themselves,
walkers carry live positions every session renders (all through presence,
§3), and fresh #lounge messages float
over their authors' heads as speech bubbles. There is no chat panel here; the
room is the chat surface, and the full history lives in #lounge on Home.

## 2. Module map

| File | Owns |
|---|---|
| `map.rs` | The 184x50 generated floor plan (`MAP` literal, do not hand-edit; re-run `scripts/gen_clubhouse_map.py --write`), collision (`walkable`), `SEATS`/`STANDING_SPOTS`/`DOOR_STACK`, interactive zones (`BACK_DOOR` out to Nightcap among them), animation cell lists, `DOOR_SIGN`. **The generator's `RUST_TEMPLATE` has drifted behind this file** — it predates `DOOR_STACK`, `BOT_SPOT`, `DOG_HOME`/`DOG_WAYPOINTS`, `BAR_APPROACH` and the `dog` parameter on `nearest_interactive`, so a bare `--write` silently *reverts* all of them. Until it is resynced: author the art in the script, run it to validate, and splice only the `MAP` and `SEATS` blocks into this file. |
| `crowd.rs` | Pure: the room derived from presence records (`crowd`: one `Patron` per user, contested spots settled, the door stack, emotes, the last pet of the dog, the pet at each patron's heel), `pick_spot` / `first_stand` (where a session sits), `dog_at` (the dog as a function of the wall clock). |
| `drunk.rs` | `DrunkMap`, the process's mirror of `user_drinks` (seeded by the ghost task, bumped on every local pour). |
| `state.rs` | Per-session state: this session's own stand (its part of its presence record, the pet at its heel set by `set_pet`), `settle` (follow a newer stand on another device, pick again after losing a spot or when a seat frees), the derived `Crowd`, camera target, animation clock, arrival/departure door events, the `Tutorial` state machine. |
| `fight.rs` | The tour's dungeon stop: a scripted fight as pure data (`BEATS`) plus its renderer. Not a game; see §5. |
| `input.rs` | Walking (arrows/hjkl), `i` composer, `w`/`x` emotes, `t` bartender mention, `n` out back to Nightcap (the avatar first steps onto `map::BACK_DOOR_MAT`, in its published stand too, so the room sees them leave by the door), Enter on landmarks/dog/the back door, tutorial Enter. Returns `false` for globals. |
| `ui.rs` | Renderer: camera pan, base-grid styling, animations, crowd placement, emote frames, speech bubbles, the pets at heel (`draw_pets`), door ambience, tutorial overlays (the boxes, the table, fight and board headers), prop popovers, composer footer, and any chat overlay that lands here (a `/summary` or reaction list requested on Home; it owns input via `screen_composes_chat`, so it must be drawn). |
| `whats_next/` | The box the first visit's tour ends on: the rows it offers and its cursor (`state.rs`), opening it, its keys and where each row goes (`input.rs`), its drawing in the tour's frame (`ui.rs`); see §5. |
| `nightcap/` | Nightcap, the small bar out back (`n` from the tavern or Enter at the back door, `map::BACK_DOOR`, past the end of the counter; Esc back): its own `Screen::Nightcap`, the stools from presence (`stools.rs`), `SharedWall`, and `CONTEXT.md`. A sub-slice, not a sibling domain. The generator script carries the door art (`back_door`), but `RUST_TEMPLATE` still lacks the `BACK_DOOR` zone and the `Interactive::BackDoor` arm, same drift as the rest. |

## 3. The crowd (multiplayer contract)

- The room is derived from presence (`app/presence`): one record per
  logged-in session on every replica, carrying its `ClubhouseStand` (the
  spot it picked or the cell it walked to, when, its last emote, its last
  pet of the dog, the pet at its heel). Every replica holding the same records draws the same room
  (`crowd::crowd`). No process-global seat map: presence is replica-clean
  (root CONTEXT.md, multi-replica rule; `SCALE.md`, Pain Point 2 ledger).
- **Everyone who logs in is in the room**, whether or not they ever open
  it: the session sits itself down at login (`State::new`, `first_stand`),
  from the records presence already has. Bots have no session, so no
  presence; they are found in `active_users` for the online flags only.
  The frame title shows no headcount: the crowd counts terminal sessions
  only, so it read lower than Home's online count (which takes IRC
  too), and two "online" numbers that disagree confuse more than they say.
- **Nobody hands out seats.** A session picks its own spot
  (`crowd::pick_spot`: a random free seat, drawn per session, else the first
  free standing spot, else the door stack, `map::DOOR_STACK` slots and
  `+N at the door` past that) and publishes it. Two sessions that pick the
  same spot in the same breath are settled in `crowd`: the earlier
  `since_ms` keeps it (then the user id), the other is drawn at the door.
  `State::settle`, on every new set of records, picks again for a session
  that lost its spot, and for one at the door once a seat or standing spot
  frees, so the door drains into the room.
- One user on two devices is one patron: the latest mover's stand. A new
  session of a user already in the room joins them where they are
  (`first_stand`), and a session follows a newer stand from its other
  device (`settle`).
- The first movement key turns a parked patron into a *walker* (even into a
  wall): the seat frees for everyone on the next flush. `s` sits a walker in
  the nearest free seat within reach. Walkers keep walking until logout.
- Cadence: every tick `App::sync_presence` hands new records to every
  session (`set_records`, which only settles this session's own spot:
  `crowd::lost_spot` is one pass, no room built) and publishes this
  session's stand when it changed. The room itself is drawn on the screen
  only: every tick (`refresh_crowd`, for the clock-driven parts) and on
  `enter_screen`, which is when whoever came and went while the screen was
  away goes through the door ambience. Own moves redraw at once, laid over
  the records (`crowd::Own`), without waiting for the round trip. The
  session's own name is the live profile name (`set_username`, every
  tick), so a rename reaches your own label too.
- Emotes (`w` wave, `x` dance) and dog pets are stamps on the stand, played
  for their wall-clock windows (`EMOTE_MS`, `DOG_PET_MS`) by every session
  on every replica.
- **The pet at heel.** A patron whose own pet (`app/pet`) is out and
  hatched has it at their heel: `ClubhouseStand.pet_at_heel` is its
  species, `None` with no pet, one put away, or an egg. The publishing
  session sets it on every presence sync (`App::sync_presence` hands
  `State::set_pet` the `PetState::portrait` while `App::pet_out`), so it
  rides the patron's own record to every replica and there is no other
  registry. It changes only when the pet comes out, goes away, hatches or
  changes species, so it compares equal between ticks and the record is
  not republished for it. Mixed versions during a deploy: the field is
  skipped on the wire while `None` and defaults to `None` when absent, a
  species this build does not know reads as `None` rather than failing
  the record (and with it the batch), and a replica a deploy behind
  ignores the field. `crowd` copies it onto the `Patron` (two devices:
  the latest mover's). `ui::draw_pets` draws it last, one letter in the
  patron's color (`c` cat, `d` dog, `b` bird, the room's Dwarf Fortress
  letters) two cells right of their feet or stool, only on free floor: a
  floor cell nothing else drew on this frame, so never over furniture, a
  wall, another patron, the dog, a label or a bubble. A taken cell means
  no pet that frame. It walks with a walker; no collision, no seat,
  nothing to click.
- **The dog** is a pure function of the wall clock (`crowd::dog_at`): cycle
  `k` trots from waypoint `k` to waypoint `k + 1` along the shortest open
  path (found once, `dog_paths`), then naps there. Nothing to sync, and it
  does not stop for walkers or pets; a pet sets its tail going.
- **Drunk glow:** `DrunkMap` (`drunk.rs`) mirrors `user_drinks` (raw
  `drunk_points` + `last_drink_at`). `Patron.drunk_level` (0 sober .. 4
  wasted, decayed at read time against wall clock via
  `late_core::models::drinks`, so a drinker sobers up while logged out)
  drives the walker's wobble and the passed-out figure here, and the printed
  `(word)` beside the name on chat author labels. `GhostService` seeds the
  map from DB every 60s on every replica (`run_drunk_glow_task`) and a pour
  bumps it at once on the replica that poured; a pour that lands while a
  seed is mid-read outranks the seed's older row, and another replica
  catches up on its next seed. The same map feeds chat author label tinting everywhere via
  `App.drunk_levels` (copied ~1/s in `App::tick`). It is not pruned by
  presence, so recent drinkers who logged out keep tinting their chat
  history until they decay.
- **Name flair:** a bought Name Glow/Gradient/Shimmer, 24h or 30-day tier (see
  `hub/shop/CONTEXT.md`) paints the name-label foreground per character
  (`put_label_styled` in `ui.rs`, flair from `ClubhouseView.name_flair` =
  `App.name_flair`, resolved ~1/s in `App::tick` from the process-shared
  flair directory). Composes with the drunk bg tint; does not touch the
  avatar glyph or presence.
  A rented title rides the same entry and trails the name on the floor
  (`clubhouse_label`, `mira, the night clerk`). The floor is a crowded
  character grid, so the title is truncated to `LABEL_MAX` (10) the way the
  name already is: a label is at most a name plus a title, never wider.
  `put_label_styled` takes the name's character count so only that prefix
  takes the color effect; the title stays in the dim label style, as in
  chat. The click box tracks the whole drawn label.

## 4. Chat: bubbles, not a panel

- There is no embedded `#lounge` chat panel. `ui::draw` splits the area
  into the tavern plus the shared `ComposerBlockView` footer (same block the
  dashboard card uses; grows while typing, shows placeholder hints idle).
  Its idle hint is the scene's (`ComposerIdleHint::Scene`, the Nightcap's
  too): j/k walk here, so it never offers them as message selection.
- `i` (or Enter in the open) composes into #lounge through the normal global
  composer pipeline; image paste works (Clubhouse is a
  `is_chat_composer_context` screen in `app::input`). Slash commands are
  off here (`ComposerCommands::Disabled`): a draft whose first word leads
  with `/` (`is_command_draft`) gets a banner, stays in the composer, and is
  neither run nor posted. A bare `/` or a `//` aside is speech and posts.
- Messages younger than ~10s render as bordered bubbles above their author's
  avatar (latest per author, up to 3 lines, width widens 28 -> 36 -> 44
  before truncating, reply-quote line stripped, `||spoilers||` drawn as
  bars through `common::spoiler::mask_spoilers`; the bartender's banner reads
  the same text). Room tails are newest-first
  (`ChatState::push_message`); `fresh_bubble_messages` depends on that.
- The bartender does not bubble over his sprite: his lines pin as a
  camera-independent banner in the top-left corner (`draw_bartender_banner`),
  so they never collide with patron bubbles at the bar and are visible from
  across the room. When several patrons ask him at once his answers queue
  (`State::update_bartender_banner`, fed each on-screen tick from
  `App::tick_clubhouse`): each line holds ~6s while more wait, ~14s solo;
  lines older than 15s never enqueue and the queue caps at 8, oldest
  dropped. Graybeard bubbles normally.
  `App.clubhouse_bartender_id`/`clubhouse_graybeard_id`/`clubhouse_bot_id`
  are captured from `active_users` during roster refresh.
- `@bot` stands at `map::BOT_SPOT`, a fixed aisle cell between the arcade
  cabinet and the poker table (not a `Seat`: no furniture glyph there, he
  just stands, same rendering as the bartender's stick figure). He bubbles
  normally like graybeard rather than using the pinned banner, so a bubble
  only appears when he is the author of a fresh #lounge message; replies he
  posts to other rooms (any room he is mentioned in, per `ai/ghost.rs`) do
  not surface here since `lounge_messages` is #lounge-only.
- **Drinks cost chips:** `@bartender` mentions (from anywhere, but usually
  `t` at the bar) run an ungrounded, schema-enforced JSON decision in `ai/ghost.rs`
  (`pour`/`offer`/`chat`): the prompt carries the patron's live balance and
  spendable amount (balance minus the 100-chip floor), the model prices the
  intoxicating drink 100-1000 chips and non-intoxicating drinks at 50 chips.
  The response explicitly classifies `intoxicating`; non-intoxicating paid
  and comped pours increment the drink count without changing stored buzz or
  its decay timestamp. The server pins a non-intoxicating pour to
  `SOFT_DRINK_PRICE` and refuses any out-of-range or unaffordable
  price (served uncharged, so the debit always matches the quoted line),
  floor-guards, and debits via
  `ChipService::buy_drink` (atomic with the `user_drinks` upsert and the
  `drink_pours` history row; non-intoxicating drinks log zero buzz points;
  ledger reason `drink_purchase`, source_ref = drink name). Unaffordable or
  chatty mentions charge nothing. A gift phrase naming one person
  (`@bartender buy @user a drink`, `one for @user`, `@user's next one is on
  me`, the closed `GIFT_PHRASES` list) instead leaves one 200-chip credit on that person's tab, even while they
  are offline, without pouring the buyer. The recipient claims it on their
  own order; see `app/ai/ROUND.md`. The tutorial greeting stays free.
- Message selection/reactions/scroll do not exist on this screen; Home owns
  them. The lounge is still pinned as the visible chat room for read cursors
  (`sync_visible_chat_room`).

## 5. First-visit tour

- **Two routes, one switch.** `state::TourRoute` names them and
  `state::TOUR_ROUTE` picks the one every session walks; flipping it is
  the whole revert. `House` is the original walk, every bullet below
  describes it unless it says otherwise. `Board` is the second version
  (`AUDIENCE.md` section 5), the first session built around
  today's board: `Welcome` -> `VisitChat` (Home) -> `VisitBoard` (The Arcade:
  today's Netwalk daily at its easiest difficulty, opened as the active
  Arcade game by `arcade/input.rs::open_lent_board`, the way Enter on
  its lobby card opens it, so the win is the Arcade's own: the win task
  runs, the chips land, the quest ticks when Netwalk is drawn, the
  solvers roster gains the name) -> `VisitWeek` (still The Arcade, its
  lobby: today and tomorrow's rungs in a box, look only). Enter at the board moves
  on only once `netwalk_state.is_solved()`, or through the skip: `s` on
  the open board asks (`BoardStop::SkipAsked`, `State::board_skip_asked`,
  the header turns into the question), Esc takes it back, Enter on it
  leaves the board unsolved (counted on a first visit by
  `late_ssh_tour_board_skips_total`, to read against the `week` stop).
  Either Enter puts the board away (`arcade/input.rs::close_lent_board`,
  `TourMove::Week`), and the Enter at the week finishes the tour (`Done`
  persisted, `TourMove::FinishedAtChat`) and lands the session on Home,
  in the chat, with the box that asks what next over it (`whats_next/`,
  the next bullet). No Stations stop (84% of newcomers are on
  plain ssh with nothing to hear), no pool break (on this route it lost
  36% of the newcomers who reached it, `AUDIENCE.md` section 3), no
  homecoming box: the solved board's
  header is the send-off and names tomorrow (a new board at 00:00 UTC
  with the hours left, the board kept in the Arcade under `2`, `?` the
  guide). The two
  routes share every stop, the gate and the headers; the route only
  decides where Enter goes from the chat stop
  (`State::tutorial_advance`), and the welcome box's and the chat stop's
  "next" copy. `State::tour_route` holds it per session so
  a test can walk the other.
- **The box the `Board` route ends on** (`whats_next/`): one list, the
  cursor on its first row, so a bare Enter takes a newcomer to a second
  thing to do. Why it is there is `AUDIENCE.md` section 4: the people who
  pass twenty minutes on day one are the ones who come back. The rows
  (`state::Offer::choices`): the shared board (`app/field`), named by its
  game with the moves the account has left today, and left out between two
  boards or with none left; today's easiest Minesweeper not finished yet,
  left out once all three are; the Games hub with DCSS selected; #lounge
  with the composer open. Up and down (or `j`/`k`) pick, Enter goes, Esc
  stays in the chat, everything else holds. The write that marks the
  tour done is already requested when it opens, so a session dropped here
  does not walk the tour again and never sees the box again. It takes the Late Edition's login
  pop with it (`PaperState::disarm_login_pop`). A first visit's answer
  counts on `late_ssh_tour_whats_next_total{choice}`; `/onboard` shows the
  box and counts nothing.
- Armed by `!extract_clubhouse_tutorial_done(user.settings)`
  (`users.settings.clubhouse_tutorial_done`, late-core). While armed the
  session lands in the Clubhouse whatever the "Land on" tweak says
  (`app/state.rs`), since the tour only fires there. A house-wide rerun is
  a forward migration that drops the key from every row (`245_reset_clubhouse_tour.sql`
  is the shape); the welcome pour stays once-ever through its own DB claim,
  so a regular gets the greeting line and no second drink. Fires once on the
  first clubhouse entry: a centered box at the door pitches what late.sh is
  (`Tutorial::Welcome`), then **Enter moves every stop on** and the tour
  walks the newcomer to the next page itself: `VisitChat` (Home) ->
  `VisitMusic` (still on Home) -> `VisitArcade` -> `VisitLobby` (still on
  The Arcade) -> `VisitTable` -> `VisitGames` -> `VisitDungeon` (still on Games) -> `VisitArtboard` ->
  `VisitMap` -> `VisitProfiles` -> `VisitJobs` (the three sections of the
  People page: `TourMove::Map` lands on the page with its Map section up
  whatever a rerun left it on, and each Enter then steps `]` itself through
  `TourMove::NextSection`, so the newcomer learns no key mid-tour and each
  box stays a few lines) -> `VisitLeaderboard` -> `VisitCalendar` ->
  `VisitLayouts` (Home again with its stock second layout up,
  `TourMove::Layouts` loads `street` the way `/layout street` does: the
  tiles, `Ctrl+E` and the layouts) -> `Homecoming` (back in the tavern;
  `TourMove::Homecoming` puts Home's `home` layout back first, so the
  newcomer's page is as the tour found it). Every top-level page gets one
  stop.
- **The copy is for somebody who knows nothing yet.** Short full
  sentences in sentence case, one key per row, no ` · ` between things, no
  mood and no house words unexplained: the tour says "puzzle of the day",
  never "rung" or "board", and says what the star is before it asks anyone
  to win one. Every line fits an 80-column terminal (72 columns in a box,
  74 in a hosted header). The comeback boxes (`../comeback/`) follow the
  same rule.
- At `VisitArtboard`, the stop lands behind the content disclaimer: the page
  stays bare and the tour box offers `S` (show the art for this visit) or
  Enter (skip to Profiles). The standalone disclaimer dialog never draws in
  the tour, the gate keeps every other key, and no choice saves a preference.
  `State::tutorial_advance` is the only thing that moves the stage; it
  returns a `TourMove` telling the gate where the next stop lives.
  `Homecoming`'s Enter finishes the tour in place and frees input. On a
  first visit's tour every stop reached counts once on
  `late_ssh_tour_stops_total{stop}` (on the `Board` route: `welcome`,
  `chat`, `board`, `week`, `done`), the welcome box included (`enter_screen`
  returns true when it began the tour; `State::tour_start` says how the one
  in progress began, so a `/onboard` rerun counts nothing). The counting
  happens in `App::enter_clubhouse` and `input.rs::tour_advance`, never
  in this state machine, so the drop between two stops is where newcomers
  leave the route; `late-ssh/CONTEXT.md`, Telemetry.
- **Every stop is one `ui::TourHeader`,** drawn one way: a title, the
  pitch, a blank row, then a breaker with the stop's keys flush right, two columns in
  from the frame (`TOUR_SIDE_PADDING`) with a breathing row above and
  below. Only where it lands differs.
- **Boxed stops** (`TourHeader::draw_box`): the welcome and homecoming
  boxes in the tavern (`ui::draw_tutorial`) and the page stops, centered
  over the real page (`ui::draw_tour_overlay`, called from `render.rs`). A
  page stop's title carries the page's own key (`Tour: big games (page 3)`), since
  the newcomer never presses it.
- **Surface stops** hold a real surface open and take the header at its
  top (`ui::tour_header`). The music stop holds the Stations modal, the
  lobby stop holds the Lobby modal (`State::tour_modal`, kept in step by
  `input.rs::sync_tour_modal`); both modals take the header as an
  argument and drop their own footer, because none of its keys work
  mid-tour. Nothing in a held modal moves on its own.
- **The practice table** (`House` route). Enter at the lobby stop opens
  `VisitTable`: a
  pool table that exists only in this session
  (`DailyState::open_practice_table`, see `app/lobby/daily/CONTEXT.md`),
  with the same header drawn above the board. The break is part of the
  route, not an option: Enter or Space plays it (`TourStep::Table`), and
  Enter moves on only once it has been struck. The one exception is a
  terminal the table does not fit (`pool_ui::fits` on the room left under
  the header, about 112x36 of content area): `ui::table_stop` answers
  `TableStop::TooSmall`, the header says so, and Enter walks on. The gate
  and the header both read `table_stop`, so they cannot disagree.
- **A quit confirm outranks a held modal.** `q` mid-tour raises the quit
  confirm while `sync_tour_modal` keeps the stop's modal open, so
  `render.rs` skips the Stations modal while the confirm is up (it draws
  later and would cover the prompt).
- **The dungeon stop.** `VisitDungeon` shows what the roguelikes behind
  the Games page feel like without running one: `fight.rs` is a scripted
  four-beat scene drawn as the whole DCSS screen (the view of the level
  centred on the hero, lit cells against remembered ones, the character
  panel under the newcomer's own name down the right, the crawl-worded
  message window underneath). Nothing is simulated or saved;
  `Fight::strike` plays the next beat. It takes the Games page over the
  way the practice table takes the board: `render.rs` draws the header
  across the top (`TourHeader::draw_above`) and the fight in the rest of
  the content area instead of the hub. Enter or Space is a blow
  (`TourStep::Fight`), and Enter moves on only once the dragon is down.
- **The board stop** (`Board` route). `VisitBoard` takes the Arcade page
  over the same way: `render.rs` draws the header across the top and the
  Arcade draws the board in the room left under it. It stands in one of
  three places, `ui::board_stop` (`BoardStop`): `Open`, the header asks
  for the board's keys and Enter is one of them (it turns the tile);
  `Solved`, the send-off, which names tomorrow's rung as what we all play
  next and the hours until it
  (`late_core::models::daily_rung::rung_for` on the next UTC day; the
  tour's own easy Netwalk is never a rung, so day one's win is never a
  star and tomorrow's can be the first), Enter moves on to the week; `TooSmall`, a terminal the
  board does not fit under the header
  (`arcade/ui.rs::lent_board_fits` on the room left under it),
  where the header says so and Enter walks on, so nobody is held at a
  board they cannot see and nobody skips one they can. The gate and the
  renderer both read `board_stop`, so they cannot disagree; a solved
  board stays solved whatever the terminal does afterwards. The gate
  hands the board's own keys and arrows to the Arcade
  (`arcade/input.rs::lent_board_key`, `lent_board_arrow`: moving,
  turning, locking, reset; never the keys that swap the board for
  another), and any board left open is closed on the way in
  (`leave_board`). A rerun whose easy Netwalk is already solved today
  meets the board solved and Enter moves on.
- **The week stop** (`Board` route). `VisitWeek` is a boxed stop over
  the Arcade lobby, the board put away under it: today's badge, starred
  once today's rung is won, tomorrow's beside it, heavy and bright as in
  the lobby, and beside them what the rung is in plain words: one puzzle
  picked every day for everyone, solving it that day earns the star next
  to your name in chat, and the next one starts at 00:00 UTC. The lobby's
  star count is left off, a bare number says nothing to somebody new. The rest of the
  week is the lobby's, visible around the box. Look only: the gate
  swallows every key but Enter and `q`, and its breaker reads
  `finish the tour`, the one stop whose Enter is not a
  "next".
  The widget is the Arcade's (`arcade/week.rs`, `arcade/CONTEXT.md`, the
  week); `render.rs` reads the `Week` for the frame and hands it to
  `ui::draw_tour_overlay`, which only places it.
- **The tour is forced.** While `State::tutorial_forced_step` is `Some`,
  `input.rs::handle_tour_gate` (which `app/input.rs` asks first, above the
  reserved chords, below the quit-confirm modal) swallows every input, mouse
  and chords included, except Enter, Space at the practice table and the
  fight, the board's keys at the board stop, and `q` (quitting always
  works). The gate, `tour_advance` (Enter at a stop, walking the newcomer
  to wherever the next one lives through the other domains' surfaces),
  `sync_tour_modal` and `start_tour` all live in this domain's `input.rs`.
  A lone Esc reaches `app/input.rs::dispatch_escape` without passing the
  gate; after the quit-confirm arm that hands it to
  `input.rs::handle_tour_escape`, which swallows it while a stop is up and
  takes back the board stop's skip question on its way. No stop can be
  skipped but the board, and that one asks first. Completion
  persists once via `ProfileService::set_clubhouse_tutorial_done`
  (fire-and-forget, failure only logged: worst case the tour runs again
  next session).
- **`/onboard` runs it again** for anyone, from any composer that runs
  commands (so not the Lounge's): the chat state raises a request,
  `input.rs::start_tour` walks to the tavern and calls
  `State::begin_tutorial` with `TourStart::Rerun`, the same route the first
  visit gets on the route in force (welcome box at the door, a fresh fight). It is just as
  forced. Only `TourStart::FirstVisit` offers the welcome pour, so a
  regular's rerun ends with no glow and no scripted greeting.
- **The hidden treasure:** the bartender is deliberately absent from the
  route. His scripted welcome (`ghost::bartender_tutorial_greeting`, local
  banner only, never posted to #lounge) plus the comped welcome pour fire
  the first time the newcomer walks up to the counter in the session of
  their first visit (`State::welcome_pour_due`); since walking is gated until the homecoming
  Enter, in practice that is after the send-off. The homecoming box ends
  with a whispered pointer at it, and the bar sign pulses until the pour is
  claimed (`State::bar_glow`). On the `Board` route, which ends in the
  chat, the glow is the only pointer, on the first walk back to the
  tavern. The once-ever guarantee is
  `UserDrinks::record_welcome_pour`, an insert-only comp that returns
  `None` for anyone who has ever drunk, so tour reruns after a mid-tour
  disconnect can't double-comp.
- The Ctrl+O profile nudge lives here on purpose: nothing opens Settings on
  connect.

## 6. Gotchas

- Single-width glyphs only in the art and effects (no emoji-class chars).
- `MAP` is generated; hand-edits get clobbered by `gen_clubhouse_map.py`.
  New furniture/zones go into the generator, then re-sync the hand-written
  constants (`SEATS`, zones, `DOOR_STACK`, test probes) from its output.
- Every presence stamp is wall-clock unix ms (`presence::svc::now_ms`), so
  stamps from different replicas compare; the pure `crowd.rs` and `state.rs`
  take `now_ms` as an argument, and tests pass fixed times and records.
- `walkable` allows standing ON the counter but never behind it; the flood
  fill tests in `map.rs` guard the bartender alley seal and seat
  reachability. `DOOR_STACK` slots must stay walkable.
- The tavern draws no widget chrome; its key hints live in
  `app_frame_title` (`render.rs`). Update that line when keys change.
