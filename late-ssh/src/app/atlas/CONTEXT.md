# Atlas Context

## Metadata
- Domain: the atlas, one dark map the whole house lights up together, each player the captain of one small ship
- Scope: `late-ssh/src/app/atlas/`, `Screen::Atlas`, `late-core/src/models/atlas.rs` and `atlas_public.rs`, migrations 312 to 316, `Config::atlas_enabled`, `Config::atlas_hour`
- Read this before: changing what is out there, how a fight or a trip goes, what anything costs, what the clock does, what a session is told or shown, or anything that reads `atlas_*`
- Design: `GAMEPLAY.md` beside this file, the game and why it is so; `KEYS.md`, every key
- Related: root `CONTEXT.md` (the multi-replica rule), `late-ssh/src/app/field/CONTEXT.md` (the shared-board shape this service follows), `late-ssh/src/app/door/CONTEXT.md` (the Games hub its card is on)
- Switched on in `dev` and `dev2` and off in `prod` (`Config::atlas_enabled`). Off, its card is not on the hub, which is the only way to `Screen::Atlas`, and `main.rs` starts neither the notify worker nor the settle task, so no world is ever opened

## 1. Summary

A captain mends and fits a ship at a dock, launches, and jumps it a sector at
a time into the dark. In a dark sector something waits: a nest to fight, an
event to settle, or nobody. Dealt with, the sector is lit for everyone and its
find carries the captain's name for it. Nothing in the hold is theirs before
they dock. A fight runs on a clock the player stops whenever they want to
think. With no time to fly, the ship goes out alone and comes back hours later
with a report. Together the house builds outposts, holds them against sieges,
and follows the signal to its source.

`GAMEPLAY.md` has the rules and their reasons. What is easy to get wrong:

- **The map** is 64 by 32 sectors, home at 32,16. A world is a function of
  its seed (`World::sector`): danger, richness, a main site and up to two
  hidden ones, and through `encounter::holds` what waits there. Distance is
  the straight line to the nearest whole sector.
- **Past the wall**, 14 from home, a sector is deep (`Coord::is_deep`): the
  hardest foes and the best finds. Nobody is kept out of it.
- **The forecast** is right 50, 70 and 85 times in a hundred with 0, 1 and 2
  lit neighbours and exact from 3. A wrong one is one step off, never two.
- **A dim sector** is lit in every rule but the dark's own. One the dark took
  is dark and known: a shade is in it, and its finds and names stay.
- **An expedition** and the free tow take 6 hours to 3 sectors out, 24 to 8, 72 past it; a trip handed over 6, 12 and 24.
- **The signal** is 100 at the source and falls 2 a sector, bent by a noise
  that grows with the distance. The source is under a storm no fight there
  feels, 23 or more from home and 3 from the edge. Before the fix it is static.
- **A name** is given once, by the finder, and fits 22 columns.
- **Show** a station by `station::known` alone, a rumour by `rumour::rings`.

## 2. Module map

A file marked **contract** holds plain types that more than one folder reads:
no rules, and changing one changes every folder.

| File | Owns |
|---|---|
| `late-core/src/models/atlas.rs` | The tables, the lock, every query. |
| `svc.rs` | `AtlasService`: every task a session can ask for, the timer, the notify worker, the snapshot, the logs and the metrics. The work is in `service/`. |
| `session.rs` | `AtlasState`, what the root holds: which of the deck, the pages and the fight's screen has the page and the keys. |
| `world.rs` | Pure: the map and everything on it, the seven stations included (three of them answer a voice), from a seed. |
| `site.rs` | Pure: the kinds of site and how rare each is. |
| `expedition.rs` | Pure: fuel, salvage, the reactor, the chart (each sector dark, scouted, lit, dim or taken by the dark, and how often it fell), the bases, where an outpost may stand, how long an expedition is gone. |
| `name.rs` | `SiteName`, a name that fits the plate and can be drawn. |
| `records.rs` | A find, a giver and who kept a sector from the dark (read off the log) as the whole house has them, and the small columns read back and stored. |
| `picture.rs`, `picture/station.rs` | Pure: a site's picture, and the twelve of the stations. |
| `ui.rs`, `map_ui.rs`, `card_ui.rs` | What the drawing shares: the row of keys, words for a sector and a time, colours; the map as a grid; the card of a find. |
| `landing_ui.rs` | The card on the Games hub and what is new on it. |
| `unit.rs` | **Contract.** Units and ids: beats, power, levels, hull, health, percent, captain, wreck, siege, expedition. |
| `ship/blueprint.rs` | **Contract.** A drawn vessel: tiles, rooms, doors, what a room holds, how big a drawing may be. |
| `ship/model.rs` | **Contract.** The ship: systems, fitted guns and parts, crew and their skills, tank, spikes. |
| `ship/captain.rs` | **Contract.** The captain as stored: bank, ship, locker, `Whereabouts` (the one answer to where the ship is), what they had today, the stations they have stood at and the rumours they heard. |
| `content/model.rs` | **Contract.** The shape of every table entry, and the closed sets the rules match on: what a gun does and which rule it bends (`Knack`), what a part bends, conditions, habits, the phases of a foe's rhythm, requirements, effects. |
| `content/hulls.rs`, `foes.rs`, `guns.rs`, `parts.rs`, `conditions.rs`, `events.rs`, `locks.rs`, `crew_names.rs`, `signal.rs`, `stations.rs` | The tables and their ids: hull designs and the first ship, glyphs and dead ships, and so on to the Old Signal's voices and the twelve kinds of station: where each may stand, the signature things it keeps and their price (`stations::price`), the voice it answers. |
| `content/foes_*.rs`, `events_*.rs`, `guns_ships.rs`, `guns_kept.rs`, `guns_bodies.rs` | The entries of the three long tables, by where a thing is met or who carries it (`guns_kept.rs`: a station's signature guns). Above each foe, in four lines, is the lock it is: what beats the plain approach, its clock, two ways through, its weak point. |
| `content/short.rs` | Constructors for a drawing's rooms and doors and an event's choices, private to `content/`. |
| `content/gallery.txt` | Every hull and foe as drawn, held by `gallery_test.rs`: the file to read to judge the art. |
| `fight/model.rs` | **Contract.** A fight as one stored value: two vessels under the same rules, orders, how it ends, what a beat tells. `Fight::sight` is how far the scanner saw on the last beat played: a pause shows nothing new, whatever power is moved in it. |
| `fight/view.rs` | **Contract.** What a captain may see of a fight, by how far the scanner sees; `phase` is what a foe with a rhythm is at: seen from outside at every scanner level, and from the level that shows its guns also how long for and what comes next. The screen is given this and never the fight. |
| `fight/engine.rs` | Pure: setting a fight up, orders and their refusals, the beat (the foe's habit, crew, shields, drives, guns, shots landing, static, how it ends), the ship afterwards. Only a won fight teaches the crew. `order` is the captain's way in; `give`, for either side, stays in `fight/`. |
| `fight/numbers.rs` | Every number of the rules. The balance is tuned here and in the content tables, nowhere else. |
| `fight/gauge.rs` | What a vessel can do right now, worked out from its rooms, power, crew, parts and the condition: what each system works at, dodge, layers, sight, how much spare power hurries the guns; which part a body looks after (by its habit: it mends fast, the rest hardly), and whether a room is broken down (a hit there takes half again as much hull). Nothing of it is stored. |
| `fight/crew.rs`, `walk.rs` | Everybody aboard on one beat: what they do where they stand, practice (capped for each hand in one fight), death; the way there, through the doors. |
| `fight/rhythm.rs` | Pure: which phase of its rhythm a foe is in on a beat, and what that does to its fire, its shell and the air. Worked out from the beat, stored nowhere. |
| `fight/strike.rs`, `noise.rs` | Guns charging, shots flying and what they do where they land, and the rule each signature gun bends (`signature_test.rs` has every signature thing with its rule and without it); static burning, crawling from rooms with power, starving in those without, and falling where a condition or a foe makes it. |
| `fight/told.rs` | The moments of a beat, cut to what the captain's scanner shows. |
| `fight/sight.rs` | Pure: the cut from a fight to its view. |
| `fight/habit.rs` | Pure: how each kind of foe hands out power, aims, holds its heavy shot and runs. Private to `fight/`: the beat calls it. |
| `fight/autopilot.rs` | Pure: the captain's side by a plain routine that sees no more than a player and always goes for the guns (for the tail of what runs), and a fight played with nobody watching. |
| `fight/drill.rs` | What a foe and the autopilot do alike: power by a list of wants, hands to where they are needed. |
| `fight/arena_test.rs`, `shelf_test.rs` | The balance, measured from the tables: every kit against every foe of its tier. `arena_report` prints it and holds it to GAMEPLAY.md's bands; it takes minutes and is ignored in the suite. Run it when a number, a gun or a foe changes: `make test ARGS="-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::fight::arena_test)'"`. `shelf_test.rs` measures what the stations keep, with each thing and without, and the voices with their answers (`test(atlas::fight::shelf_test)`). |
| `fight/pilots.rs` | Tests only: hands that fly a whole fight, from careless to well timed (`Hand`). The better two hold, time and aim a signature gun by its rule, and `shows` is what they see of a foe before the fight. The arena's tests and the world simulation share them. |
| `fight/play_test.rs` | Good play pays, by two of those hands: one that aims at the weak point and starves static, and one that also moves the volley and the power with the foe's rhythm. Each has to win clearly more than the one before it, or a fight is no puzzle. A third is a new player's first evening, everything done wrong: it has to win on the doorstep all the same, and to get hurt in the shallows without often losing the ship there. `play_report` prints what each wins by tier and the hull a win costs; it is ignored in the suite. |
| `fight/held_still.json` | One fight by fixed orders, 140 beats on, every field. `engine_test.rs` holds it. |
| `fight/screen/state.rs` | Pure: `Desk`, the player's side of a fight on show. The clock, what is picked, the alarms, the last lines, what flares up and burns out, and how the foe's shell was on the beat a moment is of. |
| `fight/screen/input.rs` | Pure: keys and clicks to orders, and the hints under the fight. |
| `fight/screen/ui.rs` | The page of a fight: what goes where at which size, the clock, the last lines, and `Drawn`, where clicks land. |
| `fight/screen/vessel_ui.rs`, `board_ui.rs` | The two vessels, the shell of a foe with a rhythm (a heavy wall all round while shut, only its corners while open) and what flies between them, or hangs outside a shut one; the rows under them: the foe's parts, its rhythm, its guns, then the board. |
| `fight/screen/letters.rs`, `noise.rs`, `words.rs` | Which letter a room or a part answers to; what static looks like; a beat, a refusal and an ending in words. |
| `pages/scene.rs` | Pure: `Scene`, everything a page outside a fight is drawn from, the stations and rings this captain knows of among it, and what it asks of the rules on a copy of the captain. A price or a refusal on a page comes from the rule that will charge or refuse it. |
| `pages/state.rs` | Pure: `Pages`, which page is on, what is picked, what is up over it; `Ask`, everything a page can ask of the game; what an answer brings up. The pages there are (`tabs`) follow from the captain, so none has to be put away. |
| `pages/input.rs` | Pure: the key tables and the hints read from them. |
| `pages/dock.rs` | Pure: the rows of the four benches of a base, their orders and prices, and what a change is worth, read off a fight started with the ship as it would be. |
| `pages/chart.rs` | Pure: a sector's card, a station's among them, what there is to do from here (`Act`, with its keys), the Old Signal's faces. |
| `pages/house.rs`, `front.rs`, `told.rs`, `words.rs`, `rows.rs` | Pure: what the house does together; the front, for the House page, the cards and the hub; what came of an order; everything else in words; a panel's words before they have a width. |
| `pages/cards.rs` | The cards of a sector's finds and the naming, over `card_ui.rs`. |
| `pages/ui.rs`, `*_ui.rs`, `lay.rs` | The drawing: the frame with its pages, gauges and keys, one file a kind of page, and the lists and wrapping they share. |
| `voyage/model.rs` | **Contract.** A ship away from its base, by hand, on its own, on its way home or adrift; what a sector holds; the orders at the helm, their answers and refusals. |
| `voyage/encounter.rs` | Pure: what a sector holds, from the seed, the shade in one that is dim or taken (`encounter::shade`), and the gentle kinds that are all there is on the doorstep (`world::DOORSTEP`) and in the hunts of a first ship, all in sheltered water, with the weaker shelter of the shallows past it (`world::SHALLOWS`); how far out it is (`Belt` for anyone, `Tier` with the source in it); what may be shown of it. |
| `voyage/event.rs` | Pure: which choices a ship has and what it lacks for the others (`event::lack`), what one does, and every effect applied. |
| `voyage/flight.rs` | Pure: every order at the helm, a fight that is over, fuel passed on, a station's counter, the ways home, the free tow from a base with no road among them, a ship at a base that fell. |
| `voyage/expedition.rs` | Pure: landing an expedition through the autopilot. It lights nests and still sectors, fights the shade on a dim or taken one, leaves an event for a captain, and comes back from the source with nothing before the fix. |
| `voyage/spoils.rs` | Pure: what a sector gives up, the same for a trip and an expedition: loot, sites, searches, wrecks. Private to `voyage/`. |
| `voyage/hunt.rs` | Pure: a captain's hunts of a day, the glyphs in lit space on their side of a cut road that are theirs alone (`hunt::today`, for the board) and what one pays (`hunt::pays`, the same on a dim sector), worked out and never stored but for the ones they won. |
| `voyage/station.rs`, `voyage/rumour.rs` | Pure: all that may be shown of a station, and to whom (its counter only to a captain who has stood there); the rings on a captain's own chart, how one more is heard and how often. |
| `voyage/sim/` | Tests only: the world simulation. Captains with habits and hands of their own (`roster.rs`) play a house for weeks through the real rules (`house.rs` the clock and the map, `captain.rs` and `outfit.rs` a captain's day, `seek.rs` their rings and stations, `bearings.rs` who lights the day's new ground past the wall, `source.rs` which voice they go at, `kit.rs` which guns and parts they pick, `ready.rs` the hull and the shopping for the source (`lists.rs` keeps what they thought of), `weigh.rs` the estimate of how a ship stands against a foe there, `trials.rs` the real fights that settle it). They know no more of a station than a player: `station::known` and `rumour::rings`. `chronicle.rs` keeps all that happened, `report.rs`, `dark.rs`, `stations.rs` and `tables.rs` print it, and `sim_test.rs` holds GAMEPLAY.md, "Pace", to it. `voices_test.rs` flies the ships a house has by the end at each voice of the Old Signal; it only reports. |
| `base/model.rs` | **Contract.** Outpost levels and states, a store's stock, the orders at a dock and their refusals. |
| `base/dock.rs` | Pure: every order at a dock and what it costs, what a ship is worth (what hunts go by), and fitting on a trip, between the slots and the hold; a new captain. |
| `base/store.rs` | Pure: the day's stock of a base, what a thing is worth, what is found where. |
| `base/outpost.rs` | Pure: starting an outpost from a ship on the spot, paying for one from anywhere, never on a station; what one costs, the same for each active captain, by how far out it is; which bases a ship can move to: through the light only. One that is cut off is towed (`voyage/flight.rs`), fit to fly or not. |
| `base/stowage.rs` | Pure: what fits aboard: tank, hold, spikes, berths, the parts that count on the map. |
| `house/model.rs` | **Contract.** What everyone shares: `HouseMap` (what every rule is given), wrecks, sieges, the Old Signal, `Deed` (what happened, for the rows and the log), the end of a world. |
| `house/bearing.rs` | Pure: the bearings, one a day for new ground past the wall and fifty for the fix, or all the ground there is, which puts the source on the chart. |
| `house/night.rs` | Pure: what the dark takes back each night, how many sectors (never more than a part of what lies open) and which, and what each base shelters. All its numbers are here. |
| `house/siege.rs` | Pure: when a siege comes and how it ends. |
| `house/signal.rs` | Pure: the voices and the heart of the Old Signal, and the wins they need from a house as big as it is now. |
| `house/ending.rs` | Pure: closing a world, opening the next, what a captain carries over, the last page's tallies. |
| `service/command.rs` | What a session asks (`CaptainCommand`) and is told (`CaptainEvent`), every refusal, and what a session has to do for its part. |
| `service/act.rs` | The work of a command, one transaction; a captain made new or carried over; the reads behind a captain and the snapshot. |
| `service/ledger.rs` | One transaction over the atlas: the map as read, the captains held, and what each `Deed` means in the tables. |
| `service/lease.rs` | One session at the helm, and the checkpoints of a fight. |
| `service/settle.rs` | What the clock does, each thing a transaction of its own. |
| `service/rows.rs` | Rows to types and back; `HouseSnapshot`. |
| `service/queue.rs` | The order in which what one session sends is served. |
| `service/report.rs` | What is logged and counted as what. |
| `service/public.rs` | The map as the web shows it: what leaves the house, worded and drawn, and the write of it (section 5, "The public web"). |
| `service/fixture.rs` | What the tests with a database share: a house of two players and the ways to put a captain somewhere. |
| `cockpit/session.rs` | `Cockpit`: one session at the helm. The captain and the map it holds, the lease, one request at a time, what is news, and when to draw. |
| `cockpit/fight.rs` | Pure: the fight being flown. Beats on the desk's clock, keys to orders, when it is worth storing, when its end is to be sent. |
| `cockpit/watch.rs` | Pure: whether the shared map knows something of the player's ship that their captain does not, and the step of the clock the map is drawn at. |
| `cockpit/glance.rs` | `Glance`: the captain as the card on the hub knows them, with no hand on the helm. |

Rules match on the closed sets of `content/model.rs` and never on a content
id, so a new gun or event touches its table alone. A variant's name in snake
case is what is stored, so renaming one is a migration.

## 3. Tables

| Table | A row is | Held by the database |
|---|---|---|
| `atlas_worlds` | a world: its seed, when it opened, the Old Signal as one value (`signal`), the last day whose night was done (`night`), how many bearings are taken, the day of the last and whether there is a fix, when it was finished and when the next one opens | one open world (`atlas_worlds_single_open`); finished and next together or not at all; at most fifty bearings, and a day exactly when there is one |
| `atlas_finds` | a site found: finder, when, name | one a site: `UNIQUE (world_id, x, y, slot)` is the finder's claim |
| `atlas_outposts` | an outpost: what is paid, when it stood, its level, what is paid to the next one, when it fell | one a sector; a level only while it stands; fallen only while it does not |
| `atlas_gifts` | what one player gave one outpost | one row a giver |
| `atlas_sectors` | a sector somebody met what is in: when it was first lit, whether it is dim or the dark has it (`dark`), how often it fell, when its lock was opened | one a sector; a lock opens, and the dark comes, only where it was lit; dim or taken, never both; one that is taken has fallen |
| `atlas_captains` | a captain in a world: the bank, the rest of `Captain` as JSON, where the ship is and when the clock brings it in, when they last played, the lease of the helm | one a player a world; the bank never below zero; a due time exactly when the clock flies the ship; a lease whole or not at all |
| `atlas_reports` | what an expedition came home with, by the expedition's id, and when it was read | one an expedition: the primary key is what lands it once |
| `atlas_wrecks` | a lost ship's cargo, whose, and who recovered it | |
| `atlas_sieges` | a siege: where, what a wave is, the wins it needs, its window, how it ended | one at a time a world (`atlas_sieges_one_at_a_time`) |
| `atlas_siege_wins` | a captain's win against a siege | one a captain a siege; it outlives the account, and then takes one off what the siege still needs |
| `atlas_deeds` | a line of the log: the `Deed` as JSON, whose, when | |
| `atlas_public` | a world as the web shows it, one JSON value, and when it last changed | one a world |
| `atlas_public_pictures` | the picture of a named find | one a site, written once |

`atlas_ships`, `atlas_trips` and `atlas_finds.trip_id` of migration 312 are
the game before this one. Nothing reads or writes them; 313 filled
`atlas_sectors` from the trips that had settled.

- The chart is `atlas_sectors` and the finds, which light one with no row too.
  `lit_at` stays set on one the dark took: lit is that and not `taken`.
- A site is not stored: `atlas_finds.slot` is 0 for the main one, 1 and 2 for
  the hidden, and the world's seed says the rest. **A change to the generator
  changes what is under an open world**, finds already made included.
- A deleted account's captain, reports and gifts go with it. Its finds,
  wrecks, wins and lines of the log stay with no name (`ON DELETE SET NULL`),
  so the map keeps its light, and what an outpost was paid stays in
  `atlas_outposts.paid`.
- **One truth each.** The bank is a column and is not in the JSON. The
  columns that say where the ship is are written from
  `Captain::whereabouts`, by `rows::captain_params` and nothing else. What a
  captain bought today is `Today::bought` in the JSON, a memorial is a
  `crew_lost` line of the log and who kept a sector from the dark a `held` or
  `taken_back` one: none has a table.
- A captain that does not parse is an error with the player's id in it, for
  that player alone: section 5 has every row that does not read back.
- **Changing a stored shape.** `Captain` with everything in it (a running
  `Fight` included), `ExpeditionReport`, `Cargo`, `OldSignal`, `Deed` and the
  ids of the content tables are stored as JSON, and a deploy finds yesterday's
  rows. A new field gets a serde default that is right for an old row, or a
  migration writes it; a renamed or removed variant is a migration.
  `service/stored.json` holds one of every shape as stored, read by
  `rows_test::what_was_stored_before_reads_back`: red means that rule was
  broken. No line in it is ever changed; a new shape is a line of its own.
- A world stays `open` until the next one opens. Between the two it is
  finished (`finished_at`): what a captain may still do there is the rules' to
  say (ships come home, nothing on the map changes), and finds can still be
  named.
- `atlas_changed` with no payload fires on all of these but the reports, with
  its captain's id when a report is read, and with no payload on a captain
  only when a ship that is or was out moved, so a checkpoint and anything done
  at a dock, moving to another base included, are silent. A helm that is left
  or goes to another session sends the captain's id too (migration 315).

## 4. The settle step

`AtlasService::settle_house_at(now)` (`service/settle.rs`) runs on every
replica every 10 seconds (`SETTLE_INTERVAL`), and before every command, load
and refresh. A thing is due by the settling replica's clock.
It looks without the lock; each thing that is due is a transaction of its own
under the lock, where it is looked at again:

1. a world whose rest is over is put away and the next one opened, and a
   world with no Old Signal is given one;
2. every night (midnight UTC) after `atlas_worlds.night`, in one transaction
   that claims them by moving it on, each by who played (`ledger::ACTIVE_FOR`)
   in this world the day before. If it fails, nothing below is done;
3. ships, in the order they fell due: an expedition lands, a tow or the
   autopilot brings a ship to its base, or home if the base has fallen;
4. sieges that are over: the outpost stands or falls, every winner is paid,
   ships docked at a fallen one are moved home; then the voices and the heart;
5. a siege to open. Whether one may be due is read off the snapshot this
   replica holds, so a tick with nothing due does not read the map.

In a finished world only the first and the ships are done. A ship that cannot
be brought in is logged and counted and holds up nobody else. The moment a
siege may open in is three minutes long (`house::siege::MOMENT`): with every
replica down for all of it, that day has no siege.

## 5. The service

`AtlasService` (`svc.rs`), built in `main.rs`, on `State` and handed to a
session as `SessionConfig::atlas_service`.

- **`subscribe_house()`**: a `watch` of `HouseSnapshot`: the `HouseMap` the
  rules are given, the finds, plates, defenders, memorials and keepers (who
  won a sector from the dark), every ship that is out, the last 200 lines of
  the log, the last page of a finished world, and the names of everybody in it.
- **`subscribe_captain_events()`**: a `broadcast` of `CaptainEvent`. Every
  session of a player hears every one of theirs; one that answers carries the
  `AskId` or the lease it was asked with.
- **`load_captain_task`** hands back an `AskId`: the captain, made new or
  carried over if need be, the reports not read, and who is at the helm.
- **`command_task(user_id, username, lease, command)`**: every command. It
  hands back the `AskId` of its `CaptainEvent::Answer`, with the captain after
  it, or none if it failed or came too late (below). `Helm`, `PassFuel`,
  `FinishFight` and `Dock` need the lease; the others do not.
- **`take_helm_task`** hands back the `LeaseId` it asks with, and answers
  `HelmTaken` or `HelmHeld` with the same one. **`keep_helm_task`** is the
  heartbeat, every 10 seconds; **`leave_helm_task`** frees it and stores the
  running fight in one statement, tried again for 20 seconds if it fails.
- **`checkpoint_task(user_id, lease, fight, now)`**: stores the running fight.
  It and the heartbeat are answered with `HelmKept` or `HelmLost`.

**A command** is one transaction under the atlas's lock (`act::run`): the
lease is checked and the captain's row locked by one `UPDATE`, the map is
read, one rule is asked, and the captain and its deeds are written
(`Ledger`). A deed somebody else was first to is dropped and not logged.
Whatever touches two captains holds the lock: the order they are locked in.

**The lease** is three columns on the captain's row. Whoever's id is on it
flies. It runs out 45 seconds after the last word and may be taken then, or at
any time by `TakeOver::Always`; one that ran out and was not taken still
holds. A word that comes late never shortens it. A session of which no word
came through for those 45 seconds does not count on the helm: it stops its
fight, reads the captain, and goes on if the helm is still its own.

**A checkpoint** is one `UPDATE` of the fight's place in the JSON and takes
no lock. Writes under a lease are numbered as they are sent
(`atlas_captains.lease_seq`), so one overtaken by a later one, or by the end of
its fight, writes nothing. The last command is numbered apart
(`order_seq`): a fight's end sent twice counts once, and a checkpoint that got
in ahead of it does not stand in its way.

**A command that hangs** is not done beside the one the player sent in its
place. It is refused 20 seconds after it was sent, when nobody waits for it
any more, and under the lease when a later one is in. The end of a fight
counts however late it comes, and once.

**The queue** (`service/queue.rs`) is one session's: taking the helm, a
command and leaving wait for the one sent before, so a page closed as soon as
it opened does not have the helm after it left, and one closed on the last
beat of a fight leaves it once the end has counted. Checkpoints and
heartbeats do not wait. Nobody waits for one that was sent 20 seconds ago.

A change to a player's captain by somebody else or by the clock (a landing, a
tow, a wreck recovered, a siege paid) is not announced to them: it shows in
`HouseSnapshot::out` and in the log, and the session loads the captain again
(`cockpit/watch.rs`). So does what another session of theirs gave an outpost.
A report read and a helm that changed hands are on no map:
`CaptainEvent::Changed` says so, on every replica.

**A house that cannot be settled** (`Settled::house`) is an error to whoever
asked: no command, no captain and no new map is read from a world whose clock
is behind. One ship that cannot be brought in is logged and in nobody else's
way.

**A row that does not read back** (`rows::Unread`: another version of the
game stored it) stops nobody but whose it is, and where it can, not them:

- What a ship is in the middle of, a fight or an event: it reads as nothing
  going on. When a session takes the helm the ship has slipped away
  (`act::take_helm`), back to where it came from with all it had, adrift if
  its tank is empty; the sector is as it was and the player is told once
  (`HelmTaken::was_cut_off`). Until then the row is kept as it is: during a
  deploy the old version may still be playing it.
- A report: not shown, and put away as read at the same moment. It was banked
  when it landed.
- All of a captain: they see that their ship cannot be read. The house goes on
  without them: a siege they had a part in is not paid to them, nor is a wreck
  of theirs, and nobody can pass them fuel.
- A wreck or a line of the log: left out of the map.
- A siege: on no map, nobody can fight it, and when its window closes it is
  taken for held.

Each is an error event and a beat: once for what is mended, once a replica
for what is left out of the map, and each time for a captain passed by.

`Config::atlas_hour` is how long an hour of flight takes: a real hour in
`prod`, 5 seconds in `dev` and `dev2`, where an expedition of 6 hours lands in
30 seconds and one of 72 in six minutes. It is read when the ship leaves; one
that is out keeps its landing time.

### The public web

`late-web` serves `/atlas` and a page a named find
(`/atlas/{map}/{x}-{y}-{slot}`, the first map 1) from `atlas_public` and
`atlas_public_pictures`, and reads no other table of the atlas. The contract is
`late-core/src/models/atlas_public.rs`; `service/public.rs` fills it.

- **What leaves the house is decided in `public::snapshot`** and nowhere else.
  A sector that is not lit is dark there, and that somebody has been to it is
  not said, but for the ones the dark took: they and the dim ones are the
  `front`. Ships and bearings are counts. A station is a find like any other:
  its counter stays in, and so does every rumour. A line of the log goes out
  when it is about the map or done for somebody else; scouting, wrecks, crew
  lost, ships adrift, fuel passed and gifts stay in, with any line whose sector
  (`public::place`) is not lit. A night's has the base and a count.
- **The source.** From the fix on, the page follows the fight
  there: the voices, the heart and their lines in the log, all without a
  place. Where it is goes out once its sector is lit, which the rules do when
  the Old Signal falls.
- **When.** The notify worker writes it after each re-read of the map, on every
  replica, outside of any command. Off, there is no worker and nothing is
  ever written.
- **Racing.** The write is one upsert that leaves a row saying the same alone.
  A replica writes in the order it read, and one that wrote an older map over
  a newer one has the notify it missed still to come, so its next write mends
  it. Nothing in it depends on the clock, or it would change with every read.
- **Pictures** are apart because one is 6 KB and never changes. They are
  drawn off the async threads and stored before the snapshot that links to
  them.
- An account that is deleted is off the page with the notify its finds and its
  lines of the log fire. A rename shows with the next change of the map.
- A failed write is the beat `public_write_failed`; the next change of the map
  makes up for it.
- **The address** of a find is spelled once, `AtlasPublicSite::path`, for the
  page's links and for the card in the game, which shows it under
  `Config::web_url` once the find has a name. `FindRecord::web_path` holds it.

### A session at the helm

`Cockpit` (`cockpit/session.rs`) is the whole of a session's side of the
service. The page keeps one while it is on show and drops it when it closes,
which gives the helm up with the fight as it stands.

- **`Cockpit::open`** asks for the helm if it is free. While another session
  of the player has it (`Helm::Elsewhere`) it asks again every five seconds;
  **`take_over`** takes it.
- **`tick(now)`** once an app tick: takes what came, plays a beat, sends what
  is due. It answers with what is news and whether to draw. **`wakes_in`** is
  how soon it has to be called again for a running fight.
- **`hold_fight`** before the tick while nobody can see the fight: its clock
  stops, and the player starts it again.
- **`ask(command)`** is `Taken`, `Busy` or `NotAtTheHelm` at once; the answer
  is a `News::Answer` of a later tick. One thing is out at a time.
- **`press_fight`** before every other key while **`fight()`** is there;
  **`put_fight_away`** once it `is_settled`.
- The fight is played ahead of the stored one, stored every five beats, after
  a beat that hurt the ship or its crew, on a stopped clock and with the
  heartbeat, and its end is sent until a captain
  comes back who is in no fight. Left before that, it is stored with its end,
  or it could be fought again. A fight found on opening starts stopped.

## 6. The screen

`Screen::Atlas` is opened by its card on the Games hub and belongs to that
page. It is off the Tab cycle and is no backtick stop: backtick does nothing
here. `App::set_screen` opens the page on the way in and closes it on the way
out, whichever key left. The root calls `AtlasState` to open, close, tick,
draw and draw the card, and `session::handle_event` and `handle_escape` for
keys; it knows nothing else of the atlas.

One of three has the page (`Stage` in `session.rs`):

- **a note**, until there are a map and a captain, and while a fight is
  another session's;
- **the fight's screen**, from the first look at a fight until its end is
  stored and a key has put the board away;
- **the pages**, otherwise. The words of an event that turned into a fight
  are read on the pages first (`Pages::is_reading`): the fight starts with its
  clock stopped, so it waits.

What a page is drawn from is a `Scene`, filled for every frame and key. An
`Ask` goes to the cockpit, and its answer to `Pages::answered` with the
captain from before it (`Tick::before`); a captain who changed without an
order goes to `looked_again`. A keeper's first words are read off the same two
captains, and what was heard comes with the answer. While an order is out the
pages get no key but the ones that lead out: `Esc`, `q` and the numbers. While
a name is typed (`AtlasState::is_typing`) the root hands every key over before
its own chords. Clicks go by the last frame, and only while its stage is on
and the terminal has its size (`Drawn` in `session.rs`). The alarms that stop
a fight's clock are kept from one opening to the next, for as long as the
session lasts.

While another session of the player has the helm the pages can be read, a row
over them says so, and an order is refused.

**The card on the hub** keeps a `Glance` while it is the card on show: one
read of the captain, another when the map knows more of the ship than the
captain does. It makes nobody a captain, so whoever never opened the atlas
has a card with no news.

**Frames.** A running fight asks for the hot tick, or a sooner one when its
next beat is due (`AtlasState::wakes_in` in `App::wake_hint`). It does not run
under an app modal, the screensaver, the splash or a breakthrough, nor on a
terminal too small to draw it. A ship moves with no event behind it, so a tick asks for a
frame once a minute while anything is on its way, the night to a dim sector
too, and once a second in the last ten minutes before it (`cockpit/watch.rs`).

**The fight.** `cockpit/fight.rs` keeps a `Desk` beside the `Fight`: it plays
a beat every `unit::BEAT` while the desk's clock runs, never two for a slow
tick and never one sooner than a beat after the last, hands every beat's
moments to `Desk::hear`, and gives `Reply::Orders` to `engine::order`. The
screen gets a `FightView` and never the fight. What is at which size is in
`KEYS.md`.

## 7. Telemetry

`late_ssh_atlas_total{beat}`, `metrics::AtlasBeat`:

| Beat | When |
|---|---|
| `voyage_launched`, `jumped`, `slipped_past`, `scanned`, `heard_static`, `searched`, `event_chosen`, `faced`, `voyage_docked`, `handed_over`, `sent_out`, `bought`, `tow_called` | an order at the helm went through |
| `fight_won`, `fight_left`, `fight_foe_left`, `fight_lost` | a fight ended, one of the four |
| `dock_work`, `report_read` | as it says; the log line has which order |
| `scouted`, `lit`, `site_found`, `named`, `lock_opened`, `crew_lost`, `wrecked`, `wreck_recovered`, `went_adrift`, `fuel_passed`, `outpost_started`, `delivered`, `outpost_standing`, `outpost_raised`, `wave_beaten`, `sector_held`, `sector_taken_back`, `sectors_dim`, `sectors_lost`, `bearing_taken`, `fix_made`, `voice_beaten`, `heart_beaten`, `world_opened`, `siege_opened`, `siege_held`, `siege_lost`, `voice_silenced`, `voice_returned`, `heart_opened`, `heart_shut`, `world_ended` | a deed of the log, once each |
| `expedition_won`, `_held`, `_took_back`, `_event`, `_still`, `_turned_back`, `_already_lit`, `_static` | an expedition landed, one of the eight |
| `night_done` | a night, each with a line in the log of its day, who played and the sectors |
| `came_home`, `towed` | the clock brought a ship in; `towed` is one that was adrift |
| `helm_taken`, `helm_taken_over`, `helm_held`, `helm_lost` | a session reached for the helm, or found it gone |
| `refused_helm`, `refused_dock`, `refused_outpost`, `refused_not_at_the_helm`, `refused_no_fight`, `refused_name`, `refused_no_report` | which rule said no; the log line has the arm |
| `captain_load_failed`, `captain_command_failed`, `helm_failed`, `checkpoint_failed`, `house_settle_failed`, `night_failed`, `public_write_failed` | as it says, each with an error event `atlas_*` of the same name |
| `encounter_unreadable`, `captain_unreadable`, `report_unreadable`, `wreck_unreadable`, `siege_unreadable`, `deed_unreadable` | a stored row does not read back (section 5), each with an error event `atlas_row_unreadable`: after a deploy, a stored shape was changed without a default or a migration |

Every beat but the failures and `helm_held` logs at info. Sectors, not deeds,
are `late_ssh_atlas_ground_total{ground}`: `dimmed`, `lost`, `held`,
`taken_back`. The map's re-read is `late_ssh_pg_refresh_seconds` under `atlas`.

## 8. Tests

`session_test.rs` plays the game through an app session's keys on a real
database: a trip from the hub through a fight to the dock, an expedition and
its report, and two sessions of one player. `cockpit/session_test.rs` does the
same one level down with the clock handed in, and `service/lease_test.rs`,
`act_test.rs`, `settle_test.rs` and `rows_test.rs` drive the service. Everything under
`voyage/`, `base/`, `house/` and `fight/`, and the files beside this one, is
pure. `content/content_test.rs` checks that every drawing can be fought in;
`fight/screen/gallery.txt` and `pages/gallery.txt` pin whole frames;
`ship/captain_test.rs` that a captain in the middle of a fight is stored and
read back whole.

Two measurements take minutes and are ignored in the suite: the arena, above,
and the pace of a house of thirty and one of eight. Run the second when
fights, prices or yields change, with
`make test ARGS="-p late-ssh --lib --run-ignored all --no-capture -E 'test(atlas::voyage::sim::sim_test::a_house_of)'"`.
`make atlas-world HOUSE=mixed SEED=1 DAYS=60` plays one house and writes the
report of it, with `DARK=off` on nights that take nothing, with `DARK=both` on either and how far they differ. Everything: `make test ARGS="-p late-ssh --lib -E 'test(atlas)'"`.

## 9. Gaps

- What a captain should know is told on the page and on the hub's card, and
  nowhere else: nothing on Home, and no notification.
- The web shows the open world only: once the next one opens, a finished
  atlas and the links to its finds are a 404.
- Names are checked for length and printing, not for what they say, and are
  public on the web as they are given: the AI
  screen does not read them, and nobody can take one down.
- The guide (`help_modal/data.rs`), the splash tips and what the bots are told
  say nothing of the atlas. They are the same text whether it is switched on
  or off, so they are written when it is on in prod.
- What a sector holds is picked from the content tables by the seed, so
  adding a foe, an event or a lock changes sectors nobody has been to in a
  world that is open, and what is known of the scouted ones.
- A script that fits the generator to enough readings can find the source.
- A read of the map reads the whole world: every find and every surveyed
  sector, on every change.
- No dashboard panel reads the counter.
- An Old Signal that does not read back stops the map, every command and the
  clock for everybody: whatever stood in for it would undo the house's wins.
  Only `stored.json` guards it. The captain of the last world that does not
  read back keeps its player out of the next one: a new captain would cost
  them their designs and marks.
- What is not guarded at the helm: a lease is measured by the clocks of the
  replicas, so one that is 45 seconds ahead takes a helm that is still held.
  Taking the helm from a session of one's own plays up to four beats again,
  none of which hurt the ship; the dice are stored with the fight, and other
  orders use them differently. A fight's end is lost, and the fight stands at
  its last checkpoint, when the helm goes to another session before the end
  is stored, or when the database is gone for longer than leaving is tried.
