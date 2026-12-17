# Zen Context (Home's tile tree)

## Metadata
- Scope: `late-ssh/src/app/zen`
- Purpose: the tile tree behind Home (`Screen::Dashboard`): its room rail, chats, panels and the things you keep alive are tiles of one tree, `App::home`, arranged in place and kept as up to nine named layouts per device. The second stock layout is `street` (the tiles Home does not draw: an ascii piece and the tank over two chats, with the clock, pulse, friends and activity, boxed), seeded once per device; the status line's care click loads `home`. What is not built: §1, Not built.
- Status: Experimental.
- Parent context: `../../../../CONTEXT.md`

---

## 1. What it is

**Rice**: a binary split tree of tiles (`state.rs`, `RiceLayout`, the
JSON it serializes to), drawn as Home inside the app frame, edited in
place in arrange mode and persisted per device on the SSH key the session
authenticated with (`user_ssh_keys.settings.home_layouts`, §Home). A chat leaf also carries the room it is bound to (`room`, absent for
the current room), so a page can hold several rooms side by side, up to
`MAX_CHAT_TILES` (10): each chat tile is a room drawn and row-cached every
frame, and a page of a hundred rooms would swallow every unread count.
Tile kinds are a closed enum: bonsai (always the care modal's true
81x26 canvas, never the preview; a smaller tile cuts it, top rows first
and the sides evenly so the trunk stays centered, `../bonsai/render.rs`
`draw_tile`, `render_test.rs`; no status row, every row is tree, since day, vigor, and
stress live in the `w` care modal), aquarium (the real reef
simulation, in a tile wider than the rail and
taller than the small tank (`../hub/aquarium/ui.rs` `reef_form`), else a
note pointing at the tank tile), tank (the same
aquarium small, the tile's whole size: the surface on its top
row, the floor on its bottom one, the fish in four lanes spread over the
water between, `hub/aquarium/ui::draw_mini_tank`; the two are
the one tank two ways, and both draw the care bar on the water's surface,
fourteen dots green for the feeding streak or red for the days unfed,
see the hub CONTEXT), ascii (an
animated piece ported from ascii.rest, `../ascii/CONTEXT.md`: earthrise
in dots, the screensaver's default and a slow piece, until `[` `]` step it through the others or Enter picks one from
the list (`ascii/picker`, over the page), including random and randomer.
Random holds one scene/style per visit; randomer changes landscape every five minutes.
Both draw only from the cheap pieces (`../ascii/CONTEXT.md`).
The title names the piece, `ascii · aurora fjord · pixels`, with the random mode
before it when selected. Each tile keeps independent session-only playback in
`ZenState`; slots follow surviving leaves through splits/closes. Leaving Home
clears playback; resizing and overlays preserve it and its timer. Only
the selection is stored on the leaf beside `room`, absent
for the default, rides along on a split, and is forgotten when the tile
changes kind, as a chat tile's room is), pet (the box from `pet/ui.rs`, also drawn as the profile portrait; its top row, `pet::ui::status_line`, reads `name title · stage · mood` as far as the width allows, led by what the pet waits on and ending on `p care`, which keeps its room ahead of the segments (the age and the rest of the detail are the care box's), and a pouch row under the box holds its waiting treat; the mood is inferred from the session by `pet/session.rs` (purring, proud, sulking, chatty, asleep, vibing, idle), with `restless` laid over it from the row by `pet/state.rs`, and everything else about the pet (stages, treats, rug bouts, the care box, the `/pet` commands) is `pet/CONTEXT.md`; when its tile shares an edge with a tank or a bonsai tile and the pet is calm (idle, vibing, or chatty) it strolls for twenty minutes then sits against that edge for five with wide eyes, on the wall clock: `PetPose::for_frame`, `STROLL_TICKS`/`WATCH_TICKS`/`LEG_TICKS`, the side from `layout::neighbour_side` and the target from `Neighbours`. A round is two legs, the tank on the first watch window and the bonsai on the second, so with both beside it they alternate and with one that one takes both windows: its five minutes in twenty-five never depend on what else the page holds. At the glass it gasps at a passing fish; at the tree it leans in for a slower sniff; a click on it is the pet's (`pet::input::handle_click`: the care box for a pet with a pick waiting, pat, give a treat; the first pat of the UTC day pays 100 chips) and does *not* focus its tile, since petting is a passing gesture and the keys belong to the chat you are typing in (`handle_pet_click` takes the click before `focus_home_tile_at`, `input_flow_test.rs`); a right click on the tile opens its care box; while the terminal cursor is inside the tile an awake, unsulking pet walks after it, eyes on the cursor), chat, music (the dock, `common/music_dock.rs::draw_music_dock`, once the tile is `MUSIC_DOCK_HEIGHT` rows and eighteen columns; shorter, the track over the station, centred; `v1`..`v5` retune it, `m` mutes), clock (block digits, the date below them when the tile is seven rows
or more; a one-row tile shows the time alone), visualizer, now (one per page: what waits on you and what is happening, in
one list, below, The `now` tile), activity
(the #lounge feed as a list, newest on top, each event's age flush right
and a friend's line in the friend color: the same
`ChatState::activity_ticker` queue the one-row ticker packs, capped at
40), friends (connected friends, here before away, then newest login:
name, the away glyph, audio source, time on; a click on a name opens
that friend's profile, `input.rs::handle_friends_click` through
`../chat/ui.rs::friends_tile_hit_test`; both lists are
chat's data, drawn in `../chat/ui.rs`), pulse (the people online now over the
last day of them as a sparkline, the peak named, a time axis under it; the
samples are presence's, `../presence/svc.rs`, and so is the drawing,
`../presence/ui.rs`; a one-row tile is the sparkline alone), presence
(`presence/ui::draw_core_block`: the online count
and the clock, then the connected friends), rooms (Home's room rail,
one per page: below), blank. The look
(border style, gap, titles) is part of the layout: a layout without a
border draws Home's rules, one with a border boxes every tile (below).

The stock `street` layout (`RiceLayout::street`; rounded borders, no
gap, titles on): an ascii piece across the top with the tank beside it
(`STREET_TANK_COLS`), two chats under them, the News view
(`Node::chat_news`, `ChatRoomBinding::News`) and `#announcements` bound by
slug (`Node::chat_in`, `ChatRoomBinding::Permanent`, so the stock tree
works on any account), and on the right (`STREET_RAIL_COLS`)
a rail of the clock at its seven rows, the pulse, the friends and the
activity feed. Every kind the stock Home leaves out, and two chats to
show a page can hold more than one. The retired `zen` page (the bonsai
beside the reef over a chat, a rail of clock, pet, `now` and
music) lives on as the tests' fixture, `RiceLayout::default` under
`cfg(test)`: the pet-watches-the-tank pin in `layout_test.rs` runs on
it.

The active chat is `App::home_chat_room_id`: the focused chat tile's
room, else the first chat tile's, else (no chat tile) the current room,
which is Home's selected room when it is a real room, else #lounge
(`ZenState::active_chat_index`, `zen::input::home_chat_rooms`; a tile bound to no
room shows the current room, and so does one bound to a room the account
has left or to a permanent room's slug its rooms do not hold). A chat
tile's binding is `ChatRoomBinding`: the current room, a room by id, a
permanent room by slug, or News, all on the leaf's one `room` key (a
uuid reads as an id, `news` as News, any other string as a slug, nothing
as the current room). News is the one synthetic view a tile can hold
(`ChatTileSource`, `ui::ChatTileView`): active, the rail follows the tile
onto its News row and the page's chat draws the room with its keys;
watching, the tile draws the same list with the same cursor
(`chat::news::ui::draw_article_list`). `[` `]` stop on News between
`#lounge` and the other permanent rooms, as the rail orders them. The
rail is what the active tile draws: the rail's selection, room or
synthetic view, its rule names that selection
(`App::home_active_chat_label`), and the composer, the message keys and
the read marking act on it (`App::home_chat_room_id`). The tile
remembers where the rail takes it: a bound tile is rebound to the room
or the News row the rail moves to, a layout edit
(`zen::input::steer_active_chat_from_rail`, from `sync_chat_tiles_to_rail`
inside `App::sync_visible_chat_room`, which every input and tick calls), so the next focus on it brings the
rail back there (`zen::input::sync_rail_to_active_chat`, from
`focus_moved` and on arriving at Home, never while Home is
already up, so a pick made on Home stands) and its layout comes back
there when loaded. The other synthetic rows (mentions, rss, browse) are
views the tile shows while they are up and bind nothing; a slug binding
whose room the rail is on stays a slug. A tile bound to no room follows
the rail as is until a pin binds it: the chat kind picked for a tile
(`zen::input::pin_chat_tiles_on_pick`, every unbound chat tile with it: with
two chats on a page, a tile that followed the rail would only ever show
the other tile's room), or its layout being left (`zen::input::load_layout`,
`save_layout_as`, `pin_unbound_chats_to_the_moment`: News while the
rail shows it, else the current room). `[` `]`, the `Ctrl+/` picker (or
`/picker`, `zen::input::pick_for_active_chat`: a room or News binds, any
other row only shows on the rail) and a `?query` message jump (which
lands on the first chat tile and selects the message) bind in one step.
Outside arrange mode a room or News that another chat tile already shows
is not shown twice: the picker and a `Space` jump move the focus to that
tile and every binding stays (`zen::input::focus_chat_showing`,
`ZenState::other_chat_tile_showing`). Whether a binding shows a room or
News is one question, `ChatRoomBinding::shows`, asked there, by the
steer and by `O`. `h` `l` and `Ctrl+N` `Ctrl+P` walk
the rail and rebind as they go, or a walk would throw the focus between tiles.
The other chat tiles are read-only views of
their rooms: messages stream in and nothing is marked read until the tile
is focused, but every tile draws its own composer strip,
because an input box that appears and disappears as the focus walks moves
every row under the reader. Only the active tile's composer is live; the
others are inert (`composer_inert` on the chat view, `inert` on
`ComposerBlockView`): titled "watching", a hint to focus the tile instead
of the chat keys, and handed an empty `TextArea`
(`idle_composer` in `render.rs`), so they never grow with someone else's
draft. A draft
never follows the focus: every submit goes to the room the composer was
opened in, so when the focus lands where the active chat's room differs
from the draft's, `zen::input::focus_moved` closes the draft rather than
drawing it under another room's label (`input_flow_test.rs`). A chat
tile's title names its room, and a stream room's also
carries the rail's watcher count, `chat · #mat-live [3]` (`[…]` while
pending, `chat::ui::stream_count_badge`): the tile draws no stream header,
so this is the page's only count. On a narrow tile the room label shortens,
never the count (`chat_tile_title`, `ui_test.rs`). A room with a pinned
headline carries its first line on the same row, after the title and over
the rule: `── chat · #lounge ── The November awards are in! o open ──`
(`draw_title_pin`, placed here; how the line reads and how short a row
drops it is chat's, `chat::ui::PinTitle`, `../chat/CONTEXT.md` §9f). The
`o open` shows on the page's chat only, where the key works. It needs a
row that names the tile: a title set to a bare rule or hidden shows no
pin, and neither does arrange mode, whose row is the mode's.

### Home

Home (`Screen::Dashboard`, `App::on_home`) draws `App::home` with
`draw_rice` inside the app frame (the frame carries the status bars; in
arrange mode the bottom row is the key footer,
`statusline::bar::build_home_arrange_row`). The geometry is
`App::home_tiles_area` and `App::home_tile_rects`, from the same pure
functions the renderer uses. The stock
Home (`RiceLayout::home`) is fixed and the same for every account: the
room rail (`rooms`, `HOME_RAIL_COLS`), the reef (`aquarium`,
`HOME_AQUARIUM_ROWS`) across the full width of the chat band and kept to
#lounge (below, Tiles kept to a room), the chat
under it (a `chat` bound to no room, so it shows the rail's; a stored
`center` reads as one), and the stock right column (`HOME_RIGHT_COLS`):
`presence`, then `visualizer` (the band's three rows), `music` (the dock's
thirteen), `now` taking the rest of the column, and `bonsai` under it at
`HOME_BONSAI_ROWS` (fourteen: the narrow tile's tree and its footer, the
fewest it draws in; given fewer it draws nothing). A short page squeezes
`now`, never the tree: a forty-row column leaves the tile four rows under
its rule, a sixty-row one twenty-four. Stock Home does not place a dedicated
`pet` tile: when no `TileKind::Pet` tile is drawn on the page (and arrange mode
is off), `pet::roam::draw_chat_roamer` draws a compact 1-row mini pet strolling
directly along the bare `─────` dashes of the `── Compose ──` rule (zero rows
or text eaten, never flickering), keeping clicks on the pet itself interactive
(`p` opens the full care box). `TileKind::Pet`
stays in the tile enum for custom layouts (`Ctrl+E`), where a pet tile beside a
tank or bonsai still watches the fish or sniffs the tree. The rail, the reef and
`presence` take their
title off outside arrange mode (`Node::untitled`, `Node::title_at`): the
band keeps the row for water and floor, so nothing moves when the mode comes
up, and `presence` gets both its rows. The stock is what a new device and `R`
get: a device keeps the `home` it already stored. A pet its owner put away (`/pet away`)
hides from roaming (and draws a note in any custom `pet` tile saying `/pet out` brings it back). `R` resets to the stock. Nothing about the terminal's size
changes a layout: a page is drawn as arranged at every width, so a phone
arranges its own Home once and keeps it on its key.

Layouts (`presets.rs`): a device holds up to nine named layouts
(`Layouts`, `MAX_LAYOUTS`), each a `RiceLayout`, and which one Home shows
(`App::home_layouts`; `App::home` is the current one, written back into
its slot by `Layouts::store_current` on every flush and before every
switch, so nothing arranged is lost). Stored whole on the SSH key
(`user_ssh_keys.settings.home_layouts`); a key with none seeds the set
from the single layout it stored before they had names (`home_layout`
as `home`, the account's as its seed), and a blob that does not parse,
is empty, or points past its items reads as that seed. Every device has
the two stock layouts to start: `home` (the stock Home) and `street`
(`RiceLayout::street`, boxed in its look). `street` is a seed, not a
stock to return to: `Layouts::seed_stock` appends it once to a set that
never had it (a device from before it existed gets it on its next login,
after its own layouts, and the set is written at once; `stock_seen`
records the seed so a deleted `street` stays deleted, and a full set
only records it; the same pass keeps a device's reefs to #lounge, once). `R` puts `home` back to stock Home and refuses every
other name with a banner (`Layouts::stock_of` is `None` for them,
`LayoutsError::NoStock`). The status line's care click loads the layout
named `home` (`zen::input::open_care`, `/layout home` by another
route: Home first, and the `No layout by that name or number` banner on
a device that deleted it). With the tank or the pet due it also takes the
chat to the room that tile keeps to, so the click lands on a reef it can feed
or a pet it can pat. A layout with no pet tile, the stock Home included,
has its pet on the chat's Compose rule in every room (`pet::roam`), so the
click leaves the room alone for it. Names are trimmed, one to
`MAX_LAYOUT_NAME_CHARS` (16) characters, unique case aside. Nothing
switches a layout but the keys, `/layout` and the care click: not
`/golive`, not a game waiting, not the screensaver, not the landing
page.

The look is Home's rules (`layout::Chrome::Rules`) while the layout's
border is `none`, Home's stock and every layout arranged from it: no
boxes, a `── title ──` rule over a panel tile (`draw_panel_rule`,
lit while the `now` tile glows or, in arrange mode, the focus is on it), a
column of air on each side of every tile but the page's chat and the
rail, and the gutter of each row split painted as one `│`
(`layout::row_gutters`, `Gaps { row: 1, col: 0 }`). Every tile wears a
title rule, and `t` picks one of three for it (`TileTitle`, `Chrome::wears`):
named, the rule alone with no text, or no row at all. In arrange mode every
tile is named whatever it says, so the focus has a ring to land on.
Outside arrange mode the rule is the tile's name and nothing else. In
arrange mode its key hint comes up on the right (`TileKind::hints`, one
table with the handler, `TileHint`): a house key the tile only names
(`HouseKey`: `w tend`, `p care` on the pet, `a reef` on the reef or
tank, `m mute`, `ctrl+/ room`, `s1-9 open`, `` ` hop``, `^G lobby`,
`click pet`, `click feed`, `click water`) on every tile, as many as fit whole, and a key
the tile takes itself (`TileKey`: `[ ] Enter pick` on an ascii tile,
`[ ] cycle` on a chat) only on the focused one. The rail names none: it takes
clicks on its rows. A layout with
a border (the stock `street`, or `b` in
arrange mode) is boxed in its look with its gap (`ZenState::chrome`,
`gaps`).

Furniture and focus: outside arrange mode only chat tiles take the focus
(`TileKind::takes_focus`), by click, `Alt+arrows`, `Alt+J` `Alt+K` or the arrows of arrange
mode; a click on a panel is its gesture (the pet is petted, the tank is fed, a
`now` row opens) and the keys stay with the chat (`focus_home_tile_at`). A page opens with
the focus on its first chat tile (`ZenState::new`, `ZenState::load`). Home's chat is its
active chat tile (`ZenState::active_chat_ordinal`: the focused chat tile,
else the first): it draws Home's card (the rail's selection, synthetic
entries included, `HomeView`) with the card's own chrome, its keys are
Home's (`input::handle_home_key`), and `App::home_chat_room_id` is `None` while
a synthetic entry is up. Every other chat tile watches its room under a
`chat · #room` rule, a click, `Alt+arrows` or `Alt+J` `Alt+K` from being the page's chat, so a stream
night is two chats: the stream room and #lounge.

The `now` tile (`now.rs`, `now_ui.rs`) is one list of what waits on you
and what is happening in the house, each row with its key at the right
edge, top to bottom:

- the backtick stops (`workspace::cycle::stop_rows`: a daily match on your
  move, the shared board while it holds moves for you today (drawn as its
  card when the tile has the rows: the board in small beside its number,
  the cells left and your moves, `field::ui::NowCard`), a house table
  you sit at, an unfinished Arcade daily, a door game
  left running, a watch kept open), each wearing `` ` ``; a click goes
  straight to that stop (`workspace::cycle::hop_to`) and backtick walks
  them in this order;
- what waits on you (`attention.rs`, the table below), the companions'
  chores folded into one care row naming each chore's Home key,
  `∘ tree w  pet p  tank a` (one space between them when tight, the keys
  alone tighter still); the key, or a click on the chore's words, opens
  that companion's modal (`HouseKey::Tend`, `Care`, `Reef`: the bonsai,
  the pet's care box, the reef), where the chore is done with `w`;
- the headline: what the live strip shows (`../live/CONTEXT.md`), its
  picture over its one row while it is fresh (`LiveState::fresh`: inside
  its minimum), with the words beside the picture on a
  tile `MIN_FULL_WIDTH` wide, then the one row; the picture is unframed,
  the tile is its frame, and the row leads with the event mark `•` lit;
  its `s` digit or a click opens it;
- the live things to join (`../live/PANEL.md`), each leading with the
  event mark in its kind's color, the headline's own stream or game left
  out, and so are your own stream and door game, on the headline too
  (`../live/CONTEXT.md` §0);
- the house's tables, newest change first (`lobby/daily/panel.rs`), and the
  counts row, `2 open · 1/4` with `^G` for the Lobby; a click on either
  opens it.

Every row that opens something under the stops wears the next `s` digit,
counted from the top: what waits on you, the headline, the live rows, past
`s9` keyless. The care row names its keys instead and takes no digit, and a
headline that opens nothing (a result) takes none, so the digits run on
without a gap.
`now::plan` shares the rows (the floor rule): the counts row, then a row for
every section with something to say, then the stops and what waits on you,
then the shared board's card whole or not at all (three rows past its stop's
own), then the headline's picture whole or not at all, then the live rows and the
tables; a cut list closes on `+N more` (`now::cut`). The drawer records
every row it drew in `ZenState::now_hits` (cleared before each frame), and
the `s` digit and the click read that record (`zen::input::open_now_key`,
`open_now_click`), so a key opens the row on screen. The rule glows while an
open challenge is unseen or the headline asks to be lit. Everything the tile
reads is gathered only while a page shows it (`App::home_shows_now`).

A stored layout from before the tile reads its `lobby` and `live` tiles as
`now` (serde aliases) and the `guests` the tiles once hosted as nothing; a
device folds them into one on its next login (`Layouts::seed_stock`,
`RiceLayout::fold_into_now`, a `stock_seen` mark): two stacked in a column
become one with both their rows, grown to `FOLDED_NOW_ROWS` (thirteen) when
they had fewer, as the old stock's pair (four and four, each under its
rule) did, so the headline's picture fits; what sits under them (the
bonsai, in the old stock) gives up the rows. Any other past the first
closes. A saved layout keeps its shape otherwise: the stock's `now` over a
fixed bonsai reaches a device only through `R`.

The board's day is a one-row banner across the top of the whole tree, over
every tile, on a day the board has a post, all-day or timed
(`draw_board_day`, the posts sharing the row as `calendar/banner.rs` fits
them, `7 for the board` flush right), and `layout::rice_areas` takes that row
off the tiles for the renderer, the clicks and the reef's bounds alike
(`App::home_board_day`). The forms by size: a tank tile draws the reef (and
binds the simulation, `App::reef_tile_inner`) only in
`hub/aquarium/ui::reef_form` (wider than 30, taller than the mini tank), else
the mini tank; a bonsai tile narrower than half the canvas draws the preview,
fitted to the tile; a music tile tall enough draws the dock, else the tile's
own rows.

There is no zoom, no chat-only key and no narrow fold: every tile on the
page is drawn, at every width, but for one kept to another room (below),
and a device that wants the chat alone arranges it so.

### Tiles kept to a room

`O` in arrange mode keeps the focused tile to the room the rail is on
(`only` on the leaf, `Node::only_at`, stored the way a chat tile's `room` is
and absent for every room; one room per tile). `O` again on that room frees
it, on another room moves it, and a banner says which. With the page's chat
anywhere else the tile goes down and its sibling takes its cells, so a reef
and a pet kept to #lounge leave the chat their rows in every other room. The
page only reflows on a room change, when the messages change anyway.

- The stock reef keeps to #lounge by slug (`REEF_ROOM`,
  `Node::only_in`). A device from before that gets the
  same once on its next login (`Layouts::seed_stock`, `RiceLayout::keep_reefs_to_lounge`,
  a `stock_seen` mark): every reef still in every room, on any layout with a
  chat; a page with no chat keeps its reef, since nothing would take its space.
  `O` on #lounge frees it for good (`ZenState::only_here` reads the slug and
  the rail's id as the same room). A room unresolved, the room list still
  landing or the account not in #lounge, reads as every room.
- The rail's selection decides, which is the active chat tile's room, so with
  several chats moving the focus can bring a kept tile up or take it down.
  News counts as a room. On a rail row that is no room (mentions, rss, browse)
  a kept tile is down, and `O` refuses with a banner.
- The rail and the chats stay up in every room
  (`TileKind::keeps_to_a_room`, `Node::set_only`): they are how the page picks
  its room, so one going down would change the room that took it down. A tile
  that becomes one forgets its room (`Node::set_kind`).
- A split's new tile keeps to the old one's room, since it carves the old
  tile's cells and they go down together.
- A room the account has left reads as every room, the way a chat tile bound
  to one shows the current room, so nothing goes down for a room that can
  never come back; the rule says `only a room you left`.
- Arrange mode brings every tile up so it can be reached, and each names its
  room in the rule (`reef · only #lounge`, `ZenState::only_labels`). Away
  from the room, entering the mode moves the page.
- The mask is session-only: `zen::input::sync_home_kept_tiles`, from
  `sync_chat_tiles_to_rail` inside `App::sync_visible_chat_room`, hands `ZenState::sync_kept_away` where the chat is
  and the account's rooms, that writes `ZenState::kept_away`, and everything reads
  it through `tile_hidden`, which arrange mode overrides. A tile that is down
  keeps its ordinal and has an empty rect at the origin, so focus, the chats'
  frames and the playback slots do not move, and it is nobody's neighbour.
  `layout::deal_split` hands a child's cells to its sibling once every tile of
  that child is down, which takes a whole section down with no section in the
  tree.
- A tile that is down is off the page for everything that asks
  (`ZenState::shows`, `shows_equalizer`, `pieces`): no wake for its
  animation, a `now` tile down lists nothing (no `s` digit opens anything,
  nothing is gathered for it), and the reef stops stepping.

### What waits on you

Every row is a fact the session already holds, and every row clears on the act that answers it. Nothing here fetches, polls or stores. A daily match on your move is not a row: it is a backtick stop, listed above them.

| Row | While | Clears on |
|---|---|---|
| `■ result: game vs name` | a finished daily match you have not looked at (`DailyState::my_finished`) | opening the board |
| `✉ @peer · n new` | a DM room with unread messages (`ChatState::unread_dms`) | reading it |
| `@ @actor in #room` | an unread mention (the same rows, read ones left out) | its row's key or click, its message rendering in its room, or opening Mentions: each stamps `read_at`, the one read signal |
| `∘ tree w  pet p  tank a` | one word and key per chore still due: `AquariumCare` has no meal today, `last_watered` is not today, the pet is out (`App::pet_out`) and not petted today | the meal, the water, the pat, each done in the modal its key or click opens |

Order: results, DMs, mentions, then the care row, its chores tree, pet, tank (`attention::items`, folded by `now_ui.rs`). The care chores are keyed on the UTC day, so they come back each morning; ownership is gated by the glue (`App::care_today`, a `Care` of three `Chore`s), a put-away pet is never due; everyone has a pet, a tank and a tree. A row's key or click does its act through the page's global functions (`open_daily_modal_globally`, `open_message_target`, and for a chore the modal its Home key opens: `open_aquarium_modal_globally`, `open_bonsai_modal_globally`, `pet::input::open_care_from_key`); a DM or mention opens in the first chat tile and moves the focus there: a DM binds the tile to its room; a mention binds it to the mention's room and selects the message the way a `Ctrl+/` message jump does. A mention in a room the account never joined, or on a page with no chat tile, opens the history modal instead, and a DM with no chat tile says so in a banner. The list never switches a layout on its own.

### Not built

- Fit shares: a split sized to its content. Splits are fixed (`Share::First`, `Share::Second`); a Fit share would touch every tree walker in `layout.rs` and `state.rs`.
- A `MyStream` chat binding, and a `layout` component on the status line.
- A layout shared as an ASCII picture, like CSS grid areas (`/layout share`): each letter a kind, each letter's cells a solid rectangle. A picture whose rectangles form a guillotine partition converts to the tree; a pinwheel is refused with a message.

## 2. File map

```text
late-ssh/src/app/zen/
|-- mod.rs        # module declarations only
|-- state.rs      # TileKind and its key table (TileHint: TileKey, HouseKey), Node (split tree), Look, RiceLayout (serde, fold_into_now), ZenState + edits
|-- layout.rs     # pure rect math: Gaps, Chrome (boxes, Home's rules), rice_fits (the 40x12 floor under which the page is its too-small notice alone), rice_areas (tiles + the arrange footer row while the mode is on), tile_rects and row_gutters over the hidden tiles' mask (deal_split), tile_inner, neighbour_side, pet_neighbours
|-- presets.rs    # Home's named layouts: Layouts (serde, the nine slots and the current), LayoutList (the L list and its typed name), LayoutCommand (/layout)
|-- attention.rs  # what waits on you: Item and items (the ordered list; what is unread is chat's call, ChatState::unread_dms and unread_mentions), Item::care_key (a chore's Home key), Care / Chore (today's three chores, App::care_today)
|-- now.rs        # the `now` tile's pure core: NowTarget (what a row opens), NowHits (the rows drawn and the care row's chores, for the keys and the clicks), plan (the floor rule over its sections) and cut
|-- now_ui.rs     # the `now` tile drawn: NowView, now_lines (every row with its key and NowClick: a row, a care row's chores, or nothing), care_line, draw_now_tile
|-- ui.rs         # ZenView (one view per domain), draw_rice (the chrome, and the one match from a kind to its domain's drawer), the picker, the layouts list, the clock and blank tiles
|-- input.rs      # handle_home_event (arrange mode's layout keys, the tiles' keys: act, one arm per TileKey), handle_home_key / handle_home_arrow (Home's keys outside arrange mode: the music prefix, backtick, the chat's), the `now` rows' opens (open_now_key, open_now_click) and `@` (open_mentions), room walk, focus, the layouts (load, save, the list, /layout, /zen)
`-- bigclock.rs   # block digit font for the clock tile
```

Glue: `render.rs` builds `ZenView` with a `HomeView` (the chat and card
views the page's chat and the rail draw from), one view per domain for
the rest (`hub/aquarium/ui::TankView`, `presence/ui::PresenceView`,
`music_dock::MusicStageProps`, `pet/ui::PetView`, `now_ui::NowView`),
one chat view per chat tile over `App::home_chat_rows_caches`, and the
arrange footer. `NowView` is built only while a page shows the tile: the
stops (`workspace::cycle::stop_rows`), the rows `App::attention_items`
gathers from `DailyState`, `ChatState` and `App::care_today`, the strip
(`LiveState::view`, `fresh`), the live rows (`live::panel::rows`) and the
tables and counts (`lobby/daily/panel::daily_feed_rows`,
`daily_panel_props`). Each tile's drawing lives in its
domain (`bonsai/render::draw_tile`, `hub/aquarium/ui::draw_reef_tile` /
`draw_tank_tile`, `pet/ui::draw_tile`, `music_dock::draw_music_tile`,
`audio/viz::draw_visualizer_tile`, `presence/ui::draw_pulse_tile`,
`chat/ui::draw_activity_tile` / `draw_friends_tile`,
`presence/ui::draw_core_block`), but the `now` tile's, which is zen's own,
built from the rows its sources hand over (`live::panel::panel_lines`,
`live::ui::headline_line` and `picture_lines`, `lobby/daily/panel::feed_lines`, `counts_line`);
`ui.rs` only dispatches on the kind. Adding a kind: the variant, its
row in `TileKind::ALL` (the one list the compiler does not check), and
the arms the build then asks for (`label`, `one_per_page`, `takes_focus`,
`hints`, the stock `home()`, the `draw_rice` match), a `draw_tile` on
the domain's surface. `input.rs`: `handle_home_event` ahead of Home's own keys,
`Ctrl+E` (`layout_chord_globally`, `go_home_for_layouts`) among the
reserved chords, the Esc arm (one call, `handle_escape`), a click on the
page (`focus_home_tile_at`), the `StatusClick::HomeLayout` click and the
guide's `HelpTopic::Layouts`.
`/layout` is parsed in `chat/state.rs` and handed over in
`chat/input.rs`. `state.rs`: `App::home`, `App::home_layouts`,
`App::layout_list`, `on_home`, `home_tiles_area` / `home_tile_rects`,
`home_chat_room_id`, `sync_aquarium_bounds`, and
`mark_home_layout_dirty` / `flush_home_layout`; the rail and the chat
tiles' policy (`sync_chat_tiles_to_rail`, `sync_rail_to_active_chat`,
`home_chat_rooms` and the pins) is zen's own, at the end of `zen/input.rs`. `tick.rs`: the aquarium
stepping, the ascii tile's cadence edge (`ascii_edge`), the anim edge
and the debounced flush. `late-core`: `extract_key_home_layouts` /
`UserSshKey::set_home_layouts` and the seed `extract_key_home_layout` in
`user_ssh_key.rs`, the account seed `extract_home_layout` in `user.rs`.

## 3. Keys

Where they are shown: in arrange mode only, each tile names its own keys on
the right of its title (`TileKind::hints`, drawn with `hint_line` so the
key is amber and the word dim, as many as fit whole), the ones the tile
takes itself (`TileKey`: an ascii tile's pieces, a chat's `[` `]`) only
with the focus on the tile. The
house keys a title names (`HouseKey`) are answered in `app/input.rs`
after Home, so arrange mode lets their letters (`w`, `p`, `a`, `m`, `s`,
`` ` ``) through
where it swallows every other stray letter (`house_letter`,
`input_flow_test.rs`); the chords (`Ctrl+/`, `Ctrl+G`) are reserved
ahead of every page. In arrange mode `?` opens `HelpTopic::Layouts`,
which lists every key, and the bottom row is a footer naming the mode's keys
(`HOME_ARRANGE_KEYS`, trimmed from the right on a narrow page). A few panels
still name keys inside the tile in normal mode: the music dock's `- = volume  m mute` under its bar and `v+r tune`,
the bonsai preview's `w care` after its `alive`/`watch`/`dry` (its age is
the care box's), the pet's `p care` at the end of its status row, and the
reef and tank's `a reef` after the care bar on the surface (dropped on a
tile too narrow for both). Those three draw the letter in amber and the
word dim. Every row of the `now` tile wears its own key at its right edge
(`` ` ``, `s1`..`s9`, `^G`), but the care row, which names `w`, `p` and `a`
after its chores.

Outside arrange mode Home's keys are Home's (`input::handle_home_key`): the
active chat tile is Home's chat, the rail its room, `i` / Enter compose
in it, `j` `k` select in it and the message actions act on its
selection; the furniture takes no keys. `Alt+arrows` and `Alt+J` `Alt+K` move
the focus to the next chat tile (right, down, `Alt+J`) or the previous one
(left, up, `Alt+K`), wrapping past the furniture (`chat_tile_hop`,
`hop_chat_tile`, `ZenState::focus_chat_step`), the same move as a click
(`focus_moved`); nothing moves with one chat tile, in a composer (the word
jumps keep the arrows, `Alt+J` `Alt+K` do nothing) or during a room jump. With the `now` tile on the page,
`s` then a digit opens the row wearing it (`open_now_key`, Home's own
prefix; any other key after `s` is swallowed; the headline is a row like
any other), and a click on a row opens it without focusing the tile. While
the chat has News, RSS or Discover selected, `s` is that pane's (save,
share, sort), so the digits wait until it is left. `@` outside a composer
picks the rail's Mentions row (`open_mentions`, not on the room jump or
cyberspace's panes, which type).

`Ctrl+E` enters arrange mode
(`zen::input::toggle_home_arrange`; `Ctrl+E` from any other page walks
Home into it first, closing the modals; not while Home's composer holds
a draft), and `/edit` from any composer runs the same chord, for terminals
that swallow it (`input::layout_chord_globally`). Leaving or entering closes
the tile picker and the ascii piece picker. In it:

- Focus: Tab / Shift+Tab and the arrows walk every tile (the page owns
  Tab; it is not the page switch here); a left click focuses the tile
  under it (not through a modal, the same guard as the pet click). A
  click on the pet pets it, a click on the reef or the tank feeds it, a
  click on the bonsai opens its care box and waters a living tree (a dead
  one only opens the box, so a replant stays the `w` key), a click on a
  name in the friends tile opens that friend's profile, and none of them
  moves the focus.
- `space` opens the tile picker over the focused tile
  (`ZenState::kind_picker`: one row per `TileKind`, alphabetical
  (`TileKind::ALL`), scrolled with the selection on a short page, `j` `k`
  and the arrows move, Enter or `space` picks, Esc closes; the picker owns
  every key and click while it is up, and a refused row stays up with a
  banner: Chat past `MAX_CHAT_TILES`, a second rail, both `one per page`).
- `S` splits the focused tile (row when wide, column when tall), `X`
  closes it (the last tile stays), `<` `>` trade one column of width and
  `{` `}` one row of height with the nearest split of that direction
  (i3's rule; a banner says so when there is none), `F` flips the
  parent, `R` resets the layout to the stock its name says, focus on its
  chat tile. `S` is refused at `MAX_TILES` (32): each split nests the
  stored JSON one level deeper and serde_json stops reading at 128, so an
  uncapped held key would write a settings row the login path can never
  parse. The layout keys that change the tree are uppercase (`S` `X` `F`
  `R`), keeping the lowercase letters free for the tiles' own keys.
- `O` keeps the focused tile to the room the rail is on, or frees it (§Tiles
  kept to a room).
- `b` cycles the border (a border boxes the layout in its look, none
  draws Home's rules), `g` the gap between boxed tiles, and `t` walks the
  focused tile's title through named, rule, hidden (`TileTitle`,
  `Node::title_at`, stored on the leaf and absent while named; a stored
  true or false from before reads as named or hidden). A rule alone costs
  the row a name does, and a `now` tile with a challenge waiting lights it. Arrange
  mode names every tile and marks the others `· rule` or `· hidden`. Under
  a border only the name draws: the border is already a rule.
- A digit `1`..`9` loads that layout and leaves the mode
  (`zen::input::load_layout`: the page goes into its own slot first; so
  `Ctrl+E 2` is the stock `street` in two keystrokes, like a tmux prefix;
  `load_layout_by_digit` serves it, and Alt+digit too, `ParsedInput::AltDigit`
  handled in `handle_home_event`: the same layout in one chord, in or out
  of the mode, on Home and outside a composer, the chat composer's gate in
  `app/input.rs`, the news composer and a feeds search checked here),
  and `L` opens the layouts list (`App::layout_list`,
  `presets::LayoutList`, drawn over the page: one row per layout with its
  digit and name, the current marked, and a note over the hints that
  Alt+digit loads one from anywhere on Home; `j` `k` and the arrows move,
  Enter loads the row and leaves the mode, Alt+digit closes the list and
  loads that slot, `n` types a name and saves the page
  as a new layout, current from then on, `d`
  deletes the row, never the last, the page showing its neighbor when it
  was the current one, `R` puts `home` back to its stock and says in a
  banner that no other row has one; a refused name says why in a banner
  and keeps the field up).
- The focused tile's own keys (`handle_tile_keys`: from the same table as
  the title's hints, each a `TileKey` and an arm of `act`): `[` `]` on a chat
  tile rebind it to the previous or next room in the rail's order, top
  to bottom, wrapping (real rooms only, a collapsed section's skipped, as
  the rail skips them; a layout edit, saved), and on an ascii tile step
  it through the pieces (`TileKey::PickPiece`, saved with the layout);
  Enter on an ascii tile opens the piece picker (`../ascii/picker`,
  `App::piece_picker`, routed ahead of the page in `app/input.rs` and
  drawn over it in `render.rs`).
- Every other key is swallowed so a stray letter never reaches the chat;
  the `v` music chords still pass (§4). Esc peels a typed name, the list,
  the picker, then leaves the mode, puts the focus back on a chat and
  writes the layouts at once.

From any composer, `/layout` opens the list (walking Home into arrange
mode), `/layout <name or digit>` loads that layout, `/layout save <name>`
saves the page as a new one (`presets::LayoutCommand`,
`zen::input::run_layout_command`; a banner names the digit it got).
Every form walks Home first (`go_home_for_layouts`).

The keepsakes' keys are Home's, never global, and need no tile on the
page (`home_letter_keys` in `app/input.rs`, not while composing): `w`
Bonsai Care, `p` the pet's care box (a selected message and the
cyberspace pane keep their own `p`), `a` the reef full screen
(`../hub/aquarium/CONTEXT.md`). On the pet a left click is its gesture
(hatch, pat, a treat), a right click on its tile opens its care box, and
it reads the rest of the session itself. The tank takes the same click as its meal
(`handle_tank_click`, before the tile focus like the pet's), and the bonsai
its watering (`handle_bonsai_click`). The sprout on the tank floor (the fortnightly bud;
leave it a week and it roots as a plant) is cut on its Shop row (`-`,
Companions), never a page key: dedicated keys accumulate and collide, and
the tile draws no caption for it either. The bonsai tile has no keys of its
own: `w` is Home's Bonsai Care key. Every layout edit marks the
layout dirty; the write is debounced to tick's one-hertz edge, to leaving
arrange mode and to leaving the page, so a held resize key costs one row
update.

## 4. Gotchas

- The aquarium simulation is bound to one rect at a time. `App::sync_aquarium_bounds`
  re-binds it to the aquarium tile's inner rect on every `set_screen`, resize,
  layout edit, and kept tile going down or coming back, from the same pure
  functions the renderer
  uses (`layout.rs`), so the sim and the drawing never disagree on size.
  Entering or leaving arrange mode moves the footer row, so it is a
  layout change like any other.
  It steps on the quarter edge while Home draws a reef tile
  (`aquarium_visible`, `App::reef_tile_inner` in `tick.rs`).
- The care bar is the tank's only care readout on the page: `CareBar`
  comes from `AquariumCare::bar` in `hub/aquarium/state.rs`, and the
  aquarium and tank tiles paint it (`hub/aquarium/ui.rs`,
  `care_bar_spans`, `ui_test.rs`) on the top row of the water, right
  end. A title row holds the title on the left and the tile's keys on
  the right, and between them a chat tile's pinned headline, nothing else.
- Arrange mode passes `v` on and defers every key while
  `App::music_prefix_armed` is set, so the `v` chords (`v x` audio source, `v s` skip vote) stay global
  although the mode swallows stray letters and `X` closes a tile. Adding
  a layout key that collides with a chord suffix is fine, the guard
  covers it.
- One chat view per chat tile is built per frame in `render.rs`, over
  `App::home_chat_rows_caches` (resized to the tile count each frame), and
  `draw_rice` hands them out in layout order. Only the active tile's view
  carries the composer, the selection, the overlay, and the mouse slots;
  the tile picker refuses Chat once ten tiles are chats (`kind_allowed`,
  the row drawn faint with `full`) and a chat tile that changes kind
  forgets its room.
- The stored layout is parsed leniently: anything unreadable falls back to
  its stock, so a bad row never locks the page. Splits store the first
  child's share in per-mille (`share`, 1..999) so one cell of any split
  is a distinct value; the resize walks the tree with the rects it lays out
  on the current terminal, so a press moves exactly one row or column and
  writes back the share that reproduces it. Home's rails are fixed splits
  instead (`Share::First { first }` for the rail, `Share::Second { second }`
  for the right column, untagged beside the bare number), so the rail keeps its
  columns at every width and a resize moves the fixed count. A resize stops with
  `MIN_TILE_CELLS` (3) left on either side, a border and one row inside,
  so a clock fits a one-row tile. A saved layout that does not parse
  (one with a percent `ratio` field, say) resets to its stock.
- The watching pet is a render-time fact: `draw_rice` finds the pet tile's
  neighbouring tank and bonsai from the frame's rects (`layout::pet_neighbours`) and passes both sides
  into `draw_pet_box`, which records them with the travel, the box's rect,
  and where the pet stood in `App::last_pet_frame` (`PetFrameInputs`) so the
  tick-side gate (`pet::ui::frame_changed`) evaluates the same pose and
  the walk after the cursor (`PetState::tick`, fed `App::last_mouse` from
  every mouse report) knows where the cursor is relative to the box.
  Adjacency is exact edge contact, not proximity: one cell of overlap on
  the perpendicular axis and edges equal plus the gap, so a diagonal or
  corner-only tile is not a neighbour.
  A sulking or sleeping pet ignores the fish, the
  tree, and the cursor.
- Pulse draws only owned values: `online_count` and
  `PresenceSession::history`, the day of headcount buckets the tick copies
  from the presence service's watch (`../presence/svc.rs`), so it adds no
  query and no lock. The column and glyph maths is `presence/pulse.rs`;
  `presence/ui::draw_pulse_tile` lays out the header, the bars and the axis. The
  last column is live (the current count), so the chart never lags the
  header, and a bucket with no sample is a gap, never a zero.
- The list tiles (now, activity, friends, pulse) draw one column in from
  each border (`pad_sides` in `draw_rice`); the presence block pads only
  the right (`pad_right`); the chat,
  the canvases, the clock, and the equalizers keep the full inner area. A
  chat tile also asks the embedded chat for no inset of its own
  (`EmbeddedRoomChatView::messages_inset: 0`): the tile border already is
  the column of air, so the text sits where Home's does. House tables and
  daily boards have no border around their chat and keep an inset of 1. The pot and the status were tried there and cut as
  low value. A
  history chart was tried and dropped: presence is per replica, so a
  process-local day of headcounts would disagree between pods.
- The mentions list loads on ask (`notifications.list()`) and after a stamp
  (`NotificationService::mark_read_for_messages_task`). While the page shows
  the `now` tile (`App::home_shows_now`) tick also requests it whenever the
  unread count differs from the last request
  (`App::home_attention_listed_unread`). That count is sampled once a second,
  so it finds new mentions but cannot clear read ones: one that moved and came
  back looks unmoved, which is why the stamp delivers the list. A stored layout naming a dropped
  kind (`inbox`, `headlines`) reads it as `blank`; a small chat tile bound
  to News is the headlines strip now (`../chat/news/CONTEXT.md`, the
  compact list).
- Tests cover the split tree, the fixed splits, the stock Home, the fold of
  stored `lobby` and `live` tiles into one `now` (grown to `FOLDED_NOW_ROWS`
  when the pair had fewer, kept when it had more), a tile's room and what a
  tile kept away is off of (`state_test.rs`), the `now` tile's floor rule
  (`now_test.rs`) and its rows, keys and targets, the digits counted down past the care row and through the headline, the care row narrowing to its keys (`now_ui_test.rs`), neighbour detection, the gutters, the rules chrome's
  insets, hidden tiles collapsing and the stock `now` tile taking the rest
  over the bonsai at its rows (`layout_test.rs`), `O` from a room and
  back and `/edit` (`input_flow_test.rs`), the named layouts and their
  seeds (`presets_test.rs`), the title modes, the hints and the chrome
  (`ui_test.rs`), the resize floor (`state_test.rs`),
  the unread rows (`rows_test.rs`), and the drawn-kinds gate
  (`state_test.rs`). `input_flow_test.rs` drives `Ctrl+E` and the keys it
  owns, `Ctrl+E` and a digit, `/layout 2`, Tab walking the tiles, the tile
  picker owning the keys and the clicks under it, the chat keys staying
  off a tile that is not a chat, the `now` tile's `s` prefix, a mention's
  row opening in history with no chat tile,
  `[` `]` in rail order, a second chat tile keeping its room with the
  rail following the active one, `Alt+arrows` and `Alt+J` `Alt+K` hopping the chat tiles, a
  room picked on another tile moving the focus there, a draft staying in its room, the pet
  click leaving Home's focus alone, and `?` opening the Layouts topic.
  The live rows are the panel's (`live/panel_test.rs`), the tables the
  lobby's (`lobby/daily/panel_test.rs`), the headline's forms the strip's
  (`live/ui_test.rs`), the care
  bar and the tank tiles the aquarium's (`hub/aquarium/ui_test.rs`), the
  bonsai cut the bonsai's (`bonsai/render_test.rs`), the music tile's
  rows the dock's (`common/music_dock_test.rs`), the pulse rows
  presence's (`presence/ui_test.rs`), the note's wrap
  `common/primitives_test.rs`; the rest of the tile drawing is untested.
