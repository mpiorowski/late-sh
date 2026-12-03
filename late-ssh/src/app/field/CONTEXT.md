# Field Context

## Metadata
- Domain: the minefield (`field` in the code, `Minefield` on screen), one Minesweeper board the whole house clears together
- Scope: `late-ssh/src/app/field/`, `late-core/src/models/field.rs`, migrations 295 and 299, the Arcade's `LobbyCard::Field`, the backtick cycle's `GameWorkspace::Field`
- Read this before: changing the ration, the board's size, what a mine costs, the marks, who the board waits on, the #lounge lines, or anything that reads `field_*`
- Related: root `CONTEXT.md` (the multi-replica rule), `late-ssh/src/app/arcade/CONTEXT.md` (the page that hosts it), `late-ssh/src/app/workspace/CONTEXT.md` (the backtick stop), `late-ssh/src/app/games/CONTEXT.md` (the `mines` kernel and the `mines_grid` drawing), root `AUDIENCE.md` (why it exists and what would say it worked)

## 1. Summary

One board stands at a time, until it is cleared; then the next one rises in
the same transaction, so there is always exactly one, and opens at 20:00
UTC the day after the clear. Everyone opens cells
on the same board, a few a day each. It is the async, shared shape between
the solo dailies and the live tables, and a way to take part that is not
talking. It lives in the Arcade, the first card of the lobby, and is the
Arcade's Minesweeper to look at and to play, on a board several times the
page: a week's work for the house, paid in chips when it falls.

The rules, all of them:

- **A board opens at the house hour.** The board a clear raises stands at
  once but takes no open and no mark until 20:00 UTC on the next UTC day
  (`FieldRules::next_opening`), whenever that day the last one fell: a
  pause to tell the house, and a start at one known time, evening in
  Europe and midday in the Americas. The first board on a database with
  none opens at once.
- **5 opens per person per UTC day.** A flood counts as one open. The
  ration is per account across every board, comes back at 00:00 UTC and
  does not carry over.
- **A mine ends your day.** The cell becomes a crater with your name on it.
  Nothing else is lost: the board has no lives and cannot be failed.
- **The first open of a board is safe**, as in the Arcade: the mines move
  off it and its neighbours.
- **Marks are free.** A flag (`F`, "a mine is here") or a question (`?`,
  "stuck here, somebody has to guess") on a hidden cell, carrying its
  setter's name. One mark a cell; anyone changes or clears one. A person
  holds at most 10 set today on the standing board. A flagged cell refuses
  an open until the flag is cleared, so a slip never spends an open on it;
  a question holds nothing back. An open takes the marks off every cell it
  uncovers.
- **A cleared board pays its hands.** Everyone with 6 or more opens on the
  board, mines hit included, gets 1,000 chips when the last safe cell is
  opened, a little over a weekly quest's 750. It is the same sum for all of them:
  opening more cells earns a place in the #lounge headline, not more
  chips, so nobody is paid to race the others to the easy cells. A mine
  costs no chips.
- **The board waits on its players.** Somebody who has opened a cell, on
  this board or one before it, has the board among their backtick stops
  each day while opens are left (the board in small on Home's `now` tile), until they
  have gone `lapse_days` (3) without an open. Somebody who never opened one
  is never reminded.
- **Guesses stay in.** A random board forces a coin flip sooner or later;
  that is the story, not a defect.

## 2. Module map

| File | Owns |
|---|---|
| `late-core/src/models/field.rs` | The four tables, the ration and mark caps held in the inserts, the standing-board lock, the reads a board's view is made of, the profile's totals. |
| `board.rs` | Pure: `FieldRules` (every dial, `FieldRules::HOUSE`), `Spec` and `resolve` (what one open uncovers), `BoardView` (a board with no mines in it), `FieldSnapshot` and `Ration`. |
| `svc.rs` | `FieldService`: the open and mark transactions, every refusal, the snapshot, the notify worker, the opening sweep, the metrics, the #lounge lines. |
| `state.rs` | `FieldState`: what one session holds (the snapshot it last read, its cursor, a cleared board it paged back to, the armed click, where the board was last drawn) and `opens_waiting`, what makes the board a backtick stop. Decides nothing about the board. |
| `input.rs` | The board's own keys, arrows and clicks; the Arcade routes them and keeps `q`, Esc, `!` and the backtick. |
| `ui.rs` | The lobby card's status, the board on the Arcade page, the rules card's body, and the card Home's `now` tile draws (`NowCard`). |

The generator, the safe first open, the neighbour count and the flood are
the `mines` kernel in `app/games`, and the grid, the cells and the click
are `mines_grid` there, both shared with the Arcade's Minesweeper: the two
boards are one drawing, so a tweak to either is a tweak to both.

## 3. The dials

`FieldRules::HOUSE` in `board.rs`; the service is built with it in
`main.rs`, and tests build theirs with a board they can reason about.

| Dial | Value | Why |
|---|---|---|
| Board | 60 by 24, 300 mines | A week for 20 people on 5 opens a day, which is 700 opens. Expert Minesweeper's density (one cell in five) on three times its area: 1,140 safe cells. Simulated, a board this size takes about 540 opens at the fewest (its 3BV) and about 640 from a hand that opens any safe cell on the edge of what is open; mines hit and opens nobody spends make up the rest. It is 244 columns by 50 lines, wider than any page, so it scrolls under the cursor both ways. |
| Opens a day | 5 | Enough to matter, too few for one person to clear a board. |
| Marks a day | 10 | Enough to flag a whole deduction, too few to paint the board. |
| Opening hour | 20:00 UTC, the day after a clear | One time the house can be told a day ahead. A clear at 00:05 waits almost two days and one at 23:55 under one; the start is always the same hour, which is the point. |
| Lapse | 3 days | How long the board keeps waiting on somebody who stopped opening. It runs across boards, so the players of one board are told of the next; short, so one curious open is not a week of a card on Home, and long enough to miss a weekend day or two. The day or two a new board stands locked count against it too: at the opening its card comes back for whoever opened a cell on the day of the clear or the two before, and #lounge's headline is what reaches the rest. |
| Reward | 1,000 chips at 6 opens | A little over a weekly quest's 750 for a week's board; more than 5 opens is two days of showing up, so one curious click is not a share. |

A new board is raised with the rules of the process that raises it; a
standing board keeps the size it was raised with (`field_boards.rows`,
`cols`, `mines`). The most rows a board may have is 26 (`MAX_ROWS`): each
wears one letter, as the grid labels them, and a cell is named by its row's
letter and its column from one (`C7`).

## 4. Persistence and the write

```
field_boards   one row a board: number, rows, cols, mines, seed,
               safe_cell (the first cell opened), status, opens_at
               (nothing opens before it), announced_at (#lounge told
               it opened), cleared_at. A partial unique index allows
               one 'standing' row.
field_moves    one row an open: board, user, cell, outcome
               ('opened' | 'crater'), cells uncovered, the UTC day it is
               rationed against. The credit and the log.
field_cells    one row an uncovered cell: (board, cell) primary key, the
               move that uncovered it, the number it shows, crater.
field_marks    one row a mark: (board, cell) primary key, user, kind, day.
```

`field_moves.user_id` is `ON DELETE SET NULL`, one of the exceptions to the
cascade rule in `late-core/CONTEXT.md`: a deleted account's cells stay
open, credited to one nameless hand (`GONE_NAME`), because the board is the
house's and a hole in it would be a lie. Marks cascade.

Every open is one transaction (`FieldService::open_at`):

1. `FieldBoard::lock_standing`: an advisory lock, then the standing row
   `FOR UPDATE`. The advisory lock is what serializes two replicas raising
   the first board, when there is no row to lock. A session that was
   looking at a board cleared since is refused (`BoardMoved`): its cell
   number means another cell now. Before the board's `opens_at` every
   open and mark is refused (`NotOpenYet`).
2. Refuse a cell already uncovered or flagged.
3. Rebuild the mine map from the seed and `safe_cell`, resolve the open
   (`board::resolve`), drop the map.
4. `FieldMove::claim_in_tx`: the insert's `WHERE` refuses when the day's
   opens are spent or the day already holds a crater. The ration is asked
   last and its refusal says nothing about the cell, so somebody out of
   opens learns nothing by trying.
5. Write the cells (the primary key is the second guard against a cell
   uncovered twice), clear their marks, set `safe_cell` on a first open.
6. When that was the last safe cell: `clear_in_tx`, pay every hand with
   `reward_opens` opens on the board (`ChipMove::FieldCleared`, the board's
   id as its `source_ref`), then `raise_in_tx` the next board with its
   `opens_at` at the house hour tomorrow. The payout rides the guarded
   status change, so a board pays exactly once.

Every early return drops the transaction: a refusal writes nothing and
spends nothing. Marks take the same lock (`mark_at`), so the cap is exact.

**The mine map never leaves the service.** It is rebuilt inside the
transaction that needs it. `BoardView` is built from the rows and has no
mine in its type; the only mines a session can draw are craters, and on a
cleared board the cells nobody opened.

## 5. Distribution

Statement-level triggers on `field_boards`, `field_moves` and `field_marks`
send `field_changed` with no payload. The process listener
(`Channel::FieldChanged`) hands it to `start_notify_worker`: a resync
raises the first board on a database with none and re-reads, a notify
re-reads. The read is one repeatable-read transaction into a shared `watch`
of `FieldSnapshot`: the standing `BoardView` and each account's latest day
of use within the lapse. A session holds that day against its own clock,
for the ration (so a snapshot read before midnight is still right after
it) and for whether the board still waits on the account
(`FieldSnapshot::plays`). The replica that ran a write
re-reads at once, so the opener's answer and the board it changed land
together.

The answer to a key (`FieldEvent`: opened, refused, failed) goes out on a
`broadcast` in the process that ran the write, which is the one the actor
is connected to; each session picks out its own in `FieldState::tick`.

A cleared board is read on demand (`load_board_task`), never cached: it
does not change.

## 6. Where it shows

**The Arcade lobby.** `arcade::state::LobbyCard::Field` is the first card,
alone under `Shared Games`, above the dailies. Its row carries what changes
(`ui::card_status`: the board's number, the cells left, the hands, and the
viewer's opens today) and no description, like every Arcade card. Enter
opens the board; `!` is its rules card (`ui::rules_lines`, every number
read from the service's `FieldRules`), the only place its rules are
written.

**The board** (`ui::draw_board`) is drawn inside the Arcade's game frame
(`arcade::ui::draw_game_frame`), through `games::mines_grid`: the same
ruled grid, cells, numbers, flags and cursor as the Arcade's Minesweeper.
What it adds: a `?` cell for a guess, the status row (board, revealed,
mines unaccounted for, hands, craters, the viewer's opens), the tip row
naming the cursor's cell and whose it is (`C7: opened by kira`), and beside
the board when the page has `SIDE_COLS` to spare the hands by cells opened
(a `*` per crater) and the board's latest opens; a board wider than the
page keeps that column while 16 cells fit beside it (`board_cols`). A board taller than the
page scrolls to keep the cursor mid-screen (`scroll`), and one wider than it
pans the same way a whole cell at a time, the row letters staying at the
left edge (`pan`, `draw_grid`); moving the cursor is how the rest of a board
is reached. The renderer writes where the board landed (`Grid`) so a click
finds its cell. A cleared board
paged back to draws under a banner saying how it went; the cells still
hidden on it are the mines nobody hit, and a flag left on one shows green.

**Keys**, on the board: `hjkl` or arrows move, Space or Enter opens, `f`
steps the mark (flag, question, none), `g` jumps to the last cell anybody
opened, `[` and `]` page through the cleared boards (listed among the keys
as `past boards` once one is cleared). A click moves the
cursor and a second click on the same cell opens it, so a slip never spends
an open; a right click steps the mark. The Arcade keeps `q` and Esc (back
to the lobby), `!` (rules) and the backtick.

**The backtick stop and the `now` card.** `GameWorkspace::Field`
(`app/workspace/cycle.rs`) is a stop while `FieldState::opens_waiting` is
`Some`: a board stands, the account opened a cell within the lapse, and
some of today's opens are left. It sits after the daily boards waiting on a
move. Spending the day's opens or hitting a mine takes it off until 00:00
UTC. On the open board the backtick always hops on, opens left or not.

On Home's `now` tile the stop draws as a card in its row's place
(`ui::now_card`, `NowCard::lines`), four rows, each opening the board, the
backtick on the last:

```
████████ minefield
██▓░  *█ board 3
█▒       138 left
         5 moves    `
```

That is Home's stock right column, 21 columns, which it fills exactly; a
wider tile puts a second blank column after the picture.

The picture is the standing board in small (`picture_lines`): 8 columns by
4 rows, so a character of the house's board is a block eight cells wide
and six tall. A block still all hidden is solid, as a hidden cell is on the
board; partly open it thins (`▓▒░`), all open it is gone, and a block
somebody hit a mine in is a `*`. The card is drawn whole or not at all
(`zen::now::plan`): a tile without the three rows to spare, or too narrow
for the words (under 21 columns), keeps the stop's one row
(`* mines 5 moves`).

**A board not open yet** draws whole, every cell hidden, under a banner
with its time (`BOARD 8 OPENS AT 20:00 UTC`, `in 14h`); the lobby card
reads `board 8 · opens in 14h`, and a key on the board is refused with the
day and the hour it opens (`FieldRefusal::NotOpenYet`, carrying the
board's own `opens_at`). It is nobody's backtick stop and no `now` card until it opens
(`FieldState::opens_waiting`).

**#lounge** hears of each board twice: when it opens and when it falls.
Each is the ticker's line and a headline, which is a message from `system`
that stays in history and search, notifies the people it names, and is
pinned to Home's frame title for two hours by its first line
(`activity::filter::lounge_headline`, `../chat/CONTEXT.md` §9f).

The opening is the invitation (`ActivityKind::FieldOpened`, a
`FieldOpenedStory`, `Headline::FieldOpened`), the house's, with no author.
Every replica runs `FieldService::start_opening_task`, which every 30
seconds reads the standing board and, once it is open and was never told,
claims `announced_at` (`FieldBoard::claim_announcement`, guarded on it
being NULL), so one replica posts it, once, and the claim's notify moves
every session onto the open board. The read comes first because the
table's statement trigger notifies even an update that touched no row.
The first sweep runs at start, so a board that opened while no replica was
up is told when one is, and so is the board that stood when this shipped
(migration 299 leaves the standing board's `announced_at` NULL). Every
number in it is read from the service's `FieldRules`.

```
🚩 Minefield board 8 is open.
The whole house clears it together, 5 opens a day each. Everyone with 6 or more opens on it gets 1,000 chips when it is cleared. Press 2 for the Arcade to join.
```

The clear is told once, from the write that cleared it
(`ActivityKind::FieldCleared`, a `FieldClearedStory`,
`Headline::FieldCleared`):

```
🚩 Minefield board 7 is cleared in 6d 4h: 31 hands opened 1,140 cells and hit 12 mines.
Most cells: @kira 212, @mo 140, @eggy 96. @mira opened the last cell.
The 18 hands with 6 or more opens on it get 1,000 chips each. Board 8 opens Friday at 20:00 UTC.
```

How long a board took is counted from its `opens_at`, not from when it
was raised.

Opens and craters stay on the board and its log (`devdocs/FEED-BUDGET.md`).

**The profile modal** shows boards helped clear, cells opened and craters
(`FieldMove::totals_by_user`), and the payout as a `minefield cleared` row
of the chip ledger.

## 7. Telemetry

`metrics.rs`, labels from closed enums:

| Metric | Labels |
|---|---|
| `late_ssh_field_opens_total` | `result` (`opened`, `crater`, `refused`, `failed`), `reason` (a `FieldRefusal`, else `none`) |
| `late_ssh_field_cells_opened_total` | none |
| `late_ssh_field_boards_cleared_total` | none |
| `late_ssh_field_openings_total` | `outcome` (`posted`, `failed`): the opening sweep's claim, counted only when an opening was due |
| `late_ssh_field_rewards_paid_total` | none: hands paid their share of a cleared board |
| `late_ssh_field_marks_total` | `result` (`flag`, `question`, `cleared`, `refused`, `failed`), `reason` |

Failures log through `late_core::error_span!` in the `*_task` that ran
them, under `field.open`, `field.mark` and `field.load_board` spans; a
failed opening claim logs as `field_opening_failed` from
`start_opening_task` and counts as `failed` above, with no span of its
own: the sweep runs every 30 seconds and almost always finds nothing.

`late_ssh_attention_seconds_total` and `late_ssh_place_visits_total` count
the open board under the place `minefield` (`metrics::Place::Minefield`).

## 8. Not built

- A colour per hand on the cells. The board is the Arcade's Minesweeper
  cell for cell; whose a cell is reads under the cursor and in the side
  column.
- A tile of its own on Home. It was one first and made the page too busy;
  the `now` card, for those the board waits on, is all Home carries of it.
- Buying an open with chips. It would let a rich account take more of the
  board.
- A tour stop. A first-day account meets the board only by opening the
  Arcade; untouched until the `Board` route's cohort reads are in.
- Laying the field over a gallery piece, so clearing it uncovers the art.
