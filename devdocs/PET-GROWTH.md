# The pet grows (what is left)

Status: built, except what this file lists. The pet is a creature every
account has from an egg: it grows up, goes by what it ate today, is
played with and is seen by other people, with nothing it needs, nothing
to lose and nothing for sale. What is built, and
how, is `late-ssh/src/app/pet/CONTEXT.md`. Delete this file when the
last item below is gone or dropped.

## The lesson of the first pet

The first pet had care (feed, water, play, treat, a streak): keys to
press with nothing behind them, removed in migration 181. The root
`AUDIENCE.md` reads every care loop the same way: busy at the level of
actions, and "day 40 is day 4". So nothing here is upkeep.

## The rules anything added has to keep

- **The pet only goes up.** Nothing decays, dies or is lost by staying
  away. An owner who was gone finds it asleep, or as restless as they
  left it, and glad.
- **Play, never upkeep.** Everything the owner can do gives something;
  skipping all of it costs nothing but a mood: three days together with
  no play and the pet reads restless, on its owner's profile too, and
  is one down on the first tied beat on the rug, until one play settles
  it.
  Nothing kept is lost by it.
- **Play is clicks and keys on the tile and in the care box.** What an
  owner rarely changes (the name, the animal, away and out, the reset)
  is a slash command, so no key in the care box can undo a pet.
- **Growth is play, capped at a day's worth.** Treats grow a hatched
  pet, earned one a UTC day at most, and only the first treat or play of a UTC
  day counts toward the bond, so there is nothing to grind.
- **Nothing about the pet is sold.** No unlock, no species, no looks, no
  toys: the Shop knows no pet.

## Unbuilt

### Hide and seek

The pet hiding in another Home tile for its owner to find. A `zen` task:
the tile tree has to offer a hiding place and take the click, and the
pet's box is the only place it is drawn today.

### The treat for a match that ended while away

A match win asks for the day's treat when the session hears its own win
(`daily_tick.own_win` in `app/tick.rs`). A daily match that ends while
its owner is disconnected earns nothing. The fix reads the result row at
the next connect instead of the event; it belongs to the lobby's daily
state, which owns that row.

### The table treat has no source

`TreatKind::Table` (the lucky) is earned by a win in `GameFamily::Table`
(Blackjack, Poker, Asterion, Tron, Ssnake), and no house table raises a
win: they tell the registry who sat down (`RoomGameEvent::SeatJoined`)
and nothing else. The wiring is a second `RoomGameEvent` from each
table's settlement, forwarded to the winner's session as a private
activity event. With treats growing the pet, it is the one family whose
play grows nothing but by door minutes. What counts as a win at each
table is undecided (a paid
Blackjack hand, a Poker pot, a round of Tron or Ssnake).

### Backing a corner with chips

A pick of a side is a stake against the house: 1,000 chips, paid back
double when the pet wins and as it was on a draw
(`late-ssh/src/app/pet/spar/CONTEXT.md`, a pick is a stake). The odds are
fixed, so they are a faucet for anyone who backs the stronger style, by
decision. What would make it a sink instead (`AUDIENCE.md`, the deflated
economy): odds read off the pure bout (`spar::state::simulate` run a
thousand times for the two pets as they stand at the weigh-in) less a
house cut, or a cap on a day's winnings.

### The rug outside its card

Who holds the rug is told by a crown on the spar cards its holder is in,
by the holder's profile and by `/spar`. The lounge's header and Home's
`now` tile do not show it, and a holder who was beaten while away is
told nothing on their next key. Each is another domain's surface
(`chat`, `zen`, `comeback`) and reads the rug through
`PetRug::standing_at`, so it is never ahead of a bout still playing.

### What moves a bout

A treat today and play both move a bout, by the same edge (the first
tied beat, about 61 in 100 against 33): a fed pet takes it from a hungry
one, a settled pet from a restless one. A treat is a game won that day:
a daily ask. The open design is to move the whole edge to play, so a
treat does nothing on the rug. Not built.

### Small debts

- The name and the put-away switch reach the owner's other sessions at
  their next connect: they are not on `pet_changed`. The switch is
  written from a task of its own, so `/pet away` and `/pet out` typed
  back to back can land in either order.
- The `pet_companions.adopted_at` column is left from the retired
  unlock: the model no longer reads it. Dropping it is a migration for
  a later release, since a build still running during the deploy selects
  it.

## Decisions taken while building

- **An egg for everyone.** The row is made at the first sign in. The
  `pet_companion` unlock is retired, with no refund for those who bought
  it.
- **Treats grow it, not days.** Ready to hatch at 2 days together (the
  day after it arrives: the first day is day 1), so every account gets a
  creature. Then young, adult and elder at 5, 20 and 60 treats eaten: a
  push into playing anything, at the cost of a pet that stays a baby for
  an owner who only chats. Days together stay the count in the care box and on the profile.
- **Every stage is a pick.** The owner picks cat, dog or bird in the
  care box when the egg is ready, and at young, adult and elder one of
  two drawings of the part that stage adds. The picks stay: eight elders
  a species. The feet come before the face so an adult's wide head never
  sits on a young animal's small feet, and the plain elder face changes
  only its brackets.

  ```text
          young: top row        adult: feet row        elder: face row
  cat     /\_/\  or  |\_/|      > . <  or  d . b       { o.o } or {=o.o=}
  dog     \,_,/  or  /|_|\      \_._/  or  w_._w       { o.o } or {:o.o:}
  bird     \|/   or  ^   ^       " "   or   J L        /{ovo}\ or \{ovo}/
  ```
- **The bird faces front**, its beak between its eyes (`ovo`), like the
  cat and the dog, in place of the first side profile. Its head stays
  small at every stage.
- **A call is a stay.** A pet sent calling shows in its host's box, care
  box and profile for an hour, under its owner's name, and stays in its
  own box too: sending it never empties the sender's tile. Calls are capped
  at one per host per UTC day (so a pet can visit multiple friends a day).
  At most three guests are drawn; the care box names them all.
- **Pets that existed before.** Reset: every pet starts as an egg, picks
  its animal again, and keeps its name and its last pat.
- **One treat a day**, from the first win in any game or ten minutes in
  a door, and one waiting at most: a treat left in the pouch refuses the
  next day's until it is given.
- **The treat is today's title.** Puzzle "the bookish", Arcade "the
  quick", Match "the cunning", Table "the lucky", Door "the brave", with
  its glyph carried, until the UTC day ends. The day goes by the first
  treat eaten in it, and on a rug that treat is the pet's style
  (`late-ssh/src/app/pet/spar/CONTEXT.md`). Nothing is kept from it.
- **No hats, no collars.** Nothing is worn.
- **The reset is two steps**: `/pet reset` says what goes, `/pet reset
  yes` does it. It keeps the name, the day's pat and a waiting treat.
- **Both toys are free.**
- **A waiting treat is not on Home's attention list**: the pouch on the
  tile is the nudge, and the list is for what is owed.
- **The art.** Drawn from parts and pinned whole in `pet/ui_test.rs`:
  the egg, three babies, and both drawings of every part.
- **The daily pat** stays as it was, 100 chips.
- **One key, and only on Home.** `p` opens the care box there, tile or
  no tile. On the tile a right click or a click on its status row opens
  it too.

## What would say it worked

- Owners who give a treat or play in a week, against owners who pat
  today (`pet_companions.last_petted`, `pet_treats.given_on`,
  `late_ssh_pet_actions_total`).
- Days with a win per owner per week, before and after treats
  (`pet_treats.earned_on`), and which families the day's first win comes
  from (`pet_treats.kind`): the test of "a push to play anything".
- Visitor pats and calls per day (`pet_visits`), and the share of
  visitors outside the 20 busiest chat authors.
- Two-day return of the cohorts that started with an egg against the
  cohorts before it. The `Board` tour's cohort reads share those weeks,
  so one cannot be told from the other where both landed together.
- Which animal is picked at the hatch, and how many change it after
  (`late_ssh_pet_actions_total{action="hatch"|"grow"|"species"|"reset"}`).

## Tensions

- **The rug changes hands.** Nothing about the pet goes down, and a rug
  bout keeps to that: no stage or bond is lost in one. The rug is the
  one thing in the pet's world somebody else can take, a title of the
  house's and not a part of the pet. Whether it ever sits on the chat
  name line is undecided, by the line below.
- **The deadchannel runner** is the prestige character with its own
  look. The pet is everyone's creature and stays off the chat name line.
- **Reach.** Every account has one, so the read is who touches it:
  `SELECT count(*) FILTER (WHERE enabled), count(*) FILTER (WHERE
  last_petted >= current_date - 7) FROM pet_companions`.
