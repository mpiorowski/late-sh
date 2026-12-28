# Pet Rug Bouts Context

## Metadata
- Scope: `late-ssh/src/app/pet/spar`, its rows in
  `late-core/src/models/pet_spar.rs`
- Purpose: rug bouts: two pets push each other off the house's one rug,
  on a card in `#lounge` the room picks sides on.
- Parent context: `../CONTEXT.md` (the pet, its growth and its bond, the
  `/spar` orders, what a spar is for the pet that started it).
- What is designed and not built: `devdocs/PET-GROWTH.md`.

---

## 1. The rules, in one place

- **Rug bouts**: pet sumo, played on one `LoungeCard` in
  `#lounge` wherever the `/spar` was typed. Two pets stand on a rug and
  push; one number says how it is going, where they meet (`rug`, 0 the
  center, `RUG_EDGE` (3) either way off the rug). The whole rule set, in
  `state.rs`:
  - Each beat both pick a stance at once. Shove beats sidestep, sidestep
    beats brace, brace beats shove; the winner pushes one step, two when
    it also took the beat before. The second step of a roll stops at the
    edge: a pet goes off from its edge, by a beat of its own, so no bout
    from the center is over in two beats.
  - A pet's **style** is the first treat it ate today (`style_of`,
    `Fighter::style`, read by `PetCompanion::last_fed`): the stance it
    favors. It is earned, never typed, and it holds until the UTC day
    ends: a second treat eaten that day, one that waited from the day
    before, changes neither the title nor the style. The
    three treats most often earned each have a stance of their own
    (`the brave`, a door, shoves; `the bookish`, a puzzle board, braces;
    `the quick`, a score run, sidesteps), so any style is one of them
    away; `the lucky` (a table) shoves too and `the cunning` (a match)
    sidesteps. A pet with a style picks its stance `FAVOURED_PERCENT`
    (55) times in a hundred; one not fed today has no style and picks
    evenly. A card shows both, so a style can be read and countered: a
    style reads the stance its own beats (`Stance::beats`), about 63
    bouts in 100 against 32. No style reads a pet with none.
  - On the first beat both pick the same stance, the pet with more pep
    takes it (`Fighter::pep`): a treat today is one up, restlessness
    (`RESTLESS_DAYS` days together with no play, `../CONTEXT.md`) one
    down. So a pet fed today takes it from one that was not, and a
    settled pet from a restless one: about 61 bouts in 100 against 33
    each, as much as reading a style is worth. A fed restless pet meets
    an unfed settled one as an equal. Restlessness is read when the bout
    is posted (`Fighter::restless`), the starter's today counted as a day
    together whichever of the spar and the day's count reaches the row
    first, and before the play its starter's spar is: a restless pet fights the spar that settles it restless. The
    card names it (`bookish (brace), restless`), and the care box's
    boost rows say it.
  - Once a bout a pet about to go over its edge may hold on: one chance
    in a hundred per bond day, up to 25.
  - A beat both pets pick the same stance on (and the pet with more pep
    did not take) goes to a pet its corner cheers through it: `CHEER_PERCENT`
    (4) chances in a hundred per backer, up to `CHEER_PERCENT_CAP` (20,
    five backers), each corner on its own. A backer is about two more
    bouts won in a hundred and a full corner seven to eleven, least for
    a pet whose style already reads the other's; a bout nobody backs is
    the one its seed gives with no crowd.
  - Off the rug loses. Both still on it after `MAX_BEATS` (12): whoever
    holds more rug has it, and dead center is a draw.
  - No stage makes a pet stronger.
- **The rug.** The house has one (`pet_rug`, a single row): its holder
  and the challenges they have seen off. The first spar won takes it
  (`SparStake::Claim`). Any bout the holder is in is for it (`Title`),
  whoever started it: `/spar` alone, `/spar @holder`, or the holder's own
  `/spar @user`. The holder stands in the defender's corner either way,
  so a bout's corners say who goes for the rug and `started_by` says who
  started it. The holder's pet defends from one step up whether or not
  its owner is there, a win or a draw is a defense, a loss hands the rug
  over with the count back at zero. A spar the holder is not in is a
  `Friendly` and moves nothing. A
  holder whose pet is put away or reset to an egg holds nothing: the
  next spar is a `Claim`. The holder wears a crown by its name on every
  spar card it is in, on its owner's profile and in its care box
  (`svc::rug_defenses`, read with the session's spar sheet: when it
  starts, when a bout its owner is in settles, and when a `Claim`
  settles, since that may take a rug the viewer's put-away pet held).
- **How often.** One bout plays at a time (`BOUT_SECS`, the longest one
  can run). A pet rests `REST_SECS` (three hours) after a spar its owner
  started (`pet_spars.started_by`, the challenger where it is not
  named); being challenged costs no rest.
- **A card is a clock.** Posted, it weighs in for `WEIGH_IN_SECS` (25),
  then shows a beat every `BEAT_SECS` (3), the last as long as the rest,
  then the result (`Bout::scene`). A bout is posted as a `Bill` (both
  pets as they stand, and a seed) and rolled once, at its **bell**, when
  the weigh-in ends: `simulate` from that seed with the corners as they
  stand, stored as the `SparReplay` every replica plays from wall clock
  with no write per beat. A card whose weigh-in has run out and whose
  roll is not in yet says `the bell!` and shows no beat.
- **Picking a side.** During the weigh-in anybody but the two owners
  backs one pet: with the card selected in chat (`j`/`k`), `1` backs the
  pet on the left and `2` the one on the right. One pick a person and
  spar, final (`pet_spar_corners`, a `SparCorner` in code). A pick
  counts: every backer makes their pet likelier to take a tied beat
  (the rule above, a `Crowd` in code). While the room picks, the card
  says what each corner has come to by its key, then the stake (`j/k,
  then 1 Mochi (+8%) · 2 Stout · bet 1,000 to win 2,000`, `(+20%, full)`
  at five) and, with nobody standing anywhere, what a backer is worth,
  the names last since they are what a narrow card cuts; from
  the first beat it names who backs whom with what each corner was worth
  at the bell, and once settled who won chips and the beats each corner
  cheered its pet through (`cheers won Mochi 2 beats and Stout 1 beat`,
  from `SparBeat::cheered`). A pick that lands answers with its stake and
  what the corner is worth with the picker in it (`side_banner`).
- **A pick is a stake.** It costs `STAKE_CHIPS` (1,000), taken with the
  pick in one transaction or not at all (`SparService::pick_corner`,
  `ChipMove::PetSparStake`, which may drain a balance to zero): a viewer
  short of it is told so and stands nowhere. Once the card has shown
  how the bout ended, a pick of the winner is paid `PAYOUT_TIMES` (2)
  its stake, a draw returns every stake and a lost stake is gone
  (`state::pays`, `ChipMove::PetSparPayout`); whoever a lost stake left
  under the chip floor is topped back up in the same payout, as after a
  lost round at a house table. The house pays at fixed odds whatever the styles say, so
  backing the stronger style mints chips: about 320 a stake at 63 bouts
  won in 100 against 32, more with a full corner. No cap, by decision.
  Neither move counts for Top Chips.
- **A shot at the rug is a stake too.** A bout its challenger starts
  against the holder (a bare `/spar`, or `/spar @holder`) costs the
  challenger `STAKE_CHIPS` on their own pet, taken in the transaction
  that posts the bout or not at all (`pet_spars.challenger_stake`; the
  bout's id is made first, so the ledger row names it): a starter short
  of it is refused (`SparRefusal::Broke`) and nothing is posted. Paid
  with the picks (`state::title_pays`): a challenger who takes the rug
  gets `PAYOUT_TIMES` the stake; a holder who keeps it, by a win or a
  draw, gets `DEFENSE_CHIPS` (250) and the stake is gone, the
  challenger topped back up to the chip floor. The cut is well under
  the stake so that losing to a friend on purpose costs more than it
  moves. From a step behind a challenger of the holder's own style
  takes the rug about 36 bouts in 100 and one the holder's style reads
  about 22, so the shot loses chips; one whose style reads the holder's,
  or who is fed against a holder who is not, takes it about 52, which
  about pays for itself. A
  free rug (`Claim`), a friendly and a bout the holder starts cost
  nobody anything. The card says the stake on its text row while the
  room picks and what it came to once settled
  (`ui::challenger_stake_note`), and the start's banner says it to the
  challenger.
- **The card is the fight**, and the only place one is drawn. Seven rows
  in chat, each from the card's left edge like the chat around it: what
  it is for (behind `🥊`, an emoji two cells wide in every font, where a
  sword drawn wide ran into the words after it), both pets full size
  where they meet, the rug with a name at each end and a crown after the
  holder's (a pet pushed off stands over its own name), the beat on
  screen, the card's keys and who backs whom. The rug is drawn
  `[  ·  ·  ◆  ·  ·  ]`: a spot for each of the five places the pets can
  meet on it, and over one of them (or a step past the last) a marker of
  where they meet now, pointing the way the last push went. A step is up
  to five columns, fewer on a narrow chat. Enter on a settled card, or a
  click, plays it again where it hangs, for that session only: the
  session draws that card with its clock started over
  (`SparCardState::replay`).
- **A settled card folds once it is old news.** Thirty minutes after it
  was posted (`chat::news::state::card_form`, the clock a News card and
  a chat YouTube link fold on) a card that has shown its ending is two
  rows: the first as it was, then the row of each pet's drawing that
  holds its eyes (`pet::ui::portrait_eyes`), as the bout left them, and
  how it ended. The keys row goes, and Enter still plays it again: a
  replay runs on a clock of its own, so the card is whole until it ends
  and folds again. A card whose bell never rang has no ending and stays
  whole. Chat's rows cache is keyed on the minute, so nothing announces
  the fold.
- **What a spar gives.** It counts as play for its starter's pet: it
  settles restlessness and bonds once a day. It costs its owners no
  chips, but for a challenger's shot at the holder's rug.

---

## 2. File map

```text
state.rs   a rug bout, pure: stances, styles, the push, the hold at the
           edge, the crowd, how it ends, a bout posted (`Bill`) and
           rolled (`SparReplay`), what a card shows on its clock
svc.rs     the one writer of spars: who may challenge whom and for what,
           the card's message, a challenger's stake, the bell that
           rolls the bout and moves the rug, corner picks, the payout,
           the owner's sheet; the cards every session mirrors
card.rs    the session's mirror of the cards, the pick of a side, the
           cards it is playing again, the banners a `/spar` answers
           with
input.rs   the keys of a selected card
ui.rs      the card's seven rows, and the two it folds to
```

Spars: `pet_spars` (one per bout: both owners by corner, `started_by`
(null on a bout from before the column: its challenger), the `stake`, the rug's
holder and their defenses going in, `message_id` (the chat line its card
hangs on, until that line is deleted); `rolled` says whether its bell
has rung: until then `replay` is the bill, `winner_id` is null and
`settles_at` (when the card shows the result) is the latest that can
be, and the roll stores the bout, the winner and the moment),
`pet_spar_corners` (the primary key `(spar_id, user_id)` is the one
pick, `stake` what it cost; `pet_spars.paid` says a bout's stakes are
settled),
`pet_rug` (the one row). Every data operation is in
`late-core/src/models/pet_spar.rs`.

---

## 3. Invariants and limits

- A bout is started under `PetSpar::lock_starts`, taken first in the
  transaction that writes it: the latest bout, the rug and the
  starter's rest are read under it, so two bouts never start on one
  reading, on any replica. The card's chat line is posted while the
  lock is held and taken back (`ChatService::delete_house_card`) when
  the bout fails to store.
- A bout outlives its card. The card is a chat line its starter may
  delete; the row then only loses `message_id`, so the record, the rest
  and the one-bout gate still count it.
- Stakes are paid once, after the card has played, by whoever gets
  there first: the worker's second chore, due at `settles_at` for the
  bout that has waited longest rolled with a stake not settled
  (`PetSpar::oldest_unpaid`, a read of its own, so no number of newer
  cards hides a payout). `SparService::pay` takes the bout's row
  (`PetSpar::lock_unpaid`, which finds nothing before `settles_at`),
  credits each stake, tops a loser back up to the chip floor and marks
  the bout paid in one transaction, so a balance never says a result its
  card has not shown, a second replica pays nothing, and a payout that
  fails is tried again whole. A pick with no stake (one made through a replica
  of the build before stakes) pays nothing.
- A stored bout carries a `style` on each fighter that nothing here
  reads (`svc::stored_bout`): a replica of the build before a style came
  from the treat cannot decode a bout without it, so each is written
  that build's name for its stance (`Scrappy`, `Stubborn`, `Sly`).
  `pet_companions.spar_style`, an owner's pick from that time, is read
  and written by nothing.
- Two flags say a bout is settled: `paid` for the picks and
  `challenger_paid` for the challenger's own stake. A replica of the
  build before the challenger's stake sets `paid` alone, so a bout it
  paid still waits (`challenger_stake > 0 AND NOT challenger_paid`), and
  `pay` then settles the challenger's stake without paying the picks
  again. A shot at the rug started through such a replica costs nothing
  and pays nothing.
- A bout is rolled once, at its bell, by whoever gets there first. Every
  replica rings every bell it knows of (`start_notify_worker`, from the
  bouts its last read found not rolled), so a replica gone mid weigh-in
  leaves no bout waiting; the roll takes the bout's row
  (`PetSpar::lock_unrolled`) and the rest find it rolled. A start that
  finds the latest bout past its time and still not rolled rolls it
  first, under the start lock, so the rug it reads is the one that bout
  left.
- The roll reads the corners that stand. A pick holds the bout's row
  while it lands (`FOR SHARE` in `PetSpar::pick_corner`) and is refused
  once the bout is rolled, whatever the clock says: no pick lands behind
  the roll's reading, and none is shown that did not count.
- A spar's result is stored at its bell and shown when its beat comes.
  Nothing drawn before then may say it: the message's own
  text (what a client with no card shows) names who meets whom and never
  the winner, a card is played again only once settled, and the session
  reads its record again when a bout settles, not when it starts. The
  rug's row is written at the bell too, so it keeps how it stood before
  (`held_before`, `defenses_before`) until `moved_at`, when the card
  shows the result: every reader goes through `PetRug::standing_at`, and
  none reads `holder_id` bare. The `winner_id` column is ahead of the
  card for as long as a bout runs, so nothing but the record and the
  payout read it, each only from its `settles_at`
  (`PetSpar::record_for_user` takes the moment it is read at,
  `PetSpar::lock_unpaid` too), and only once it is rolled: a bout waiting
  for its bell is no draw.
- A corner pick is refused by the insert itself once the weigh-in is over
  or the bout is rolled (`PetSpar::pick_corner`), never by a check
  before it.
- A new stance, style, stake or way to end a bout adds a variant and
  breaks every match on it: none has a catch-all.

---

## 4. Telemetry

`late-ssh/src/metrics.rs`, labels from closed enums:
`late_ssh_pet_spars_total{outcome}` (every `/spar`: the stake of one that
started, `friendly`, `claim` or `title`, else `refused` or `failed`),
`late_ssh_pet_spar_corners_total{outcome}` (`picked`, `refused`,
`failed`), `late_ssh_pet_spar_bells_total{outcome}` (every bell a
replica rings: `rolled` by it, `already` rolled by another, `failed`),
`late_ssh_pet_spar_payouts_total{outcome}` (every payout a replica
tries: `paid` by it, `already`, `failed`). Failures are logged once, in
`start_spar_task`, `ring_counted`, `pay_counted`, `pick_corner_task`
and `sheet_task`. Spans: `pet.spar.start_task`,
`pet.spar.ring`, `pet.spar.pay`, `pet.spar.pick_corner_task`.

---

## 5. Tests

- `state_test.rs`: one bout whole, beat by beat, from a seed; the
  stance triangle; every bout ending on or off the rug as its finish
  says; a pet going off only from its edge, never in two beats; a style
  even against itself and read by its counter; the day's treat as the
  style, and none for a pet not fed; a stage changing no bout;
  the fed pet's first tie, a restless pet giving it up and a treat and
  restlessness cancelling out; one hold at the edge for a bonded pet; the
  holder's step up; a corner cheering only its own pet through only tied
  beats, and what a full one is worth in bouts won; a card's clock, and
  a bout not rolled staying at its weigh-in.
- `svc_test.rs`: the rug from free to claimed, defended, taken,
  left alone by a friendly, and free again when its holder's pet is put
  away, each moved at the bell and shown only once its card has played;
  one bout at a time, two started at once included; a bell rolling the
  bout once with the corners as they stand, and no pick after it; a
  replica's worker ringing the bell when the weigh-in runs out, and the
  roll reaching a replica that did not ring it; a bout nobody rang
  rolled before the next starts; a pet resting after a spar its owner
  started; a restless pet fighting its own spar restless and settled
  after it; a pick as a stake taken with it, refused to a viewer short
  of it, paid double to the winner's backers once and only after the
  card has played, and the worker paying it; a holder who starts a bout
  standing in the defender's corner
  and losing the rug to the pet that beats it, against a real database.
- `ui_test.rs`: the card whole in its weigh-in, live (never the
  result ahead of its beat) and settled, the crown by the holder and
  moving with the rug; what a backer and each corner is worth, and the
  bell on a card not rolled; a settled card crediting each corner with
  its beats; a narrow card's shorter steps.
- `card_test.rs`: a pick that landed saying what the corner is worth
  with the picker in it, and a full corner.
- `late-core/src/models/pet_spar_test.rs`: the record, and a bout kept
  off it until its card has shown the result; a bout with no result
  until its one roll, which closes the corners; a bout, its record and
  its rest outliving a deleted card; a pet's rest, a corner pick and
  what refuses one, the rug standing as it did until the bout that moved
  it has been shown.
