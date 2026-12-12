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
  - A beat both pets pick the same stance on (and the fed pet did not
    take) goes to a pet its corner cheers through it: `CHEER_PERCENT`
    (4) chances in a hundred per backer, up to `CHEER_PERCENT_CAP` (20,
    five backers), each corner on its own. A backer is about two more
    bouts won in a hundred and a full corner about ten, whatever the
    styles; a bout nobody backs is the one its seed gives with no crowd.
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
  says what each corner has come to by its key (`1 backs Mochi (+8%)`,
  `(+20%, full)` at five) and, with nobody standing anywhere, what a
  backer is worth; from the first beat it names who backs whom with
  what each corner was worth at the bell, and once settled who picked
  the winner and the beats each corner cheered its pet through (`cheers
  won Mochi 2 beats and Stout 1 beat`, from `SparBeat::cheered`). A pick
  that lands answers with what the corner is worth with the picker in it
  (`side_banner`). Nothing is staked and nothing is paid.
- **The card is the fight**, and the only place one is drawn. Seven rows
  in chat: what
  it is for, both pets full size where they meet, the rug with a name at
  each end (a pet pushed off stands over its own name), the beat on
  screen, the card's keys and who backs whom. The rug is drawn
  `[  ·  ·  ◆  ·  ·  ]`: a spot for each of the five places the pets can
  meet on it, and over one of them (or a step past the last) a marker of
  where they meet now, pointing the way the last push went. A step is up
  to five columns, fewer on a narrow chat. Enter on a settled card, or a
  click, plays it again where it hangs, for that session only: the
  session draws that card with its clock started over
  (`SparCardState::replay`).
- **What a spar gives.** It counts as play for the challenger's pet: it
  settles restlessness and bonds once a day. No chips.

---

## 2. File map

```text
state.rs   a rug bout, pure: stances, styles, the push, the hold at the
           edge, the crowd, how it ends, a bout posted (`Bill`) and
           rolled (`SparReplay`), what a card shows on its clock
svc.rs     the one writer of spars: who may challenge whom and for what,
           the card's message, the bell that rolls the bout and moves
           the rug, corner picks, the owner's style; the cards every
           session mirrors
card.rs    the session's mirror of the cards, the pick of a side, the
           cards it is playing again, the banners a `/spar` answers
           with
input.rs   the keys of a selected card
ui.rs      the card's seven rows
```

Spars: `pet_spars` (one per bout: both owners, the `stake`, the rug's
holder and their defenses going in, `message_id` (the chat line its card
hangs on, until that line is deleted); `rolled` says whether its bell
has rung: until then `replay` is the bill, `winner_id` is null and
`settles_at` (when the card shows the result) is the latest that can
be, and the roll stores the bout, the winner and the moment),
`pet_spar_corners` (the primary key `(spar_id, user_id)` is the one pick),
`pet_rug` (the one row). Every data operation is in
`late-core/src/models/pet_spar.rs`.

---

## 3. Invariants and limits

- A bout is started under `PetSpar::lock_starts`, taken first in the
  transaction that writes it: the latest bout, the rug and the
  challenger's rest are read under it, so two bouts never start on one
  reading, on any replica. The card's chat line is posted while the
  lock is held and taken back (`ChatService::delete_house_card`) when
  the bout fails to store.
- A bout outlives its card. The card is a chat line its challenger may
  delete; the row then only loses `message_id`, so the record, the rest
  and the one-bout gate still count it.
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
  card for as long as a bout runs, so nothing but the record reads it,
  and the record counts a bout only from its `settles_at`
  (`PetSpar::record_for_user` takes the moment it is read at), and only
  once it is rolled: a bout waiting for its bell is no draw.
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
`late_ssh_pet_spar_styles_total{style}`. Failures are logged once, in
`start_spar_task`, `ring_counted`, `pick_corner_task`, `sheet_task` and
`set_style_task`.

---

## 5. Tests

- `state_test.rs`: one bout whole, beat by beat, from a seed; the
  stance triangle; every bout ending on or off the rug as its finish
  says; a pet going off only from its edge, never in two beats; a style
  even against itself and read by its counter; a stage changing no bout;
  the fed pet's first tie; one hold at the edge for a bonded pet; the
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
  started, against a real database.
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
