# The Late Edition (`app/paper`) Context

## Metadata
- Domain: @graybeard's daily paper: one edition per UTC day, printed once per public room and read by every login.
- Status: Active

## What it is

A newspaper, not a per-reader summary. `/summary` is per viewer because its window is the reader's own device mark. The paper's window is fixed (edition dated D covers the UTC day D-1), so one room's column reads the same to everyone and is printed exactly once. Cost is per room per day, never per reader.

It is also where the operator's word lands: every `#announcements` post from the covered day prints at the top, as written, with no model in the path and no threshold. The same posts are what the herald announces outside the terminal the day the edition prints, briefed into one short post that links the edition (`late-ssh/src/app/herald/CONTEXT.md`). Under it, YESTERDAY ON LATE.SH: the covered day in numbers (the radio's top stations by listener, the tracks queued in the booth, the games finished in the arcade, the Lobby's matches started and finished, the doors opened), late.sh's own rows and no model either, so the first thing a newcomer reads of the paper is what the place does in a day. There is no login announcements modal: the paper reaches a reader in the next day's edition, once, at login. A same-day notice ("maintenance tonight") is not something the paper can carry; the operator posts a day ahead, or the room itself is the channel.

## Module map

| File | Role |
|---|---|
| `svc.rs` | `PaperService`: the sweeper (the press) and the open requests (the newsstand, today's or a dated back issue); `tick(app)`: the session-side orchestration (login pop, `/paper [YYYY-MM-DD]`, the admin press). The three system prompts live here, and `yesterday_column`, the pure writer of the numbers column. |
| `state.rs` | `PaperState` (per session), `PaperModal`, `PaperCommand` + parser, `PaperInk`/`PaperSpan`/`PaperLine` (the ink vocabulary), and `lay_out`: the pure function from an edition's rows plus this reader's rail order to the modal's lines. Reads no palette. |
| `ui.rs` | The centered modal, announcements-shaped; `ink_style` maps `PaperInk` onto the theme, exhaustively, inside the draw. |
| `input.rs` | `j/k`/`↑`/`↓`/PgUp/PgDn scroll, Home returns to the top, `h`/`l`/`←`/`→` leaf to the nearest printed edition either side, `Esc`/`q`/`Enter` or `[x]` close. Wheel and scrollbar gestures stay inside the modal. |
| `late-core/src/models/paper.rs` | Every read and write of `paper_room_editions` and `paper_sections` (migrations 173 and 258), including `PaperEdition::nearest_printed`, the leafing neighbour. NEW WORK reads `late-core/src/models/job_posting.rs`; YESTERDAY reads `leaderboard::day_tallies` (the games, with their `Shelf`; a door's plays are its `door_openings`, the hub's rows, `app/door/CONTEXT.md`), `leaderboard::day_lobby_starts` (the Lobby's claims, by `daily_matches.started_at`), `RadioListen::top_stations_on` and `YoutubeListen::listeners_on` (the roll call's rows, `app/audio`: everyone online with the source picked, paired or not) and `MediaQueueItem::count_queued_between`, all model surfaces. |

## The press (multi-replica rule as applied)

- Every replica runs `start_sweeper_task` (`PAPER_SWEEP_INTERVAL`, 5 min). A sweep is: today's edition, list unsettled public rooms with human messages in the window, settle each, then the sections.
- **Rows are the claims.** A room under `PAPER_MIN_MESSAGES` (5) gets a `quiet` row and no call. Otherwise `claim_printing` inserts a `printing` row (`ON CONFLICT ... DO UPDATE` takes over a `printing` row older than the stale bound or a `failed` row under the attempt cap), and only the winner calls the model; `finish` flips it to `ready` with the text, or `quiet` when the model had nothing usable (one call, no retry). A failed print marks the row `failed` and keeps its attempt count: the next sweep claims it again until `PAPER_MAX_ATTEMPTS` (3), then the row is settled for the day, so an outage never turns the day's budget into a retry storm on the shared key. A `printing` row older than `PAPER_STALE_CLAIM` (20 min) is a dead replica's and is taken over; `mark_quiet` takes over stale and failed rows too. Sections already settled are skipped before any claim, so `Lost` only ever counts a claim another replica holds right now.
- Rooms: `visibility = 'public'`, kind in lounge/topic/language, slug not `announcements` (`ANNOUNCEMENTS_SLUG`; those posts print verbatim, never as a column), #lounge activity lines excluded (`chat_messages.is_activity`; the `system` user's headlines print like any message), the house's #lounge cards excluded (every line `ChatMessage::create_house_card` marked `chat_messages.is_news_card`: a News share's, since the shares print on the reading page, and a hung Artboard piece's, since a card is drawn from its piece), no viewer and no ignore list (`ChatMessage::list_public_room_between`). Private rooms, DMs, game rooms, and #deadchannel never reach it.
- Sections, in page order: `yesterday` (no call: the top `PAPER_YESTERDAY_STATIONS` = 6 stations of `radio_listens` (six so the line shows the catalogue's spread, small counts included), the booth's listeners from `youtube_listens` next to its tracks queued over the window (`Booth: 7 listeners, 13 tracks queued`, either half alone when the other is none), `day_tallies` and `day_lobby_starts` over the covered day (the arcade by finishes with the most played game; the Lobby by matches started and finished, either half alone when the other is none, with the busiest game by the two together, the roster's order on a tie: `Lobby: 4 matches started, 3 finished, Chess most played`; the doors by openings per hub card, the five most opened named and the rest folded into `others`, with the roguelikes' runs won: `Doors: 14 opened, NetHack 9, DCSS 4, Brogue 1, 1 run won`), written by `yesterday_column` in that order; `quiet` on a day nothing happened, which is a dev stack), `reading` (yesterday's News shares via `Article::list_shared_between`, `quiet` when nobody shared) and `outside` (grounded `generate_reply`; the user turn carries the date anchor and the last `PAPER_OUTSIDE_MEMORY_EDITIONS` printed Outside pages as "already covered" so a slow week does not repeat; AI news is rationed to one line and only when enormous; a `NOTHING` answer settles `quiet`). `outside` prints on every edition.
- Admin press hooks, banners with a tally when done: `/paper print` runs today's sweep now (`print_edition`, shared with the sweeper); `/paper preview` lays out tomorrow's edition over today so far **in memory** (`preview_edition`: same printers and threshold, no claims, no rows) and opens it as the caller's modal only, so the midnight sweep prints the real edition over the whole day and no other reader ever sees a draft; `/paper reset` deletes today's rows and the caller's `paper_shown_on` stamp so both the print and the login pop can be seen again. `note_room_print` / `note_section_print` are the one place a print outcome becomes a tally line, a metric, and a log line.
- Clients are scoped to each query; nothing holds a pooled connection across the model call.

## The newsstand

- `request(user_id, trigger)` loads today's rows, and only today's (`request_edition` is the one way to read another day), plus the covered day's `#announcements` posts (`read_announcements`: `ChatRoom::find_public_non_dm_by_slug` then `ChatMessage::list_public_room_between_with_author` over the edition window, oldest first, the newest `PAPER_ANNOUNCEMENTS_LIMIT` = 50; no room means no announcements, not an error). `Login`: if the edition has any `ready` page, or an announcement over an edition the sweeper has already reached (`is_swept`: any row at all, quiet ones included), `User::claim_paper_shown` stamps `users.settings.paper_shown_on = edition`; an announcement over an unswept edition answers `Empty` and spends nothing, so a reader in at 00:02 is not stamped over a paper whose columns are minutes away. A lost claim (other device, other replica) sends nothing. `Command` (`/paper`) always answers and costs nothing. `/paper YYYY-MM-DD` (`request_edition`) reads that day's edition the same way, but only if the sweeper already reached it (`is_swept`) and it has a print or an announcement; a future day, a day before the paper, or an unswept one answers `NotPrinted(date)` and a banner. Nothing is ever printed on demand for a dated request. A ready answer is a `PaperIssue`: the edition's rows, the announcements, on today's edition only NEW WORK, and the nearest printed editions on either side (`earlier`/`later`, from `PaperEdition::nearest_printed`: a `ready` section or a still-public `ready` room page, so all-quiet days are stepped over; an edition that is only announcements is reachable by `/paper YYYY-MM-DD` but not by leafing).
- The session arms `login_pop_pending` for everyone with the `paper_at_login` tweak on (Ctrl+O Tweaks → Startup → "Daily paper at login", default on), newcomers included: since a new account is only in the auto-join rooms, theirs is mostly an Elsewhere list with `/join` hints. A session its CLI moved here (off a draining pod, or on a quit-modal restart) is not a login and does not arm it (`late-ssh/src/app/handoff/CONTEXT.md`), and a login whose comeback moment's box opens after the splash disarms it (`late-ssh/src/app/comeback/CONTEXT.md`): the box takes the paper's place that day. So does the box the first visit's tour ends on (`clubhouse/whats_next`), so a newcomer who walks the tour to its end first gets the pop at a later login. `tick` fires it only once the opening sequence is over: splash down and the clubhouse tour settled (`clubhouse::state::State::tutorial_settled`, which treats an armed-but-not-started tour as unsettled so the modal never lands over the walkthrough's key capture).
- Layout (`lay_out`): byline, ANNOUNCEMENTS (each post as `@author · HH:MM` then its body lines as written, no markdown pass; the section is absent on a day the operator said nothing), YESTERDAY ON LATE.SH (the `yesterday` section's lines, the radio, the booth, then one per shelf, each a plain sentence with no bullet, like NEW WORK; absent when quiet), NEW WORK (the job feed's releases of the covered day, read at open time with no claim and no model, printed for every reader: a reader with an open or casual work card gets up to `PAPER_MATCHES` = 3 matches on their card's tags and langs, or a pointer at the shelf when none matched, a reader with no card gets the one line that sells the card, and a not-looking card or a day with no release gets a one-line faint hint; `PaperIssue.work`, built by `read_work`, is `None` on a preview and on a back issue, which drop the section: `JobPosting::list_released_on` keeps only postings still `active`, so an old day's count would shrink as they close; see `late-ssh/src/app/jobs/CONTEXT.md`), YOUR ROOMS in rail order (favorites first, from `ChatState::visual_order`), ELSEWHERE ON LATE.SH (public rooms you are not in, bumped rooms first, top `PAPER_ELSEWHERE_LIMIT` = 3, with a `/join` hint on topic rooms only, since `/join #<code>` would open a new topic room rather than the language room), WHAT WE WERE READING, OUTSIDE, then a footer naming quiet rooms, rooms still at the press, and rooms that missed it (`failed` at the cap). Nothing in the layout is per reader beyond ordering and membership.
- The modal sits above every other overlay in input and render order; a ready paper waits in `pending_modal` while a newcomer's tour holds the keys. `/paper preview` carries today's announcements so far the same way (`PressOutcome::Previewed.announcements`), with no NEW WORK.
- `/paper` shows an "at the press…" modal until the rows land; `Esc` on it drops the request (`awaiting` cleared), so a late answer never pops over something else. A dated `/paper YYYY-MM-DD` uses the same `PaperTrigger::Command` and the same modal.
- Leafing (`←`/`→`, `svc::browse`) asks for the neighbour the issue on screen named, as `PaperTrigger::Browse` through `request_browse`, the dated read. The current edition stays up until the answer replaces it, with the scroll back at the top; closing the paper meanwhile drops the answer. At either end the issue names no neighbour, the key does nothing, and the footer offers only the ways that lead somewhere (`← Oct 3`, `Oct 5 →`). The spinner and a `/paper preview` carry no neighbours.

## The public web

`late-web` prints the same rows at `/paper` (the newest edition with a printed section), `/paper/YYYY-MM-DD` and the RSS feed `/paper/feed.xml` (`late-web/src/pages/paper/`): the announcements as written, YESTERDAY ON LATE.SH, WHAT WE WERE READING and OUTSIDE, and nothing else. Room pages never leave the clubhouse, NEW WORK and ELSEWHERE are per reader and stay in the modal. The web leafs by `PaperSectionRow::nearest_ready`, so a day with only a room page is stepped over there. The window (`PaperEdition::window`, which `edition_window` here delegates to) and the announcements limit (`ANNOUNCEMENTS_LIMIT`) are the model's, so both surfaces read one rule. Nothing is printed on demand for the web either: it reads what the press left. `/paper/YYYY-MM-DD/image.png` is the edition's front page as a text card (the covered day's most played arcade game with its picture, from `day_tallies` and the one rule the YESTERDAY line reads, `DayTally::most_played`; YESTERDAY ON LATE.SH whole, then the head of OUTSIDE and WHAT WE WERE READING), the herald's picture on its paper days (`late-ssh/src/app/herald/CONTEXT.md`).

## Reader controls

The offset, the drawn geometry, the scrollbar thumb and its drag, and the mouse
gestures are the shared `ScrollView` (`app/common/scroll_view.rs`, also the News
reader's); the paper owns its keys, its page size, and what closing means.
The wheel inside the popup scrolls three wrapped rows. The right-margin scrollbar
appears only when the paper overflows; its thumb drags proportionally, and track
clicks page toward the pointer. Outside clicks do not dismiss. The draw records
geometry and uses Ratatui paragraph line counting to clamp all scroll paths,
including after resize. Until the next full draw publishes a body (after a
resize, or while the frame is too small to print) scrolling is inert, so a
brief shrink keeps the reading position. Release, resize, focus loss, and
closing cancel dragging.
The `[x]` button uses the same request-cancellation path as Esc, including while
loading. Keyboard-only mode ignores mouse reports. The paper draws above other
ordinary modals, matching its input priority.

## Telemetry

`record_paper_print(PaperPrintResult)` per page (printed / quiet / lost / failed) and `record_paper_open(PaperOpenResult)` per request (login / command / browse / empty / not_printed / already_shown / failed; `browse` is a leafed-to edition; `not_printed` is a dated request for an edition that does not exist, kept apart from `empty`, today's paper not being out yet). Print failures log through `late_core::error_span!` with the edition and room.

## Tests

`make seed-paper` runs `scripts/seed_paper_test_data.sh [PARAGRAPHS]` against
the local Compose Postgres service. It replaces today's UTC `reading` and
`outside` sections with marked synthetic text;
room pages, chat, user settings, and older editions are untouched. The default
100 numbered paragraphs exercise wrapping, Unicode, blank lines, and scroll
limits. `make seed-paper PAPER_PARAGRAPHS=5` changes the length (1–1000).
Reopen `/paper` to reload; it needs no AI service or server restart.

`input_test.rs` covers wheel boundaries, scrollbar paging/dragging/release,
resize, keyboard-only mode, modal priority, and loading cancellation through
the complete App input path. `ui_test.rs` also checks wrapped scroll extents.

`state_test.rs` (whole-modal layout assertion with announcements at the top and the numbers under them, command parsing including `/paper YYYY-MM-DD` and invalid dates), `ui_test.rs` (the modal drawn under one theme after being built under another), `svc_test.rs` (window math, column tidying, the numbers column written from tallies, stations and a count, the newsstand's claim path against a real DB including an announcement-only paper that pops at login only once the edition is swept, an issue's neighbours across unprinted days, the login pop with the announcement above the columns, and `/paper` and leafing with the arrows driven through a full `App`), `late-core/src/models/paper_test.rs` (claims, reclaim, finish, sections, candidates with `#announcements` skipped, the nearest printed edition stepping over quiet days and rooms gone private), `chat_message_test.rs` (the announcements window query), `user_test.rs` (the shown stamp).

## Gotchas

- The reading and outside prompts inherit `GRAYBEARD_PERSONA` from `app/ai/ghost.rs`, whose chat rules say never to name people; the column rules are appended after it and explicitly override that, because a paper that names nobody is useless.
- A room made private after its page printed keeps the row and loses the reader: `PaperEdition::load` joins on `visibility = 'public'`.
- @graybeard's chat replies read the printed edition too (`app/ai/ghost.rs`, `graybeard_paper_notes`), so he can answer for what he wrote; a change to a column's shape reaches his chat prompt.
- The grounded path is prompt-enforced only (see `AiService::generate_json_with_search`); `tidy_column` is what makes the Outside reply safe to render.
- **Lines carry ink, never colour.** `theme`'s palette lives in a thread
  local that `App::render` sets from the reader's profile, but the modal is
  built during `tick`, which runs earlier in the same step
  (`ssh.rs::render_once`: input, then `tick`, then `render`) and on whatever
  tokio worker thread the session woke on. `lay_out` reading the palette
  meant the paper printed in whichever session last rendered on that thread,
  so `/paper` came up a different colour almost every time. `lay_out` now
  emits `PaperInk` and `ui.rs` resolves it in the draw. Anything else that
  builds styled spans off the render pass has the same bug: the chat
  `/members` overlay had it too, and carries the same cure
  (`common/overlay.rs::OverlayInk`).
