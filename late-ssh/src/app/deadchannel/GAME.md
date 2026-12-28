# GAME.md: deadchannel, the character layer of late.sh

Status: **seed doc, vision + decisions.** Successor to DRAGON.md (removed
2026-08-07; its thesis survives here, its "extend Green Dragon" framing does
not). Nothing here is committed design: every step gets its own design review
before implementation. This file exists so future spitballing starts from the
thesis instead of re-deriving it.

This is an **experiment**. It can fail, and the success metrics below define
what failing looks like. Theme and name are decided: **deadchannel**.

## Why

The diagnosis this game rests on lives in the root `AUDIENCE.md` (what
people do on late.sh, where their time goes, and what the numbers say):
chat is the center, anything needing coordination starves, people want to
be seen rather than to own things, care loops without an audience decay,
doors as destinations have a ceiling, and the chip economy is deflated.
What this game takes from it: LORD's real retention engine was never its
mechanics. Solo, the game is a skeleton (grind forest, buy armor, kill
dragon, reset). It survived for years on other players as content
(ambushes, the daily news screen, rivalries), sysop-driven seasonal resets,
and IGM bolt-on content cadence. We rebuild those three engines and skip
faithful-mechanics parity entirely.

North-star check for any idea: **does it ship a story into #lounge?**

## The idea in one sentence

A new game that is not a place you visit but the persistent character layer
of late.sh: your character lives in chat, things happen to it while you're
offline, daily rations gate a 10-minute ritual, and the game's entire job is
to generate stories, stakes, and status for the surfaces people already
live in.

## Decisions made (2026-08-07 spitball session)

- **New game, new name, not a Green Dragon extension.** After stripping the
  door and LORD's simulated-social features, the salvage was too thin to
  justify the constraint. The Green Dragon door **stays untouched** as-is in
  the Games hub; this game is a separate thing. No migration question:
  everyone starts fresh at season one.
- **Reuse the LoGD balance data 1:1.** Combat curves, price ladders, gem
  chances, level pacing: twenty-years-tested numbers, and they're
  fiction-free (rename the items, keep the math). Deviations from the curves
  need a stated reason. Four stand: a glyph pays four times LoGD's bits
  and over five times its exp (`PAY_BITS_PERCENT`, `PAY_EXP_PERCENT`),
  because a day is five fights and the climb is two to three weeks
  ("The daily ration loop", "The road pass"); a drop keeps 65% of the
  exp (`EXP_KEEP_ON_DEATH`); the armorer's wall costs 225% of LoGD's
  ladder (`PRICE_PERCENT`, "The crystal pass"), because at LoGD's
  prices a runner held the top kit half way up; and patch is a bit a
  point (`PATCH_PERCENT`), the signal's price between rolls. The
  fight itself is no longer LoGD's: the round ("The road pass")
  replaced the exchange loop and the door's resolver. This is the real salvage from the dragon work, plus
  the pure-resolver + per-user save schema *shapes* as a parts bin.
- **No full-screen game destination.** Interaction surfaces are: a
  lightweight modal (Lobby-modal shape) for spending rations / setting fight
  plans / buying looks, the character sheet on the profile, the chat badge,
  and the feed. What died is the place you travel to, not the UI.
  *Amended 2026-09-01:* the ban stands for gameplay but not for
  transactions; the night city returns as a full-screen errand
  destination under strict rules. See "The three surfaces".
- **Strip the simulated-social 90%.** No gossip, flirting, gardens, outhouse
  equivalents: LORD faked a community because BBSes had one phone line; we
  have a real one and the fake one competes with it. Keep cheap *world*
  flavor (named monsters, injuries, weird events) because that's raw
  material for feed lines and the announcer. Strip fake socializing, not
  texture.
- **V1 mechanics frozen at LORD-simplicity.** One attack loop, a handful of
  gear tiers, stances for the arena, nothing else. Every "we could add"
  mid-build goes on the season roadmap, not into scope. With a new game the
  main risk is no longer a boring base, it's the blank page plus "we could
  add so much": scope is how solo projects die at 70% done.

## The design gate (apply to every proposed mechanic)

**Does another player see it?** Fight plans pass (your rival reads your
history). Ambushes pass (feed line). Cosmetics pass. A skill tree fails:
it's you, alone, in a menu. Combat depth is content players burn through in
two weeks and nobody in chat ever sees; it is explicitly not the retention
lever and gets no investment beyond the reused LoGD curves.

## Theme (decided 2026-08-07)

**The neon undercity inside the machine.** Blade Runner register, machine
substance. The city is what the inside of the machine looks like: rain that
falls as static, alleys of dead channels, bars where the signal is warm, and
out in the dark, the **glyphs**: creatures made of the same characters the
terminal renders.

- **You are a runner**: the version of you that stays in the city when you
  log off. This keeps theme-explains-mechanics: offline ambushes and the
  login news screen are diegetic (of course things happened, your runner
  never left), and Blade Runner hands us bounty hunting as the fantasy
  centerpiece, so the bounty system is fiction, not just economy.
- **The screenshot test (hard language rule).** Every game noun must be
  legible from what's on screen, never from a man page. In: glyph, static,
  signal, runner, dead channel, flicker. Out: kernel, daemon, segfault,
  root, heap. Rationale: a large share of users are not devs; static is
  folklore (haunted TVs, Matrix, vaporwave), the kernel is homework. The
  deep-lore season boss is an Old Signal shape (something broadcasting at
  the bottom of the city since before anyone connected), never a Unix
  internal.
- **Diegetic spectacle.** Enemies are made of the medium itself: a fight
  where a swarm of block characters corrupts the fight panel, a boss whose
  presence tears the frame border for everyone watching. Screen-tear as a
  boss mechanic costs a render function, not an art team, and no one needs
  it explained: they can see it.
- **The bridge fiction.** The clubhouse is the surface, the city is what's
  behind the screen, and chat spawns are the leak between them: a glyph
  flickers into #lounge, someone's runner puts it down, the room watches
  the static clear. The fiction of "the game bleeds into chat" and the
  architecture of it are the same sentence.
- The noir voice is the announcer's voice.

### Name (decided 2026-08-07)

**deadchannel.** Three layers in one word: the Neuromancer opening line
("the sky above the port was the color of television, tuned to a dead
channel"), the exact aesthetic DNA of the theme; fully non-dev legible (a
dead TV channel looks like static, everyone knows it); and late.sh speaks
IRC, rooms ARE channels, so the game's home room can literally be
**#deadchannel**: the haunted channel underneath the clubhouse. The name
gives us a place in the app for free, and place is what this design is
about.

Runner-up, kept on record because it also fits: **afterglow** (what a CRT
does when switched off, the image that keeps burning when you stop
looking, which is the offline-runner fiction in one word; warmer and more
melancholy-cozy than deadchannel). A candidate for naming something
inside the world later rather than the game itself.

Rejected: *downtime* (collides with ops vocabulary: "downtime tonight at
20:00" must never be ambiguous between maintenance and a fight card),
*static*/*signal* (too generic to own), *phosphor* (borderline on the
screenshot test), *the flicker* (reserved as fauna vocabulary alongside
glyphs and the Old Signal).

## Core design

### The daily ration loop (the ritual floor)
- X forest-equivalent fights, Y PvP attacks, one boss attempt per UTC day.
  Fixed reset so "tomorrow" is a concrete promise.
- A session spends rations in 10-15 minutes and is interruptible at any
  point. Thin combat is a feature at this session length.
- Ration status lives in the same mental slot as quests/streaks: a line on
  the city's landing sheet, a streak mirroring the `QuestService` daily-streak shape (a count of days, no bonus).
- **The climb is two to three weeks** (decided 2026-10-06; it was three
  to four). A runner who walks every day's road and reads the hand puts
  the Old Signal down in about two weeks; one who plays it on the
  `Auto` key, in about three; one who is careless about it, a week
  later. The first mark is a habit you come back to, not a run you
  finish in a sitting and not a season. `fight/sim.rs` plays it a day at
  a time and `sim_test.rs` holds the window; every balance change is
  judged against it.

### The three surfaces (decided 2026-09-01)

**Lounge = the snack. Wire = the log. City = the wallet.** Every piece of
the game lives on exactly one of these three surfaces, and each surface
has one job. When a mechanic doesn't know where it belongs, this table
decides.

**#lounge: the snack.** Spawns land where the eyes already are, but under
a hard secrecy rule: **only runners see the game.** The spawn, the fight,
the kill, all of it is render-layer theater injected into the sessions of
invited players only. Zero DB rows in lounge, no kill lines, nothing on
IRC, nothing in scrollback; the truth lives on the wire. Details:

- A glyph posts into the lounge view of every runner present (shared
  world event: server-side spawn with HP, hits resolved centrally, state
  pushed to eligible sessions, rendered locally). This is the first
  machine that is NOT like the haunting: first contact is per-session
  private dice, a lounge spawn is one synchronized world object. Same
  theater pipeline, different spine, and it is the expensive piece of
  this phase.
- Any runner answers it with one command; the command is swallowed (never
  posts as a message), one damage roll off the LoGD curves, one reaction
  line in the theater. A flicker dies to one hit: the snack stays a
  snack, twenty seconds of play mid-scroll. Occasionally a bigger shape
  (a howler) lands with several runners' worth of HP and the room gets a
  two-minute pile-on: no party system, no invites, co-op is "whoever is
  in the room hits it", the only multiplayer that survives the liquidity
  math. Credit names everyone who landed a hit.
- **Civilians see nothing, ever.** Their entire experience of the game is
  overhearing runners' real messages around an invisible event ("dax get
  in here", "who took the last hit", "gg") and typing "wtf are you
  talking about". The half-conversation IS the story shipped into
  #lounge, written by humans, better than any generated line. The
  confusion is the marketing, and the only cure for it is the funnel:
  fill your bio, wait for the static, get invited. The one thing that
  leaves the door is a runner's painted poster on their profile: art,
  hung alone, with no face, badge, or word of the wire beside it.
- **The visuals are a setting.** A runner can switch off the clubhouse
  overlay ("hide the static") and remain fully in the game: rations
  tick, wire and city work, they just keep their chat pure chat. Plenty
  of people here just want to chat; the game must never cost them that.
- Timeouts give stakes: a spawn nobody answers slips deeper into the
  wire and does something small but visible on the wire (never in
  lounge).
- The old "everyone watches the fight" spectacle is not dead, it is the
  **public phase flip**: one day, when there are enough runners to make
  it a show, spawns become visible to the whole room, and that flip IS
  the game's public launch. No announcement needed; the first glyph
  tearing into lounge in front of forty civilians is the announcement.

**#deadchannel: the wire.** The runners' back room and the game's
unfiltered log in one place. Everything real posts here as actual
messages, timestamped, as it happens: every spawn and kill, every bounty
posted and collected, every death, every offline event (your ambush at
3am is on the wire at 3am), the Old Signal's broadcasts, plus ordinary
runner chat between the lines. Half the messages are the game, half are
people; that mix is the fantasy. Consequences:

- **The feed budget only governs #lounge.** The wire is deliberately
  unfiltered; people who want the firehose idle here with the room
  open, people who don't never see it. This resolves the budget tension
  (`devdocs/FEED-BUDGET.md`) by geography instead of filtering.
- The welcome-back paper quotes the wire instead of generating a recap:
  the morning read is genuine news about you, not a summary.
- The wire is also the doorway: you reach the city through #deadchannel,
  which keeps the invite gate meaning something.

**The night city: the wallet.** A full-screen destination after all
(amending the 2026-08-07 ban), revived under one rule that keeps it safe:
**transactions only, nothing ever happens there that you could miss.**
Shops, the armorer, repairs, the quest board, the daily ration ritual:
you descend with a wallet, spend ten minutes, and the game kicks you out
while you still want more (the LORD town shape: town is menus, the game
happens in the news and the field). No spawns, no ambushes, no timed
events in the city, ever; the moment standing in the city beats standing
in chat, the door-ceiling diagnosis applies and we have rebuilt the
mistake. The market being the *only* place to buy is what makes it a
place at all: scarcity of place is the fiction's spine, same as the
"only place there" clubhouse.

**The runner's day (the loop this geography produces):**

- *Morning.* Connect, splash, lounge. The ration ticked at midnight.
  Mid-scroll a flicker posts, invisible to civilians; one command, one
  line back, the wire records the kill. Twenty seconds. For half the
  players this is the whole game, and that is fine.
- *The ritual.* Once a day, on your own schedule: drop into #deadchannel,
  read the wire since last night (who died, what the Signal said, whose
  bounty cleared), descend into the city, spend (repair, upgrade, take a
  quest), get kicked out by the ration cap. Ten minutes, back to lounge.
- *The overnight.* Your runner stays down there. What happens to it
  (ambush, quest event, your name on a bounty) posts to the wire as it
  happens, so tomorrow's read is news, not a report.

### The login news screen (the killer feature)
- "While you were gone: mira ambushed you, you lost 340 gold, your bounty is
  now 8k." Every login opens with consequences.
- My ten minutes creates content for your session tomorrow. Offline PvP,
  arena results, boss kills, bounty changes, all rendered as morning news
  and (budget permitting) #lounge lines.
- Story variety over combat depth: fifty feed-line templates instead of five
  is cheap and is the difference between gossip and a cron log.

### The visibility layer (be-seen fuel)
- Customizable ASCII character: we own the renderer, looks are picked/earned/
  bought. Level/class/title as a chat badge; character sheet on the profile.
- One identity system, multiple surfaces. Never a separate progression or
  wallet for any sub-surface; that's two identity systems fighting for one
  presence layer.
- Cosmetics are the proven shop category (see Why), so lean in hard:
  rotating/limited seasonal stock for scarcity and shop check-ins. No
  legendary looks: a set only a few can wear becomes the look everyone
  chases and then everyone wears.

### Chat encounters (the onboarding funnel)
- The Mudae/Pokécord shape: something spawns in a room, runners present
  fight it with their characters, reward lands on their sheets, the line
  ships to the wire. Zero coordination, works at any concurrency,
  stronger the more people idle in chat: exactly our population shape.
  *Amended 2026-09-01:* the claim model is co-op pile-on, not
  first-to-react (everyone who hits shares the credit line), and lounge
  spawns are runner-only theater until the public phase flip; the full
  spec lives in "The three surfaces".
- Solves onboarding without a manual: someone who never opened a modal now
  owns a level-1 character and has a reason to look at it.
- The Mudae warning: those bots won on pre-loaded attachment (anime
  characters, Pokémon). A homegrown collectible set has none, so the
  attachment object here is *your own character*, not the spawns.
- Spawn cadence is a feed-budget question (event, not wallpaper);
  encounters mint curiosity for the ration surfaces rather than consuming
  rations.
- **The spawn/event mechanism stays generic** (spawn → first-reactor claims
  → feed line): it's a content pipeline, not a feature. A new encounter
  type is an afternoon of data (name, art, numbers, feed lines). This is
  the anti-staleness plan (world beats: a troll week, a plague, a two-day
  siege, on a cadence we control) and the door to pet-style spawns later
  without a second identity system.

### First contact (the haunting, decided 2026-08-31)

Status (2026-09-02): all four stages and the eligibility gate exist in
this directory, `late-ssh/src/app/deadchannel/` (see `CONTEXT.md` beside this file), built
for several replicas (every cap and stamp a conditional claim on the
user row). The haunting is open to everyone: stage 1 arms for every
session (the mods met it cold first, as the playtest); stages 2-4 sit behind active time, touched
settings, and an AI-screened bio with placeholder thresholds (2 hours on the
Late Time board's all-time total, 2 keys, 100 characters; the length is only the floor under
which no screen is spent, the AI screen does the judging).

- **The game is never announced; it arrives.** Onboarding as haunting: the
  bridge fiction says the city is behind the screen and chat is the leak,
  so first contact IS a leak. No tutorial, no reward, no explanation, and
  the first beats deliberately end with nothing: restraint is the magic.
- **The escalation ladder** (cheapest to loudest, each stage roughly an
  afternoon of render code, all pure client-side theater until the last):
  1. **Deniable.** Ambient corruption where the eyes already are, and
     the v1 target is decided: **the presence clock.** A glitch is only
     legible against stability, and the clock is the most stable,
     most-glanced-at element on screen (pinned core block, Home's presence
     tile); the visualizer is the trap choice (already chaos, a burst
     of static there reads as the visualizer being a visualizer), the
     ticker is busy text, the splash too brief. Spec for the
     implementer: replace one or two characters of the rendered HH:MM
     with characters drawn from the game's fixed glyph alphabet (the
     same set stage-4 spawns will render with, so the clock glitch is
     retroactive foreshadowing), hold roughly 200ms (one frame at 15fps
     is too fast to trust), restore. Rolled per session (independent
     dice, so two people almost never see it together: "did anyone else
     see that?" gets "no?" back, which is deniability and gossip in one
     move), rare (order of once per hours-long session, at most once or
     twice a day per user), render-layer only (the one DB touch is the
     per-user burst counter), open to every session. Ladder count (tuned 2026-09-01): **three
     bursts total per person**, persisted; the third quiets the clock
     for good and opens stage 2, and the quiet is itself part of the
     escalation. Whether unchosen users keep an unbounded ambient clock
     instead is a fuse-time question. Chrome, never
     content: chat message bodies stay untouched (a glitched clock is
     spooky, a glitched sentence reads as data corruption). NOT the
     clubhouse: the tavern is a hallway everyone tabs straight out of,
     and its only lingering audience is brand-new users, the one group
     the fuse must not spend itself on. Later variety (splash tear,
     ticker stamp, bonsai leaves) rides the same machinery. Nobody is
     sure they saw it.
  2. **Personal, and witnessed.** The corruption chooses you, and the v1
     target is decided: **your own name.** Spec for the implementer:
     immediately after their message lands (the
     one moment of guaranteed attention: eyes always follow your own
     send), the author label of that just-landed message renders with
     two or three of its characters swapped for glyph-alphabet
     characters, holds roughly 800ms, swaps to a different two or three
     for roughly 800ms more, heals (tuned 2026-09-01: heavier and well
     past the clock's ~200ms; the second wave added 2026-09-03, because
     stage 2 is meant to be hard to miss and a single flash can be
     written off as a render hiccup). Only a send that renders its own
     author header is a target: a fast follow-up to your own message
     groups under it as a
     continuation with no label at all, so a hit there would spend
     itself invisibly and the roll skips it. The body is never touched:
     the escalation over stage 1 is targeting, not content ("chrome,
     never content" still holds; your name is chrome that happens to be
     *you*). Rejected on purpose: corrupting the message echo itself,
     which plants "did that send garbled to everyone?", a
     data-integrity doubt and the panic rule violated in its most
     personal form.

     **Reversed 2026-09-05: the room sees it too.** Stage 2 shipped
     private ("in the sender's session only") and that was the wrong
     call, for one reason: a beat nobody else can corroborate is a beat
     the person can talk themselves out of, and stage 3 then walks in and
     says the static knows your name to somebody who has already decided
     they imagined it. Stage 1 wants deniability and gets it honestly,
     from independent dice ("did anyone else see that?" / "no?"). Stage 2
     is the rung where that answer turns into *yes*, and a room that saw
     it is worth more than a person who is not sure they did. It costs
     nothing the panic rule protects: the corruption is still the label
     and never the body, so nobody is left looking at a garbled sentence
     wondering whether their send went out broken. What was rejected
     above stays rejected; that was the message echo, not the name. What
     the room sees is somebody's *name* tearing, which reads as the
     static reaching for a person, which is what the fiction has been
     claiming all along. Deliberately not simultaneous: everyone paints
     the same two waves from whenever the message reached them, because
     pinning the room to one clock would mean persisting a beat that is
     over in a second and a half. Somebody who arrives after the fact
     sees a clean name: the static does not perform for an empty room.

     Chosen users only (the eligibility gate), never
     before the clock has spent its three bursts (the ladder never
     skips a rung), one in a few sends and capped once per UTC day
     (the cap paces, the dice only pick the send), **three total hits
     per person**, the third arming the door; the two doors sit a day
     apart and the DM comes the day after the second, so for a person
     who connects daily the full ladder is one week),
     render-layer only, no DB beyond the per-user arming counter.
     Later variety (your name
     on a Home tile, the composer placeholder) rides the same
     machinery. Thematic payoff: when the stage-3 whisper says the
     static knows your name, it is describing what already happened.
  3. **The whisper (the held door).** Delivered on the splash screen,
     twice per person ever and never the same line twice: these two
     times it does not skip. Triggered by the chain, not the calendar:
     the third stage-2 hit arms it (the per-user counter), and it fires
     on the armed user's next fresh connect, so
     the beat is flickers one evening, then the door holds when they
     come back: the haunting follows you home. A day or more later the
     door holds again with a harder line (the first pool: the static
     noticed you; the second: "something is trying to break in. do you
     see it?"), which stretches the wait before the DM and turns one
     jump-scare into a pattern. The splash is
     the liminal space (the doorway between outside and inside the
     machine), inherently private and per-session, so the whisper
     touches no chat surface at all. The load-bearing mechanic
     (**reversed 2026-09-13**): the scene plays whether or not anyone
     presses anything. It first shipped as *respond, don't ignore* (Esc
     surged the static and started the line early), and without a
     keypress the scene was a quiet line under the cup that people were
     missing. Now the static pulses from the first frame, the skip hint
     corrupts and dissolves as the voiced line types itself, and every
     key, Esc included, does nothing. The panic rule still holds because
     the screen is visibly alive the whole time: *something is holding
     the door*, never a hung terminal. Hard time cap of a few seconds,
     then it releases on its own. Screenshot-bait, "glitches are coming" energy;
     still no game to play.
  4. **The invitation (decided 2026-08-31: the whole game is opt-in).**
     Not a breach: no game ever lands on anyone unasked. Some days
     after the second held door, the contact goes real, and **it arrives
     through a breakthrough (added 2026-09-13):** the DM alone, met cold,
     was taken for spam, so once it is due the next own send tears the
     whole screen with the door's static while a voiced line says the
     voice finally got through and names it, and the DM lands as the
     line finishes. The scene is theater, the DM is the invitation: a DM from the game's
     first voice, a character calling for help from the other side, not
     a system announcing a feature (name and copy at design review; a
     plea beats a pitch, it makes the reader the protagonist). It rides
     the proven ghost-user plumbing (@bartender's shape: dedicated DB
     user, fixed fingerprint) and, unlike stages 1-3, it persists on
     purpose: this is where the fiction goes real, and an invitation
     that vanishes cannot be followed three days later. It ends with
     the only instruction the entire haunting ever gives:
     `/join #deadchannel`. Typing the command IS the consent: runner
     created, the haunted channel under the clubhouse opens, the game
     exists for you and nobody else. The name decision (rooms ARE
     channels) becomes the consent mechanism. **The invitation is the
     key, not a head start (decided and built 2026-09-01, reversing
     the earlier open-join call): `/join #deadchannel` works only for users whose
     invitation stamp is set.** An open door would let people skip the
     eligibility funnel entirely, and the funnel (fill your bio, touch
     your settings, put in the hours) is the point. Everyone else gets
     the same static line the reserved slug gives today ("only static
     on that channel"): the door answers only to the marked. Gossip
     still does the marketing, aimed one step earlier: overhearing the
     name and bouncing off the door is what sends people to fill their
     bio and wait for the static to choose them. The old stage 4 (a
     glyph flickering into #lounge, the room watching a runner put it
     down) is not dead, it is relocated: that is the game's public
     phase, once enough runners exist to make it a show. The room
     itself has its own room kind, `kind='deadchannel'` (migration 170
     extends the `chat_rooms` kind CHECK; the room seeds itself on the
     first invited join): every room listing is a kind
     whitelist (browse lists only `topic`, IRC lists
     lounge/language/topic), so a new kind is invisible to all of them
     by construction, exactly how game rooms already hide, and without
     inheriting the game-room join path or `game_kind` semantics. The
     channel is never discoverable, only spoken of; once you are in, it
     sits at the bottom of Core on the rail, under `#voice`, a fixture
     next to the lounge rather than one channel among many.
- **The eligibility gate is a whisper campaign.** Stages 2-4 target users
  with a filled bio, touched settings, and real tenure (thresholds at
  design review; built 2026-09-02 with placeholders, and the bio leg is
  an AI screen, "does this read as a person describing themselves",
  cached per bio text so it costs one call per rewrite, never per
  login, and only spent once the free legs, tenure and settings,
  already pass): the static chooses the invested. Stage 1 is universal
  on purpose (ambient, harmless, and the "did anyone else see that?"
  gossip works better when anyone might have). The gate is evaluated at
  session init (three cheap reads where the user row already loads) and
  arms that session's stage-2 dice; no stored chosen flag, so filling
  your bio tonight means the static can find you tomorrow, and if the
  community reverse-engineers the pattern, that folklore does the
  profile push for free. Eligibility gates *entering* the funnel, never
  continuing it: once the arming counter has hits, the haunting does
  not retreat, whatever later happens to the bio. Side effects are the
  point: it pushes profile completion, and it makes the first glitch a
  social event (the chosen asking #lounge "did anyone else see that??"
  while half the room has no idea). The mystery ships a story into
  #lounge before the game has a single mechanic: north-star meets day
  zero.
- **Hard rules:**
  - **Never eat the message.** Enter on a written message is an act of
    trust in the app's healthiest feature. The haunting is theater
    *around* the send, never the send itself: the message always
    delivers untouched; only the sender's local echo, the idle
    composer, or the ambient frame get corrupted.
  - **Render-only, TUI-only.** No DB rows, no chat history, and IRC
    clients see nothing, which is the fiction stated as architecture:
    the city only leaks through the terminal.
  - **Aesthetic, never system.** The audience is terminal people; a
    hijacked input can read as "compromised server", and that panic is
    the failure mode. No fake errors, no fake disconnects, nothing
    resembling a real terminal failure. Static and corruption are
    obviously *voiced*, never mechanical.
  - **A ready answer** for the inevitable "I found a display bug"
    report.
- **First contact is a nonrenewable resource.** It works exactly once per
  person. Two timing rules: never burn it on real users while it is
  staff-scoped scaffolding, and never light it until the breach is close.
  The whole ladder is a fuse of one to two weeks before the first real
  spawn, not a promise without a date: "glitches are coming" followed by
  months of nothing curdles into a broken feature.

### Offline PvP / ambush (the story engine)
- Attacking sleeping players. Risk and consequence are what make the news
  screen worth reading and the feed worth gossiping about.
- Needs a consent/grief model before launch: level bands, shields after a
  loss, possibly opt-out (see Open questions).

### The arena (the spectacle and the chip sink)
- **Skill lives in preparation, not execution** (the autobattler insight).
  Owners pre-commit a secret fight plan: a stance (small RPS triangle:
  aggressive > cautious > reckless > aggressive) plus a gambit slot or two
  ("open with the big swing", "hold the potion until under 30%"). Plans are
  secret; fight *history* is public. Betting becomes reading people, not
  looking up stats.
- Keep the plan-space small (three stances, a handful of gambits). Fifteen
  knobs make plans unreadable and betting collapses into coinflips; the
  at-a-glance readability of the meta IS the product.
- **Shaped luck:** tune the resolver so the on-paper favorite wins ~65-70%.
  Script drama into the event stream deliberately (crits, near-death rally,
  botched gambit): not to change outcomes, but because the play-by-play
  needs moments people retell.
- **Parimutuel betting, never a bookmaker.** Everyone bets chips into a
  pool, winners split pro-rata, house rakes ~10% and *burns it* (chip sink
  working on every fight). Odds emerge from the crowd; showing the live
  pool split ("70% of chips on mira") provokes contrarians and is itself
  content.
- **Nightly fight card at a fixed hour.** An appointment without
  coordination: present spectators watch the play-by-play land line by
  line, everyone else gets a highlight feed line and the morning news.
  Challenge → announced in feed → betting window (hours) → resolution.
  Rides the existing daily-games deadline/your-turn plumbing.
- **Announcer ghost** on the proven @dealer plumbing, pointed at the fight
  event stream: flavor that doesn't come from a template pool, directly
  attacking line-staleness.
- Fighter side-stakes (both escrow chips, winner takes pot), title fights
  for rank-1 flair.
- Expectation-setting: at ~30 concurrents the card is 2-5 fights a night
  and that's fine. Matchmaking never gates on "enough players": challenges
  are person-to-person, plus maybe one house-arranged match daily between
  willing characters so the card is never empty.

### Bounties
- Pay chips to put a price on someone's character; whoever takes them down
  (ambush or arena) collects a cut, the rest burns. Chip sink and story
  generator in one move: "tom put 10,000 chips on mira's head" is the best
  feed line the system can produce, and it converts idle rich-player wealth
  into drama for everyone else. Bounties funnel targets onto fight cards.

### Seasons (the "what's after the boss" answer)
- Rides the existing monthly leaderboard/awards rails: monthly cycle,
  plaque resets, permanent `profile_awards` for the month's top placements,
  weekly first-slayer flair (champion-flair shape).
- LORD's prestige cycle (kill boss → reset with a mark) is already a season
  mechanic; LORD just never put a calendar on it. The reset is what makes
  the race exist.
- Season cadence is also the content cadence: each season is where
  new-game energy safely lands (a new spawn family, a world event, a
  profession) once the loop has proven people care.

### Economy rules (hard lines)
- **Chips never buy power. Only visibility (cosmetics) and stakes (bets,
  bounties, buy-ins).** A 200k-chip whale buying extra fights or better
  gear kills the game in a week.
- Game-internal gold stays internal. Chips flow *in* as sinks; out only at
  rare milestone awards (boss-slain / champion `profile_awards` + chip
  payouts, the shape NetHack and Lateania already use). Beware building a
  printing press into an already-flooded economy.
- **The Old Signal pays 40,000 chips once a month**, on the Top Chips
  board like every other boss, behind the same monthly rule as every
  milestone on the site: once per mark and at most once every 30 days
  per account (the `deadchannel_old_signal_slain` reward template). The
  climb back is two to three weeks, so a runner who goes straight back
  down meets the lockout: a second mark inside the month is kept, and
  unpaid. That matches Lateania's full
  run (four crowns at 10,000, each at most once every 30 days) on
  purpose: the undercity is the accessible way to the top of the payout
  ladder, five minutes a day and no skill ceiling. The number moves only
  with the rest of that table.

### The retention model (honest version)
- A player burns hot for 2-4 weeks, sees the content, then settles into
  ambient mode: rations in 5 minutes, the occasional spawn tap, keeps the
  badge, reads the news. **Ambient players are fully valuable**: still a
  body to ambush, a name in the arena, a line in the feed. Retired
  characters are content too. Design for that curve, not for infinite
  grind; the treadmill answer (more levels, more tiers, skill trees) is
  expensive and targets players who were leaving anyway.
- Four renewable reasons to log in tomorrow: the ration ritual (floor),
  the monthly season race (ceiling), arena/ambush rivalries (renewable
  middle: other players don't deplete), world beats (authored surprise on
  our clock).

## Phase 2 design pass: the runner (2026-09-02)

Status: **design pass, character only.** What a runner is, what it wears,
what it looks like, and where each of those is seen. The city's screens,
the fight loop beat by beat, the overnight engine, and the wire's voice
are the next passes; this one fixes the data all of them read. Every
number below is the LoGD number as already transcribed in
`late-ssh/src/app/door/greendragon/{data,model}.rs` unless a reason is
stated beside it; the Green Dragon door itself stays untouched.

### The runner in one sentence

A runner is your username with a level, a band, two gear slots, three
daily bars, and a look; there is no second name, no inventory, no points
to allocate, and nothing on it another player cannot see.

### The stat block (LoGD 1:1, renamed)

| On screen | What it is | Number | LoGD source |
|---|---|---|---|
| level | 1 to 15 | exp ladder `EXP_TO_ADVANCE`, the same on every climb | `lib/experience.php` |
| a glyph's pay | bits and exp per kill | LoGD's creature table at 400% bits and 540% exp (`PAY_BITS_PERCENT`, `PAY_EXP_PERCENT`): LoGD paced a season of ten fights a day, this ladder is two to three weeks of five; paying more per kill keeps prices and thresholds LoGD's | creature seeds |
| a drop | exp kept | 65% (`EXP_KEEP_ON_DEATH`), not LoGD's 90%: a few drops on the way up cost a week, the sim's four-week runner | `EXP_KEEP_ON_DEATH` |
| crystals | the rare currency | one kill in twelve leaves one, a bright glyph always; a drop never takes them, a mark and the ledge do | forest gems |
| signal | health | 10 per level, full at the day roll | `HP_PER_LEVEL` |
| attack / defense | what the cards are worth: a strike hits for the attack, a block holds a share of the defense | level + weapon tier / level + armor tier | `battle-skills.php` |
| rations | steps of the road left today | 10 per UTC day, five of them fights | `TURNS_PER_DAY` |
| charge | moves left today | band skill / 3 + 1 per UTC day | specialty uses |
| bits | money on hand | start with 50 | `START_GOLD` |
| stash | money in the city's locker | untouched by death; a tenth kept on the way in, no interest; a mark or the ledge empties it | `bank.php` |
| debt | owed to the bits machine | up to one piece at the level, off the wall; +10% of each loan, once; half of every kill's bits until paid; nothing clears it | `bank.php` borrowing |
| band | tuner, jammer, ghost, or none | chosen on the first descent | specialties |
| band skill | move unlocks | +1 per level gained | specialty points |
| marks | Old Signal kills | permanent; each resets level, gear, and bits, adds +1 attack and defense (cap 5) | dragon kills |

Vocabulary decided here, all passing the screenshot test: **signal** is
health (the Old Signal is the deepest one; "mira's signal dropped" is a
death line and needs no gloss), **bits** is money (runner-up: scrip),
**charge** is what moves spend, **band** is class (runner-up: line; band
because tuner and jammer are radio words and "what band are you" is the
right amount of strange), **marks** is prestige. Attack and defense stay
attack and defense: numbers on a sheet, not fiction.

### Three bars, one clock (health, stamina, mana)

Yes to three pools, and the mapping is exact: signal is health, rations
are stamina, charge is mana. Two rules make them one mental model instead
of three:

- **Only signal moves during play.** Rations and charge only go down;
  nothing during a session refills anything.
- **Nothing regenerates on a timer.** All three refill at the UTC day
  roll, together, and never in between. Timed regeneration is the mobile
  shape ("your stamina is full!"): it turns the ritual into a nag and
  the nag into a reason to resent the game. The fixed reset is the
  promise the ration loop was built on ("tomorrow" is concrete), and
  LoGD ran twenty years on it.

The day roll is lazy: the first touch of the runner row after midnight
UTC rolls it, as one conditional `UPDATE ... WHERE day < $today` (the
glitch-day claim shape from the haunting). No cron, no scheduled reset,
replica-safe by construction, and a runner nobody touches costs nothing.

### Death (decided; closes the open question)

**Signal dropped** means off the wire until the day roll. You still read
the wire and still see the lounge theater; you cannot hit, and the wire
says so when you try. You lose the bits on hand and 35% of your
exp (`EXP_KEEP_ON_DEATH`, 0.65; LoGD's tenth made a drop too cheap to
matter over a month); the stash is untouched, gear is untouched, and so
is the debt.
Punishment as spectatorship, in the exact surface you live in, and it is
visible: **your mark renders as static (`░`) in chat until the roll**,
so the room sees you are down before you tell them. No paid resurrection
in v1: LoGD's graveyard is a chips-buy-power hazard waiting to happen,
and "back tomorrow" is a better story than "paid 200 to skip the
night".

### Bands and moves (the answer to "skills")

**No skill tree.** It fails the design gate outright (you, alone, in a
menu), and it is the treadmill answer to a retention problem the
treadmill does not fix (see "The retention model"). Combat depth is not
the lever and gets no investment beyond the reused curves.

What a runner gets instead is LoGD's specialties, 1:1 in numbers, under
new names: three **bands**, each a ladder of four **moves** unlocked by
band skill and spent from charge. The band is public (a word on the
sheet, a word in every wire line about you: "mira, ghost, level 7"); the
moves are private detail nobody else needs to read.

| Band | Was | Register |
|---|---|---|
| **tuner** | Mystical Powers | works the signal itself: mends, siphons, summons a hand of the medium |
| **jammer** | Dark Arts | noise and corruption: summoned static, curses that cut a foe's attack, wither |
| **ghost** | Thief Skills | unseen: poison, the hidden strike, the backstab |

Rules:

- **Chosen on the first descent into the city, not at join.** LoGD picks
  on the first new day; a join creates a bandless level-1 runner (a real
  LoGD state), and the city has the room to explain three sentences
  that a composer command does not.
- **Switching is allowed** at the city, and the other band's progress is
  benched, not lost (LoGD keeps each path's skill and uses; the port
  already models this). "mira went jammer" is a wire line.
- Move names are build-time content at feed-template quality (a repeated
  flavor line is a bug report). Each must pass the screenshot test; the
  four moves of a band should read as one voice.
- Bands are not arena stances. Stances (phase 4) are a per-fight secret
  plan; the band is who you are. Keeping them apart keeps the arena's
  plan space small.

### Gear: two slots, fifteen tiers

Weapon and armor, tiers 1 to 15, one shared `COST_LADDER` at
`PRICE_PERCENT` (108 bits at tier 1 to 23,287 at tier 15), power equals
tier, 75% trade-in on the piece you hand back. Bought at the city's
armorer with bits, any tier the purse reaches: the price is what keeps
the kit on the level ("The crystal pass"). The blade shop sells the
next tier up for crystals.
Chips never touch gear: this is the hard economy line made concrete. In
LoGD the tier is the item and the name is pure fiction, so the rename is
free and the names carry no balance.

Names (draft, lowercase in the voice's register, final at the city
pass). Tier 0 is bare hands and street clothes. The ladder climbs from
street junk to things made of the medium itself, so the top tiers sound
like broadcast folklore, never hardware:

| Tier | Weapon | Armor |
|---|---|---|
| 1 | bent antenna | thrift coat |
| 2 | box cutter | rain shell |
| 3 | tire iron | padded jacket |
| 4 | rebar club | riot vest |
| 5 | stun baton | foil-lined coat |
| 6 | nail gun | kevlar weave |
| 7 | cable whip | faraday coat |
| 8 | arc torch | lead apron |
| 9 | static knife | static cloak |
| 10 | flicker blade | shielded rig |
| 11 | feedback saw | ghost weave |
| 12 | dead-air saber | dead-channel mantle |
| 13 | burnout lance | blackout plate |
| 14 | channel breaker | white-noise shell |
| 15 | the last broadcast | the test pattern |

(`faraday coat` is the one borderline entry on the screenshot test; swap
it if a non-dev reader stumbles.) Gear names show on the sheet and in
fight and wire lines ("mira's flicker blade"), which is the only reason
they exist.

### The look (the be-seen fuel)

The avatar is **one object at two sizes**: a portrait where there is
room, a mark where a person is one cell. Both are built from pieces, and
pieces are the thing chips buy.

**The portrait.** 5 columns by 3 rows, three slots, one row each: **hood**
(top), **eyes** (middle), **coat** (bottom). Rows stack, so any hood
composes with any coat and the set never needs compatibility rules. The
rack is gated by level: three pieces per slot at level 1, three more
at 4, 7, 10, and 13 (fifteen per slot), free once unlocked and
re-picked at the tailor for nothing, forever. A join assigns a random
level-1 look so the mark exists from the first second. There are no
earned or legendary pieces: a piece only a few can wear becomes the
look everyone chases and then everyone wears. Feats (the Old Signal
kill) earn a badge, not clothes, and no piece carries the Signal's `╬`
on the chest.

**The mark.** One cell: a glyph, rendered in the chat author badge stack
(beside the bonsai glyph, the existing precedent for a game glyph there)
followed by the level, `▚7`, and as the runner's avatar glyph on the
clubhouse floor, where runners become the only patrons who are not the
default glyph. Starter marks are the characters of `MARK_ALPHABET`,
free, so a fresh runner already wears the alphabet the city's fauna is
made of: all of it but the Signal's `╬`, which is the paragon count and
nobody's to wear. Rarer marks are bought. The badge's color is the newest tint the
level opened, and an Old Signal kill shows as `╬N` after the level
(`▚3╬2`): proof no chip can buy, so the room learns to read it.

**Pieces come in two kinds, and the look tells the story:**

- **Bought** pieces: chips, at the tailor in the city, permanent (never
  rented: the shop's lesson is that permanent and visible sells, and the
  rental treadmill is what made effects a moment). The tailor's rack
  rotates by season and a piece that leaves the rack never returns, so
  a look dates you the way a jersey does.
- **Level** pieces: the tailor's rack opens by level, three per slot
  every three levels, so the look says how far down you have been.
  There are no earned pieces: a piece only a few can wear becomes the
  look everyone chases and then everyone wears. Milestones (the Old
  Signal kill, a season placement, later the arena title) earn badges,
  not clothes.

Because the piece set is closed, a look is legible to anyone who has
learned it: this coat says "was here in season one", that tint says
"level ten", and the badge beside the name says "did the thing". Both
are status; both are why you look.

**Signal corrupts the look.** The portrait renders with cells replaced by
static in proportion to missing signal (the haunting's `glitched_name`
machinery, pointed at a 5x3 grid): a runner at 3/40 looks half dead on
their card, and a dropped signal turns the mark to `░`. Health becomes
something other people see without a number.

**Where the look is seen** (the design gate, answered per surface):

| Surface | Size | Who sees it |
|---|---|---|
| chat author line | mark + level | everyone in the room |
| clubhouse floor | mark | everyone on the floor |
| profile card (`p`, `/profile @user`) | badge + portrait + poster | anyone who looks |
| web `/profiles/{slug}` | poster (the portrait is not drawn there) | the whole internet: the brag that leaves the terminal |
| #deadchannel messages | portrait in a 3-row gutter beside every runner's message | runners only; the wire is the game's own room, so the face rides every message there (decided 2026-09-02) |
| the wire | portrait as a three-line message | runners; printed by the game on a level gained and on an Old Signal kill, the two moments worth a picture |
| the fight panel (later) | two portraits facing | whoever is watching |

**Tackled: "show the avatar in chat."** One chat row cannot hold a face,
and a face beside every message in #lounge would be wallpaper by lunch
and would break the chat-stays-chat rule the game lives under. The mark
is the face's signature and the lure to press `p`; the portrait lives
where there is room. **The one exception is #deadchannel itself**
(decided 2026-09-02): the wire is the game's own room, every author
there is a runner, and the message list reserves a small gutter on the
right where the author's portrait sits beside their message. Only
there, never in any other room, and never a frame or border around the
message (that is the theater leaking into content, which the haunting
rules forbid for the same reason).

**Visibility rule (decided).** The mark and the sheet are public,
civilians included. Only the theater is runner-only; the status never
is. This is exactly the half-conversation the three-surfaces design
wants: "what is the little square next to your name" is the question
that sends someone to fill their bio. Cosmetics are the shop's one
proven category; hiding them from the room would hide the product.

**Portrait sketches (2026-09-02).** The register is decided from these:
dense, symmetric, made of the medium, no limbs (slashes as arms read as
a stick figure and were rejected). Every row is five cells; a portrait
is three rows stacked.

The voice's family, the operators, and the fauna:

```
afterglow   operator    antenna     crowned     heavy hood   dead air
  ╬═╬         ┼─┼         ╫╫╫       ▚▞▚▞▚        ▗███▖         ▀▀▀
 ▐◈ ◈▌       ▐■ ■▌       ▐◉ ◉▌     ▐◈ ◈▌        ▐◈ ▪▌        ▐▬▬▬▌
  ▟▓▙         ▐▓▌         ▟█▙       ▟▓▙          ▟▓▙          ▟░▙
```

The bands and the street looks:

```
ghost       visor       static      the glyph   tuner       jammer
  ░▒░         ▄▄▄         ▚▞▚         ▝▀▘        ╪═╪         ▙▄▟
  ◌ ◌        ▐═══▌       ▐● ●▌       ▐▚ ▞▌      ▐○ ○▌       ▐╳ ╳▌
  ▒░▒         ▟█▙         ▟▓▙         ▟╬▙        ▟═▙         ▟▒▙
```

What the sketches decided:

- **The coat's center cell is the emblem.** `▟╬▙`, `▟═▙`, `▟▓▙` are one
  coat with a different chest; emblems are the cheapest way to grow the
  catalog. The Signal's `╬` is kept off every chest: it belongs to the
  boss, not to a coat.
- **Static shades inside a piece mean "half in the city already."** The
  ghost band's pieces mix `░▒▓` into themselves, so the corruption effect
  and the fashion speak one visual language and a wound never reads as
  a bug.
- **Corruption is a render effect, never pieces.** The same runner at
  full, half, low, and dropped signal:

```
  ╬═╬       ╬░╬       ░═░       ░░░
 ▐◈ ◈▌     ▐◈ ░▌     ░◈ ░░      ░░░
  ▟▓▙       ▟▓░       ░░▙       ░░░
```

- **One tint per piece, never per cell**, from a closed palette of about
  seven (static grey, amber, phosphor green, cyan, magenta, red, white),
  opened by level. No earned tint on the face: gold stays out of the
  palette. **The Old Signal mark opens every colour on the poster, and
  only there**: without a mark the poster's brush holds the seven tints
  (all of them, whatever the level), with one it mixes any colour. The
  face keeps its seven; a feat still earns a badge, never clothes. Two people in the same three
  pieces and different tints already look different, so the catalog
  multiplies without more art. The wire prints portraits in plain text
  (chat bodies carry no color and IRC would need color codes); the
  profile card, the #deadchannel gutter, and the fight panel paint them.
- **The face is composed, never drawn.** No freehand cells in a
  portrait. A closed piece set is what makes a look legible ("that coat
  is season one") at one cell and in a gutter beside every message, and
  it is also the only thing between the tailor and a room full of ASCII
  dicks. Building a face is picking a hood, eyes, a coat, and a tint for
  each. That is the whole of the tailor's editor.
- **The poster is the one free-painted surface.** A 32 by 12 picture,
  painted at PRINTS (a shop on the street by the tailor, free) and hung
  on the profile beside the face, in the terminal and on the web. It is
  profile-sized and lives only there: never in the chat, the wire, the
  street, or the fight, so the legibility rule above stays the face's.
  It is moderated the way the Artboard is: a moderator takes one down
  (`/mod deadchannel remove-poster`), and its owner burns it at PRINTS.
  A runner without one shows the test card, seven bars in the seven
  tints. The name is poster on purpose: never "mark" (taken twice),
  "tag" (showcases wear hashtags on the same screen) or "card" (the
  fight's word).
- **Glyph width is the real risk.** Box drawing and block elements are
  single width everywhere; shapes like `◉ ◈ ◔ ◌` are ambiguous width
  and render double wide in some terminals and fonts, which would tear
  the portrait. The piece alphabet is a tested closed set and a test
  asserts every row is exactly five single-width cells; emoji are out
  entirely.

**The data model (decided 2026-09-02):** art in code, ownership in the
database, the way the door keeps its ladders in `data.rs`.

- **Pieces are a Rust const table**, one entry per piece: a code, its
  slot, the five-cell row, and the level that opens it.
  The width test above runs over this table, so a bad glyph fails the
  build instead of someone's card.
- **A shop SKU references the piece code**; a catalog migration per rack
  in the existing `ON CONFLICT (sku)` shape, ownership in
  `user_purchases`. Level pieces have no SKU at all, so they cannot be
  sold by accident.
- **The look is one JSONB column on the runner row**, parsed at load into
  a typed struct and rejected loudly on an unknown code (the boundary
  rule the user settings already follow):

```json
{
  "hood": {"piece": "hood.cross", "tint": "amber"},
  "eyes": {"piece": "eyes.gem",   "tint": "white"},
  "coat": {"piece": "coat.heavy", "tint": "static"},
  "mark": {"glyph": "▚"}
}
```

- **Rendering is one pure function**: look plus signal fraction in, three
  styled rows out. Corruption is applied there, seeded by user id and
  the UTC day, so a wound looks the same all day instead of shimmering
  every frame.

**Pricing** (placeholders, design review; every purchase burned whole, see
"Shop rules the game inherits" below):

| Piece | Chips |
|---|---|
| starter piece or starter mark | free |
| common piece | 2,000 |
| rare piece | 10,000 |
| rare mark | 25,000 |

Looks are deadchannel's chip sink from day one, before the arena or a
single bounty exists.

### The sheet (what the profile card shows)

For a runner reading a runner's card, beside the ordinary profile: the
badge (mark, level, and marks), the portrait wounded by the missing
signal, and the poster. The rest of the sheet (signal, exp, bits, the
kit, the tally) stays on the street, where the strip and the Night City
card carry it for the runner themself; the stash stays private. A
civilian reading a runner's card sees nothing game-related but the
poster, and only once one with ink hangs: the picture alone under a
plain `poster` heading, no face, no badge. The test card never leaves
the door.

Titles by marks (LoGD's dragon-kill titles, one neutral name per rung,
build-time content) live on the sheet and in wire lines, **never in the
chat title slot**: the shop rents that slot for 1,000 a day and a free
runner title would undercut it. The mark is the runner's chat presence;
that is enough.

### What a runner is not (decisions)

- No skill tree. Bands and their four-move ladders are the whole of it.
- No charm, no flirting stat, no mounts, no mercenaries, no
  companions in v1. (Companions as an earned fourth portrait slot is a
  season idea, not a v1 idea.) *Amended 2026-10-04:* gems came back as
  crystals ("The crystal pass"); the rest stands.
- No timed regeneration of anything.
- No inventory. Two slots, one item each, the tier is the item.
- No point allocation on a level gained: a level is a level (LoGD gives
  flat HP and attack/defense per level, and it was never boring for the
  lack of a stat screen).
- No character name. The runner is you; one identity system.
- No paid resurrection.
- No chips anywhere near power: gear is bits only, looks are chips only,
  and the two wallets never convert.

### Persistence (the row)

`deadchannel_runners`, one row per user (`user_id` unique), id UUID v7.
Columns: level, exp, signal, weapon_tier, armor_tier, bits, stash, debt,
rations_left, charge_left, day (the UTC date of the last roll), band,
band_skill, the benched band progress, alive, marks, peak_level, and the look as
four piece codes (hood, eyes, coat, mark). All data ops in one late-core
model, the multi-replica rule throughout: the day roll and every spend
are conditional claims on the row (`WHERE day < $today`, `WHERE
rations_left > 0 ... RETURNING`), so several replicas and two devices of
one person always agree. The invited join creates the row with a random
starter look and no band. Leaving #deadchannel never deletes it: the row
carries a `left_at` stamp, so the gate shuts and the portrait goes dark
while the character (its look, and everything phase 2 grows beside it)
waits for an invited rejoin, which clears the stamp and hands back the
same face. Piece ownership rides `user_purchases` with a
new catalog category; the mark reaches the chat author line through the
existing chat label query, never a second directory.

### Shop rules the game inherits

The chip-sink roadmap that built the Shop (rentals, gild, burn
milestones, pot, door payouts, the round) is finished and its doc is gone
(2026-09-03); its ideas that never shipped are dropped. The rules it ran
on still bind every piece, band, and ration the city sells:

- **Chips never buy power.** Only visibility (pieces, tints, the mark) and
  stakes. No purchase changes a fight's outcome.
- **Every chip movement is a named `ChipMove` variant** in
  `late-core/src/models/chips.rs`. Never reuse `ShopPurchase` or `Credit`
  for a new mechanic.
- **Burns are the gap between a debit and a credit.** No house wallet, no
  chips in limbo. A purchase burned whole is a debit and nothing else.
- **One wallet, one identity system.** Ownership rides `user_purchases`;
  name-adjacent visuals ride the existing flair pipeline or the chat label
  query. Never a second directory, never a second wallet.
- **Catalog edits are migrations** (`ON CONFLICT (sku) DO UPDATE`). Retire
  SKUs with `active = false`, never delete: purchase history keeps them.
- **Replica-safe.** Anything drawn or settled by a sweeper claims its row
  with `UPDATE ... WHERE status = 'open' RETURNING *`, so exactly one
  replica wins.
- **Prices sit in one price band with the Shop.** A completionist arcade
  day is about 2,000 chips; rentals price against that day, and the month
  tier is 40x the day tier.
- **Spectator side bets on fights** (the arena, phase 4) were parked in
  the shop roadmap for the game to own; the pot's parimutuel shape is the
  engine to copy when they come.

### The ladder above (brief; the next pass names it)

Fourteen **operators** hold levels 2 to 15 (LoGD master stats: attack
2L, defense 2L, signal 11L), each an old voice on the wire with a name
and a line, beaten once per level to climb. Level 15 opens the **Old
Signal**; putting it down leaves a mark and resets the climb (see
"Marks: the reset"), and is the season loop's engine. Names and copy
belong to the city pass.

### Marks: the reset (decided)

Classic LoGD, with Diablo's paragon feel: the climb resets, the status
never does.

- **The gate.** At level 15 with the exp to leave it (`exp_to_seek`, the
  last rung of the curve), the next step into the screen meets the Old
  Signal instead of a glyph. A dropped signal against it costs what any
  drop costs, and the exp lost usually puts the gate a day or two of
  glyphs away again.
- **The numbers.** 300 signal, 35 attack, 22 defense, tuned for the
  round, the drafted deck, and the hit ramp, which reaches the boss too
  (ten signal is the finer knob to finish on), not LoGD's dragon (300 /
  45 / 25, numbers for an exchange loop). From the top of the wall a first kill lands
  about one try in two on the `Auto` key and nine in ten for a runner
  reading the hand, whatever was drafted; a glass of static on ice makes
  the key near sure. Held by the arena's contract for every build
  (`fight/BALANCE.md`). Revisit when the bands ship.
- **What the kill takes:** level back to 1, exp to 0, weapon and armor to
  tier 0, bits to the starting 50, the locker emptied, the crystals gone. The climb is a
  real climb again, and nothing saved for it carries over.
- **What it keeps:** the peak level (the tailor's rack stays open), the
  look, the badges, the kill count, today's rations, the debt, and the
  inks (INK below: the one purchase made for the climbs after this one).
- **What it gives:** a mark. Marks are the paragon number, shown behind
  the Signal's glyph in the badge (`▚3╬2`); each adds +1 attack and +1
  defense up to a cap of five (the second climb drops less, a veteran
  never outgrows the room) and climbs the title ladder (placeholder copy: heard, tuned, carrier, broadcast, old
  voice). The first kill grants the rankless `SIG` profile badge. A kill
  pays 40,000 chips, at most once every 30 days: the one milestone payout
  (see "Economy rules"), and the only place bits ever turn into chips. A
  second mark inside the month is kept all the same, unpaid. The payout is
  a debt on the row until the house answers: a grant that fails is retried
  on the next step or connect, never lost with the mark.
- **A mark never taxes the ladder.** LoGD scaled every exp threshold by
  the dragon kills (a quarter of level times a hundred per kill), a brake
  on stats that bought more forest fights a day. Here five fights a day
  pay a fixed exp, so the mark bonus buys no pace, only fewer drops, and
  scaling the ladder would be a day's tax on a veteran reader with
  nothing paying it back (`fight/BALANCE.md`, "The second climb is a day quicker"). The
  ladder is the same on every climb.
- **A mark empties the stash** (decided with the money pass below): a
  full locker waiting at level 1 would make the second climb a shopping
  trip.

### Build order for this phase

1. The runner row, created by the invited join with a random starter
   look (pieces and tints), and the portrait in the #deadchannel
   message gutter. The room stops being empty and the be-seen surface
   exists before a single fight does. Then the sheet on the profile
   card, the mark and level in the chat badge stack and on the
   clubhouse floor.
2. The day roll and the three bars on the row (claims), with signal
   corrupting the portrait and the dropped-signal mark.
3. The city pass: the tailor (looks, chips), the armorer (gear, bits),
   the locker, the band choice, the ration ritual against glyphs.
4. Piece catalog v1: starter sets, the first rack, the first earned
   pieces.

## The city pass: the street (2026-09-18)

Status: **built, art only, under the clubhouse.** The night city exists
(`late-ssh/src/app/deadchannel/city/`, see `city/CONTEXT.md` beside this
file). It is the undercity: `0` is the clubhouse, `0` again goes down,
runners only (2026-09-19; it was a dedicated page `7` for a day). Two art
registers are built and one is still to be chosen. Decisions this pass
fixed:

- **One glyph per person, in either register.** The runner walks the
  street as its mark (the one-cell avatar decided in the phase 2 pass).
  The clubhouse's three-row figures were considered and rejected for the
  city: at that zoom a terminal shows two shopfronts.
- **Two registers to choose between (2026-09-19).** The first pass drew
  the street front-on, Rangedrifter-style: multi-cell facades, carts,
  a skyline. It read as a plaza: symmetrical, wide, no corridors. The
  second is pure Dwarf Fortress: top-down, one tile per thing, nothing
  drawn larger than a cell. A side street four tiles wide that doglegs,
  alleys one to three wide, rooms you walk into, stalls of five tiles,
  a ledge over the drop, and room on the floor for cats and NPCs later.
  **Tiles won**, the same day: it went long (440 columns, three legs, a
  canal, a back lane), gained walkers pacing the street, and the drawn
  one left the live script (git history has it).
- **Blade Runner, not cyberpunk.** Dark, wet, few strong light sources,
  warm sodium against cold neon, everything else in silhouette. Not
  saturated everywhere: terminal cells cannot blend, so color on every
  cell reads as noise. So the street is lit: every lamp, sign, doorway
  and window is a light source with falloff stopped by walls, the
  street fades to black with distance, rooms are dark until you are at
  the door, walls throw shadows, rain shows only in light. And the city
  has **its own palette**: it does not follow the person's theme, not
  even for the background or the overlay text. A hundred palettes
  cannot all be lit well; one look, tuned once.
- **Alive without state.** The street's extras, the people pacing it,
  the cats, the rats, the rain, the searchlight, are all pure functions
  of the tick. Nothing moves that could desync across replicas, nothing
  is persisted. Real NPCs and cats with behavior come later; the walkers
  are the placeholder that makes the street read as inhabited now.
- **The street is one block.** Stairs down, the armorer, the tailor, the
  lockers, bands, the bar, the screen, patch; carts and stalls against
  the walls; the board and the bits machine; the railing and the lower
  city's lights; the way up to the wire in a gap of the rail, where you
  arrive and where you leave. The tile register adds what has no
  function, on purpose: two tenements, a lockup with a guard, a pawn shop
  with its shutter down and its sign still burning, a motel called
  SLEEP, a hidden court with a shrine. The map is generated from stamps
  (`scripts/gen_city_map.py`), never hand-drawn, so it can grow a second
  block without redrawing the first.
- **Names.** The street sign reads `STATIC ROW`; the bar is `DEAD AIR`
  (the signal is warm in here); repairs are `PATCH`; the giant screen has
  no sign and needs none. All pass the screenshot test. Banners in the
  glyph alphabet hang off the buildings: the city's own script, and
  nobody can read it, which is the point.
- **No function behind anything yet, and the panels say so.** Every shop
  opens and shows its real catalog (the fifteen gear tiers at LoGD prices,
  the rack cut to the runner's peak level with the portrait in the mirror, the
  three bands) under a line in the voice saying the till is not open. The
  street answers Enter at a cart with a line from a small pool. Placeholder
  copy, design review pending: the draft **move names** (tuner: retune,
  siphon, carrier, clear channel; jammer: hiss, jam, wither, blackout;
  ghost: smear, from behind, unseen, vanish), the board's four notices, the
  bar's drink list, the reader's lines (which point at the haunting).
- **Shared, nothing timed.** Every runner who went down this session
  stands on the street until they log out, lit while looking and dim while
  on another page (city/CONTEXT.md). No spawns, no clock. The screen's
  static and the rain are render-only ambience.

Done since: the signs smear into the wet ground, a car runs the street
with its headlights ahead of it, the monorail crosses the sky,
billboards cycle the glyph script, rain splashes on the puddles, and at
the railing Enter looks over the ledge at the lower city (a half-block
perspective picture, the showpiece). The screen is the forest (the
fight pass, next section). The armorer's till trades and the tailor's
mirror edits the look (pick, not draw: rows, racks, tints, the mark, the
join's dice again; the rack gated by level, free once unlocked). Still to come on the
street: the locker, the band choice.

## The fight pass: where the ration goes (2026-09-24)

Status: **built as an experiment**
(`late-ssh/src/app/deadchannel/fight/`, `fight/CONTEXT.md` beside this
file). The question was where the daily fights happen and how anyone
sees them. The three surfaces already answered half of it (the ration
ritual is the city's, the wire is the log); this pass fixed the shape:

- **The forest is the static at the end of Static Row.** The screen
  closes the street as three tiles of static, and the whisper already
  taught that static is where glyphs come from. Enter there spends a
  ration. A fight only happens when you ask for it, so the city rule
  holds: nothing there can be missed. No glyphs wandering the tiles: a
  street worth standing in is exactly the failure the door-ceiling
  diagnosis names, and the LoGD numbers are an exchange loop, not a
  roguelike.
- **The fight is a panel over the street, not a place.** Two five-by-three
  portraits facing, yours and the glyph's, the exchange line by line in
  the announcer's voice, three keys. The ASCII drama is the two faces
  corrupting to static as signal drops (the wound renderer from "The
  look", pointed at both). Five exchanges, twenty seconds, ten rations in
  five minutes. The Old Signal is the exception, and the "diegetic
  spectacle" line above made concrete: its scene takes the whole screen
  in red, the empty rows fill with static, the frame's border loses
  cells to static and the box shudders a column from frame to frame
  while it broadcasts, and everything goes still once it is down. One
  render function, no art team, nothing to explain.
- **Interactive like LORD, state on the row.** Attack, run (bands and
  their moves come with the band choice). Each key is one transaction on
  the locked runner row with the fight as a JSON column, so a dropped
  session or a second device finds the same fight waiting; the ration was
  spent when it started. Auto-resolving the whole fight in one claim with
  a standing "bail under 30%" gambit (the arena's preparation idea) was
  the thinner alternative and was passed over: `run` as a live decision
  is what makes a forest a forest. The door's pure resolver is imported,
  not copied; the door stays untouched.
- **The wire sees the news, never the play-by-play.** Ten fights times
  ten runners times five lines drowns the room under human chat, and
  LORD's news screen never listed forest fights either. The wire gets a
  dropped signal and a level gained (with the face); kills, rounds, and
  runs post nothing. This tightens "every spawn and kill" above: every
  *result worth a story*, as messages, as they happen.
- **The fauna is one glyph per level,** fifteen of them, from the
  flicker (barely there) to the interference (from somewhere below), each
  a portrait in the runner's own format so a fight is two faces in one
  register. Names, arrival lines, and the drop lines are placeholder
  copy at feed-template standards, design review pending with the rest.
- **Levels climb on exp in the fight, for now.** The operators are the
  design (beaten once per level); until they exist this is the one
  stated deviation, so the runner is not level 1 forever. It can carry a
  runner into a glyph their gear cannot beat; the step down (the money
  pass, below) is the way back.
- **The armorer's till is open.** The first bits sink, and the LoGD one:
  a tier above what you carry, 75% back on the piece you hand in, no
  credit. It runs through the fight's command path on the locked row
  (one writer per row) rather than a second service, and the answer is
  the armorer's line in the panel, not a wire post: a purchase is the
  runner's business, and the piece does its own talking in the hit line.
  The wall is a cursor and two keys because a numbered list of thirty
  items is a menu, and the city is not menus. Only up, never down: a
  runner selling their blade for cash is a LoGD loophole, not a scene.

- **The tailor's mirror is the look's editor.** One write per `wear`,
  no lock (a look is one value, never a sum, so two devices dressing at
  once simply race and the last one is the face), through the same
  change trigger the join uses, so every surface that paints the look
  follows on the directory refresh. Nothing posts to the wire: the new
  face rides the runner's next message there, which is the be-seen fuel
  doing its own work. The rack is a window of up to five around the worn
  piece rather than the whole row (the whole rack, once, while it is
  shorter), so the panel fits eighty columns and the eye stays on the
  piece.

The exchange loop above (attack, run, the door's resolver) was the
placeholder, and "The road pass" has replaced it: a step into the static
is a step down the day's road, and a fight is a hand of cards. What this
section fixed still stands under it: the fight as a panel over the
street, the row as the fight, the Old Signal taking the screen, the
wire hearing the news and never the play-by-play, one glyph a level, the
armorer's till, and the tailor's mirror.

## The money pass: the step down, the locker, the machine, the ledge

Status: **built** (`fight/` and `city/`,
`fight/MONEY.md`). The question was a real one: a
runner walked past the armorer, levelled on exp into the hiss with bare
hands, dropped, and stood at level 2 with no bits and a fight they win
three times in a hundred. LoGD never locks there, because promotion is a
choice (the master), you can go slumming, and the bank keeps your gold.
Auto-levelling took the first away, so the rest had to exist, and each
is harder than LoGD's on purpose: this game should cost more than the
one it borrowed from.

- **The picker before every step in.** `f` does not start a fight: it
  shows the sheet and what waits, each glyph with its numbers, pay, and
  a threat word (easy, even, risky, grim) that is the fight simulated to
  the end from where you stand. LoGD's master told you after the fact
  that you were not ready; the picker tells you before. A fight already
  waiting skips it. *Amended 2026-10-06:* the picker is the road now
  ("The road pass"): the same sheet and the same warning under the day's
  map, for whichever node the cursor is on.
- **The step down (`g`).** The glyph a level below, at half its pay
  (LoGD's slumming pays in full). A way out of a fight you cannot win,
  never a better farm than the fair one.
- **The lockers.** The stash: a drop never reaches it, a tenth of every
  deposit is the locker's (LoGD's bank is free and pays interest), out is
  free, all or nothing. It is only worth anything
  because it is a walk away: bits earned in a fight are on you until
  you carry them there, which keeps "one more fight or bank it" a real
  question.
- **The bits machine.** The machine that hums on the street lends: the
  price of one piece at the level, read off the armorer's wall, a tenth
  of the loan added to the debt once when it pays out, half of every
  kill's bits taken until it is square, and nothing clears it but
  paying. The blade now, about two levels of garnish later: one piece
  ahead for a tenth of its price, and a piece is safe from a crossing
  where bits on hand are not. No daily rate: a day roll is any touch on the
  row, a connect included, so interest at the roll would bill a runner
  for days they never fought and compound past anything the garnish
  could pay. The debt only goes down, and playing pays it.
- **The ledge.** Two presses of `r` over the drop start the runner over:
  level 1, bare hands, empty pockets and locker. The marks, the peak, the
  kills, the face, and the debt come down too, no starting bits, and not
  with the signal down, so it is never loan forgiveness, a bit farm, or a
  way back on the wire before the roll. (The crystals go too.) The wire hears it, so a runner
  with nothing to lose is refused: the fall is not a free line to post.
- **The operators stay unbuilt.** The step down and the machine answer
  the lock from below, for a fraction of fourteen named characters, and
  the road pass may replace the exchange loop they would gate. If the
  climb reads too soft once staff have played this, the operators are
  the cleanest way to make it harder.

## The crystal pass: the wall's price, the bright glyph, and something to want (2026-10-04)

Status: **built** (`fight/`, `city/`,
`fight/CRYSTALS.md`). A week of staff play asked two questions at once.
A level 8 runner held the whole level 15 kit, both pieces, with bits to
spare: the armorer was finished half way up the ladder. And with the kit
done, a day was ten identical presses of the same key. LoGD answered the
second with gems: a small chance of something special in every forest
fight, spent on things gold could not buy. Both answers are in:

- **The wall costs what a level pays.** The first cut gated the wall (a
  tier a level) and was thrown out the same day: a gate makes the
  reading come out right without making the game right, and hides the
  number that was wrong. The number was the price. Under triple pay,
  LoGD's ladder let a level buy two to four tiers. The wall now asks
  225% of the ladder, at which a level's kills pay for about its own
  pair of pieces, and patch asks half a bit a point, because at the old
  patch price a runner one tier behind spent on patch what the next
  tier needed and never caught up (`fight/BALANCE.md`, the sweep). The
  careful runner now fights every level in that level's kit and wears
  the top one at 15; gear takes over half the bits earned, patch under
  a quarter. Nothing stops a rich runner buying ahead, but the wall
  asks half as much again for every tier a piece would sit above the
  level (`PRICE_LEAD_PERCENT`): at a flat price the bright glyph's double
  bits buy the keen runner three tiers over the level by the median
  climb, and at three over nothing on the road is a fight. The trade-in
  is read off the ladder, so the premium does not come back.
- **Crystals.** One kill in twelve of the glyph of your level leaves
  one. Rare enough to be a moment, common enough that a week holds a
  few. They are the one thing a dropped signal does not take (LoGD's
  gems survived death too): losing the purse is the cost of a drop,
  losing the rare thing would make nobody carry it. A mark and the
  ledge take them with everything else.
- **The bright glyph.** Two steps of every day have a bright one waiting
  behind them: the glyph of your level burning harder, for double the
  bits and a certain crystal. The picker shows it with its threat word
  like any other offer, so it is a choice and never an ambush, and it
  is for that step only. The two steps come from the date alone, the
  same for every runner (the Le Word lesson below: one object a day for
  the room to compare, "the bright one is on six today"), which also
  means no column and no reroll. *Amended 2026-10-06:* they are two
  nodes of the day's road now, one lane each, on the map from the first
  step: walked to, or walked around. It pays the plain glyph's exp on
  purpose: the pace of the climb belongs to the rations, and a second
  way to level faster would have to be balanced against the first.
  From the wall's kit it is about a coin toss; one thing a crystal buys
  makes it a fight to take. *Amended 2026-10-06:* in the round it is a
  fight to read: near sure for a runner playing the hand, a real risk
  on the `Auto` key, and most of a signal either way. Its edge is a
  share of the level (half the level in attack, rounded up, and the
  plain glyph's defense), not of the glyph's own numbers: a percentage
  rounded up would double the flicker and add a sixth at the top, a wall
  on day one and nothing by level 10. It is the same step up all the
  way, and read sharp it is meant to go down about three times in four,
  never nine in ten.
- **One patch a day.** The signal is a budget of two bars a day: the one
  the roll fills and the one patch buys, spent when the runner says so.
  Patch at any time, a bit a point, measures as a careful runner who
  patches before every fight, never runs, never drops, and pays three
  percent of its bits for it: the day has no attrition and the road's
  five fights are five separate full-signal fights. A rising price was the other way, and a
  runner with seventy thousand idle bits buys through any price; a
  count cannot be bought. It is a wall by the balance manual's rule, and
  the rule's reason (a wall hides a wrong number) does not hold here:
  the number was tried. The day keeps the grammar it had: ten rations,
  one glass, two brights, one patch. The siphon is in every deck from
  the first step, the one heal between the patch and the roll, and the
  level 3 draft asks jab or brace (a free hit or a free guard). The threat word reads the sheet as it stands, so the same
  bright glyph reads easy at a full bar and grim at a third: the word
  gets its second life for free.
- **The fight scales up.** Everything in a round is linear in the level
  (attack and defense are level plus tier, the table is a line), so
  left alone the fight at 15 is the fight at 5 with bigger numbers, and
  only the runner gains cards on the way up. Two numbers break the line on
  purpose: a glyph's hit climbs a few points a level
  (`HIT_RAMP_PERCENT`), and its noise throws one more static card every
  few levels (`NOISE_LEVEL_STEP`), so the deck the glyph corrupts keeps
  pace with the deck the runner builds.
- **The blade shop prices the lead.** Three crystals for a piece at or
  under the level, two more a tier past it. At a flat three, the two
  crystals a day the bright glyphs pay buy four tiers over the level by
  level 9 and the whole wall at 11, and at four tiers over nothing on
  the road is a fight. The keen runner's kit is held to the same band
  as the careful one's.
- **Dead Air pours.** A glass for a crystal, one a day, gone at the
  roll: attack, defense, or the signal's bars. The consumable sink, and
  the reason to walk into the bar. The prepared runner's move is to
  save one for the Old Signal (two tries in five dry, a little better
  than even with a glass).
- **Dead Air pours a card.** Three of the six on the menu are pours: a
  surge, a burn, or a mute in every deck dealt today, for the same
  crystal and the same one slot. A glass is a point on the sheet and
  reads as noise next to a tier of gear; a pour is a decision made
  looking at the road (a surge for the bright glyph, a burn for a day of
  noise glyphs, a mute for a heavy hitter), which is what the bar
  lacked. A pour is never a trap: the arena holds that none costs the
  key more than the dice against the bright glyph (a wipe did, poured
  into a clean deck, so squelch is a burn). The three stat glasses
  stay; they are the Old Signal's.
- **INK: the needle.** The INK sign is lit. A draft inked for ten
  crystals is both of its cards: the pick goes in as always and the
  other option comes in beside it, from the draft's level on, in this
  climb and every one after. Marks pay the sheet (+1 attack and defense
  each, capped); ink pays the deck. An ink is the one thing a climb's
  crystals buy that the mark does not take back, so the choice is this
  climb (a blade now, a glass tonight) against every climb after. The
  needle takes one draft for every mark held, and one more: a first
  climb inks one, a mark opens the next, four in all, and only a draft
  the climb has reached: an ink that pays nothing yet is a trap. Not stats: a
  second system paying the number the mark already pays would be the
  mark done twice. Measured on the key, where the days a drop costs
  are the only days a wider deck can save: the second climb marks a day
  sooner than the first; with every draft inked, four days sooner,
  which is the careful reader's first climb. The gate moves seven
  points on the key with every draft inked (57% to 64%).
- **The blade shop takes the other wallet.** The next tier up from what
  a slot carries, for three crystals and no bits. The standing sink:
  three crystals is a few days' luck, and what they buy grows with the
  climb, so the choice between a glass tonight and a piece later is a
  real one.
- **Shops are the game, the street is flavor.** A runner could not tell
  a shop that mattered from a painted wall: every sign burned alike, the
  loan lived in a machine at the far end, crystal gear on a cart, and
  the working shops were bunched at the west end. Now everything that
  spends or earns is inside a lit shop, placed by how often it is
  needed: the armorer and the blade shop in the middle, patch and Dead
  Air beside them, the lockers at the wire stairs, loans toward the
  screen, the tailor out west. A shop with nothing in it yet keeps its
  sign barely on, in its own color, so the street still reads as lived
  in (MARKET, SHRINE, PAWN, BATHS, BANDS, SLEEP, VIDS), and says
  "not open yet" at the door. They get lit one at a time, and a sign
  coming on is news; INK (which was CLINIC and read as a second patch)
  is the first one lit, for the needle, and RING, beside the blade
  shop, the next, for the ring ("The arena pass").
  Stalls and carts stay as flavor and, later, small bonuses.
- **Not mounts, not mercenaries.** LoGD spent gems on a horse (more
  forest fights) and hired swords (a second attacker). More fights a day
  breaks the ten-minute ritual, and a companion is a second combat
  system; neither is here. A glass and one tier of gear are numbers the
  sheet already has; a pour and an ink are cards the deck already has.
- **The balance is measured.** `fight/arena.rs` plays every matchup and
  four whole climbs through the real machine under any set of numbers
  (`data::Rules`), and one contract holds every target as a band
  (`fight/BALANCE.md`): the pace of the careful and reckless runners,
  the kit tracking the level, where the bits go, the fair fight easy and
  the bright one a coin toss, a glass that helps against the Old Signal
  without handing it over, and the whole crystal pass worth days, not
  weeks (the runner who plays all of it marks about two days ahead of
  the one who plays none). The drop keeps 65% of the exp, down from 70,
  to hold the reckless runner at four weeks.

What this pass leaves for the next: the board's standing orders are the
natural third crystal source ("put down three bright ones this week"),
and the reader, who already talks about the static, is the natural place
to ask which steps are bright tomorrow.

## The road pass: the daily run, the hand, and being seen (2026-09-24)

Status: **the round and the road are built**
(2026-10-06; `fight/cards.rs`, `fight/road.rs`, `fight/policy.rs`,
`fight/CONTEXT.md`, measured in `fight/BALANCE.md`). The level colors
were built earlier. Ambush is built ("The crossing pass"), the arena
as the ring ("The arena pass"); bounties are decided, not built. "As
built" below says where the code differs from what this section
decided, and why. A design conversation after the fight,
the armorer, and the tailor landed. Three threads: what the game must
give people (visibility, ten times what the bonsai and the arcade give),
what to do about PvP at forty people, and what the fight itself should
be once it stops being LoGD.

### The lesson of Le Word

The arcade's runaway game is Le Word, and it is not because it is the
best puzzle. It has five things at once that nothing else here has all
of, and every one of them maps onto the diagnosis at the top of this
file:

- **Short and bounded.** Two minutes, six guesses, over. It cannot be
  ground and it cannot eat an evening from people who are here to vibe
  with music on. Sudoku asks twenty minutes of attention and gets it
  from almost nobody.
- **Everyone plays the same object.** One global word. Two people who
  have played have something to say that nobody else can decode until
  they have played too. Personal boards are a fact about you; a shared
  board is a thing for the room.
- **The share card is a story without a legend.** The grid shows luck,
  skill, the near miss, the panic on row five, and yours differs from
  mine in a way that invites comparison.
- **Failing is content.** A 6/6 or an X is a better post than a 3/6.
  Games where failure is silent produce fewer posts than games where
  failure is a picture.
- **No skill floor.** Everybody knows words. Nobody feels stupid.

**Rule for everything below: deadchannel is the Le Word of RPGs, never
the Sudoku of RPGs.** Same object for everyone each day, a hard visible
bound, a picture at the end, loud fun failure, one key for the first-day
runner. The number that tests the theory is share rate per completion
per daily; the gap between Le Word and the rest is the whole brief.

### Detached from LoGD

The forest exchange loop (attack, run, the door's resolver) was the
placeholder that got the ritual, the row, the scene, and the wire built.
It stays only until the round below replaces it. Kept as is, because
none of it cares what happens inside a round: the row as truth, rations,
signal, the lazy day roll, the fixed scene panel, the wire's news, the
armorer, the tailor, the level colors. Replaced: the resolver and the
attack/run commands.

### The round: ten cards, three energy, two intents

A card fight, in the Slay the Spire shape, cut down until the balance
fits in one head. Balatro's scoring (poker hands, multipliers) is the
thing to resist longest: glorious, and a balance sink; it can arrive as
a season beat once the loop stands.

- **One deck, ten cards, no builds at v0.** Five strikes, three blocks,
  two of the band's moves (the move names already drafted under
  "Bands"). Everyone starts with the same ten, one strike of them a
  siphon ("One patch a day" above). The weapon tier adds to
  strike numbers, the armor tier to block numbers, so gear still matters
  and the armorer still sells; the deck itself does not change. Balance
  is a spreadsheet with two columns, and the gear ladder, already
  priced, carries the power curve.
- **Draw five, three energy, end turn.** Strike costs one, block costs
  one, a band move costs two. Unplayed cards discard; the deck
  reshuffles when empty.
- **The foe telegraphs two intents.** Hit for N, or charge and hit for
  2N next turn, shown before you play. "Block or race" is the whole
  tactical question and it reads at a glance. Fifteen glyphs, one table
  row each, the numbers they already have.
- **Static corrupts the deck.** When a hit lands, one static card goes
  into your discard: costs one, does nothing. The hand fills with noise
  as the signal drops, the portrait corrupts the same way, and a dropped
  signal is a hand you cannot play. One metaphor for health, deck, and
  face; ours and nobody else's, and free on top of the loop above.
- **Auto.** One key plays the obvious policy: strike unless the foe is
  charging, block when it is, band move when the energy is there. The
  daily floor for the ambient runner, and later the offline policy for
  ambush and the arena for free.
- **Balancing is a test.** Ten cards and two intents means every
  matchup simulates: a seeded test drives the auto policy through a
  thousand fights per level and asserts the win rate lands in a band.
  Retuning a number is running that test, not a playtest.
- **On the row:** the fight JSON grows a deck, a hand, a discard pile,
  energy, and the foe's intent. Commands: play card N, end turn, run,
  auto. The scene gets a hand row along the bottom, five compact cards
  in the city palette, number keys to pick.

Waits: jokers and multipliers, a card shop, relics, deck building, foe
variety past two intents. Each is data once the loop stands, and each is
a season beat, not a launch feature.

### The road: ten rations, ten steps, one road for everyone

The ration is a step down a branching road, not a fight. The road is the
lower city the ledge already looks down at; the screen is where you step
in. This is the piece that makes a daily run, and a run is what people
talk about.

- **One road per day, seeded by the UTC date, the same for everyone.**
  The Le Word shape. "Did you take the left at four, the elite charges
  on turn one" is where the talk comes from, and it makes the wire a
  spoiler channel civilians overhear.
- **Ten nodes, a hard bound.** About four fights out of ten; the rest
  are one-key choices. Three minutes with auto, ten with the hand. If a
  run ever runs past that, we built a sudoku.
- **Node kinds:** fight (the round); elite (both intents live, a card
  drop on the kill: where jokers enter later, one at a time, as rewards
  rather than a shop); rest (clear static from the deck; the signal
  is patch's); cache
  (bits, which walk back up to the armorer: the road is the faucet, the
  street is the sink); event (a line and a choice, pure copy in the
  voice, an afternoon each: the content slot that never runs dry).
- **The row holds the run:** position, the deck as it stands, static in
  it, bits found. The day roll starts a new road and wipes the old one
  the way it wipes a hanging fight now. A dropped signal ends the run
  where you stand; back tomorrow.
- **The end of a run is a share card:** the road as a picture, ten
  columns, the forks lit, the node you fell on marked. The arcade's
  proven trick pointed at the game. Dying at seven is a better card
  than clearing it.
- **The wire gets one line per run,** not per fight: a run is a story
  unit, a fight is not.
- **The map render** is the one new surface: a small branching graph
  in the city palette above the fight panel. The road comes from a pure
  date-seeded generator with a whole-state test, like the city map and
  the dailies, so a bad road is a failing test and not a bad day for
  forty people.

### As built (2026-10-06)

The round and the road were built together, not a week apart, on one
decision: the road is what makes the day a shared object, and a road
over the old exchange loop would have been five presses of one key with
a map over them. Where the build differs from the text above:

- **The deck starts as five strikes, three blocks, a surge, and a
  wipe** ("The draft" below is how it changes). The band choice is not
  built, so there are no band moves to deal. The
  surge (two and a half strikes for two energy) and the wipe (a block
  that throws every static card out of the hand) are the bandless
  deck's two moves; a band's replace them when the bands ship.
- **Block stays up until a hit eats it.** It does not fall at the end
  of the turn. Without that, a glyph that gathers shows you a heavy you
  cannot prepare for, and the telegraph is a taunt. With it, "put it up
  now or hit now" is the question on every gathering turn.
- **Three intents, not two.** It hits, it gathers and comes down for
  double, or it throws *noise*: two static cards, no damage, no block
  stops it. Noise costs one enum arm and makes static a thing glyphs do
  to you as well as a thing hits leave behind. Every glyph has its own
  fixed order of moves, shown whole on the road before you step: the
  howler only ever gathers and comes down, the ghost frame opens on
  noise. That order is its identity.
- **No dice but the shuffle, the run included.** Running takes whatever
  the glyph meant to do this turn, against the block standing, and then
  you are out. Run while it gathers and it is free. A coin toss on the
  way out of a fight where everything else is shown would have been the
  one hidden roll.
- **Auto is a turn, not a fight.** `a` plays the obvious turn and ends
  it, so the runner on the key presses it three or four times a fight
  (the old attack key, the same finger) and can take the hand back on
  any turn. It hits with everything, guards a heavy, and puts energy it
  has left over on a block when something is landing. It never gives up
  a hit to block a plain one and never thinks ahead: the hand played
  well takes about a third of the damage, and that gap is the whole of
  what skill is worth.
- **Static rides the deck for the day**, capped at a hand's worth
  (five), and playing a static card (one energy) throws it out for
  good. A rest clears the deck; patch does not.
- **Every road is five fights.** Not "about four out of ten": exactly
  five steps are a fight in every lane, the first and the last always,
  so no route levels faster than another and the pace of the climb
  stays the rations'. What a route chooses is which fights are the
  bright ones and what the five steps between them give.
- **Four node kinds: glyph, bright, rest, cache.** The elite is the
  bright glyph the crystal pass already had (harder, double bits, a
  certain crystal); it moved from "two steps of the day" onto two nodes
  of the map. Events and card drops wait, as data.
- **The step down is a key on a glyph's node** (`g`), not a node of its
  own, so the way back from a fight you cannot win is on every fight
  step of every road.
- **The share card is three lanes by ten steps**, the lane walked lit
  by how each step went, in the arcade's card grammar. It gives nothing
  away about the road and says how your day went on it.
- **The climb is two to three weeks**, down from three to four ("The
  daily ration loop").

Measured, and what it taught (`fight/BALANCE.md`): a level a day for
the first week, the Old Signal on the screen on day 16 whoever plays the
cards, and the first mark that day for a careful runner and a day or so
later on the `Auto` key. And the cost of no dice: odds move in steps, so
the Old Signal and the bright glyph sit near cliffs that the arena's
contract has to hold.

### The draft: new cards for everyone (2026-10-06)

Decided over the bands, which wait: a class choice splits the room into
three decks to balance before anybody has played one. The draft gives
every runner new cards to play with and keeps one deck to tune.

- **Four drafts, two cards each, the same for everybody.** At levels 3,
  6, 9, and 12 a new card is waiting on the road: one of two, and the
  road waits until it is taken (`1` or `2`; an inked draft asks nothing,
  and `1` takes both). "What did you take at
  nine" is a thing the wire can ask, because everybody was asked the
  same question.
- **The deck stays ten.** The card goes in over a strike or a block,
  never beside one. Draw odds do not move, a hand is still five of ten,
  and a deck is still read at a glance. Sixteen decks exist, and the
  arena fights all of them on every pass.
- **Every question has two right answers.** Level 3, for a strike: a
  *jab* (free, three quarters of a strike) or a *brace* (free, a whole
  block): a free hit or a free guard (the siphon is in every deck: "One
  patch a day"). Level 6, for a block: a
  *riposte* (hits for a block and a half and all the block standing) or a
  *bulwark* (two and a half blocks for two energy): armor as a weapon
  or as a wall. Level 9, for a strike: a *burn* (free, two energy, and
  one more for each static card in hand, burned up) or a *ground* (a
  strike, and one more for each static card in hand, thrown out):
  static turned into energy or into damage. Level 12, for a strike: a
  *sever* (two and a half strikes once the glyph is at half) or a
  *mute* (two energy, the glyph's move this turn does nothing): the
  finisher or the cut-out.
- **Nothing new on the table.** Every card is made of what the round
  already had: a hit, a block, energy, static, the signal. Every number
  is a share of the strike or the block, so the armorer still prices all
  of it and a weapon tier makes every card bigger.
- **No card is a trap on the key.** The first burn paid for its energy
  with a static card, which the `Auto` key took every turn and choked
  on. A card the floor cannot play is a wrong answer dressed as a
  choice, so the burn now only gives, and the key learned to block with
  the energy it has left. The contract holds every build to the pace
  and every draft's two options to within a day and a half of each
  other.
- **A mark takes the cards back** with the level, and so does the
  ledge. The next climb is asked again.

Waits: card drops from bright glyphs (the collecting loop), a way to
see the whole deck outside a fight, the wire saying what a runner took,
and the bands, whose two moves would replace the surge and the wipe.

### Being seen: your color is your level

The badge (mark plus level, `▚7`, decided 2026-09-02) is where the
game's status lives in chat, and its color is earned, never bought:

- **Level bands tint the badge.** The badge wears the newest tint the
  level unlocked: grey 1 to 3, phosphor 4 to 6, cyan 7 to 9, magenta 10
  to 12, red 13 and 14, white at 15; the earned tint only after an Old
  Signal kill. The room learns the ladder in a week without a legend.
- **The badge carries the level color; the username keeps the shop
  color.** Username gradients are the shop's one hit. Both on one line
  would fight; side by side they read as "has chips" and "did the
  thing", the exact distinction "The look" draws.
- **Tints and pieces in the tailor unlock by level, not by price.** Every
  three levels opens three pieces per slot and a tint: static and amber
  at 1, phosphor at 4, cyan at 7, magenta at 10, red at 13, white alone
  at 15. Bits stay internal and buy gear; chips buy pieces later. The
  mirror names what the next unlock level opens: a reason to come back
  at four.
- All of it in #deadchannel only until the public flip.

### PvP at forty people

The ranking under "Core design" holds: ambush is the story engine, the
arena the spectacle and the chip sink, bounties the glue. Decisions from
this pass:

- **The deck is the preparation layer.** The arena's secret stances are
  replaced by the deck: your build plays itself offline with the auto
  policy, bettors read decks the way they were meant to read people,
  and live fights and offline ones share one mechanism.
- **Ambush is the first PvP to build,** because the fight machine and
  the row already carry it: the defender is their sheet and deck, the
  log lands on their row as "while you were gone", and the next descent
  plays it back as the same scene with the attacker's portrait on the
  other side. The login news screen made concrete without the digest
  engine. On the road, a runner you meet is a node: "you crossed tom at
  six", never a menu.
- **The grief model, settled** (closes the open question's in-game
  half; the "only a bounty opens you" idea starves ambush at this
  population): an ambush costs a ration, so it competes with the road;
  level band of plus or minus two, no punching down; one ambush per pair
  per day and a runner is hit at most once per day, so the worst login
  is one thing happened; the loser's signal drops and bits on hand go
  (the locker ships before the ambush, so carrying is a choice); the
  victim gets a revenge token, one answer within a day that costs no
  ration, which turns a hit into a rivalry, the renewable middle of the
  retention model.
- **The arena stays as designed** minus stances (parimutuel bets, the
  nightly card, the announcer ghost) and comes after ambush proves
  people read the news, because betting is the big build.
- **No clans, no guilds.** Anything that needs coordination starves
  here, and a guild is a coordination machine. Bands are the tribe: pick
  once, wear the word, a weekly tally on the wire ("tuners took the
  week") for faction feeling with zero coordination. If bands work as
  tribes, clans never need to exist.

### Build order

1. *Built.* The round as a pure state machine with the seeded
   simulation test, a fixed starter deck, fifteen foes with intents, the
   hand row on the existing panel.
2. *Built.* The road with four node kinds (glyph, bright, rest, cache),
   the map render, the run share card, the one wire line per run.
   Events and card drops follow as data.
3. Level badge and color bands in #deadchannel, tints gated by level in
   the tailor.
4. *Built.* The lounge spawn ("The lounge pass"): the flicker and the
   howler on #lounge's composer, `/hit`, the day's budget and dice.
5. *Built.* The crossing ("The crossing pass"): ambush as a road node,
   the answer in place of the revenge token, the news as a line on the
   road rather than a replay (the locker is in, so carrying bits into
   the day is already a choice).
6. *Built.* The arena as the ring ("The arena pass"): live duels
   between marked runners, bets in bits, the gate at the draft levels.
   Bounties next. Bands as tribes when the band choice ships.

Telemetry is the prerequisite for reading any of it: game wins must be
exported per game and split so the dashboard says what people actually
do, and share rate per completion per daily is the first number to pull.

## The lounge pass: the glyph on the composer (2026-10-14)

Status: **built** (`late-ssh/src/app/deadchannel/lounge/`,
`CONTEXT.md` §3d). The first piece of "#lounge: the snack" and the
first shared world object: one spawn, server-side hits, every runner's
screen in step. Decided over ambush as the social piece to ship first,
because it is the north-star mechanic (a story civilians overhear), it
works at three runners of any level, and it is positive-sum: the first
social thing a new runner meets is a pile-on, not a mugging.

- **Two kinds, hits not damage.** A flicker dies to one hit; a howler
  takes three hits from three different runners. One hit per runner per
  spawn, so a howler needs the room: "dax get in here" is literal. Level
  does not matter in the lounge: the level 2 and the level 12 are equals
  there, which is what makes the level 2 useful on day one. No cards, no
  `Auto`: the card fight is the city's ten minutes, the lounge is twenty
  seconds mid-scroll, so a lounge glyph is one command.
- **On the composer, as chrome.** The glyph stands in the composer's
  placeholder, where the eye and the fingers already are and where it
  never scrolls away; while the person types it is the glyph alone in
  the composer's title. "Never eat the message" holds: it never covers
  typed text, and `/hit` is swallowed only for a runner looking at
  #lounge. For a civilian `/hit` is an unknown command like any other
  slash word, exactly how `/haunt` behaves for non-admins: nothing is
  posted and nothing is explained.
- **Three flickers and one howler a day, spread by rule, landing by
  dice.** The UTC day is cut into three eight-hour windows and each owns
  one flicker, at a dice minute inside it, landing only while a runner
  is looking at #lounge (so the Europe evening and the US evening each
  get theirs, and the first hour cannot eat all three); a window that
  closes unspent loses it. The howler lands at a dice minute anywhere in
  the day once two runners are looking; two cannot finish it, so when it
  lands the pressure is real, and slipping is content. 45 minutes
  between any two. A flicker lives five minutes, a howler ten:
  you had to be looking. The counts and the windows are fixed; only the
  moments are dice, so nobody sets an alarm and the lounge never becomes
  a queue. The dice are rolled once per day on the row, by whichever
  replica touches it first, and shared.
- **Pay, never exp.** A flicker pays its killer a cache's worth of bits
  at their level (the road's cache, the machine's garnish first); a
  howler pays every hitter a crystal. The climb's pace stays the
  rations', and the daily budget caps the faucet by construction: at
  most three caches and one crystal a day, and only for runners who
  were there. Nothing in the lounge hits back; the only stake is time.
  A dropped signal cannot hit.
- **The wire, at most once per spawn.** The kill names everyone who
  hit; a slip names who hit it and how many it needed, and a spawn
  nobody hit slips away unsaid.
  Nothing lands in #lounge, in scrollback, or on IRC.
- **Measured where it lands.** The lounge's pay is not in the sim yet:
  the budget bounds it (three caches and a crystal a day at most), and
  a lounge income line in `fight/sim.rs` is the next balance question
  once staff have watched a week of spawns.

Still open: the howler's hit count against the room (as many hits as
runners looking, minimum two, if two-runner evenings always lose it);
whether the spawner should wait for a runner at all or let a flicker
slip into the wire; and the "hide the static" setting and its name.

## The crossing pass: a runner on the road (2026-10-15)

Status: **built** (`fight/` with the rest of
the road, `fight/CONTEXT.md` "The crossing"; the rows in
`deadchannel_ambushes`). Ambush on the road-node shape "PvP at forty
people" chose, and the first negative-sum thing in the game, so the
decisions are mostly about who pays what.

- **A node, never a menu.** One quiet step of every road has a crossing
  on one lane, beside a rest and a cache, so it is always a choice and
  never the only way. Who waits there is found the moment the road is
  looked at and again under the lock when the step is taken: a standing
  runner within two levels either way, not crossed today, not paired
  with you today, signal up, no fight on their row, and with an answer
  in them: the sim plays their fight against your numbers first, and a
  sleeper whose answer back would read grim is walked past. Nobody is
  crossed by a runner they could not beat back; measured at matching
  kits that is the same level or upward below level 6 (one draft in the
  deck, every gap decisive) and two levels either way from about level
  8, and the gate follows the cards wherever the balance moves them
  instead of fixing a number that the drafts make wrong. The road says who,
  their level, their numbers, their threat word, and what they carry:
  "carrying 340 bits, 170 to take" is the lure and "carrying nothing"
  is the locker doing its job. Nobody left is a quiet crossing and a free walk past.
- **The sleeper fights as a glyph wearing their numbers.** Full signal,
  their attack and defense with the kit, the marks, and today's glass,
  and one mind for every sleeper: hit, hit, wind up, heavy. Their cards
  stay in their pocket. The deck-plays-itself fight of "PvP at forty
  people" needs a symmetric engine the round does not have; the
  numbers are what the kit and the level bought, and that is what the
  crossing tests. Logging off hurt is not a free kill: a sleeper is
  never fought at the signal they left at.
- **The attacker chose the fight, so the attacker takes the road's full
  bet.** Win: half of what the sleeper carried, no exp, no kill on the
  sheet. Lose: the fall the road already has, signal down for the day,
  every bit on hand to the sleeper, the exp cut. No exp on a win on
  purpose: with exp on the table the optimal road is hunting runners
  and the band stops being a courtesy and becomes a farm; bits buy the
  kit, so the prize is real anyway.
- **The sleeper risks only what they carry.** Signal is the day's
  budget of whoever is actually playing; taking it from someone asleep
  spends their next day before it starts, and an exp cut for a fight
  they never saw is the thing that empties a room of thirty. The worst
  login is "tom crossed you while you were gone. 170 bits gone." on the
  road, which stings and makes a story and costs no day. Half, not
  every bit: taking it all made the locker a chore every night, and half
  against the locker's tenth makes carrying a bet.
- **The answer is the revenge token.** Whoever was crossed and lost is
  owed one answer within two days (one is a miss for the once-a-day
  runner who finds the crosser mid-fight the first evening): `r` on the
  road fights the one who did it, no ration, for what they took or half
  of what they hold on hand, whichever is more, out of their locker too
  (at half of the hand alone the crosser banked the loot for a tenth
  and the answer was for nothing), one per crossing, and only while
  they are on the wire (standing, signal up, no fight); otherwise it
  keeps. The answer is the renewable middle of the retention model: a
  hit becomes a rivalry.
- **Caps as rows.** One crossing on a sleeper a day and one between any
  two runners a day are unique partial indexes on the ambush row, so
  any number of replicas enforce them, and the answer counts against
  neither. The two-runner evening the lounge worries about is the
  crossing's good night: two runners in the band is one crossing and
  one answer.
- **The news is a line, not a replay.** The road shows the latest
  fight on you inside the answer window and the answer owed; the wire
  carries every crossing with the step and what changed hands. The
  replay of the scene with the attacker's portrait is a day of its own
  once the log format settles; the line carries the story the doc
  wanted first.
- **Measured where it lands.** The crossing moves bits between runners
  and burns nothing, so the economy's totals are untouched and the sim
  walks around the crossing (`fight/sim.rs::route`). What to watch in
  staff play: how often the crossing is taken against walked past, and
  whether the locker empties the hands so every crossing reads
  "carrying nothing".

Still open: whether the sleeper's deck should play (a second mind per
build, or a pattern chosen from the drafts), bounties on top of the
crossing, and the scene replay.

## The arena pass: the ring, two marked runners and the street's bits

Status: **built** (`late-ssh/src/app/deadchannel/ring/`,
`CONTEXT.md` §3e, `ring/CONTEXT.md`; the rows in `deadchannel_bouts`,
`deadchannel_bout_bets` and `deadchannel_ring_decks`). After the Old
Signal the second climb is the first one again; the ring is what a mark
adds to it. A live card duel between two runners who hold a mark,
called out on the wire, watched and bet on by any standing runner, and
owed at four levels of every climb after the first. It is the arena of
"Core design" and "PvP at forty people", and it departs from both in
three places: bits, not chips; live slots, not stances; a bell per
bout, not a nightly card.

- **Live, and never left waiting.** A marked runner on the wire calls
  another; they accept; the bell rings a minute later; the bout is
  four rounds of forty-five seconds at most. A fight two people play
  while the street watches is the spectacle. A call nobody takes in
  five minutes is fought all the same, the caller against the deck of
  the runner called: the deck playing itself offline ("PvP at forty
  people") is the corner nobody stands in, laid every round by the
  ring's obvious round, the same hand that plays a corner that lays
  nothing in time. A call is never a wait on another person: the gate
  shuts the road while one is open, and a fight that needs two people
  at one hour is a fight most calls never get.
- **Nobody there is said, everywhere.** A bout against a deck names the
  corner `their name's deck` on the wire and on every row of the panel,
  marks it `not here`, and stays off both runners' records: a win over
  the ring's own hand is no record, and nobody loses a fight they were
  not at. The book, the purse and the gate are the same as any bout's.
  Only runners who are not away can be called, so a call is for
  somebody who can step in and the deck is what answers when they do
  not. Nobody steps in late.
- **Marks in the ropes, anyone at the rail.** Only a runner with a mark
  calls or is called, so the ring is what the top of the climb opens.
  Any standing runner watches and bets, which is how a level 2 is in
  the story on day one.
- **Flat numbers; the deck is the build.** Level, kit, the marks bonus
  and the day's glass stay outside: both corners fight on attack 16 and
  defense 12 (a strike of 10, a block of 7) and 45 signal, and every
  card keeps the share of those it prints on the road. What a runner
  brings is the deck: the base ten, four picks chosen at the ring (one
  card of every draft, whatever the level reached: sixteen decks), and
  the other card of every draft inked. Ink is the one thing off the
  road the ring keeps. Both decks are public and locked when the call
  is taken, so bettors read decks the way the old arena meant them to
  read plans.
- **Live slots, not stances.** The older section's secret plan (a
  stance in a triangle, a gambit or two) is the round's slots. Each
  round both corners hold a hand of five, open to everyone, and three
  energy, and lay up to four cards into slots in the order they come
  out; nobody sees a corner's slots until the round comes out. Then the
  slots come out one at a time, both corners at once: the guards go up,
  a mute cancels the card across from it, both hits land together, and
  a hit that gets through leaves static in the other deck. Block
  carries between rounds, as on the road. A signal at zero ends it,
  both at zero in the same beat is a draw, and after round four the
  higher signal takes it. Reading the open hands is the skill; where a
  mute goes is the bluff.
- **Four slots, not three.** With three, a round runs out of slots
  before it runs out of energy: a burn's extra energy and a free card
  buy nothing, and the decks that feed on static win 60 to 79% on the
  clock. One slot more than three energy buys at a card apiece makes
  every round short of energy and never of slots, and where the empty
  slot sits is a choice.
- **The clock.** A call gives five minutes to step in. The accept, or
  the call running out, deals round one and sets the bell a minute out,
  the betting window, and the fighters can lay round one in the
  meantime. Round one has forty-five seconds from the bell; every later
  round has six seconds to watch the last one come out, then
  forty-five. The bell is short and the round is long on purpose: the
  wait is the part nobody came for, and a hand of five cards takes
  reading. Both locked with the bell rung, it comes out at once. At
  zero what is laid is locked and a corner that laid nothing is played
  by the clock's hand, so a bout with bets on it always finishes.
- **One ring, a pair once a day.** One bout at a time, no calls while
  it is taken, one open call per caller, and two runners fight each
  other once a UTC day whichever of them calls. Unique indexes on the
  bout's row are the rules, so any number of replicas agree.
- **Bits, not chips.** The older section bet chips and burned the rake
  as the site's chip sink. The ring bets bits: the stake is the money
  the road pays, the undercity keeps to its own currency, and the burn
  is a bits sink instead of a chip sink. Still parimutuel, never a
  bookmaker: the book is open from the accept to the bell, a press is
  one cache's worth of bits at the bettor's level, three presses at
  most, one corner each, and a fighter backs only their own corner. A tenth of the pool burns, a tenth goes to the
  winning fighter, and the rest is split among the bets on the winner by
  their size, rounded down, the dust burned. A draw, or bets on one
  corner only, hands every stake back. Nothing is minted.
- **A bell per bout, not a nightly card.** At forty people a fixed hour
  finds nobody. A call reaches the runner wherever they are: the voice
  sends them a DM, which is hard to miss the way a line on the wire is
  not, and a session of theirs elsewhere gets a banner. The wire's line
  is the street's news of it and mentions the runner called; the line
  for the bout set mentions the caller. A runner down in the city gets
  the ring's notice on the street (a call to them, a bout set or on)
  with the key that steps in, and is never walked there.
  The minute before the bell is the betting window the nightly
  card's hours were. The wire carries three lines (the call, the bout
  set, how it ended); there is no announcer ghost, no share card for a
  bout, and the reveal is the whole round shown at once, not a
  slot-by-slot animation.
- **The gate.** A runner with a mark whose level reaches 3, 6, 9 or 12
  owes the ring a bout, and until it is fought every step of the road,
  the crossing and the answer are refused. Win, lose or draw: one bout
  clears every gate up to the level stood at. A mark and the ledge
  start the count again, and a first climb never owes one. The road's
  balance takes the bout as fought: it is another runner's to give,
  and no part of the pace.
- **Measured on the clock.** Every one of the sixteen decks plays the
  field from both seats on the clock's own hand, and the contract
  (`ring/policy_test.rs`) holds each between one third and two thirds,
  with at least half the bouts ending in a knockout. Signal 45 is the
  number the contract set: 34% to 63%, 72% knockouts, three rounds a
  bout; higher, the static piles up and the decks that feed on it run
  away.
  The clock plays a mute and a bulwark worse than a person does, so the
  decks built on them sit at the low end; what a read hand makes of
  them is not measured.

What the decisions cost, named so the dashboard can say whether to pay
it: a marked runner at a gate cannot walk the road until another marked
runner is on the wire and not away to call (the `ring_owed` beat counts
every step turned down there, and `no_show` against `accepted` says how
often the ring is a duel and how often a deck); a bout against a deck
is the easier one, played by the floor, for the same gate and purse; a
runner past
level 3 on a second climb owes a bout before their next step; a call
is a DM to the runner called and a line on the wire, limited only by one open
call per caller, the five-minute window, and the same runner not rung
again until the last call's five minutes are up; and watching is at the
RING shop only.

Still open: stepping in late to a bout your deck is fighting, a call
back to a runner who is calling you counting as the accept, a spar with
no gate and no book, a belt for the top of
the record, bounties on top of the ring, a share card for a bout, and
watching from somewhere other than the shop.

## Experiment framing

Success metrics, named now so the experiment can fail honestly:
- stories shipped to #lounge per day (the north star)
- daily ration check-ins (ritual retention)
- bet participation (does the spectacle + sink work)
- NOT hours-in-game. Two good gossip lines a day and a 5-minute ritual for
  40 people is total success at this population.

Sequencing, each phase testing something before paying for the next:
1. **Feed budget.** The global lines/hour valve on #lounge's system
   feed (`devdocs/FEED-BUDGET.md`; only the per-user 30-min repeat
   window exists). Everything above multiplies feed volume. Not a gate
   for phase 2: the three-surfaces decision put every phase 2 output on
   the wire, which is unfiltered by design, so phase 2 ships zero lines
   to #lounge; the budget is the gate for the lounge theater in phase 3.
   The "while you were gone" news lives on the wire; The Late Edition
   (`app/paper`) is a daily newspaper, not a per-reader digest, and
   carries no game section.
2. **Character layer + rations + login news.** Tests: do people do the
   daily loop.
3. **Chat spawns.** Tests: does the room engage. Spawns start on the
   wire in #deadchannel, then reach #lounge as runner-only theater (the
   snack loop, invisible to civilians; see "The three surfaces"); the
   public phase flip (everyone sees the glyphs, the room watches a
   runner put one down) is this phase's last beat, shipped only once
   enough runners exist to make it a show, and doubles as the game's
   public launch. The shared-world spawn spine (server-side HP, central
   hit resolution, state pushed to runner sessions) is this phase's
   real engineering cost; the haunting's per-session dice cannot be
   reused for it. The first-contact haunting ladder (see Core design)
   is the fuse: it ends at the invitation, so it must not fire for real
   users until phase 2's character layer can receive a
   `/join #deadchannel`; its machinery can be built and staff-tested
   any time earlier, the invitation stamp being the only key to the
   room.
4. **Arena + betting + bounties.** Tests: spectacle and chip sink.
5. **Seasons** wrap it once the loop is proven.

## Open questions

- ~~**PvP consent/grief model.**~~ Decided in two halves: the base
  layer (2026-08-31) is that the whole game is opt-in via `/join
  #deadchannel`, so nobody who never joined can be crossed, ever; the
  in-game tuning (2026-10-15, "The crossing pass") is a band of two
  levels either way, one crossing on a sleeper a day, one between any
  two runners a day, the sleeper risking only what they carry, and the
  answer. Retiring a runner without deleting it is `/leave`.
- ~~**V1's one visible surface.**~~ Decided 2026-09-02: the mark and
  level in the chat badge stack, plus the mark as the clubhouse floor
  glyph; see "The look" in the phase 2 design pass.
- **Quests at 30 users (the city's board).** Leading idea, undecided: a
  quest is a *standing order* ("put down five flickers this week",
  "survive the Signal's broadcast tonight"), fulfilled through the
  ambient loop rather than a separate activity, so the board sells
  reasons to care about spawns you'd see anyway. There is no walking, so
  "go here, click thing" quests cannot exist.
- ~~**What dying means.**~~ Decided 2026-09-02: signal dropped, off the
  wire until the day roll, bits on hand and a share of the exp lost, the
  mark renders as static in chat meanwhile; see "Death" in the phase 2
  design pass.
- ~~**Who may start a fight.**~~ Decided 2026-10-15 ("The crossing
  pass"): the road does, one crossing a day on one lane, and the caps
  are what keep one bully from emptying the room: a sleeper is crossed
  once a day at most, and only by someone within two levels. The
  bounty as the only opener was the earlier idea and starves ambush at
  this population.
- **The big-fight grammar.** What a howler pile-on and a season boss look
  like beat by beat (threshold reactions, frame corruption for watchers
  after the public flip), and the exact name of the "hide the static"
  setting.
- **First-contact tuning.** The eligibility thresholds (built as
  placeholders: 100 bio characters as the floor under which no screen is
  spent, lowered from 200 on 2026-09-02 when a real mod's honest bio came
  in at 199, the AI screen doing the judging above it; 2 of a closed
  list of 11 deliberately set keys; 2 hours on the Late Time leaderboard's all-time total (time at the
  keys, plus the connected time counted before it left idle time out)
  rather than account age,
  since an account that signed up and left is not invested; people will
  paste a generated bio to clear the screen and that is fine, the gate
  measures investment, not authorship), and the two whisper pools: the
  voiced lines need the same variety discipline as feed templates, since
  a repeated whisper is a bug report, not a haunting.
- **The voice never answers.** The invitation opens a real DM, and the
  natural human reply to a plea is to answer it; nothing listens on the
  voice's side. Decide deliberately at design review: a scripted
  one-shot reply, or the fiction that the channel died after the plea,
  stated in the DM itself. Also confirm the voice's name (`afterglow`
  is implemented but was only reserved, not decided) before real users
  ever see the DM.
- **Professions as interdependence (v2 at the earliest).** As "+10% yield"
  they fail the design gate; as interdependence (only the blacksmith
  repairs gear, only the healer shortens recovery) they pass, because
  players need each other by name. Economy design, gated on the core loop
  proving out.

## Graveyard note

- **DRAGON.md (2026-08-07):** the dragon-as-layer thesis lives on in this
  file; "extend Green Dragon" died because the salvage (content, not
  curves) was too thin to justify the constraint. The Green Dragon door
  itself remains in the Games hub, untouched.
- **Card/pet collection game as a separate thing:** folded into the generic
  spawn mechanism. If chat encounters work, pet-style spawn families ride
  the same pipeline and the same identity system later; never a parallel
  progression/wallet.
- **Space trade/fight MMO** and the **SOCIAL.md events/tournaments
  pillar**: parked, not wrong; both are coordination machinery for a
  population we don't have. They sit on the shelf in the root
  `AUDIENCE.md`, Ideas.
