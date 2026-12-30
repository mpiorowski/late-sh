# GAMEPLAY.md: the atlas, the whole game

Status: **design, the target the build aims at.** `CONTEXT.md` beside this
file says what the code does today; "Build state" at the bottom says which
parts of this design exist. Every number here is a starting value: the
simulations own the final ones.

## The game in five lines

One dark map, shared by the whole house. Every player captains one ship.
You fly out of a base by hand, jump by jump, into sectors nobody has lit:
each one holds a fight, an event or a quiet find. What you clear stays lit
for everyone and what you find carries the name you give it. The house
builds outposts to push the border out, holds them together when the dark
pushes back, and in the end reaches the source and brings down the Old
Signal together. Then the atlas is hung on the web with every name on it,
and a new dark map begins.

The gold standard for the feel is FTL: a ship with rooms and a crew, never
enough power, a clock you can pause, and a build that is different on every
trip. The difference is that our map stays, and everyone shares it.

## Pillars (every mechanic is held to these)

1. **The fight is the puzzle.** There are no puzzle games inside the atlas:
   the arcade has those. The puzzle is every fight: the enemy is a lock,
   your parts are the keys, and the clock runs ("Every enemy is a lock").
   Around it sit two plain choices: what to fit against what is out there,
   and fuel, hull and cargo against one more jump. If a decision has one
   right answer every time, it is not a decision and it goes.
2. **Never show everything for free, and things must break.** A fight where
   all is known and nothing fails is a sum, and a sum gets solved. Sight
   costs power. Rooms take damage, static spreads, crew get hurt.
3. **Nobody waits for anybody.** No mechanic needs two people online at the
   same minute. Working together means doing your part whenever you are
   here: a siege, the source, a locked site, a wreck to recover.
4. **Everything good is seen.** A name on the map, a line in the log, a
   banner on an outpost, a card on the web. If nobody else can see a thing,
   it is worth less than a thing they can.
5. **Nothing is lost for good while you are away.** Crew die and cargo is
   lost only with the captain at the helm. A ship on autopilot can fail,
   never be ruined. Ground the dark takes can be taken back, and a name is
   never lost.
6. **Co-op only.** No player takes anything from another player.
7. **Plain words on screen.** Every noun reads without a manual: ship, hull,
   power, crew, fuel, salvage, static, glyph, outpost, the wall, the source.

## A day, in order

1. Open the atlas. The log says what the house did since you left. If your
   ship flew an expedition overnight, open its report and name what it
   found.
2. At the dock: repair, refuel, spend salvage (a system, a gun, a crew
   member), and fit the ship for where you are going.
3. Pick a base to leave from and launch. Fly into the dark by hand. Each
   dark sector is one encounter. Clear it and it is lit, and its site is
   yours to name.
4. Turn for a base while you still have the fuel and the hull, or push on
   and risk the cargo.
5. Dock. The cargo is banked. Give salvage to an outpost, or answer a siege.
6. Leaving for the day: send the ship on an expedition, and it flies one
   sector on its own while you are gone.

A hand flown trip is 20 to 40 minutes. A player who only sends expeditions
spends two minutes a day and still lights the map.

## The world

- The map is 64 by 32 sectors with home near the middle, a function of the
  world's seed. A sector is **dark** (nobody cleared it), **scouted**
  (someone met what is there and left: it is known, not cleared), **lit**
  (cleared, safe, its main site found) or **dim** (lit, with the dark on
  it: one more night and it is lost).
- Every sector has a danger (quiet, rough, storm), a richness, a main site
  and up to two hidden sites. The forecast for a dark sector gets better
  with lit neighbours.
- **What a dark sector holds is fixed by the seed**, the same for whoever
  comes: a glyph nest, an event, or nothing but the site. So a scouted
  sector is real news: "a ghost frame at 41,12, bring spikes" is true for
  the next captain, and they can go home and refit for it.
- **Lit sectors are safe.** Crossing one costs fuel and nothing else.
- **Lit is not for ever.** At the edge, away from every base, the dark
  takes ground back a little every night ("The dark takes ground back").
- **Stations** are hidden in the dark, seven a world, each with something
  sold nowhere else ("Stations").
- **The wall** stands 14 sectors from home. Past it is **the deep**: glyphs
  are stronger, storms are common, finds are richer. For now nobody is
  stopped at the wall. The gate (who may cross) is a later layer.
- **The signal**: every find carries a reading, higher toward the source.
  The source is far into the deep, in the eye of a storm, where the air is
  still.
- **Bearings.** A reading says which way, never where. On each day the
  house lights ground past the wall that was never lit before, it takes
  one bearing, and never more than one a day. Fifty bearings make a fix:
  with the fiftieth the source's sector is on the chart for the whole
  house, scouted as if a ship had stood there. Until then it is static to
  every ship, scan, expedition and event: nothing is found there, nobody
  can face the Old Signal, and the chart says how many bearings are
  taken. A bearing once taken is kept, whatever the dark takes back, and
  whoever lit that day's first new ground is named for it. So the source
  is a matter of days out there, the same for a house of eight and of
  thirty, and no house buys its way to it. Getting a ship there is still
  the house's own work. If the house ever has no dark ground left past
  the wall but the source's own sector, it has its fix at once.
- Sites are planets, wrecks, ruins and stranger things, each with its own
  generated picture. A site is named once, by its finder.

## The ship

A ship is a **hull design** plus what the captain has put into it.

- **Hull design.** A drawn ship: a grid of rooms joined by doors, a hull
  strength, a crew limit, gun slots, part slots, a tank and a hold. Designs
  differ in more than numbers: the layout decides where static can spread
  and how far the crew must run. Everyone starts in the skiff. Other designs
  are bought, found or earned.
- **Rooms and systems.** A room can hold one system. Systems have a level
  (bought with salvage) and take power up to that level. A level costs
  more the higher it is, and from the fifth on three times as much again:
  the last levels are paid for in the deep, and a ship is not finished
  before the house has its fix on the source.

| System | What power buys |
|---|---|
| guns | charge for the fitted guns; each gun needs its own power |
| shields | layers; a layer stops one shot and comes back after a while |
| engines | the chance to dodge, and how fast the jump drive charges |
| scanner | how much of the enemy you see (see "Sight") |
| medbay | heals crew standing in it |
| helm | takes no power; with nobody at it the ship cannot dodge or jump |

- **The reactor** is the power you have: 6 at first, 16 at most. There is
  never enough for everything.
- **Moving power has a price.** Power taken away is lost at once: a gun
  loses its charge, shield layers drop, engines stop dodging. Power put
  back comes up slowly: a gun charges from nothing, layers grow back one by
  one, engines turn up a level every few beats.
- **Spare power drives the guns.** Power that nothing asks for makes the
  fitted guns charge faster, so leaving some free is a choice, not a waste.
- **Slots.** Gun slots hold guns, part slots hold parts. Spares wait in the
  locker at home. Fitting is free at any base and impossible in a fight.
- **The tank** is jumps of fuel. **The hold** is how much salvage and how
  many loose parts a trip can carry.

## The crew

- Named people, two at first, up to the hull's limit. Hired at a base or
  met in an event.
- A crew member stands in one room and walks to another through the doors,
  a step a beat (a step is one row or two columns of the drawing, because
  characters are tall). What they do depends on where they stand:
  - at a system: it works better (the helm dodges at all, guns charge
    faster, shields come back faster, engines dodge more)
  - in a damaged room: they repair it
  - in a room with static: they clear it, and it hurts them
  - in a room with boarders: they fight
- **Skills** grow with use: helm, engines, shields, guns, repair, fighting.
  A veteran gunner is worth keeping alive. One fight teaches only so much,
  and only a won fight teaches, so stalling behind shields is not a school.
- Crew have health. The medbay heals. A crew member who dies at the helm's
  watch is gone, and the map keeps a small mark where it happened, with
  their name and their captain's.

## The fight

Two sides, the same rules for both. Your ship is on the left, cut open so
every room, system and crew member shows. The enemy is on the right.

- **Beats.** The fight runs on a clock of beats, about two and a half a
  second. Space pauses it. Orders can be given paused and take effect on
  the next beat. It is a thinking game, never a reflex one. The clock
  starts paused, and it pauses itself on alarms the player can switch off
  (a system down, boarders, a crew member badly hurt).
- **Power** is the main verb. See "The ship".
- **Guns** charge over beats and fire at the part of the enemy you aimed
  them at. A gun can be held ready, and a volley fired together.
- **Shields** stop shots a layer at a time. Getting through them is the
  first puzzle of every fight: fast small guns to strip the layers, the
  heavy one timed to land behind them, or a spike that ignores them, or a
  jammer that knocks them down.
- **Dodging.** Engines and a crewed helm give a chance that a shot misses.
- **Damage** lands on the hull and on the room it hit: that room's system
  loses levels until repaired. A hit can hurt the crew standing there.
- **Static.** Some hits leave static in a room. Static jams the room's
  system, hurts crew in it, and every few beats crawls into a neighbouring
  room whose system is powered. A room with no power starves it. So the
  answers are: send crew in to clear it, or pull the power and let that
  room go dark until it fades. The ship's picture breaks up where static
  sits.
- **Boarders.** Some glyphs throw motes into your rooms. They attack crew
  and systems until the crew kill them.
- **Rhythm.** Most enemies move through phases: holding their fire and
  then loosing it all at once, pouring shots, a shell that shuts (shots
  glance off, only spikes and jammers get through) and then opens (every
  hit counts double), air that turns thick with static. Each phase wants a
  different split of power: guns while it is open, shields or engines when
  the volley comes, dark rooms when the air is thick. What it is doing now
  shows on its picture for anyone. How long it lasts and what comes next
  costs scanner power. A few plain kinds near home have no rhythm, so the
  first fights teach one thing at a time.
- **Sight costs power.** What you see is what the scanner had on the last
  beat, so a look always costs a beat of power somewhere else. The scanner
  decides what the right side of the screen shows:

| Scanner power | You see |
|---|---|
| 0 | the enemy's shape and hull, the rest is static |
| 1 | its parts, their damage and its shield layers |
| 2 | its guns and how charged each is, how long its phase lasts and what comes next |
| 3 | where its next shot is aimed, and what is inside it |

- **Leaving.** The jump drive charges through the fight. When it is full
  the ship can jump away: the sector is scouted, not lit, and nothing is
  won.
- **Winning.** The enemy's hull at zero. The sector is lit, salvage and
  sometimes a part come aboard.
- **Losing.** Your hull at zero, or no crew left alive. See "Risk".
- **Conditions.** A storm sector bends the rules of the fight in it, for
  both sides: a static storm halves the scanner, a dead calm stops dodging,
  a surge gives a power more, a power flood charges guns faster, a long
  cold slows mending, snowfall drops static into rooms, crackling air makes
  static crawl faster. The condition is on the sector card before you jump.
- **A dropped connection never costs the ship.** The fight waits, paused,
  where it was.

## The enemies

- **Glyphs**: creatures made of the terminal's own characters. A glyph is
  built from the same grammar as a ship, so what you learn about targeting
  carries over: its parts are its rooms, and each part does a job (a throat
  that fires, a shell that shields, eyes that aim, a tail that dodges, a
  heart that powers the rest). Break the eyes and it misses more; break the
  throat and it stops firing.
- Each kind has its own drawn body, its own guns and its own habit: one
  always goes for your shields, one throws static and waits, one boards,
  one runs when hurt.
- **Dead ships**: hulls the static took. They fight with ship rules on both
  sides, crew of motes included.
- Kinds come in tiers by distance from home, and the deep has its own. A
  storm sector holds a stronger one of its tier.
- **The Old Signal** is at the source. See "Shared fights".

### Every enemy is a lock

This is the rule every enemy kind is built to, and the arena tests hold it.

- **One thing that beats the plain approach.** A shell that grows back
  faster than light guns strip it, a body that dodges most single shots, a
  throat that hits before yours is charged. Charging everything and firing
  at the hull must not be the best line against any kind.
- **One clock.** Something that gets worse the longer the fight runs: a
  heavy gun winding up, boarders arriving in waves, static rising, the
  glyph charging its own jump to leave with the loot. The clock is what
  makes the order of your moves matter.
- **At least two ways through**, for different kits. Strip the shell and
  land the heavy shot behind it, or jam the shell, or spike past it, or
  break the heart first so everything it does slows down. A ship that
  lacks the clean answer still has a costly one.
- **A weak point worth finding.** Breaking the right part early should
  change the fight, and seeing which part that is costs scanner power. A
  body mends one part fast and the rest slowly, a hit on a part already
  broken takes more hull, and the best part to aim at differs from kind to
  kind: heart, guns, tail, eyes, shell.
- **When matters as much as where.** Against a kind with a rhythm, a volley
  held for the open shell and power moved with the phases must clearly beat
  the same aim fired as soon as it is ready.
- **Numbers never win alone.** Inside its tier no kind falls to a strong
  ship played without thought, and none needs one exact part.
- **Room to read, room to recover.** The first beats are for looking. One
  mistake costs hull or a hurt crew member, never the whole fight.
- **The same kind is a new fight** with a different ship, a different crew
  or under a different condition. That is where the variety comes from, so
  kinds, guns and conditions are designed to cross.

## Guns and parts

- **Guns** differ in what they are for, not only in size:

| Family | What it does |
|---|---|
| pulse | shots a shield layer stops; one, two or three a volley |
| spike | goes through shields; uses up spikes carried in the hold |
| cutter | a line across several parts; weak against shields |
| jammer | no damage; knocks power out of the part it hits |
| scatter | several shots at parts it picks itself |

- **Parts** bend one rule each, in a fight or on the map: a storm sail (a
  storm's condition counts half), a long ear (a scanner level for free), a
  cutting arm (opens sealed holds), a tow hook (carries a wreck's cargo
  home whole), a salvage arm (more salvage from every find), a quiet drive
  (sometimes slips past a nest without lighting anything).
- Guns and parts are found in the dark, bought at bases and given by
  events. A part found on a trip can be fitted on the spot.
- No gun or part is simply better. Each is the answer to some enemies and
  useless against others, and the slots are too few for all of them.

## Encounters and events

Arriving in a dark or scouted sector starts what it holds:

- **A nest.** A fight. Most rough and storm sectors.
- **The doorstep.** Within two jumps of home there are no storms, and a
  nest holds only a plain kind whose lesson is aim and shields: nothing
  that smothers rooms with static and no strong one. The hunts offered to
  a ship that is still as it started follow the same rule. All of these
  fights are in **sheltered water**: what lives there charges, regrows and
  mends at half the pace and is slower still to run, while the captain's
  ship is as fast as ever, so a first fight flown carelessly is won, and one
  flown well costs less. Three and four jumps out are **the shallows**:
  every plain kind from around home, over a third slower at all it does, and
  storms with no shelter at all. There a captain who is still careless gets
  hurt and wins about half, and one who aims wins. From five jumps out the
  dark is what it is. A siege is fought in the shelter of its base's ground.
- **An event.** A few lines in the announcer's voice and two or three
  choices. Some choices only appear for a ship with the right part, system
  level or crew skill, and one with a price only to a ship that has it
  aboard. The outcome can be salvage, fuel, a hurt crew member, a new one,
  a part, a fight, or a look at the sectors around. An event belongs to whoever
  settles it first, and a captain who comes to it later finds it gone.
  A bold choice is a bet. It can cost hull, fuel, a hurt hand or a fight
  that starts badly, and over the events of a belt it pays about what it
  costs and what the safe choice would have given, together. So it is
  right for a sound ship and wrong for a battered one. A choice that asks
  for a part, a system or a skill is the reward for having it, and pays
  more than it costs. Nobody dies in an event, and the safe choice is
  small and costs nothing. A choice with a sure price shows the price.
- **Still.** Nothing but the site.

Some sites stay and are **locked**: a sealed hold, a buried door, a dead
ship's log. The sector is lit by whoever clears it, and the lock is on the
map for everyone, with what opens it ("needs a cutting arm"). Whoever
comes with the key gets what is inside, and both names go in the log. It
is an errand for whoever carries the right part, nothing to work out.

**Scanning.** A ship beside a dark sector can spend a jump of fuel to read
exactly what it holds, if its scanner is good enough. Then the captain can
go in, go round, or go home and refit. A scan scouts the sector for
everyone.

**Lighting a sector gives the jump's fuel back.** Clearing what a dark
sector holds refills what it cost to get in, so a trip that keeps winning
keeps going, and it is the hull and the crew that send a ship home.

**Hunts: something to fight every day.** The dark sends wanderers into lit
space. Each day every captain is offered up to three hunts on the board at
any base: a glyph seen in a lit sector within reach, of that belt's tier.
Flying there is a fight like any other; a win pays salvage and sometimes a
part, and lights nothing. A hunt belongs to the captain it was offered to,
so nobody takes another's, and they are different every day. Hunts are why
a captain always has a real trip to fly, also on the days when the dark
left in reach is more than their ship can take. Hunts fit the whole ship,
its systems, guns and parts together, never the reactor alone: a captain
who buys power first is not sent what the rest of the ship cannot face.

**Hidden sites.** A ship standing in a lit sector can spend a jump of fuel
to search it: a chance, better with the scanner, of turning up the next
hidden site there. An expedition to a lit sector searches it the same way.

## Risk: what a trip can cost

- **Cargo is not yours until you dock.** Salvage and loose parts are in the
  hold until the ship reaches a base.
- **Hull damage and hurt crew stay** from fight to fight until a base.
- **Out of fuel** away from a base, the ship is adrift. Another captain who
  flies to it can pass it fuel, and both names go in the log. Otherwise a
  tow comes after half a day and half the cargo pays for it. The captain
  can also give up the cargo and be home at once.
- **Wrecked** (the fight lost): the ship is towed to its base with what is
  fitted. The cargo stays where it fell as a wreck on the map. Any captain
  who gets there recovers it: half the salvage to them, and the rest with
  every gun and part back to its owner, or all of it if they are the owner.
  The nest that did it is still there.
- **Nobody is locked out.** A ship that is towed in is patched for nothing
  to a third of its hull, and one that comes in to a base with less than a
  third of a tank is given that much, so it can leave again the same day.
  The first full repair and the first full tank of each day are free; after
  that they cost salvage.

## Bases: home and outposts

- **Home** is the first base. Every standing outpost is one too. A captain
  can launch from any base: moving between them through lit space is free.
- At a base: repair, refuel, fit, buy and sell, hire, upgrade, bank cargo.
- At home somebody signs on for nothing to a ship with fewer than two
  aboard, until it has two. The last two of a crew cannot be let go.
- **The store** at each base has a small stock that changes every day: a
  few guns, a part or two, sometimes crew. Different bases stock different
  things, and bigger outposts stock better. A captain buys each thing on
  a shelf once a day. Spikes are the exception: every store sells them,
  three at a time, as often as they are asked for, until the rack is full.
- **An outpost** is started by anyone whose ship is there on a trip, on a
  lit sector far enough from other bases, and paid for by anyone from any
  dock. It stands when it is paid in full. Its
  card lists who built it. More salvage raises it: a yard (cheaper
  repairs, a store), then a beacon (exact forecasts and free scans around
  it).
- Outposts are how the border moves. A trip can only go as far as its tank
  from a base, so the house reaches the deep one outpost at a time.
- **What an outpost costs follows the size of the house**: the number of
  captains who played in the last week: gave their ship an order, passed
  on fuel, ended a fight or gave to an outpost. A ship that lands by itself
  is not playing. The house pays the same for each
  of them, and never for fewer than three. A house of eight and a house of
  forty should both reach the source in about the same number of weeks.

## Expeditions: the game while you are away

- From a base, a captain can send the ship to one sector on autopilot. It
  takes real time by distance: 6 hours near, a day farther, three days for
  a long haul. It comes back on its own.
- The autopilot flies the same game: it meets what the sector holds and
  fights it with the ship as it is fitted, by the same fight rules, with a
  plain crew-and-power routine a person at the helm can beat. A win lights
  the sector and brings salvage by the hold. A loss turns the ship back:
  the sector is scouted and the ship comes home hurt. An event sector is
  not lit by an expedition: the autopilot takes the safe choice once,
  scouts the sector and leaves the event for a captain at the helm.
- An expedition can be sent to a dim sector to hold it, or to one the dark
  took to take it back: the autopilot fights the shade there.
- An expedition that lands far out sometimes brings a rumour of a station.
  One that was turned back brings none.
  It can find a station and cannot shop at one.
- On autopilot no crew die and no wreck is left (pillar 5).
- The ship is in one place: docked, on a hand flown trip, or on an
  expedition.
- A captain in the middle of a hand flown trip can hand the helm to the
  autopilot to bring the ship back to a base over real time: six hours
  from near, half a day from farther, a day from far out.

## Shared fights: sieges and the Old Signal

One mechanic, two sizes: a target that needs wins from many different
captains inside a window, each win a normal fight flown whenever that
captain is around. Whoever leaves or loses one has another go at that same
one the next day; winning is not limited.

- **A siege.** From time to time the dark moves on a frontier outpost. The
  siege needs a number of wins, set by how many captains are active, each
  from a different captain, before its window closes. Any captain flies to
  the outpost's sector and fights one wave. Held: every defender is paid
  and named on the outpost's card. Lost: the outpost goes dark and has to
  be paid for again before it is a base. The sectors around it stay lit.
- **The Old Signal.** At the source. It has several voices; each needs
  wins from different captains, as many as the size of the house asks for
  now until somebody has won against it, and never more than that after.
  A voice keeps the wins against it until it falls silent, unless nobody
  wins against it for two weeks. A silent voice stays silent for a week
  and then comes back whole. So the house gathers its wins against the
  hard voices first and silences the easy ones last. When all are silent
  at once the heart opens for three days and needs its own wins. Every fight there is the hardest in the game and losing one is
  a wreck like any other. No storm bends a fight at the source, so the end
  is as hard in one world as in the next. When the heart falls, the atlas
  is done.

## The dark takes ground back

The border moves both ways. What the house lights it has to hold, and the
dark answers the house: the harder the house pushed yesterday, the more
the dark takes tonight.

- **Every night the dark marks sectors**: one for every two captains who
  played the day before, rounded up, and never more than one in six of the
  lit ground no base shelters, though one at least while any lies open.
  Playing is giving the ship an order: a ship
  that lands by itself is not playing. With nobody playing the dark marks
  nothing, so a house on holiday comes back to the map it left.
- **A marked sector is dim.** It is still lit in every rule: safe to
  cross, good for a forecast, a road between bases. Everyone sees it on
  the chart and in the log. Still dim at the next night, it goes dark.
- **Which sectors.** Only the edge: lit sectors with dark beside them,
  outside every base's shelter, the farthest from a standing base first.
  Home shelters everything within four jumps (the doorstep and the
  shallows), an outpost two, a yard three, a beacon four. So where the
  house builds is where the map stays, and an outpost lost to a siege
  takes its shelter with it.
- **Holding a dim sector** is a fight like a hunt, open to everyone: a
  shade of the kind that lives that far out. The first captain to win it
  lights the sector again, is paid as for a hunt, and is on its card as
  the one who held it. Whoever is still fighting for a dim sector when
  the night takes it wins it back all the same, for the pay of a hunt.
- **A sector the dark took** is dark again and holds a shade, never the
  event or the find it had. The names on it stay, with their finders.
  Whoever clears it lights it again and is on its card as the one who
  took it back. It pays as a nest does, without a find. Whoever comes
  second is paid the same, without the jump back.
- **A road can be cut.** With dark between two bases, moving between them
  is no longer free: somebody has to fly the gap and light it. Nobody is
  stranded: from a base that is cut off, a captain can always have the
  ship towed home for nothing, whether it is fit to fly or not. It takes
  as long as an expedition that far out, and the ship is away for it.
  Only a ship at an outpost that fell is home at once.
- **What the dark never takes**: home, the sector an outpost stands on (a
  siege is how the dark comes for those), anything in a base's shelter, a
  name, a find, and anything in a finished world. A sector that was dim
  when a base's shelter reached it stays dim until somebody holds it, and
  is not lost while the shelter stands.
- **The front is news.** The log and the card on the hub say what went
  dim, what was held and what was lost: "The dark is on three sectors
  past Cold Lantern."

## Stations

An outpost is built and gives reach. A station is found and gives
something nobody else sells.

- **A world hides seven stations**, placed by the seed: one in the
  shallows, so every captain can reach one in the first week, two more
  before the wall, three in the deep and one near the source. A station
  is the main site of its sector: clear the sector and it is found, named
  by its finder and drawn like any find.
- **A station is not a base.** No repairs, no fuel, no banking, no
  launching. It is a stop on a trip flown by hand: with the ship in its
  sector the captain can go to its counter. No outpost can stand on a
  station's sector: the trip there stays a trip.
- **Each station keeps one or two signature things**: a gun or a part,
  sold nowhere else and found nowhere else. A signature thing bends a rule nothing else bends, so it opens a
  way through some fights that no other kit has. It is never simply
  stronger: the rule under "Guns and parts" holds for it too.
- **Paid from the bank**, at a fixed price, and one of each thing at a
  time: a second is not sold to a captain who still has the first, aboard,
  in the locker or in a wreck of theirs still out there, and one who lost
  it for good can buy it again. A ship fits one of each. What is bought
  is cargo like any other until the ship docks or the thing is fitted,
  and is lost with the ship.
- **What a station keeps is known only to those who have been there.**
  Everyone sees that a station was found, where, its name and its finder.
  Its counter is shown only to a captain whose ship has stood in its
  sector on a trip by hand. Telling the house is done in words, in chat:
  knowing costs nothing, and the trip is still each captain's own to fly.
- **Every world's stations are different.** The seed draws the seven
  from a larger set of signature things, and where each stands, so what
  was true in the last atlas is not true in this one.
- **Three of them matter at the end.** Among a world's stations are the
  answers to three of the four voices of the Old Signal, never to all
  four: with its answer a voice is a fair fight, without it a brutal one.
  Which voice has no answer differs from world to world, so every world
  has one voice the house has to break the hard way, and three reasons
  to look.

## Rumours

A rumour says roughly where a station is that nobody has found yet.

- A rumour is a ring on the captain's own chart, and the station is
  somewhere inside it. A vague one is nine sectors across, a close one
  five, and an exact one is the sector. The middle of a ring is not the
  station.
- **Where they come from**: the keeper of a station gives every captain
  who comes one rumour of the nearest station nobody has found, so each
  station leads to the next; an expedition that lands far out sometimes
  brings one; some events have a choice that gives one; a recovered
  wreck's log can hold one.
- A second rumour of the same station makes the ring smaller.
- A rumour is the captain's own: it is not in the log and not on the web.
  The house hears of it when the captain says so. When the station is
  found, every ring for it goes.

## The end, and the next atlas

- The world closes: no launches, the map frozen, a last page listing every
  captain with what they lit, named, built and defended.
- The finished atlas stays on the web until the next world opens. Keeping
  every finished atlas on the web for good is wanted and not built: the
  rows stay in the database, and the page shows only the open world.
- A new world opens a few days later with a new seed. A captain keeps the
  hull designs they own and a mark for each atlas finished. Salvage, guns,
  parts, system levels and crew start over.

## Being seen

- **Names** on sites, shown with the finder, on the map and on the card.
- **The log**: the house's news in the atlas page, newest first. Sectors
  lit and named, outposts started and standing, sieges, wrecks and
  recoveries, crew lost, locks opened, the Signal's voices falling,
  stations found, sectors gone dim, held, lost and taken back.
- **Cards**: a site's picture, name, finder, reading and place.
- **The web atlas**: the whole map as a public page at `/atlas`, with
  every name and its finder, the outposts and who built and held them, the
  siege that is on, the Old Signal's state and the recent log. Every named
  find has a page of its own with its picture, made to be pasted into a
  chat, and its card in the game shows that address. The page keeps the
  dark dark: a dark or scouted sector says nothing of what it holds, ships
  are only counted, and log lines about wrecks, cargo and crew stay inside.
  It shows the front, dim sectors and ground the dark took back, and a
  found station as a find like any other: never what a station keeps, and
  never a rumour.
- **Notices**: a ship back from an expedition, a siege on, a wreck of
  yours recovered. On the atlas page and on its card in the Games hub.

## Salvage: where it comes from and where it goes

- In: clearing sectors, sites, events, wrecks recovered, sieges held,
  expeditions.
- Out: system levels, the reactor, guns and parts, crew, fuel and repairs
  past the free ones, hull designs, outposts and their levels.
- An outpost and a ship upgrade should compete for the same salvage: a
  captain always has two good uses for it.

## Pace (what the simulations are held to)

- A hand flown trip: 20 to 40 minutes, three to six dark sectors.
- A new captain wins the first fights with care and loses a ship in the
  first week if careless. Measured with the first ship and a careless
  hand (guns set once and forgotten, the gunner sent to every broken
  room): 92 fights won in 100 on the doorstep with 1 ship lost, 63 won and
  19 lost in the shallows, 1 won and 89 lost in open near space. A hand
  that aims wins every fight in sheltered ground.
- A house of thirty daily captains reaches the wall in about three weeks
  and has its fix on the source in ten to twelve. A house of eight does
  the same within two weeks more. Two worlds differ by no more than three
  weeks. Measured by the world simulation on five worlds, with captains
  who aim and keep time: the wall on day 20 for thirty, on day 15 and 16
  for eight who all play every day and on day 18 and 19 for a mixed
  eight; the fix on day 65 for thirty, on day 63 for both keen eights
  and on day 70 and 77 for the mixed eights. The fix comes about a week
  early for thirty and for a keen house.
- From the fix to the fall of the heart takes one to three weeks. Measured:
  9 days for thirty. Missed on both sides for eight: 3 to 5 days for a
  keen eight, whose ships are all finished weeks before the fix, and 23
  and 31 days for a mixed eight, where three captains carry the fights.
- A captain at the helm has at least three fights worth flying to on every
  day of the atlas, the first and the last. Counted: the hunts of the day
  the tank reaches, one of them harder on purpose, and plain fights the
  ship is a match for within a trip of three dark sectors. Measured on a
  house of four over six worlds: true on every one of 1,008 looks. The
  first captain into a new world has them only behind the dark beside
  home.
- Nobody is ever locked out. A beaten captain can launch again the same
  day: a towed ship is patched to a third of its hull, a ship in at a base
  has a third of a tank, and home crews a ship up to two for nothing.
- Played well, a won fight costs between a seventh and a third of the
  hull, so a trip is a question of when to turn home. Measured with a
  tier's own kit: 19 to 29 percent.
- Aim beats the autopilot, and timing beats aim. Measured in fights won in
  100 with a tier's own kit, autopilot, then aim, then aim with timing:
  55, 67 and 74 near home, 48, 55 and 69 in the mid belt, 47, 59 and 68
  far out, 47, 54 and 69 in the deep, 36, 48 and 55 at the source. The
  source figures are not measured against the voices as they are now.
- The starting ship has two different guns, so the first fight already
  asks which to use, and wins its first near fights played with care.
- A player who only sends expeditions lights about a tenth of what a
  player at the helm does, and can afford the same ship a few weeks later.
  Measured: 8 to 12 percent. Missed for the ship: after twelve weeks it
  is worth about nine tenths of the ship of a helm's day 14.
- No gun, part or hull design wins more than two fights in three across
  the enemies of its tier on the autopilot.

### The dark, stations and the world simulation

Targets, measured by the world simulation on five worlds of 112 to 140
days: two of eight captains who all play every day, two of a mixed
eight, one of thirty.

- A house that plays every day keeps between two thirds and four fifths
  of the ground it lights outside a base's shelter. Measured at the end
  of a typical week: 82 to 95 percent, so the dark presses less than
  meant on a house that plays.
- The wall and the source come no more than a quarter later than they
  would with no dark taking ground. Not measured since the bearings: no
  world was played with the dark off.
- On two days in three there is a dim sector some captain can reach and
  dares to hold. Measured: 70 to 99 days in 100.
- With half of a house of eight still playing, no week ends with less lit
  ground than it began with. Measured: no such week in 30. A full house
  of eight had one in 48, and houses of four had one each.
- A road between two bases is cut in fewer than one week in four.
  Measured: none to one week in nine.
- A house that stops playing loses no more than what was dim on its last
  night. Measured while a ship that landed still counted as playing: 5
  to 8 sectors lost with 4 dim. Not measured since that count was put
  right.
- A house of eight finds its first station in the first week, and most
  worlds have all seven found before the heart falls. Measured: the first
  on day 1 to 3 in six worlds of eight and on day 12 in one, and six or
  seven of seven found by the fall of the heart.
- A voice of the Old Signal asks for the best ship and its answer. The
  best ship a captain can bring, any hull with the best shop guns and
  parts, flown in time and in calm air, wins a voice 15 to 30 times in
  100 without its answer and 55 to 75 with it; the best barge with the
  answer wins 35 to 55. Measured in fights won in 100, best ship without,
  best ship with, best barge with: the hum 15, 66 and 56 with a salt
  line, the click 26, 72 and 68 with a patient knock, the carrier 21, 68
  and 51 with fire doors, the whisper 28, 56 and 51 with a lead curtain.
  The click is held to every hull and not to the barge alone, as few
  guns get through to it: each hull's best ship wins 8 to 30 without the
  knock and 35 to 77 with it. Measured: 12 to 26 without and 43 to 72
  with. A ship with ordinary guns that do not suit the voice wins next to
  nothing, answer or no answer: against the click the knock wants a spike
  gun beside it, and a barge with the knock beside a hammer, a stutter,
  hail or a snow gun wins 0 to 2 in 100. All of this is flown in time. A
  captain who aims and does not keep time does better than that at the
  whisper, in a copy of the fight outside the arena: 55 in 100 without
  the answer in an outrigger, and 72 in a barge with it. The whisper is
  not yet held to the better of the two hands.
- No signature thing breaks the two in three rule above, and each is the
  best answer to at least one enemy and of no use against another.
  Measured: none goes over 62. The skeleton key's best answer is the lost
  ferry, 69 to 83 in 100. The bilge valve is meant for the hive (20 to 41
  on the autopilot in a small look, nothing for a hand that keeps time)
  and the static stove for the snow (not measured as it is now).
- Bold choices are balanced by judged prices, not by measured ones: what
  they do to a house's salvage and hull is not measured yet.

**The world simulation** is the tool all of "Pace" is measured with, and
it has to be good enough to trust: a whole house played through the real
rules, day by day, with nothing of the service or the database in it.

- It plays any number of captains, each with a habit (at the helm every
  day, a few days a week, weekends only, expeditions only, gone after a
  week) and a hand (careless, aiming, timing: the routines the arena
  holds).
- It plays all of the game: trips, events and their choices, fights,
  expeditions, hunts, outposts, sieges, the dark taking ground, stations
  and rumours, the Old Signal, the end of a world.
- One command runs a house, a seed and a number of days and prints a
  report: the map day by day (lit, dim, lost, taken back, bases, roads
  cut), what each captain did and has, where salvage came from and where
  it went, which foes and events were met and how each went, and what was
  found when.
- It says what went wrong in plain lines: a captain with nothing to do, a
  captain who cannot get going again, a day with no front, a station
  nobody could reach, a house going backwards.
- Its captains choose a ship for the source the way a house would learn
  it: trial fights by their own hand rank the sets they could field, the
  ship they will really bring is tried as it is before a costly move, and
  a set somebody won with is copied first. A captain whose ship stands no
  chance at a voice stays away for a week and tries again.

## Known and not yet put right

What the arena and the simulation have shown and nobody has fixed. Each
is a fact about the game as it is, with the number behind it.

- **The whisper is too easy for a captain who aims and does not keep
  time.** 55 in 100 without its answer in an outrigger (hammer, torch,
  big hush) and 72 in a barge with it, against targets of 15 to 30 and 35
  to 55. Measured in a copy of the fight, not in the arena. The voices
  report (`fight/shelf_test.rs`) flies the timing pilot alone, so it does
  not see this. It should fly both hands and hold the better one.
- **The timing pilot holds a jammer back from its volley**
  (`time_guns` in `fight/pilots.rs`), which is why it wins 0 with the ship
  the aiming pilot wins the whisper with. Freeing it moves the voices:
  the whisper then fits its bands only at hull 91, and narrowly (72 at
  hull 90, 26 at hull 93), and a knife wins the click 42 in 100 without
  the knock. So the pilot and the two voices have to be done together.
- **The patient knock works beside a spike gun and beside little else.**
  On a bare barge against the click: harpoon 55, splinter 49, needle 29,
  cold spike 26, every other shop gun 0 to 2.
- **A keen house ends its world too fast.** 3 to 5 days from the fix to
  the fall of the heart, against a target of one to three weeks: all
  eight ships are finished weeks before the fix and each voice asks a
  house of eight for two wins. A mixed eight takes 23 to 31 days, with
  three captains carrying the fights.
- **The fix comes about a week early** for thirty and for a keen eight
  (day 63 to 65, against weeks ten to twelve).
- **The dark presses less than meant.** A house that plays keeps 82 to 95
  percent of its open ground at a week's end, against two thirds to four
  fifths.
- **Most pairs of guns win nothing at a voice.** Of 204 pairs of shop
  guns on a barge with the answer and two good parts, flown by the
  aiming pilot, the middle pair wins 0 at the hum, the whisper and the
  carrier, and 5 to 16 pairs win 20 or more. Parts count as much as guns:
  torch and big hush at the whisper win 2 bare, 19 with the curtain and
  72 with the curtain, a loading rail and spare plates. Nothing in the
  game tells a captain which sets work but a fight lost.
- **The simulation's own guess at a fight is poor** (`voyage/sim/weigh.rs`):
  it rates a cold spike beside the knock above a harpoon, where the
  fights say half. Trial fights overrule it wherever one was flown.
- **Not measured:** a world with the dark off since the bearings, the two
  slow band tests in `voyage/sim/sim_test.rs` since the bearings, and the
  source figures of "aim beats the autopilot" against the voices as they
  are now.

## Switched off until it is ready

The atlas is behind one switch in the config. With it off nothing of the
atlas shows, no world opens and no loop runs.

Left for later, on purpose: the deadchannel city as the home port, the gate
at the wall for players with a bio and an invitation, the haunting,
captains signing on as crew of each other's ships, boarding the enemy, and
trades a station teaches one of the crew.

## Build state

- Built and played from the Games hub: everything in this file but what is
  under "Left for later". The dark taking ground back, stations and
  rumours are built and have been played by the tests and the simulation
  only, not yet by a house.
- The world simulation (`voyage/sim/`, `make atlas-world`) plays
  everything in this file.
- The numbers under "Pace" marked as measured come from the arena
  (`fight/arena_test.rs`, `fight/play_test.rs`) and the house simulation
  (`voyage/sim/sim_test.rs`). Where one misses its target, the line says so.
