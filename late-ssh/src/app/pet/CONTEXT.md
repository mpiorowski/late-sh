# Pet Context

## Metadata
- Scope: `late-ssh/src/app/pet`, its rows in `late-core/src/models/pet.rs`
- Purpose: the Pet Companion: a creature that hatches when its owner
  shows up and grows up on the treats they earn by playing, goes by what
  it ate today, and needs nothing.
- Status: live for every account. Nothing about it is sold: the
  `pet_companion` Shop item is retired and the Shop knows no pet.
- Parent context: `../../../../CONTEXT.md`. The per-user state shape it
  follows is worked in `../bonsai/CONTEXT.md`.
- What is designed and not built: `devdocs/PET-GROWTH.md`.

---

## 1. The rules, in one place

Nothing about the pet ever goes down. No hunger, no decay, no streak to
break: an owner who stays away finds it asleep, or as restless as they
left it, and glad they are back.

- **Every account has one.** `PetCompanion::ensure` makes the row at the
  first sign in: an egg, out. The migration that added growth reset the
  pets that existed to eggs too (name and last pat kept).
- **Days together.** One per UTC day on which the owner pressed a key
  with the pet out. The count only rises. It is not calendar age. It
  hatches the egg, is the `day N` in the care box, and after the hatch
  is the restless clock (below).
- **Treats eaten** (`treats_eaten`). One per treat given. A treat is
  earned one a UTC day at most, so nothing is ground; one left waiting
  overnight and the next day's can both be eaten on that day. The count
  only rises.
- **Stages**: `egg`, `baby`, `young`, `adult`, `elder` (`state::need_for`).
  The hatch needs 2 days together (the day it arrives is day 1, so the
  egg is ready the day after). Young, adult and elder need 5, 20 and 60
  treats eaten, counted from the hatch, since an egg eats nothing. An
  owner who never plays keeps a baby: it loses nothing, it only stays.
- **The hatch is the owner's pick.** Days never hatch an egg. A click on
  a ready egg opens the care box, which shows the three babies; `1` cat,
  `2` dog, `3` bird hatches it as that animal. Until then the row's
  species means nothing and an unnamed egg goes by "egg" everywhere.
- **Every later stage is the owner's pick too.** The treats make a pet
  ready and enter no stage. A click on a pet with its treats opens the
  care box, which shows it drawn two ways; `1` or `2` grows it into that one.
  Each stage adds one part: the top at young (the cat's ears pointed or
  straight, the dog's floppy or upright, the bird's crest a tuft or
  horns), the feet at adult (neat or big paws, tucked or out, small feet
  or long legs), the face at elder (plain or whiskered, plain or
  freckled, the bird's wings down or up). The picks stay, so three of
  them make eight elders a species. `( )` and `{ }` mark the adult and the
  elder and are never a pick. Treats given while a pick waits still
  count, so a pet with the treats for two stages picks twice in a row.
  The care box's grow row says what is left (`young after 3 more
  treats`), and so does the banner when a treat is eaten
  (`PetState::fed_line`).
- **A stage and its picks are one value** (`Form`, from the `stage` and
  `looks` columns): a young pet without its top cannot be stored or
  drawn.
- **One treat a day.** The first win of a UTC day in any of the house's
  games earns it, and so do ten active minutes in one door screen. Its
  kind is where it came from: `puzzle` (a daily puzzle), `arcade` (a
  score game), `match` (a daily match), `table` (a card or casino table),
  `door`. No house table raises a win yet, so nothing earns the `table`
  treat today (`devdocs/PET-GROWTH.md`). At most one waits in the pouch, and while one waits no other is
  earned; an egg can earn but not eat. Lateania's mob kills are not wins:
  its minutes earn a door treat.
- **The treat shows today.** The last treat eaten (`Fed`), if eaten this
  UTC day, is a title after the name (the bookish, the quick, the
  cunning, the lucky, the brave) and a glyph carried beside the feet
  (`# * & $ !`), and it picks the line a call brings back. Both are gone
  at the day's end. A baby shows the title only (its tail has that cell);
  an egg shows neither. It is looks everywhere but on the rug, where a
  pet fed today wins the first tied beat (Rug bouts).
- **The bond.** The first treat given, toy play (five fetches) or spar
  started of a UTC day is a bond day. Shown in the care box, and it is a
  pet's chance to hold on at the edge of a rug (below).
- **Restless.** A hatched pet `RESTLESS_DAYS` (3) days together past its
  last play reads `restless` (`Growth::unplayed_days`): it paces with
  `o.O` eyes, never sleeps, and its owner's profile shows it to everyone
  with the reason (`no play in 3 days`). A play settles it: the
  `FETCHES_A_PLAY`th (5) toy fetched in a UTC day in one session
  (`PetCommand::Play`), or a spar its owner starts. The clock is `played_day`, the count of days together its last
  play was on, which the hatch starts and the reset zeroes. A play that
  reaches the row before the day's first key is counted takes the count
  that day will have (`Growth::play`), so the order of the two commands
  never costs a day. Days together, not calendar days: staying away never
  makes it restless, and an owner who does comes back to a pet that
  missed them. It is a mood; nothing goes down. The service says when a
  play settled it (`Did::Played { settled }`), and the session's banner
  follows that.
- **Visits.** Anyone can pet someone else's pet from chat (`/pet @user` or
  `Shift+P` on a selected message) or from its owner's profile, and send their
  own hatched pet to call (`/visit @user` or `v` on profile) to several
  different friends per UTC day. Repeat pats/calls on the same host on the
  same day return friendly answers without duplicating visit rows. House pets
  live with `@bartender` (`Stout`), `@bot` (`Byte`) and `@graybeard` (`Ink`).
- **Rug bouts** (`spar/`): pet sumo, played on one `LoungeCard` in
  `#lounge` wherever the `/spar` was typed. Two pets stand on a rug and
  push; one number says how it is going, where they meet (`rug`, 0 the
  center, `RUG_EDGE` (3) either way off the rug). The whole rule set, in
  `spar/state.rs`:
  - Each beat both pick a stance at once. Shove beats sidestep, sidestep
    beats brace, brace beats shove; the winner pushes one step, two when
    it also took the beat before. The second step of a roll stops at the
    edge: a pet goes off from its edge, by a beat of its own, so no bout
    from the center is over in two beats.
  - A pet picks the stance its **style** favors half the time: `scrappy`
    shoves, `stubborn` braces, `sly` sidesteps. The style is its owner's
    one decision (`/spar style <style>`, `pet_companions.spar_style`); a
    pet whose owner never picked fights by its animal's nature (a cat
    scrappy, a dog stubborn, a bird sly). A card shows both styles, so a
    style can be read and countered: stubborn reads scrappy, sly reads
    stubborn, scrappy reads sly, about 57 bouts in 100 against 38.
  - On the first beat both pick the same stance, a pet fed today takes it
    from one that was not. That is all a treat does here, whatever its
    kind.
  - Once a bout a pet about to go over its edge may hold on: one chance
    in a hundred per bond day, up to 25.
  - Off the rug loses. Both still on it after `MAX_BEATS` (12): whoever
    holds more rug has it, and dead center is a draw.
  - No stage makes a pet stronger.
- **The rug.** The house has one (`pet_rug`, a single row): its holder
  and the challenges they have seen off. The first spar won takes it
  (`SparStake::Claim`). `/spar` alone, or `/spar @holder`, challenges the
  holder for it (`Title`): the holder's pet defends from one step up
  whether or not its owner is there, a win or a draw is a defense, a loss
  hands the rug over with the count back at zero. Any other spar is a
  `Friendly` and moves nothing, the holder's own challenges included. A
  holder whose pet is put away or reset to an egg holds nothing: the
  next spar is a `Claim`. The holder wears a crown by its name on every
  spar card it is in and on its owner's profile.
- **How often.** One bout plays at a time (`BOUT_SECS`, the longest one
  can run). A pet rests `REST_SECS` (three hours) after a spar its owner
  started; being challenged costs no rest.
- **A card is a clock.** Posted, it weighs in for `WEIGH_IN_SECS` (20),
  then shows a beat every `BEAT_SECS` (3), the last as long as the rest,
  then the result (`SparReplay::phase`). The bout is rolled once, when it
  is posted, and every replica plays the stored replay from wall clock
  with no write per beat.
- **Picking a side.** During the weigh-in anybody but the two owners
  backs one pet: with the card selected in chat (`j`/`k`), `1` backs the
  pet on the left and `2` the one on the right. One pick a person and
  spar, final (`pet_spar_corners`, a `SparCorner` in code); the card
  names who backs whom, and once settled who picked the winner. Nothing
  is staked and nothing is paid.
- **The card is the fight**, and the only place one is drawn. Seven rows
  in chat: what
  it is for, both pets full size where they meet, the rug with a name at
  each end (a pet pushed off stands over its own name), the beat on
  screen, who backs whom and the card's keys. The rug is drawn
  `[  ·  ·  ◆  ·  ·  ]`: a spot for each of the five places the pets can
  meet on it, and over one of them (or a step past the last) a marker of
  where they meet now, pointing the way the last push went. A step is up
  to five columns, fewer on a narrow chat. Enter on a settled card, or a
  click, plays it again where it hangs, for that session only: the
  session draws that card with its clock started over
  (`SparCardState::replay`).
- **What a spar gives.** It counts as play for the challenger's pet: it
  settles restlessness and bonds once a day. No chips.
- **Free-roaming across the app** (`roam.rs`): stock Home drops the dedicated
  `TileKind::Pet` box (giving `Aquarium` the full top band in `#lounge`), and
  a compact 1-row mini pet strolls smoothly along the bare `─────` dashes of
  the `── Compose ──` rule in chat (zero messages or events text eaten). A
  pet that came calling walks the rule a step behind it for as long as it
  stays (the latest, when several are staying), and one badge at the rule's
  right end says what is waiting: `egg! [p]`, else `treat! [p]`, else
  `N came by [p]`, the pats and calls not looked at yet
  (`PetState::visitors`), which stays until the care box opens and marks
  them seen. Meanwhile
  the full 3-row evolved pet appears in spars, the `p` care box, profiles,
  Arcade, and the top-right spare corner of the Arcade menu, `Games`,
  `Profiles`, `Leaderboard` and `Calendars`, never over a drawn cell. `TileKind::Pet` stays available in `Ctrl+E`.
- **Bigger interactive Care Modal** (`modal_ui.rs`): 88 cols wide with a
  10-row pen supporting up to 3 visiting guests (`GUESTS_SHOWN = 3`) that hop
  excitedly when toys are thrown, `g` to pat guests right inside your pen, and
  a `spar` row with the style it fights in, the styles that one is strong
  and weak against, whether today's treat gives it the first tie, and its
  lifetime record.
- **A call is a stay.** The caller's pet is its host's guest for
  `STAY_MINUTES` (60) from the call: drawn in the host's box, care box
  and profile as it looks now, named `owner's Name`. It never leaves its
  own box: its owner's tile says `visiting <host>, N min left`. A guest
  put away or reset to an egg is no guest, and its hosts are told when
  it changes (below). The stay is the `pet_visits` row's `created`;
  nothing is written when it ends.
- **Toys.** A ball and a toy mouse, both free. Five fetches in a UTC day
  are a play.
- **The daily pat.** The first click of a UTC day pays 100 chips
  (`PET_CHIP_BONUS`), as it always did.
- **Slash commands** (`input::Order`, typed in chat): `/pet cat|dog|bird`
  changes a hatched pet's animal and nothing else (its picks carry over
  as that animal's drawings); `/pet away` and
  `/pet out`; `/pet reset` says what a reset takes and `/pet reset yes`
  does it (back to an egg on its first day: days, treats eaten, stage,
  picks, bond go;
  the name, the day's pat and a waiting treat stay). `/petname` shows
  its name, `/petname <name>` sets it and `/petname clear` removes it
  (`Order::Name`), for a pet put away too.
- **Put away** (`/pet away`): the row keeps everything and takes
  nothing. No day is counted, no treat earned, no pat paid, no visitor
  let in. `/pet out` and `/petname` still work, and so do the orders
  that are not about the pet itself: a pat of someone else's pet
  (`/pet @user`) and `/spar style`. Every other order is refused.

---

## 2. File map

```text
state.rs     the rules, pure: days, stages and their picks, the bond,
             restless and the mood laid over it, the reset,
             GameFamily -> TreatKind, today's title, which screens are
             doors, call lines, the hour of a stay
svc.rs       the one writer: lock the row, apply one rule, store, notify;
             the read a profile makes
session.rs   the session's mirror, the mood reading, moments, the toy,
             the walk after the toy or the cursor
input.rs     clicks on the tile, the care box's keys, the `/pet`,
             `/petname`, `/visit` and `/spar` orders
ui.rs        the bodies drawn from picked parts, the tile's rows, the
             profile portrait, the one-row mini pet
modal_ui.rs  the care box, its rows flowed to the box's width
roam.rs      the pet off its tile: on chat's Compose rule with its badge,
             and in the spare top-right corner of other pages
spar/
  state.rs   a rug bout, pure: stances, styles, the push, the hold at the
             edge, how it ends, where a card is on its clock
  svc.rs     the one writer of spars: who may challenge whom and for what,
             the roll, the card's message, the rug, corner picks, the
             owner's style; the cards every session mirrors
  card.rs    the session's mirror of the cards, the pick of a side, the
             cards it is playing again, the banners a `/spar` answers
             with
  input.rs   the keys of a selected card
  ui.rs      the card's seven rows
```

Rows: `pet_companions` (one per user, the growth columns, `looks` (the
picks, in order, checked against `stage`) and `revision`; the
`adopted_at` column is left from the retired unlock and the model does
not read it),
`pet_treats` (the primary key `(user_id, earned_on)` is the day's claim,
a partial unique index keeps one waiting), `pet_visits`
(the primary key `(owner_id, visitor_id, day, kind)` is the claim: one
pat and one call a day per visitor and host). Every data
operation is in `late-core/src/models/pet.rs`.

Spars: `pet_spars` (one per bout: both owners, the winner, the stored
`replay`, the `stake`, the rug's holder and their defenses going in,
`message_id` (the chat line its card hangs on, until that line is
deleted) and `settles_at` (when the card shows the result)),
`pet_spar_corners` (the primary key `(spar_id, user_id)` is the one pick),
`pet_rug` (the one row). Every data operation is in
`late-core/src/models/pet_spar.rs`.

---

## 3. Architecture

The bonsai's shape: a pure rule over a locked row, one writer, a session
mirror that never decides.

- `PetService::act_task(user_id, PetCommand, reply)` is the orchestration
  half: a span, the work half `act`, the metrics, the activity event for
  the paid pat, and a `PetOutcome` on the session's channel. `act` ensures
  and locks the row (`SELECT ... FOR UPDATE`), refuses a pet put away,
  runs one `Growth` rule or one claim, stores, `pg_notify`s `pet_changed`
  in the same transaction, and returns the whole `PetSnapshot` (row,
  pouch, the last treat eaten, unseen visitors, the guests staying and
  where this pet is staying itself).
- **The row decides, never the session.** Every claim (the day, a treat,
  a bond day, the pat's chips, a visit) is a write on the locked row or an
  `INSERT ... ON CONFLICT DO NOTHING` in that transaction, so two
  sessions or two replicas racing settle to one.
- **Ordering.** Every write a mirror shows bumps `pet_companions.revision`
  (`store`, `touch`, `mark_visits_seen`, `set_species`). A reload and an
  answer race each other; `PetState::install` drops a snapshot older than
  the one it holds.
- **Fan-out.** `pet_changed` carries the owner's id through
  `pg_listener` (`Channel::PetChanged`) into a process-local broadcast;
  a session whose user it names reloads. That is how a second session
  and an owner on another replica hear of a visit. A call tells the
  caller's sessions too, so their tiles learn where the pet went. A pet
  that is staying somewhere tells its hosts when what they draw of it
  changes (`PetCompanion::notify_hosts`: its name, the put-away switch,
  its animal, its form, a reset), so the host's reload drops or redraws
  it.
- **A stay ends on the clock.** A mirror holds the guests and its own
  stay with the time each began, and the tick drops them when
  `state::stay_left` says the hour is up (the UTC clock is `PetTick`'s
  day and day age). No write, no notice, no read.
- **The species.** `PetCommand::Hatch(species)` and
  `PetCommand::Species(species)` write it under the same lock
  (`PetCompanion::set_species`, which bumps `revision`); the second is
  refused on an egg (`Refusal::Egg`). `PetCommand::Grow(pick)` stores
  `Growth::grow`, refused without the treats (`Refusal::NotReady`).
  `PetCommand::Give` counts the treat into `Growth::eat` in the same
  transaction that marks it given.
  `PetCommand::Reset` stores `Growth::reset()`.
- `PetService::visit_task(visitor, owner, kind, reply)` is the surface
  other domains call (the profile modal, through `PetState::visit`);
  `visit_by_username_task` is the same visit from chat, the member looked
  up by name first (`PetState::visit_by_username`).
  Both pets are read without a row lock (`PetCompanion::find_out`); the
  `pet_visits` claim is what makes a visit happen once. A pat touches
  the host's row; a call touches the host's and the caller's, in the
  order of their ids, so each mirror orders the snapshot after it by
  `revision`. `PetService::profile_pet` is the one read a profile makes:
  the pet as it is drawn there (`ProfilePet`), with the pets staying
  with it.
- The session asks sparingly: the day once per session and UTC day (again
  after a failure, or after the pet is brought back out: not before the
  switch's write is over, `PetOutcome::Switched`, since a count that
  finds the pet still away is refused for the day), a treat once
  a day and not while one waits, and only one owner command
  is out at a time (`busy`), so a held key queues nothing.
- **The mood is still read, not stored state**: `mood_at` from the
  session's signals (a win, a loss, a message, music, a pat, quiet). The
  row keeps the last one for the profile. `state::unsettled` lays
  `restless` over both, the session's reading and the profile's stored
  mood, from the row's `played_day`, so a profile shows it while the owner
  is away.

Glue outside this folder, each a delegation: `app/tick.rs` hands the tick
its facts (`PetTick`: the last key, whether the pet is out, the UTC day)
and tells the pet of wins (`note_win(now, family)`) and of active seconds
on a screen (`note_active_seconds`); `app/input.rs` routes clicks to
`input::handle_click`/`handle_right_click` and the open care box to
`input::handle_modal_input`; `app/render.rs` draws `modal_ui::draw` from the pet's
`PetView` and hands the Arcade `portrait()` while the pet is out;
`App::sync_presence` hands the same to the Clubhouse's `set_pet` for the
record it publishes; `chat` parses `/pet` with
`input::parse_order_in_room`, `/visit` with `input::parse_visit_order` and
`/spar` with `input::parse_spar_order`, and hands the order to
`input::handle_order`; `zen/ui.rs` draws `roam::draw_chat_roamer` on a
Home with no pet tile and `app/render.rs` draws `roam::draw_page_roamer`
on the pages with a spare corner.

---

## 4. Surfaces

- **The Home tile** (`ui::draw_tile`, a `zen` tile): the box the pet
  roams, a status row above it and a pouch row under it when the tile is
  tall enough (five rows for the first, six for both). The status row
  ends in `p care`, Home's key for the care box: a narrow tile drops the
  segments before it first, and only one without room for the name and
  the key drops the key. The stock Home has no pet tile: the pet strolls
  the chat's Compose rule instead (`roam.rs`), and `Ctrl+E` places the
  tile (`zen/CONTEXT.md`, Home).
- **An egg short of its days says when** (`Growth::days_to_hatch`,
  `state::hatch_wait`, the one wording): `hatches tomorrow` on the pouch
  row, `it hatches tomorrow` in the care box, and the day's paid pat reads
  `The egg is warm (+100 chips): it hatches tomorrow`
  (`PetState::petted_line`, which the glue's `PetPetted` banner asks for).
  A patted egg rocks while the pat keeps it purring, as a ready one does
  until it is hatched.
- **Guests in the box** (`ui::draw_pet_box`, so the tile and the care
  box's pen alike): the newest three stand in a strip on the right,
  fourteen cells each, never more than half the box's width. The pet's
  zone is the rest, so its walk, its toys and its clicks never reach
  them. A box with a row to spare names each guest on its bottom row and
  everyone stands on the row over it; a box of three rows draws the
  bodies only. The status row counts them when there is more than one.
  A guest stands still, idle, and blinks: the tick reports those edges
  (`ui::guest_moved`) while a box is on screen. While a toy is in play the
  guests purr and hop, each on its own beat.
- **Clicks**, in order, on the pet: one with what its next stage asks
  for (a ready egg, or a hatched pet with its treats) opens the care box for the pick; the
  day's pat; give the waiting treat; otherwise purr. On the pouch's
  treat: give it. On a row: the care box. On the floor: throw a
  ball. A right click anywhere on the tile: the care box.
- **The care box** (`show_pet_modal`): a pen with the same box, then
  rows for the treat, growing (a picker while a pick waits: the three
  babies for a ready egg, the pet drawn two ways for one ready to grow),
  where it is staying while it is out calling (`visiting`), play, its
  spar style and record, who came by and who is staying now (`here now`), three
  by name and the rest counted, and for a hatched pet the slash
  commands that change it. A restless pet's play row says why and how
  many fetches are left. A row too long for the box flows on under
  its own value column (`modal_ui::flow`), so nothing is cut at the
  border, and the box is as tall as its rows. Keys: `w` pet it
  (what a click on it does, and the care key every companion's box
  shares: the bonsai's water, the reef's meal), `f` give, `1` `2` `3` hatch a ready egg as a cat,
  a dog or a bird, `1` `2` grow into the first or second drawing, `b`
  ball, `m` toy mouse, `g` pat the newest guest, `?` guide, `q`/Esc close.
  Opening it marks the visitors seen. Also opened by `p` on Home, tile
  or no tile (`input::open_care_from_key`, which `app/input.rs` calls;
  a pet put away gets a banner saying `/pet out` instead).
- **The profile** (`profile_modal`, through `ui::Portrait` and
  `portrait_lines`): the body in its form, the title, `stage · day N`,
  the mood (a restless one with `ProfilePet::restless_why`), and a crown
  with its defenses while it holds the rug. A visitor gets `p`
  (pet it) and `v` (send yours). Today's treat rides `ProfilePet.fed_today`.
  The pets staying with it (`ProfilePet.guests`, as of the load) stand
  beside it (`ui::portrait_with_guests`) over a `with owner's Name` row.
- **The Arcade corner** (`arcade/ui.rs`, `draw_beside_pet`): while a
  game is open and the pet is out and hatched, its portrait sits in the
  top right corner of the game's area when the board leaves that corner
  spare, on the wall tick. No room or an egg: not drawn. Decoration only.
- **The tavern heel** (`clubhouse`): a hatched pet that is out walks at
  its owner's heel in the Clubhouse, one letter (`c` cat, `d` dog, `b`
  bird) on free floor beside them, seen by every session on every
  replica. It rides the owner's presence record
  (`ClubhouseStand.pet_at_heel`, its species), never a local registry.
- Both read `PetState::portrait()`: a `ui::Portrait`, whose fields are
  the pet's own. Another surface draws it (`portrait_lines`) or asks
  `Portrait::animal()`, which is `None` for an egg, so none of them
  pairs an egg with the species its row still holds. The profile's
  `ProfilePet` answers the same two ways (`portrait()`, `animal()`). The
  glue builds the portrait only while `App::pet_out`; each surface
  leaves an egg out.
- **Moments** are session-only and last seconds: eating, the welcome
  back (longer the more days away), the hatch.

---

## 5. Invariants and limits

- A new stage adds a variant to `Form` and an arm to `form_rows` and
  `need_for`; a new animal adds an arm to each part (`top_row`,
  `feet_row`, `elder_face`, `pick_name`, `mouth`): all exhaustive, no
  catch-all. The rows themselves (`form_rows` and its parts), the treat
  titles (`TreatKind::title`) and the stay window (`stays_since`) live
  in `late-core/src/models/pet.rs`, because the web profile draws the
  same pet (`still_rows`): there is one copy of each.
- A spar its owner starts is a play, and the one writer stores it:
  `PetService::act_in` is `act` inside the caller's transaction, so the
  play lands with the bout or not at all.
- A bout is started under `PetSpar::lock_starts`, taken first in the
  transaction that writes it: the latest bout, the rug and the
  challenger's rest are read under it, so two bouts never start on one
  reading, on any replica. The card's chat line is posted while the
  lock is held and taken back (`ChatService::delete_house_card`) when
  the bout fails to store.
- A bout outlives its card. The card is a chat line its challenger may
  delete; the row then only loses `message_id`, so the record, the rest
  and the one-bout gate still count it.
- The bird's beak is the middle cell of its eyes (`face_cells`), so every
  eye string is three cells with the nose in the middle.
- Every body is seven cells plus one column (the tail, and on the floor
  row the carried glyph): eight, the box's `PET_WIDTH`.
- An egg short of its days that nobody just patted and a sleeping pet are
  fully static; `ui::frame_changed`
  compares the same `PetArt` the draw uses, so a frame is only paid when
  the box changes.
- A match win earns the day's treat only in a connected session: a daily
  match that ends while its owner is away earns nothing.
- The name and the put-away switch reach the owner's other sessions at
  their next connect (they are not on `pet_changed`); the species is.
- The put-away switch is written from a task of its own: `/pet away` and
  `/pet out` typed back to back are two writes that can land in either
  order.
- A spar's result is stored when its card is posted and shown when its
  beat comes. Nothing drawn before then may say it: the message's own
  text (what a client with no card shows) names who meets whom and never
  the winner, a card is played again only once settled, and the session
  reads its record again when a bout settles, not when it starts. The
  rug's row is written at the post too, so it keeps how it stood before
  (`held_before`, `defenses_before`) until `moved_at`, when the card
  shows the result: every reader goes through `PetRug::standing_at`, and
  none reads `holder_id` bare. The `winner_id` column is ahead of the
  card for as long as a bout runs, so nothing but the record reads it,
  and the record counts a bout only from its `settles_at`
  (`PetSpar::record_for_user` takes the moment it is read at).
- A corner pick is refused by the insert itself once the weigh-in is over
  (`PetSpar::pick_corner`), never by a check before it.
- A new stance, style, stake or way to end a bout adds a variant and
  breaks every match on it: none has a catch-all.

---

## 6. Telemetry

`late-ssh/src/metrics.rs`, labels from closed enums:
`late_ssh_pet_actions_total{action,result}` (every command; `result` is
`stored`, `refused` or `failed`), `late_ssh_pet_days_total`,
`late_ssh_pet_stage_ups_total{stage}`,
`late_ssh_pet_treats_total{kind,beat}`,
`late_ssh_pet_visits_total{beat}`,
`late_ssh_pet_spars_total{outcome}` (every `/spar`: the stake of one that
started, `friendly`, `claim` or `title`, else `refused` or `failed`),
`late_ssh_pet_spar_corners_total{outcome}` (`picked`, `refused`,
`failed`), `late_ssh_pet_spar_styles_total{style}`. Failures are logged
once, in `act_task`, `visit_task` and `visit_by_username_task`, and for
spars in `start_spar_task`,
`pick_corner_task`, `sheet_task` and `set_style_task`.

---

## 7. Tests

- `state_test.rs`: the rules, whole-state from egg to elder by days, then
  treats, and picks, the reset, today's title, the hour of a stay,
  restless by days together and settled by a play, a play ahead of the
  day's count, the mood laid over.
- `svc_test.rs`: every claim against a real database, two sessions
  racing, a pet put away, the hatch pick, the grow pick, a change of
  species, a reset, visits and calls, a restless pet on its profile, the guest a call leaves and the
  rows it moves, a guest that changes telling its host.
- `session_test.rs`: the mood reading, the walk, the first key of a day,
  the day counted after the pet is brought back out, the click chain,
  the door clock, five fetches settling a restless pet, snapshot ordering, the portrait, a stay from the call
  to the end of its hour.
- `modal_ui_test.rs`: long care rows wrap under their label inside the
  care box, a restless pet's play row, the spar row naming the styles
  the pet's own beats and loses to.
- `ui_test.rs`: both drawings of every part of every species, whole;
  the eight elders a species; the eight columns; what the care box
  offers; guests in the box and beside a portrait; poses and the frame
  gate.
- `input_test.rs`: the care box through a rendered app, `w` as a pat, the hatch pick,
  the grow pick, a guest in the care box and on the tile, the `/pet`
  and `/petname` words and what each order does.
- `roam_test.rs`: the mini pet on the Compose rule clear of the messages
  and events rows, the egg's badge beside it, a guest a step behind, the
  `came by` count.
- `late-core/src/models/pet_test.rs`: the rows and their claims.
- `spar/state_test.rs`: one bout whole, beat by beat, from a seed; the
  stance triangle; every bout ending on or off the rug as its finish
  says; a pet going off only from its edge, never in two beats; a style
  even against itself and read by its counter; a stage changing no bout;
  the fed pet's first tie; one hold at the edge for a bonded pet; the
  holder's step up; a card's clock.
- `spar/svc_test.rs`: the rug from free to claimed, defended, taken,
  left alone by a friendly, and free again when its holder's pet is put
  away, each shown only once its card has played; one bout at a time,
  two started at once included; a pet resting after a spar its owner
  started, against a real database.
- `spar/ui_test.rs`: the card whole in its weigh-in, live (never the
  result ahead of its beat) and settled, the crown by the holder and
  moving with the rug; a narrow card's shorter steps.
- `late-core/src/models/pet_spar_test.rs`: the record, and a bout kept
  off it until its card has shown the result; a bout, its record and its
  rest outliving a deleted card; a pet's rest, a corner pick and what
  refuses one, the rug standing as it did until the bout that moved it
  has been shown.
