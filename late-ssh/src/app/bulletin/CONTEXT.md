# The bulletin

The house's news, in one modal: the operator's `#announcements` posts on
top, then the headlines the house itself posted that are still news a day
later (the award roll, a DCSS, NetHack or Brogue win, a field opening or
falling, the week's featured project, an invite paying out, a vote call). It
exists
for the people who never log in again: a `late` CLI keeps one session open
for days and moves it across deploys (`../handoff/CONTEXT.md`), so anything
shown "at login" never reaches them. The bulletin pops on a session that is
already open.

It reaches a reader three ways:

- **The pop.** Once a day, at 18:15 UTC (`POP_TIME_UTC`, the room's busiest
  hour) or the first quiet moment after it, on every session of an account
  that has something unread posted by then. A quarter past, because the
  house posts its own news from 18:00 (the award roll, a vote call) and
  those belong on that evening's bulletin: a last-day vote call a day late
  calls to a vote already closed. Nothing is urgent: a note posted at 19:00
  pops the next evening, and counts on the `now` row meanwhile. The tweak
  "Daily bulletin pop" (Ctrl+O Tweaks, Startup; `users.settings.bulletin_pop`,
  default on) turns the pop off and nothing else: the row still counts and
  `/bulletin` still opens it. The session reads it off its profile
  (`ProfileState::profile`), so a save takes effect at once on every
  session of this replica; the profile starts from the login's read of
  the row (`SessionConfig.bulletin_pop`), so a session just moved by a
  handoff never pops on a default. A session on another replica does not
  hear the save (profile snapshots are a process's own), so the read
  behind a pop checks the row too (`User::bulletin_reader`) and refuses,
  `turned_off`: no session pops an account that turned it off.
- **`/bulletin`.** Any time, the whole week, with what is new marked. A
  chat command, so from Home and the pages with a composer, not from the
  Clubhouse or the Nightcap, where commands are off. It opens on the key
  that sends it (`chat/input.rs::handle_post_submit_requests`), never a
  tick later, so no other key of the same burst finds the screen without
  it.
- **The `now` row.** While anything is unread, Home's `now` tile carries
  `▤ bulletin · N new` as the first row of what waits on you
  (`../zen/attention.rs`, `Item::Bulletin`); its `s` digit or a click opens
  the modal.

The web prints the announcements alone at `/bulletin` and
`/bulletin/YYYY-MM-DD` (`late-web/src/pages/bulletin`), and the herald's
announcement post links the dated page (`../herald/CONTEXT.md`). The
house's headlines name members and stay in the terminal.

## Files

| File | Role |
|---|---|
| `state.rs` | Pure rules, no clock and no I/O: `floor` (after what an item is new to an account), `boundary` and `pop_due` (the 18:15 rule), `unread`, `Quiet` (whether the screen can take a pop), `lay_out` (entries to the modal's lines, in `Ink`, never colour), `is_command`, `Trigger`, `BulletinModal`, `BulletinState`. |
| `svc.rs` | `BulletinService`: the process's cache of the week's stamps and its notify worker, `request` (the read behind the modal, and the one `match` holding its metrics and log), `acknowledge` (the mark's write). `tick`, `open_from_command`, `open_from_row`, `close`: the session side. |
| `ui.rs` | The centered modal on the shared `ScrollView`; `ink_style` maps `Ink` onto the theme inside the draw. |
| `input.rs` | `j`/`k`, arrows, PgUp/PgDn, Home scroll; `Esc`, `q`, Enter and `[x]` close; every other key is swallowed. |

## What is listed

The rows are `bulletin_items` (`late-core/src/models/bulletin.rs`, migration
312; 313 stamps the accounts that exist as caught up): one row per listed chat message, pointing at it and copying none of
it, so an edit shows and a hard delete takes the item with it. Chat's send
path writes the message and its item in one transaction
(`../chat/svc.rs::send_message_returning`):

- a `Wording::Typed` message in the public `#announcements` room is
  `BulletinKind::Announcement`. Only an admin's send lands there: the send
  path refuses everyone else on the room the message lands in, a bot
  answering a mention included, since what is typed there goes on the web
  and out through the herald;
- a headline is listed when `Headline::bulletin` says so
  (`../chat/headline.rs`): one arm per headline, no catch-all, so a new
  headline cannot be posted before someone decides whether it is news that
  keeps or a call to act now. The pot's draw and last call, a stream going
  live and an event starting are the calls: not listed.

Every read keeps to public rooms and to the kinds this build knows
(`kind = ANY(..)`), so a room made private takes its items off without a
write, and a draining pod of an older release never meets a kind it cannot
parse. The modal's read has no limit: the week is the bound, and closing
the list marks all of it read, so none of it may be cut.

## What is new, and when it pops

- **The mark.** `users.settings.bulletin_seen` (RFC 3339) is the moment up
  to which the account has read. `User::advance_bulletin_seen` only moves it
  forward (`GREATEST`), so it needs no claim and two writers cannot lose
  each other's.
- **The floor.** An item is new to an account when it was posted after
  `floor = max(mark, account created, now - 7 days)`. A new account is not
  handed the week before it existed, and nobody is handed more than a week.
- **The mark moves when the modal is closed, not when it is shown.** A pop
  on an idle session can be lost before anyone sees it: a drain handoff
  moves the session and carries no overlay, and a dropped line takes it
  too. Nothing was spent, so the next session pops again. The cost is that
  two awake sessions of one account can both show it until one is closed.
- **The close.** The session moves its own mirror at once (the `now` row
  clears on that frame, and a failed write cannot pop the same modal
  again), then the service stores the newest entry's `created` and sends
  `Seen` to this replica's sessions, where a popped copy showing nothing
  newer closes on its own. A session on another replica learns at its next
  ask. An empty modal marks nothing.
- **Quiet.** A pop lands only when `Quiet::holds`: the splash down and the
  tour settled, no overlay open and the paper not on its way
  (`PaperState::is_opening`), nothing being typed or sitting unsent, no
  video, voice room or haunt breakthrough, the session not away, no key
  for `SETTLE` (10 s), and the screen the Clubhouse or Home. Every screen
  is decided by name in `screen_takes_a_pop`: a running door takes its
  keys before any modal, and a game or a drawing is not to be covered. A
  session parked anywhere else pops when it is back on one of the two.
- **The ask.** The session decides on a mirror (its own copy of the mark,
  and the replica's stamps), then the service reads the rows and decides
  again: `Ready`, or `NothingDue` when the account read it elsewhere or
  the item is gone. Anything but `Ready` holds the next ask for `RETRY`
  (60 s). A `Ready` that lands on a screen no longer quiet is dropped and
  asked again; one that lands after a sibling's `Seen` is judged again
  against the session's own mark and opens nothing.
- **Whose answer.** Every answer on a replica rides one broadcast
  channel, so each ask has an id (`Ask`) and a session opens only on the
  answer to its own; any answer about its account still moves its mirror
  of the mark.
- **A lost answer.** At the pop time every quiet session asks inside one
  tick, so the channel is sized above a pod's session ceiling
  (`EVENT_CHANNEL_CAP`, 512). A session that lags anyway reads what is
  left first, its own answer included if it survived; only if it is still
  waiting after that does a pop stop waiting and ask again after `RETRY`,
  and an ask by hand get sent again, so a spinner never stays.
- **A screen too small.** Under 28 columns or 7 rows inside the popup the
  draw shows the frame alone; closing that marks nothing read.

## Replicas

The items and the mark are rows. Each replica keeps the `created` of the
week's items in one `watch`, re-read on `bulletin_changed` (a statement
trigger on insert and delete, `Channel::BulletinChanged`,
`Refresh::Bulletin`) and on every listener resync; sessions read it on
their tick and never touch the database to know a pop is due. A stamp older
than the week stays in the cache until the next item, which is harmless:
every reader floors at the week.

## Deploy skew

`chat_messages.pinned_until` and its index are still in the table, unread
and unwritten: a draining pod of the release before selects the column by
name and reads pins on every room load. Both go in a later migration
(`SCALE.md`, Small Debts). A headline or an announcement written by such a
pod during its drain gets no item.

## Telemetry

`late_ssh_bulletin_opens_total{result}`, counted per read: `pop`,
`command`, `row` (a read that had a bulletin to show, by what asked; a pop
whose screen filled meanwhile is asked again and counts again),
`already_seen`, `nothing` and `turned_off` (a pop's read that had none, or
whose account wants none), `failed`. Spans `bulletin.open` and `bulletin.seen`; a failed read is
`bulletin_open_failed`, a failed mark write `bulletin_seen_failed`. The
stamps re-read is `late_ssh_pg_refresh_seconds{domain="bulletin"}`.

## Tests

`state_test.rs`: the floor, the boundary, `pop_due` and `unread` as tables
(the house's six o'clock post making that evening's pop),
`Quiet` over every screen and every busy hand, the whole modal as one
assertion, the command. `svc_test.rs`, through a full `App` on a real
database: the pop waiting for a quiet screen; closing it marking it read
for every session (a lost session spending nothing, a sibling's copy
closing, a later session told and staying quiet); `/bulletin` and the `now`
row, an empty week, and the row clearing on the read; the tweak turning
the pop off and leaving the row, known from the first tick, and read again
at the row; an answer that survived a lag opening, one lost asked for
again (a spinner at once, a pop after the pause); a pop answered after a
sibling read it staying shut. `../paper/svc_test.rs`: a spent login pop is over, which the pop
here waits on.
`late-core/src/models/bulletin_test.rs`: the rows. `../chat/svc_test.rs`:
which sends write an item.
