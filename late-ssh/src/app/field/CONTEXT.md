# Field Context

## Metadata
- Domain: the shared board (`field` in the code), one board the whole house clears together, a Minesweeper (`Minefield` on screen) and a hidden picture (`Mural`) by turns
- Scope: `late-ssh/src/app/field/`, `late-core/src/models/field.rs`, `late-core/src/models/mural.rs`, `late-core/src/mural.rs`, the `murals` binary and `scripts/murals.sh`, migrations 295, 299 and 309, the Arcade's `LobbyCard::Field`, the backtick cycle's `GameWorkspace::Field`
- Read this before: changing the ration, the board's size, what a mine or a smudge costs, the pictures, the marks, who the board waits on, the #lounge lines, or anything that reads `field_*` or `mural_pictures`
- Related: root `CONTEXT.md` (the multi-replica rule), `late-ssh/src/app/arcade/CONTEXT.md` (the page that hosts it), `late-ssh/src/app/workspace/CONTEXT.md` (the backtick stop), `late-ssh/src/app/games/CONTEXT.md` (the `mines` kernel and the `mines_grid` drawing), root `AUDIENCE.md` (why it exists and what would say it worked)

## 1. Summary

One board stands at a time, until it is cleared; then the next one rises in
the same transaction, so there is always exactly one, and opens at 20:00
UTC the day after the clear. Everyone plays the same board, a few moves a
day each. It is the async, shared shape between the solo dailies and the
live tables, and a way to take part that is not talking. It lives in the
Arcade, the first card of the lobby: a week's work for the house, paid in
chips when it falls.

It is one of two games (`FieldGame`), and they take turns:

- **The Minefield** is the Arcade's Minesweeper to look at and to play, on
  a board several times the page.
- **The Mural** is a picture nobody is told, cut into panels of 15 by 15
  that are each a nonogram of their own (`PANEL_SIDE`). The house fills it
  in cell by cell and learns what it is as it comes up.

A cleared minefield raises a mural on a random picture from the pool that no
board has had (`MuralPicture::draw_unplayed_in_tx`), or another minefield
when the pool has none left. A cleared mural raises a minefield, and so does
a database with no board. Both are rows of the same table under the same
numbers, and everything below holds for both unless it says which.

The rules, all of them:

- **A board opens at the house hour.** The board a clear raises stands at
  once but takes no open and no mark until 20:00 UTC on the next UTC day
  (`FieldRules::next_opening`), whenever that day the last one fell: a
  pause to tell the house, and a start at one known time, evening in
  Europe and midday in the Americas. The first board on a database with
  none opens at once.
- **10 moves per person per UTC day.** An open on a minefield, where a flood
  counts as one, or a fill on a mural, one cell each. The ration is per
  account across every board, comes back at 00:00 UTC and does not carry
  over.
- **A slip ends your day.** A mine becomes a crater with your name on it; a
  cell the picture leaves blank becomes a smudge with your name on it.
  Nothing else is lost: the board has no lives and cannot be failed.
- **A finished line costs nobody a day.** Once a row or a column of a panel
  has as many filled cells as its clue adds up to, its other cells are
  blank for everyone to see: they draw empty, and a fill there is refused
  and spends nothing (`mural::DoneLines`, `FieldRefusal::NothingThere`).
- **A mural needs no guess.** Every panel is solvable line by line on its
  own, checked before its picture goes in the pool (section 9). What the
  picture is stays with the service until the last cell is filled
  (`GameView::Mural::title`).
- **The first open of a minefield is safe**, as in the Arcade: the mines move
  off it and its neighbours.
- **Marks are free.** A flag (`F`, "a mine is here"; on a mural `x`, "this
  is blank") or a question (`?`, "stuck here, somebody has to guess") on a
  hidden cell, carrying its setter's name. One mark a cell; anyone changes
  or clears one. A person holds at most 10 set today on a standing minefield
  and 60 on a mural, where crossing out is how it is worked. A flagged cell
  refuses an open until the flag is cleared, so a slip never spends an open
  on it; a question holds nothing back. An open takes the marks off every
  cell it uncovers, and a fill that finishes a line takes them off its
  blanks, where nobody could see or clear them.
- **A cleared board pays its hands.** Everyone with 6 or more moves on the
  board, slips included, gets 1,000 chips when the last cell falls, a little
  over a weekly quest's 750. It is the same sum for all of them: opening
  more cells earns a place in the #lounge headline, not more chips, so
  nobody is paid to race the others to the easy cells. A slip costs no
  chips.
- **The board waits on its players.** Somebody who has opened a cell, on
  this board or one before it, has the board among their backtick stops each
  day while opens are left (the board in small on Home's `now` tile), until
  they have gone `lapse_days` (3) without an open. Somebody who never opened
  one is never reminded.
- **Guesses stay in the minefield.** A random board forces a coin flip
  sooner or later; that is the story, not a defect.

## 2. Module map

| File | Owns |
|---|---|
| `late-core/src/models/field.rs` | The four tables, the ration and mark caps held in the inserts, the standing-board lock, the reads a board's view is made of, the profile's totals. |
| `late-core/src/mural.rs` | Pure: `Picture`, a drawing cut into panels: its clues, whether lines alone solve it (`stuck_cells`), and the nudges that make them (`make_solvable`). |
| `late-core/src/models/mural.rs` | The pool of pictures (`mural_pictures`): the insert the binary prints, the draw of one no board has had. |
| `board.rs` | Pure: `FieldRules` (every dial, `FieldRules::HOUSE`), `Spec` (the answer: mines or a picture) and `resolve` (what one move uncovers), `BoardView` (a board with no answer in it, what its game adds in `GameView`), `FieldSnapshot` and `Ration`. |
| `mural.rs` | Pure: a cell's panel and place in it (`Place`, `F 3,12`), and which lines of a panel are finished (`DoneLines`). |
| `svc.rs` | `FieldService`: the open and mark transactions, every refusal, the snapshot, the notify worker, the opening sweep, the metrics, the #lounge lines. |
| `state.rs` | `FieldState`: what one session holds (the snapshot it last read, its cursor, a cleared board it paged back to, the armed click, where the board was last drawn) and `opens_waiting`, what makes the board a backtick stop. Decides nothing about the board. |
| `input.rs` | The board's own keys, arrows and clicks; the Arcade routes them and keeps `q`, Esc, `!` and the backtick. |
| `ui.rs` | The lobby card's status, the board's page (the frame, the status row, the banners, the hands) and the minefield on it, the rules card's body, and the card Home's `now` tile draws (`NowCard`). |
| `mural_ui.rs` | The mural on that page: the cursor's panel with its clues, the whole picture in small beside it, where a click on either lands (`MuralGrid`), and the picture on the `now` card. |

The minefield's generator, the safe first open, the neighbour count and the flood are
the `mines` kernel in `app/games`, and the grid, the cells and the click
are `mines_grid` there, both shared with the Arcade's Minesweeper: the two
boards are one drawing, so a tweak to either is a tweak to both.

## 3. The dials

`FieldRules::HOUSE` in `board.rs`; the service is built with it in
`main.rs`, and tests build theirs with a board they can reason about.

| Dial | Value | Why |
|---|---|---|
| Minefield | 96 by 26, 520 mines | A week for 20 people on 10 opens a day. Expert Minesweeper's density (one cell in five) on five times its area: 1,976 safe cells. Simulated, a board this size takes about 930 opens at the fewest (its 3BV) and about 1,100 from a hand that opens any safe cell on the edge of what is open; mines hit and opens nobody spends make up the rest. Because a mine ends the day, the 10th open is rarer than the first: at one open in 12 to 20 hitting a mine, 10 a day comes to 7 or 8 spent. It is 388 columns by 54 lines, wider than any page, so it scrolls under the cursor both ways. |
| Mural | 75 by 60, 900 to 1,600 cells filled | Twenty panels, five across. The size is the picture's, the limits are the `murals` binary's. A fill is a move, so the fills are the fewest moves it takes: the same week as a minefield, longer for a dark picture. |
| Moves a day | 10 (`daily_opens`) | Enough to matter, too few for one person to clear a board. |
| Marks a day | 10 on a minefield (`daily_marks`), 60 on a mural (`mural_marks`) | Enough to flag a whole deduction, too few to paint the board. Sixty is the blanks of a panel or so. |
| Opening hour | 20:00 UTC, the day after a clear | One time the house can be told a day ahead. A clear at 00:05 waits almost two days and one at 23:55 under one; the start is always the same hour, which is the point. |
| Lapse | 3 days | How long the board keeps waiting on somebody who stopped opening. It runs across boards, so the players of one board are told of the next; short, so one curious open is not a week of a card on Home, and long enough to miss a weekend day or two. The day or two a new board stands locked count against it too: at the opening its card comes back for whoever opened a cell on the day of the clear or the two before, and #lounge's headline is what reaches the rest. |
| Reward | 1,000 chips at 6 opens | A little over a weekly quest's 750 for a week's board; 6 opens is most of one day's ration, so one curious click is not a share. |

A new board is raised with the rules of the process that raises it; a
standing board keeps the size it was raised with (`field_boards.rows`,
`cols`, `mines`), while the moves a day are the process's and apply to it at
once. The most rows a minefield may have is 26 (`MAX_ROWS`): each wears one
letter, as the grid labels them, and a cell is named by its row's letter and
its column from one (`C7`). The most columns is 99 (`MAX_COLS`), the two
digits the grid's column numbers have. `FieldRules::HOUSE` past either does
not build.

## 4. Persistence and the write

```
field_boards   one row a board: number, game, rows, cols, what its game
               needs (a minefield's mines, seed and safe_cell, the first
               cell opened; a mural's picture_id), status, opens_at
               (nothing opens before it), announced_at (#lounge told
               it opened), cleared_at. A partial unique index allows
               one 'standing' row.
field_moves    one row an open: board, user, cell, outcome
               ('opened' | 'crater'), cells uncovered, the UTC day it is
               rationed against. The credit and the log.
field_cells    one row an uncovered cell: (board, cell) primary key, the
               move that uncovered it, the number it shows, crater.
field_marks    one row a mark: (board, cell) primary key, user, kind, day.
mural_pictures one row a picture: title (unique), rows, cols, cells (a 0 or
               a 1 each, row by row).
```

`field_boards_is_one_game` holds a board to the columns of its game, and
the model reads them as one closed value (`FieldSetup`). `picture_id` is
unique, so no picture is played twice, and has no `ON DELETE`: a picture a
board was played on cannot be deleted from under it. A smudge is stored as a
crater, and a filled cell shows the number 0, which nothing draws.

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
3. Read the answer (`read_spec`: the mine map rebuilt from the seed and
   `safe_cell`, or the picture), refuse a fill on a mural's finished line,
   resolve the move (`board::resolve`), drop the answer.
4. `FieldMove::claim_in_tx`: the insert's `WHERE` refuses when the day's
   opens are spent or the day already holds a crater. The ration is asked
   last and its refusal says nothing about the cell, so somebody out of
   opens learns nothing by trying.
5. Write the cells (the primary key is the second guard against a cell
   uncovered twice), clear their marks and those on the blanks the move
   settled (`Spec::settled`), set `safe_cell` on a first open.
6. When that was the last safe cell, or the picture's last: `clear_in_tx`, pay every hand with
   `reward_opens` opens on the board (`ChipMove::FieldCleared`, the board's
   id as its `source_ref`), then `raise_next` puts up the other game's
   board with its `opens_at` at the house hour tomorrow. The payout rides the guarded
   status change, so a board pays exactly once.

Every early return drops the transaction: a refusal writes nothing and
spends nothing. Marks take the same lock (`mark_at`), so the cap is exact.

**The answer never leaves the service.** It is read inside the transaction
that needs it. `BoardView` has no mine and no unfilled cell in its type: the
only mines a session can draw are craters, and on a cleared board the cells
nobody opened; of a picture it holds the clues and what is filled, and the
title only once the board is cleared.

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
(`arcade::ui::draw_game_frame`), under its game's name. Both games have the
status row, the tip row, the banners and the hands; the rest of this
paragraph is the minefield, drawn through `games::mines_grid`: the same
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
is reached. The renderer writes where the board landed (`state::Drawn`) so a
click finds its cell. A cleared board
paged back to draws under a banner saying how it went; the cells still
hidden on it are the mines nobody hit, and a flag left on one shows green.

**The mural** (`mural_ui::draw`) is too big to play whole, so it is two
drawings. The panel the cursor is in is a nonogram like the Arcade's: three
columns a cell, guides every fifth line, its clues on the left and on top,
a finished line's clue green and its blanks empty, where an unsettled cell
is a dot. The clues get the room the widest of any panel needs, so nothing
shifts as the cursor crosses into the next one, and on a short page the
rows scroll under column clues that stay. Beside it is the whole picture in
small, as far as it is filled, with the cursor's panel on a lighter ground:
half blocks (75 by 30) where the page has the room, braille (38 by 15)
where it has less, nothing on a narrow one; the hands and the latest fills
go under it. A smudge is red on both. Panels are lettered left to right, top
to bottom, and a cell is its panel and its place there from one (`F 3,12`),
in the tip row and the log.

**Keys**, on the board: `hjkl` or arrows move, capital `HJKL` jump a panel
on a mural (a cell on a minefield), Space or Enter opens or fills, `f` or
`x` steps the mark (flag, question, none), `g` jumps to the last cell anybody
opened, `[` and `]` page through the cleared boards (listed among the keys
as `past boards` once one is cleared). A click moves the
cursor and a second click on the same cell opens it, so a slip never spends
a move; a right click steps the mark. On a mural's small picture either
click only moves the cursor there. The Arcade keeps `q` and Esc (back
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
         10 moves   `
```

That is Home's stock right column, 21 columns, which it fills exactly; a
wider tile puts a second blank column after the picture.

The picture is the standing board in small (`picture_lines`). A mural's is
the same 8 by 4 characters of braille, a dot lit once a third of the cells
under it are filled. A minefield's is 8 columns by
4 rows, so a character of the house's board is a block twelve cells wide
and seven tall. A block still all hidden is solid, as a hidden cell is on the
board; partly open it thins (`▓▒░`), all open it is gone, and a block
somebody hit a mine in is a `*`. The card is drawn whole or not at all
(`zen::now::plan`): a tile without the three rows to spare, or too narrow
for the words (under 21 columns), keeps the stop's one row
(`* mines 10 moves`, `■ mural 10 moves`).

**A board not open yet** draws whole, every cell hidden, under a banner
with its time (`BOARD 8 OPENS AT 20:00 UTC`, `in 14h`); the lobby card
reads `board 8 · opens in 14h`, and a key on the board is refused with the
day and the hour it opens (`FieldRefusal::NotOpenYet`, carrying the
board's own `opens_at`). It is nobody's backtick stop and no `now` card until it opens
(`FieldState::opens_waiting`).

**#lounge** hears of each board twice: when it opens and when it falls.
Each is the ticker's line and a headline, which is a message from `system`
that stays in history and search, notifies the people it names, and is
pinned to #lounge's title for two hours by its first line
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
The whole house clears it together, 10 opens a day each. Everyone with 6 or more opens on it gets 1,000 chips when it is cleared. Press 2 for the Arcade to join.
```

A mural's opens on 🧩, counts fills, and says only that there is a picture.

The clear is told once, from the write that cleared it
(`ActivityKind::FieldCleared`, a `FieldClearedStory`,
`Headline::FieldCleared`):

```
🚩 Minefield board 7 is cleared in 6d 4h: 31 hands opened 1,976 cells and hit 12 mines.
Most cells: @kira 342, @mo 240, @eggy 166. @mira opened the last cell.
The 18 hands with 6 or more opens on it get 1,000 chips each. Board 8, a mural, opens Friday at 20:00 UTC.
```

A mural's first line, the one the title keeps, is where everybody learns
what it was: `🧩 The mural is whole, and it is: a small key.`

How long a board took is counted from its `opens_at`, not from when it
was raised.

Opens and craters stay on the board and its log (`devdocs/FEED-BUDGET.md`).

**The profile modal** shows boards helped clear, cells opened and craters
(`FieldMove::totals_by_user`), and the payout as a `shared board cleared`
row of the chip ledger. Both games count together.

## 7. Telemetry

`metrics.rs`, labels from closed enums:

| Metric | Labels |
|---|---|
| `late_ssh_field_opens_total` | `result` (`opened`, `crater`, `refused`, `failed`), `reason` (a `FieldRefusal`, else `none`) |
| `late_ssh_field_cells_opened_total` | none |
| `late_ssh_field_boards_cleared_total` | `game` (`minefield`, `mural`) |
| `late_ssh_field_boards_raised_total` | `raised` (`mural`, `minefield`, `minefield_no_picture`): what a clear put up. The last is a mural's turn with no picture left; every clear also logs the raise at info, with `game` and `pictures_left` |
| `late_ssh_field_openings_total` | `outcome` (`posted`, `failed`): the opening sweep's claim, counted only when an opening was due |
| `late_ssh_field_rewards_paid_total` | none: hands paid their share of a cleared board |
| `late_ssh_field_marks_total` | `result` (`flag`, `question`, `cleared`, `refused`, `failed`), `reason` |

Failures log through `late_core::error_span!` in the `*_task` that ran
them, under `field.open`, `field.mark` and `field.load_board` spans; a
failed opening claim logs as `field_opening_failed` from
`start_opening_task` and counts as `failed` above, with no span of its
own: the sweep runs every 30 seconds and almost always finds nothing.

`late_ssh_attention_seconds_total` and `late_ssh_place_visits_total` count
the open board under its game's place, `minefield` or `mural`
(`metrics::Place`).

## 8. Not built

- A colour per hand on the cells. The minefield is the Arcade's Minesweeper
  cell for cell, and the mural is a picture; whose a cell is reads under the cursor and in the side
  column.
- A tile of its own on Home. It was one first and made the page too busy;
  the `now` card, for those the board waits on, is all Home carries of it.
- Buying an open with chips. It would let a rich account take more of the
  board.
- A tour stop. A first-day account meets the board only by opening the
  Arcade; untouched until the `Board` route's cohort reads are in.
- Pictures made from photos or gallery pieces. At 75 by 60 in one colour
  only a drawing made for the size reads: a detailed image turns to mush.

## 9. The pictures

A picture is made once, ahead of its turn, and lives in `mural_pictures`
and nowhere in the repo, which is public: the house is guessing at it. One
is used up per mural, about one every two or three weeks.

1. Draw it as an SVG, black on white, in a 750 by 600 viewBox (a cell is 10
   by 10), as `tmp/murals/<title-with-dashes>.svg` (gitignored). The file's
   name is the title the house is told at the end. Bold silhouettes, with
   something in every panel.
2. `scripts/murals.sh check` samples each drawing to 75 by 60, finds the
   panels lines alone do not solve, nudges a few cells until they do
   (`Picture::make_solvable`), and prints the result. It refuses a picture
   with under 900 or over 1,600 cells filled, more than 2 panels all blank
   or all filled, or more than 40 cells nudged. Look at what it prints: that
   is what the house will see.
3. `scripts/murals.sh load-local` or `load-prod` runs the same check and adds
   them to the pool. A title already there is left alone.

`late_ssh_field_boards_raised_total{raised="minefield_no_picture"}` and the
`pictures_left` field on a clear's log line say when the pool wants more.

Code older than migration 309 cannot read a mural's row, so the first
pictures go into a database once every pod on that code is gone: with the
pool empty only minefields rise, which every version reads.
