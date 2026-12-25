# Field Context

## Metadata
- Domain: the shared board (`field` in the code), one board the whole house clears together, a Minesweeper (`Minefield` on screen), a hidden picture (`Mural`) or joined sudokus (`Quilt`), and the vote on which is next
- Scope: `late-ssh/src/app/field/`, `late-core/src/models/field.rs`, `late-core/src/models/mural.rs`, `late-core/src/mural.rs`, the `murals` binary and `scripts/murals.sh`, migrations 295, 299, 309 and 310, the Arcade's `LobbyCard::Field`, the backtick cycle's `GameWorkspace::Field`
- Read this before: changing the ration, the board's size, what a slip costs, the pictures, the quilt, the marks, the vote, who the board waits on, the #lounge lines, or anything that reads `field_*` or `mural_pictures`
- Related: root `CONTEXT.md` (the multi-replica rule), `late-ssh/src/app/arcade/CONTEXT.md` (the page that hosts it), `late-ssh/src/app/workspace/CONTEXT.md` (the backtick stop), `late-ssh/src/app/games/CONTEXT.md` (the `mines` kernel and the `mines_grid` drawing), root `AUDIENCE.md` (why it exists and what would say it worked)

## 1. Summary

One board stands at a time, until it is cleared; then none does while the
house votes on the next, which rises and opens at 20:00 UTC the day after the
clear. Everyone plays the same board, a few moves a
day each. It is the async, shared shape between the solo dailies and the
live tables, and a way to take part that is not talking. It lives in the
Arcade, the first card of the lobby: a week's work for the house, paid in
chips when it falls.

It is one of three games (`FieldGame`):

- **The Minefield** is the Arcade's Minesweeper to look at and to play, on
  a board several times the page.
- **The Mural** is a picture nobody is told, cut into panels of 15 by 15
  that are each a nonogram of their own (`PANEL_SIDE`). The house fills it
  in cell by cell and learns what it is as it comes up.
- **The Quilt** is 23 sudokus sewn together at the corners, so the box two
  of them share has to fit both. The house places it digit by digit.

Between two boards the house votes on which is next. Every board is a row of
the same table under the same numbers, and everything below holds for all of
them unless it says which.

The rules, all of them:

- **The house votes on the next board.** A clear leaves no board standing,
  and that is what an open vote is: there is no row for it. It closes at
  20:00 UTC on the next UTC day (`FieldRules::next_opening`), whenever that
  day the last board fell, and the winner opens right then: a pause to tell
  the house, and a start at one known time, evening in Europe and midday in
  the Americas. One vote an account, changed as often as it likes. The game
  just played is not on the ballot, nor is the mural without a picture no
  board has had (`vote::ballot`). The most votes win; a tie, or no vote at
  all, goes to the game away the longest, which is listed first
  (`VoteView::winner`). The first board on a database with none is a
  minefield and opens at once.
- **10 moves per person per UTC day.** An open on a minefield, where a flood
  counts as one, a fill on a mural, one cell each, or a digit on a quilt.
  The ration is per
  account across every board, comes back at 00:00 UTC and does not carry
  over.
- **A slip ends your day.** A mine becomes a crater with your name on it, and
  so does a cell the picture leaves blank. A wrong digit leaves its cell
  open, because it still wants the right one; what was tried there and by
  whom stays on the cell (`BoardView::misses`). Nothing else is lost: the
  board has no lives and cannot be failed.
- **A digit anybody can see is wrong costs nobody a day.** One already in the
  cell's row, column or box (`quilt::clash`), or already tried there, is
  refused and spends nothing (`FieldRefusal::DigitSeen`, `DigitTried`).
- **A quilt needs no guess.** It is made by taking digits off a full answer
  only while singles alone still lead back to it (`Quilt::sew`): there is
  always a cell with one digit left or a digit with one place left, so it
  has one solution.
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
  or clears one. A quilt has no bad cell to flag, so only the question. A
  person holds at most 10 set today on a standing minefield or quilt and 60
  on a mural, where crossing out is how it is worked. A flagged cell
  refuses an open until the flag is cleared, so a slip never spends an open
  on it; a question holds nothing back. An open takes the marks off every
  cell it uncovers, and a fill that finishes a line takes them off its
  blanks, where nobody could see or clear them.
- **A cleared board pays its hands.** Everyone with 6 or more moves on the
  board, slips included, gets 1,000 chips when the last cell falls, a little
  over a weekly quest's 750. It is the same sum for all of them: more
  good moves earn a place in the #lounge headline, not more chips, so
  nobody is paid to race the others to the easy cells. A slip costs no
  chips.
- **Hands are ranked by good moves.** A good move is a move that was not a
  slip: a safe open on a minefield, a right fill on a mural, a right digit
  on a quilt (`FieldHand::good`). A flood is one open however many cells it
  uncovers, so the luck of a blank, the safe first open above all, tops
  nothing. On a mural or a quilt a good move is one cell, so the count is
  the cells. Marks are not counted: they are free, anyone changes them, and
  a board clears without them.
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
| `late-core/src/models/field.rs` | The five tables, the ration and mark caps held in the inserts, the standing-board lock, the reads a board's view is made of, the profile's totals. |
| `late-core/src/mural.rs` | Pure: `Picture`, a drawing cut into panels: its clues, whether lines alone solve it (`stuck_cells`), and the nudges that make them (`make_solvable`). |
| `late-core/src/models/mural.rs` | The pool of pictures (`mural_pictures`): the insert the binary prints, the draw of one no board has had. |
| `board.rs` | Pure: `FieldRules` (every dial, `FieldRules::HOUSE`), `Spec` (the answer: mines, a picture or a quilt) and `resolve` (what one move uncovers), `BoardView` (a board with no answer in it, what its game adds in `GameView`), `FieldSnapshot` (its `Stage` is the standing board or the open vote) and `Ration`. |
| `mural.rs` | Pure: a cell's panel and place in it (`Place`, `F 3,12`), and which lines of a panel are finished (`DoneLines`). |
| `quilt.rs` | Pure: where the patches lie and what they share (`Layout`, `patches`, `peers`), a cell's name (`F 3,7`), `clash`, and the quilt with its answer (`Quilt`): how it is made and how it is written. |
| `vote.rs` | Pure: what is on the ballot, how the count stands (`VoteView`), who wins. |
| `svc.rs` | `FieldService`: the open, mark and vote transactions, the settling of a vote, every refusal, the snapshot, the notify worker, the sweep, the metrics, the #lounge lines. |
| `state.rs` | `FieldState`: what one session holds (the snapshot it last read, its cursor, a cleared board it paged back to, the armed click, where the board was last drawn) `opens_left`, the opens the standing board has for this person today, and `opens_waiting`, the same for someone already playing it, which makes the board a backtick stop. Decides nothing about the board. |
| `input.rs` | The board's own keys, arrows and clicks; the Arcade routes them and keeps `q`, Esc, `!` and the backtick. |
| `ui.rs` | The lobby card's status, the board's page (the frame, the status row, the banners, the hands) and the minefield on it, the rules card's body, and the card Home's `now` tile draws (`NowCard`). |
| `mural_ui.rs` | The mural on that page: the cursor's panel with its clues, the whole picture in small beside it, where a click on either lands (`MuralGrid`), and the picture on the `now` card. |
| `quilt_ui.rs` | The quilt on that page: the sudokus around the cursor, the whole quilt in small beside them, and where a click on either lands (`QuiltGrid`). |
| `vote_ui.rs` | The vote on that page, and where a click finds a game (`Ballot`). |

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
| Quilt | 5 by 3 patches and the 8 between them, 57 by 33 cells | 23 sudokus, some 1,215 digits to place, about 55 of them certain at the start. A digit is a move: five days at 26 people on 10 a day. Making one takes a second or two, which is why it is stored and not remade from a seed. |
| Moves a day | 10 (`daily_opens`) | Enough to matter, too few for one person to clear a board. |
| Marks a day | 10 on a minefield or a quilt (`daily_marks`), 60 on a mural (`mural_marks`) | Enough to flag a whole deduction, too few to paint the board. Sixty is the blanks of a panel or so. |
| Opening hour | 20:00 UTC, the day after a clear | One time the house can be told a day ahead. A clear at 00:05 waits almost two days and one at 23:55 under one; the start is always the same hour, which is the point. |
| Lapse | 3 days | How long the board keeps waiting on somebody who stopped opening. It runs across boards, so the players of one board are told of the next; short, so one curious open is not a week of a card on Home, and long enough to miss a weekend day or two. The day or two of a vote count against it too: at the opening its card comes back for whoever opened a cell on the day of the clear or the two before, and #lounge's headline is what reaches the rest. |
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
               cell opened; a mural's picture_id; a quilt's every
               cell), status, opens_at
               (nothing opens before it), announced_at (#lounge told
               it opened), cleared_at. A partial unique index allows
               one 'standing' row.
field_moves    one row an open: board, user, cell, outcome
               ('opened' | 'crater'), cells uncovered, the UTC day it is
               rationed against, the digit tried on a quilt. The credit
               and the log, and where a quilt's wrong digits are read.
field_cells    one row an uncovered cell: (board, cell) primary key, the
               move that uncovered it, the number it shows, crater.
field_marks    one row a mark: (board, cell) primary key, user, kind, day.
field_votes    one row a vote: (board, user) primary key, the cleared board
               it follows, the game picked.
mural_pictures one row a picture: title (unique), rows, cols, cells (a 0 or
               a 1 each, row by row).
```

`field_boards_is_one_game` holds a board to the columns of its game, and
the model reads them as one closed value (`FieldSetup`). `picture_id` is
unique, so no picture is played twice, and has no `ON DELETE`: a picture a
board was played on cannot be deleted from under it. A wrong fill is stored as a
crater, and a filled cell shows the number 0, which nothing draws. A quilt
is stored with its answer (migration 310 has the letters), a placed cell
shows its digit, and a wrong digit has a move and no cell.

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
2. Read the answer (`read_spec`: the mine map rebuilt from the seed and
   `safe_cell`, the picture, or the quilt).
3. Refuse a cell already uncovered or flagged, a fill on a mural's finished
   line, and a digit that is on show or was tried there. Resolve the move
   (`board::resolve`), drop the answer.
4. `FieldMove::claim_in_tx`: the insert's `WHERE` refuses when the day's
   opens are spent or the day already holds a crater. The ration is asked
   last and its refusal says nothing about the cell, so somebody out of
   opens learns nothing by trying.
5. Write the cells (the primary key is the second guard against a cell
   uncovered twice), clear their marks and those on the blanks the move
   settled (`Spec::settled`), set `safe_cell` on a first open.
6. When that was the last safe cell, the picture's last or the quilt's last
   digit: `clear_in_tx`, pay every hand with `reward_opens` opens on the board (`ChipMove::FieldCleared`, the board's
   id as its `source_ref`). No board stands after it, so the vote is open.
   The payout rides the guarded status change, so a board pays exactly once.

A vote is one transaction under the same lock (`vote_at`), so none lands
after the count. `settle_vote` runs in the sweep: once the closing hour is
past, one replica counts, makes the board that won and raises it with that
hour as its `opens_at`. A quilt is made under the lock, off the async
threads; nobody waits on it, since no board stands and the vote is closed.
A board found standing ends the vote, whoever raised it.

Every early return drops the transaction: a refusal writes nothing and
spends nothing. Marks take the same lock (`mark_at`), so the cap is exact.

**The answer never leaves the service.** It is read inside the transaction
that needs it. `BoardView` has no mine and no unfilled cell in its type: the
only mines a session can draw are craters, and on a cleared board the cells
nobody opened; of a picture it holds the clues and what is filled, and the
title only once the board is cleared; of a quilt the digits given and those
placed.

## 5. Distribution

Statement-level triggers on `field_boards`, `field_moves` and `field_marks`
(and `field_votes`) send `field_changed` with no payload. The process listener
(`Channel::FieldChanged`) hands it to `start_notify_worker`: a resync
raises the first board on a database with none and re-reads, a notify
re-reads. The read is one repeatable-read transaction into a shared `watch`
of `FieldSnapshot`: the standing `BoardView` or the open `VoteView`, and each account's latest day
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
alone under `Shared Games`, above the dailies, under one line on how it works
(`ui::card_heading`). Its row carries what changes (`ui::card_status`: the board's number, the cells left, the hands, and the
viewer's moves today; `Vote` and how many votes are in while the house
votes) and no description, like every Arcade card. Enter
opens the board; `!` is its rules card (`ui::rules_lines`, every number
read from the service's `FieldRules`), the only place its rules are
written.

**The board** (`ui::draw_board`) is drawn inside the Arcade's game frame
(`arcade::ui::draw_game_frame`), under its game's name. Every game has the
status row, the tip row, the banners and the hands; the rest of this
paragraph is the minefield, drawn through `games::mines_grid`: the same
ruled grid, cells, numbers, flags and cursor as the Arcade's Minesweeper.
What it adds: a `?` cell for a guess, the status row (board, revealed,
mines unaccounted for, hands, craters, the viewer's opens), the tip row
naming the cursor's cell and whose it is (`C7: opened by kira`), and beside
the board when the page has `SIDE_COLS` to spare the hands by good moves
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
go under it. A wrong fill is red on both. Panels are lettered left to right, top
to bottom, and a cell is its panel and its place there from one (`F 3,12`),
in the tip row and the log.

**The quilt** (`quilt_ui::draw`) is one drawing of every sudoku where it lies,
eight columns and four lines a box, as much of it as the page has room for,
scrolled to keep the cursor in the middle. The cursor's patch is outlined in
amber, the cells its digit has to differ from are on a lighter ground, and
every digit the same as the cursor's is green. Given digits are grey, placed
ones amber, an empty cell is a dot, and one somebody got wrong a red cross;
the tip row says with what (`not 7 (kira)`). Beside it, when the page has 93
columns, is the whole quilt in small: a box a patch of shade that fills in as
its digits are placed, and every patch's letter in its middle, with the hands
under it. The cursor steps over the gaps between patches (`BoardView::step`).

**The vote** (`vote_ui::draw`) takes the page while no board stands: the games
with a line on each, a bar and a count, the viewer's pick, and when it
closes. With one game on the ballot (no new picture for the mural) there is
nothing to vote on: the page, the card and #lounge say which board is next
and when it opens (`VoteView::decided`). `j` and `k` move, Space or a click votes, `[` pages back to the board
just cleared and `]` returns.

**Keys**, on the board: `hjkl` or arrows move, capital `HJKL` jump a panel
on a mural and six cells on a quilt (a cell on a minefield), Space or Enter
opens or fills, `1` to `9` place a digit on a quilt (and so do not turn the
page there), `f` or `x` steps the mark (flag, question, none), `g` jumps to the last cell anybody
opened, `[` and `]` page through the cleared boards (listed among the keys
as `past boards` once one is cleared). A click moves the
cursor and a second click on the same cell opens it, so a slip never spends
a move; a right click steps the mark. On the small picture or quilt either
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
under it are filled, and a quilt's the same with given digits counting. A
minefield's is 8 columns by 4 rows, so a character of the house's board is a block twelve cells wide
and seven tall. A block still all hidden is solid, as a hidden cell is on the
board; partly open it thins (`▓▒░`), all open it is gone, and a block
somebody hit a mine in is a `*`. The card is drawn whole or not at all
(`zen::now::plan`): a tile without the three rows to spare, or too narrow
for the words (under 21 columns), keeps the stop's one row
(`* mines 10 moves`, `■ mural 10 moves`, `▦ quilt 10 moves`).

**A board not open yet** (one raised to open later; a vote's winner opens as
it rises) draws whole, every cell hidden, under a banner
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
seconds settles a vote that has closed, then reads the standing board and, once it is open and was never told,
claims `announced_at` (`FieldBoard::claim_announcement`, guarded on it
being NULL), so one replica posts it, once, and the claim's notify moves
every session onto the open board. The read comes first because the
table's statement trigger notifies even an update that touched no row.
The first sweep runs at start, so a board that opened while no replica was
up is told when one is, and so is the board that stood when this shipped
(migration 299 leaves the standing board's `announced_at` NULL). Every
number in it is read from the service's `FieldRules`.

```
🧵 A new quilt is open.
It's a pile of sudokus sewn together at the corners, and we all solve it together. You get 10 moves a day. Make 6 or more before it's done and you get 1,000 chips. Press 2 for the Arcade to play.
```

A minefield opens on 🚩 and a mural on 🧩, and all a mural's says is that
nobody knows what it is.

The clear is told once, from the write that cleared it
(`ActivityKind::FieldCleared`, a `FieldClearedStory`,
`Headline::FieldCleared`):

```
🚩 Minefield cleared in 6d 4h! 31 players opened 1,976 cells and hit 12 mines.
Most opens: @kira 61, @mo 48, @eggy 30. @mira opened the last cell.
18 players made 6 or more moves and get 1,000 chips each. What's next: the Quilt or the Mural? Press 2 for the Arcade and vote, it closes Friday at 20:00 UTC.
```

The top hands are counted in good moves, in the game's word: `Most opens`
on a minefield, `Most cells` on a mural, `Most digits` on a quilt.

It is the call to vote as well. A mural's first line, the one the title
keeps, is where everybody learns what it was: `🧩 The mural is done, and
it's: a small key!`

How long a board took is counted from its `opens_at`, not from when it
was raised.

Opens and craters stay on the board and its log (`devdocs/FEED-BUDGET.md`).

**The profile modal** shows boards helped clear, good moves and craters
(`FieldMove::totals_by_user`), and the payout as a `shared board cleared`
row of the chip ledger. All the games count together.

## 7. Telemetry

`metrics.rs`, labels from closed enums:

| Metric | Labels |
|---|---|
| `late_ssh_field_opens_total` | `result` (`opened`, `crater`, `refused`, `failed`), `reason` (a `FieldRefusal`, else `none`) |
| `late_ssh_field_cells_opened_total` | none |
| `late_ssh_field_boards_cleared_total` | `game` (`minefield`, `mural`, `quilt`) |
| `late_ssh_field_boards_raised_total` | `raised` (`minefield`, `mural`, `quilt`): what a vote put up; the raise also logs at info, with `game`, `votes` and `pictures_left` |
| `late_ssh_field_votes_total` | `result` (`cast`, `refused`, `failed`), `game` (the pick, else `none`); a changed vote counts again |
| `late_ssh_field_openings_total` | `outcome` (`posted`, `failed`): the sweep's opening claim, counted only when an opening was due, and `failed` for a vote it could not settle |
| `late_ssh_field_rewards_paid_total` | none: hands paid their share of a cleared board |
| `late_ssh_field_marks_total` | `result` (`flag`, `question`, `cleared`, `refused`, `failed`), `reason` |

Failures log through `late_core::error_span!` in the `*_task` that ran
them, under `field.open`, `field.mark`, `field.vote` and `field.load_board`
spans; a vote that could not be settled logs as `field_vote_settle_failed`
and a failed opening claim as `field_opening_failed` from
`start_opening_task` and counts as `failed` above, with no span of its
own: the sweep runs every 30 seconds and almost always finds nothing.

`late_ssh_attention_seconds_total` and `late_ssh_place_visits_total` count
the open board under its game's place, `minefield`, `mural`, `quilt` or
`board_vote`
(`metrics::Place`).

## 8. Not built

- A colour per hand on the cells. The minefield is the Arcade's Minesweeper
  cell for cell, and the mural is a picture; whose a cell is reads under the cursor and in the side
  column.
- A tile of its own on Home. It was one first and made the page too busy;
  the `now` card, for those the board waits on, is all Home carries of it.
- Buying an open with chips. It would let a rich account take more of the
  board.
- A tour stop of its own. A first-day account is offered the board by the
  box the tour ends on (`clubhouse/whats_next`), never walked onto it.
- Pictures made from photos or gallery pieces. At 75 by 60 in one colour
  only a drawing made for the size reads: a detailed image turns to mush.

## 9. The pictures

A picture is made once, ahead of the vote that picks it, and lives in `mural_pictures`
and nowhere in the repo, which is public: the house is guessing at it. One
is used up per mural the house votes for.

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

The `pictures_left` field on a raise's log line says when the pool wants
more. With none left the mural is off the ballot.

Code older than migration 309 cannot read a mural's row, so the first
pictures go into a database once every pod on that code is gone: with the
pool empty no mural is on the ballot. Code older than migration 310 cannot
read a quilt's row either, and raises the next board itself on a clear: a
quilt rises no sooner than the closing hour the day after a clear, by when a
deploy's old pods are gone, and a board raised under an open vote ends it.
