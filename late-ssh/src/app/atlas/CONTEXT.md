# Atlas Context

## Metadata
- Domain: the atlas, one dark map the whole house lights up together, one expedition a player at a time
- Scope: `late-ssh/src/app/atlas/`, `Screen::Atlas`, `late-core/src/models/atlas.rs`, migration 311, `Config::atlas_hour`
- Read this before: changing what is out there, what a trip costs or brings back, how a ship lands, what a session is told or shown, or anything that reads `atlas_*`
- Related: root `CONTEXT.md` (the multi-replica rule), `late-ssh/src/app/field/CONTEXT.md` (the shared-board shape this service follows), `late-ssh/src/app/deadchannel/runner/CONTEXT.md` (who is a runner), `late-ssh/src/app/door/CONTEXT.md` (the Games hub its card is on)

## 1. Summary

A player packs a ship, picks a dark sector and launches. The ship is gone for
hours or days of real time and lands whether or not anybody is watching. The
first ship to a sector lights it for everyone, and what it found carries the
finder's name. Somewhere past the wall is the source; every find carries a
signal reading, and the readings lead to it.

The rules:

- **The map.** 64 by 32 sectors, home at 32,16. A world is a function of its
  seed (`World::sector`): danger, richness, a main site and up to two hidden
  ones. One sector in ten is empty, none within 3 of home. Distance is the
  straight line to the nearest whole sector.
- **The wall** stands 14 from home. 664 sectors are near it, 1,383 past it,
  and only a player with deep reach goes there or builds there.
- **The ship** has 6 points at first and 16 at most, all of them split
  between fuel, scanner and hold on every trip (`Loadout::new`). The next
  point costs 6 salvage and each one after it 8 more, 420 in all.
- **A trip** launches from the nearest base. Up to 3 sectors is a hop of 6
  hours, up to 8 a day's flight of 24, anything farther a haul of 72. An hour
  is as long as `Config::atlas_hour` says (section 5). One trip a ship at a
  time.
- **Fuel** is a point a sector, one way. A rough dark sector asks 2 more and
  a stormy one 4; a lit one asks nothing extra. A tank short of the distance
  does not launch. A tank short of the danger turns back: the sector stays
  dark, its true danger is on the chart, and nothing comes home.
- **The forecast** is right 50, 70 and 85 times in a hundred with 0, 1 and 2
  lit neighbours and exact from 3. A wrong one is one step off, never two.
- **The scanner** finds a hidden site 10 times in a hundred a point, 90 at
  most, one a trip.
- **The hold** brings back 0, 6, 9 or 14 salvage a point by richness (barren,
  thin, fair, rich), a fifth more or less by luck. A lit sector pays half.
- **Outposts** cost 25 salvage from anybody's ship, need a lit sector and
  stand 5 or more from home and from each other. Every ship launches from a
  standing one. Whoever starts one puts the first salvage in, so there is no
  outpost with an empty plate, and one takes no more than it needs.
- **The signal** is 100 at the source and falls 2 a sector, bent by a noise
  that grows with the distance. The source is an anomaly under a storm, 23 or
  more from home and 3 or more from the edge, and the only reading of 100.
- **A name** is given once, by the finder, and fits 22 columns.

`sim_test.rs` pins the pace: a lone player reaches the wall around day 14, a
house lights the near map in 26 to 27 days and the whole of it in 76 to 77.

## 2. Module map

| File | Owns |
|---|---|
| `late-core/src/models/atlas.rs` | The six tables, the lock, every query. |
| `world.rs` | Pure: the map and everything on it, from a seed. |
| `site.rs` | Pure: the kinds of site and how rare each is. |
| `expedition.rs` | Pure: the ship, the loadout, the plan, how a trip ends (`resolve`), the chart, the bases, the outposts, every price. |
| `sim.rs` | Pure: the game played by a rule, for the pace the tests pin. |
| `name.rs` | `SiteName`, a name that fits the plate and can be drawn. |
| `records.rs` | What the service hands out (`AtlasSnapshot`, `PlayerShip`) and how it is read back from the rows. |
| `svc.rs` | `AtlasService`: the settle step, the commands, every refusal, the snapshot, the notify worker, the logs, the metrics. |
| `picture.rs` | Pure: a site's picture. |
| `session.rs` | `AtlasState`, a session's side: the service, the receivers, the page while it is open, keys to commands, answers to the page. |
| `view.rs` | What of the shared map one player is shown (section 6). |
| `state.rs`, `input.rs` | Pure: the helm, one player's cursor, packing and card, and the keys that move them. |
| `ui.rs`, `map_ui.rs`, `panel_ui.rs`, `card_ui.rs` | The drawing. |
| `banner_ui.rs` | Every answer and refusal in words. |
| `landing_ui.rs` | The card on the Games hub. |

## 3. Tables

| Table | A row is | Held by the database |
|---|---|---|
| `atlas_worlds` | a world: its seed and when it opened | one open world (`atlas_worlds_single_open`) |
| `atlas_ships` | a player's ship in a world: points, salvage | one a player a world; salvage never below zero |
| `atlas_trips` | a trip: target, base, distance, the three loadout numbers, the roll seed, when it launched and lands; once settled, how it ended and what it brought; when its owner opened it | one in the air a ship (`atlas_trips_one_in_the_air`, on world and player where `settled_at` is null) |
| `atlas_finds` | a site found: finder, trip, when, name | one a site: `UNIQUE (world_id, x, y, slot)` is the finder's claim |
| `atlas_outposts` | an outpost: what is paid, when it stood | one a sector |
| `atlas_gifts` | what one player gave one outpost | one row a giver |

- The chart is not stored. It is rebuilt from the settled trips
  (`AtlasTrip::surveys`: lit, or only turned back from) and the finds.
- A site is not stored either: `atlas_finds.slot` is 0 for the main one, 1
  and 2 for the hidden, and the world's seed says the rest. **A change to the
  generator changes what is under an open world**, finds and landings that
  were already read included.
- A player with no ship row has the starting ship; the first launch writes
  it.
- A deleted account's ship and gifts go with it. Its trips and finds stay
  with no name (`ON DELETE SET NULL`), so the map keeps its light, and what
  an outpost was paid stays in `atlas_outposts.paid`. A ship it had in the
  air still lands.

## 4. The settle step

`AtlasService::settle_at(now)` lands every trip whose `lands_at` has come. It
runs in one transaction under the atlas's advisory lock, takes the due trips
in landing order (then by id), and works each out against the chart as the
one before it left it: the first ship down is the finder, however late it
launched. For each it writes the outcome, claims the finds and credits the
salvage. A second caller finds nothing due.

- Every replica runs it every 10 seconds (`SETTLE_INTERVAL`), and it runs
  before every command and every read of the map or a ship. A call with
  nothing due takes no lock.
- It opens a world if none is open.
- The luck of a trip is its `roll_seed`, drawn at launch, so when it settles
  changes nothing about how it ends.
- A trip is due by the settling replica's clock.
- Launches, upgrades and gifts take the same lock, so none reads a ship or a
  map half settled. Opening a landing and naming a find are one conditional
  `UPDATE` each and take none.

## 5. The service

`AtlasService` (`svc.rs`), built in `main.rs`, on `State` and handed to a
session as `SessionConfig::atlas_service`.

- **`subscribe_snapshot()`**: a `watch` of the shared map, `None` until this
  replica has read it. It holds everything, past the wall included: what a
  near player may see is for the screen to decide.
- **`subscribe_events()`**: a `broadcast` of `AtlasEvent`, each addressed by
  `user_id`; a session keeps its own.
- **`load_ship_task(user_id, username)`**: reads the player's own ship
  (points, salvage, the trip in the air, the landings not opened) and answers
  with `AtlasEvent::Ship`. A session asks on open, and when its ship leaves
  the map's `aloft`: a landing is not announced to its owner any other way.
- **`act_task(user_id, username, AtlasCommand)`**: every command. The answer
  is an `AtlasEvent::Ship`, then `Done`, `Refused` or `Failed`; the map is
  refreshed before either goes out.
- **`reach(user_id)`**: deep for a standing deadchannel runner, by the runner
  directory `App::is_runner` reads (`RunnerLookService::subscribe`), near for
  everyone else. A deep trip launched before its captain walked off still
  lands.

`AtlasRefusal` is typed and not worded here; `banner_ui.rs` words it.

The channel is `atlas_changed`, fired by triggers with an empty payload on a
world opened, a trip launched or settled, a find made or named, an outpost or
a gift. A ship and an opened
landing are one player's business and fire nothing, so two sessions of one
player on two replicas agree on them the next time either reads.

`Config::atlas_hour` is how long an hour of flight takes: a real hour in
`prod`, 5 seconds in `dev` and `dev2`, where a hop lands in 30 seconds, a
day's flight in two minutes and a haul in six. It is read at launch; a ship
in the air keeps its landing time.

## 6. The screen

`Screen::Atlas` is opened by its card on the Games hub and belongs to that
page. It is off the Tab cycle and is no backtick stop: backtick does nothing
here. `App::set_screen` opens the page on the way in and closes it on the way
out, whichever key left, so the page is held only while it is on show and a
half typed name goes with it (`f` on the sector asks for it again). The root
calls `AtlasState` to open, close, tick and draw, and `session::handle_event`
and `handle_escape` for keys; it knows nothing else of the atlas.

- **On open** the session takes the map this replica holds and asks for the
  player's ship. Until both are there the page says which one it waits for,
  and Esc leaves.
- **On tick** it takes the events, then the map, in that order: the map is
  refreshed before an answer goes out. When the map and the player's ship
  disagree on it being in the air it asks for the ship again. A landing the
  session had not seen is a banner, on open as well, and the ship's line in
  the panel says to press `o` until every report is read.
- **Frames.** A ship moves with no event behind it, so a tick asks for a
  frame once a minute while any is out and once a second in the last ten
  minutes of the next to land. Nothing out, nothing asked.
- **Who sees what.** `Reach::covers` is the rule, and `view.rs` applies it to
  the snapshot: a near player gets no find, building site, ship bound there
  or captain from past the wall, and a base there is "a base past the wall"
  with no coordinates. Their own ship and the report of it are always
  theirs. The chart and the bases go to the plan whole, because the launch is
  worked out against them whole.

| Key | On the map |
|---|---|
| arrows, `h` `j` `k` `l` | move; shift or a capital goes five |
| click | the cursor to a sector |
| `Tab`, `Shift+Tab` | pack the ship, from fuel or from the hold |
| `Enter` | launch at the sector under the cursor |
| `o` | the oldest report not read |
| `f` | the cards of what was found here |
| `b`, `s` | start an outpost here, give all the salvage it needs to one |
| `u` | another point for the ship |
| `Esc`, `q` | leave |

Packing: up and down pick the gauge, left and right move points, `Tab` goes
on, `Enter` launches, `o` opens a report from here too, `Esc` is back to the
map; so is a launch. Cards: `Tab` or left and right
turn them, `Esc`, `q` or `Enter` closes. On a find of the player's own with no
name every key is the name's: `Enter` keeps it (the suggested one if nothing
is typed) and `Esc` leaves it for later. The digits, `?` and the music keys
are the global ones except while a name is typed. The tables are in
`input.rs`, and the hints under the page are read from them.

## 7. Telemetry

`late_ssh_atlas_total{beat}`, `metrics::AtlasBeat`:

| Beat | When |
|---|---|
| `launched` | a ship left |
| `landed_turned_back`, `landed_found`, `landed_uncovered`, `landed_salvage`, `landed_empty` | a trip settled, one of the five |
| `site_found` | one a site, so a landing may carry two |
| `opened` | an owner looked at a landing |
| `named`, `upgraded` | as it says |
| `outpost_started`, `delivered`, `outpost_standing` | the first gift, a later one, and the one that finished it as well |
| `refused` | a rule said no; the log line has which |
| `failed` | a command or the read of a ship failed |
| `settle_failed` | the 10 second sweep failed; the next one retries |

Every beat but the failures logs at info with `user_id` and `username`, and
the failures log as error events: `atlas_command_failed`,
`atlas_ship_load_failed`, `atlas_settle_failed`. The map's re-read is
`late_ssh_pg_refresh_seconds` under `atlas`.

## 8. Tests

`svc_test.rs` drives the service against a real database with the clock
handed in; `session_test.rs` plays through an app session's keys on the same
house, and `view_test.rs` holds the wall to it; `world_test.rs`, `expedition_test.rs`, `sim_test.rs`,
`name_test.rs` are pure. `make test ARGS="-p late-ssh --lib -E 'test(atlas)'"`.

## 9. Gaps

- A ship that comes home is told only on the page: nothing on Home, the hub
  card or a notification says so.
- The wall says nothing of how to pass it.
- A card cannot be shared out of the terminal.
- Names are checked for length and printing, not for what they say: the AI
  screen does not read them, and nobody can take one down.
- Nothing closes a world. Finding the source is logged and changes nothing,
  and there is no second world after it.
- Salvage runs out of uses: a full ship and enough outposts leave it with
  nothing to buy.
- A script that fits the generator to enough readings can find the source.
  People reading the map cannot do it from the near side of the wall.
- A read of the map reads the whole world: every find and every surveyed
  sector, on every change.
- No dashboard panel reads the counter.
