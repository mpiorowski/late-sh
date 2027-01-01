# Atlas Keys

Every key of `Screen::Atlas`. The tables in the code are
`fight/screen/input.rs`, `pages/input.rs` and `Act::key` in `pages/chart.rs`,
and the hints on the screen are read from them; this file is the map of them.
`session.rs` decides who gets a key (`CONTEXT.md`, section 6).

A lone `Esc` puts away what is on top, then goes back to the first page, then
leaves for the Games hub; the ship stays where it is, and so does a fight.
`?` opens the guide, except while a name is typed: then every key is the
name's, the app's Ctrl chords included. While the answer to an order is on its
way, a page takes `Esc`, `q` and the numbers and no other key. While another session of the player
has the helm, `r` takes it.

## A fight

A room of the captain's ship answers to a small letter and a part of the foe
to a capital, dealt from the names (`letters.rs`), so capitals always aim the
gun in hand. The fight keeps `a` `f` `j` `r` for itself, the page `m` `v` `q`.

| Key | In a fight |
|---|---|
| `Space` | stop and start the clock |
| `1` to `9`, then a small letter | pick one of the crew, send them to that room |
| small letter | go to that room's system on the board |
| up, down | walk the board: the systems, then the guns |
| right, left | a power more or less; a gun on or off |
| `Tab`, `Shift+Tab` | the next gun in hand, the one before |
| capital | aim the gun in hand at that part; `B` is anywhere on the body. A cutter takes two: where its line starts and ends |
| `Enter` | the gun in hand fires once when it is ready; again takes it back |
| `r` | the gun in hand fires whenever it is ready, or holds |
| `f` | every held gun that is ready fires |
| `j` | jump away: the clock stops for a second look, `Space` goes, `j` stays |
| `a`, then `1` to `4` | the alarms that stop the clock, on and off: a system down, boarders, crew hurt, the foe's rhythm |
| `Esc` | back out of what is picked |
| click, wheel | what the key of the thing under it does; the wheel is power |

The clock, both vessels, the foe's rhythm, the board and the keys are at every
size. Under the tallest drawings an 80 by 24 terminal has no row left for the
foe's parts by name, none for the log, whose newest line is then beside the
clock, and one for the foe's rhythm and its guns together.

An alarm says beside the clock what happened and, for the first three, in a
line what can be done about it. The fourth stops the clock before the first beat
of every new phase of the foe's and says what changed; it is off until the
player turns it on.

On the board `+` is a level of the engines that has its power and is still
coming up, and the heading says how much faster the guns charge for the power
left free.

The scanner's steps decide what the foe's side says, and a stopped clock holds
everything still but a flash burning out.

`q` does nothing here, and neither does a digit nobody or a capital no part
answers to: a slip in a hurry does not leave the fight, and neither does `Tab`
once it is over. When its end is stored, any key or a click puts the board
away. Under a modal of the app's the clock stops, and `Space` starts it again.

## The pages

Which pages there are, the first being where they start:

| The ship is | Pages |
|---|---|
| docked | Ship, Fitting, Store, Crew, Chart, House, Log |
| docked, the atlas finished | The end, Chart, House, Log |
| out by hand, on an expedition, on its way home, adrift | Chart, Ship, Fitting, Crew, House, Log |
| in an event | Here, Ship, Fitting, Crew, House, Log |
| in a fight | none |

| Key | On every page |
|---|---|
| `Tab`, `Shift+Tab` | the next page, the one before |
| `o` | the oldest report not read |
| `Esc`, `q` | back to the first page, then leave |
| `PgUp`, `PgDn` | the rest of words that do not fit; the last line says so where there is more |
| click | pick a page, a row or a sector, never more than that |

| Key | Ship, Fitting, Store, Crew |
|---|---|
| up, down | pick a row |
| `Enter` | what the row is for: launch, repair, build, take out, fit, buy, hire; a hunt is shown on the chart. On a trip only fitting and taking out work, with what is in the hold |
| `x` | be rid of it: sell a spare, let somebody go; asks first |

| Key | Chart |
|---|---|
| arrows | the cursor; shift goes five |
| `Space` | the cursor back to the ship |
| `Enter` | the first thing the sector is for |
| `l` `j` `d` | launch, jump (into a hunt, a nest or ground the dark took it is a fight, and the panel says so), dock |
| `s` | scan the sector beside the ship, search the one it is in |
| `u` | open the lock here |
| `w` | fight for the place the ship is at: a wave of the siege, or the shade on a dim sector, or pick a voice of the Old Signal |
| `k` | see what the keeper of the station here has |
| `p` | pass fuel to a ship adrift here |
| `e` | send an expedition; asks first |
| `t` | take the ship to this base |
| `b` `g` | start an outpost where the ship is on a trip, give salvage to one |
| `c` | the cards of what was found here, and naming |
| `h` | let the ship fly home by itself; at a dock no lit road leads home from, have it towed. Asks first |
| `x` | give up the cargo when adrift; asks first |

A box over the page (a report, a question, an amount, a voice to pick, a
station's counter, a card) takes every key but `?`. A question or an amount goes away unanswered
when the ship has changed under it.

An event: up and down pick, `Enter` chooses, and nothing is picked at first,
so an `Enter` too many settles nothing. The voices and a counter: up and down
pick, `Enter` fights or buys, `Esc` leaves. House: up and down, `Enter` shows it
on the chart, and for the source the nearest new ground past the wall. Log and
the end: up, down, page up and down scroll. How much to give: left and right by
one, up and down by ten, `a` for all. While a name is typed every key is the
name's. `j` is a jump here and in a fight; no other
letter of the fight's own (`a` `f` `r`) does anything on a page, but `a` for
all of an amount.
