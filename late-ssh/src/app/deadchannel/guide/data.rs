//! The undercity guide's copy: every key and every rule of the street,
//! the fight, the counters, and the wire, in the voice's register. Kept
//! out of the site guide (`app/help_modal`) on purpose: that one is fed to
//! the bot, and the street is for runners to read themselves.
//!
//! This is the one place a runner is told how the city works, so it is
//! kept exact: a key, a price, a rule, or a counter that changes changes
//! here in the same change (city/CONTEXT.md). Every noun passes the
//! screenshot test (static, signal, glyph, ration, bit, wire), lowercase.
//!
//! Prose carries four marks the renderer reads: `` `f` `` is a key, drawn
//! as a lit chip; `*40,000 chips*` is a number or a name that matters,
//! drawn bright; `‹jab›` is a card, drawn in its neon with the marks kept,
//! the way every screen of the game names a card (a name that is no card
//! fails `ui_test`); and `{patch}` is an action, drawn in the action green
//! without the braces, or a glyph's move (`{hits}`, `{gathers}`,
//! `{heavy}`, `{noise}`) in the color the scene warns with. Nothing else
//! in the copy uses a backtick, an asterisk, an angle mark, or a brace.

use crate::app::deadchannel::city::map::Neon;

/// One heading, the neon it burns in, and what sits under it.
pub struct Section {
    pub title: &'static str,
    pub neon: Neon,
    pub blocks: &'static [Block],
}

/// The pieces a section is built from, each drawn its own way so the
/// guide reads at a glance instead of as a wall.
pub enum Block {
    /// The game's loop, stage by stage, drawn as one chain of arrows.
    Loop(&'static [&'static str]),
    /// What the whole game pays, boxed apart: a title and its lines.
    Prize {
        title: &'static str,
        lines: &'static [&'static str],
    },
    /// Keys and what each does, laid out as a grid of chips.
    Keys(&'static [Key]),
    /// Numbers that run the day, the number bright and its meaning beside.
    Figures(&'static [Figure]),
    /// One rule, a sentence or two, as a bullet. Marks allowed.
    Rule(&'static str),
}

pub struct Key {
    pub key: &'static str,
    pub does: &'static str,
}

pub struct Figure {
    pub value: &'static str,
    pub means: &'static str,
}

/// The guide, top to bottom. The first section is the whole game in a
/// screen, for the runner who reads nothing else; every rule it states is
/// spelled out again in its own section under it.
pub const SECTIONS: &[Section] = &[
    Section {
        title: "the short version",
        neon: Neon::Amber,
        blocks: &[
            Block::Loop(&[
                "walk the road",
                "buy gear",
                "hit level 15",
                "kill the Old Signal",
                "go again",
            ]),
            Block::Prize {
                title: "the prize",
                lines: &[
                    "*40,000 chips* for putting down the Old Signal, once every 30 days",
                    "a *mark* behind your name on the wire that never comes off",
                ],
            },
            Block::Keys(&[
                Key {
                    key: "←↑↓→",
                    does: "{walk} (hjkl too)",
                },
                Key {
                    key: "enter",
                    does: "{go in} a door",
                },
                Key {
                    key: "f",
                    does: "{open} the road",
                },
                Key {
                    key: "1-5",
                    does: "{play} a card",
                },
                Key {
                    key: "e",
                    does: "{end} your turn",
                },
                Key {
                    key: "a",
                    does: "{auto}: play the turn for me",
                },
                Key {
                    key: "r",
                    does: "{run}",
                },
                Key {
                    key: "p",
                    does: "{patch} your signal to full",
                },
                Key {
                    key: "0",
                    does: "{back up}",
                },
                Key {
                    key: "?",
                    does: "{open} this guide",
                },
            ]),
            Block::Figures(&[
                Figure {
                    value: "10",
                    means: "steps of road a day, five of them fights",
                },
                Figure {
                    value: "00:00 utc",
                    means: "signal and steps refill, and the road is a new one",
                },
                Figure {
                    value: "0 signal",
                    means: "the street takes your bits, done till the refill",
                },
            ]),
            Block::Rule(
                "`f` opens *the road*: ten steps, three lanes, the same road for every runner today. each step goes to your lane or the one beside it. half the steps are glyphs; the rest are a {rest} or a {cache}, and one of them has a *crossing* on one lane.",
            ),
            Block::Rule(
                "a fight is a *hand of cards*: five drawn, three energy a turn, and the glyph shows its next move before you play. `a` plays the obvious turn for you, every turn if you like. at levels *3*, *6*, *9*, and *12* you pick a *new card* for the deck.",
            ),
            Block::Rule(
                "*gear is the cards.* your weapon is what a strike hits for, your armor what a block holds. at the armorer `w` buys the weapon and `a` the armor, bits only. a level pays for about *one tier of each*: every level you gain, go back for the next piece.",
            ),
            Block::Rule(
                "the road shows you the fight before you take it. *grim* means your gear is behind: `g` {steps down} to the glyph a level below, for half the pay.",
            ),
            Block::Rule(
                "`p` {patches} your signal to full from anywhere for a bit a point, times your level, *once a day*. spend it before the fight that needs it, not after a drop: the roll is the next one.",
            ),
            Block::Rule(
                "two nodes of every road are *bright* glyphs. they are harder, pay double bits, and always leave a *crystal*. a crystal buys a glass or a pour at dead air, three buy the next piece up at the blade shop, no bits asked, two more a tier past your level, and ten ink a draft at ink for good.",
            ),
            Block::Rule(
                "at *level 15* with the exp to leave it, the next glyph on the road is *the Old Signal* instead: *300* signal, *35* attack, *22* defense, and no bits.",
            ),
            Block::Rule(
                "put it down and you wake at level 1 with bare hands, fifty bits, an empty locker, and no crystals. the *mark* is your paragon level (▚3╬2 on the wire): a point of attack and defense each, up to five, and the same ladder to climb again. with a mark, the road waits at *3*, *6*, *9*, and *12* until you fight a bout at *the ring*.",
            ),
        ],
    },
    Section {
        title: "the street",
        neon: Neon::Cyan,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "←↑↓→",
                    does: "{walk} (hjkl too)",
                },
                Key {
                    key: "shift+walk",
                    does: "{run} six steps, stopping at the first door",
                },
                Key {
                    key: "enter",
                    does: "at a door: {go in}",
                },
                Key {
                    key: "enter/esc",
                    does: "inside: {back out} to the street",
                },
                Key {
                    key: "0",
                    does: "{back up} to the clubhouse",
                },
                Key {
                    key: "esc",
                    does: "with nothing open: {up} to the chat, #lounge open",
                },
                Key {
                    key: "?",
                    does: "{open} this guide",
                },
            ]),
            Block::Rule(
                "`enter` at the wire, the cable by the stairs, also goes back up to the clubhouse.",
            ),
            Block::Rule(
                "the lit shops, and what each is for. every one has its own section further down.",
            ),
            Block::Figures(&[
                Figure {
                    value: "the armorer",
                    means: "weapons and armor, fifteen tiers, for bits",
                },
                Figure {
                    value: "patch",
                    means: "your signal back to full, once a day, for bits",
                },
                Figure {
                    value: "the lockers",
                    means: "bits a dropped signal cannot reach, a tenth kept going in",
                },
                Figure {
                    value: "the bits machine",
                    means: "a loan the price of a piece, paid back out of your kills",
                },
                Figure {
                    value: "dead air",
                    means: "the bar: a glass or a pour for a crystal, one a day",
                },
                Figure {
                    value: "the blade shop",
                    means: "the next tier up for crystals, no bits",
                },
                Figure {
                    value: "the ring",
                    means: "marked runners duel card against card; anyone bets bits on it",
                },
                Figure {
                    value: "ink",
                    means: "both cards of a draft, for good, for ten crystals",
                },
                Figure {
                    value: "the tailor",
                    means: "your face, the rack opening with your level",
                },
                Figure {
                    value: "prints",
                    means: "a poster you paint, hung on your profile, free",
                },
                Figure {
                    value: "the ledge",
                    means: "the railing: start over at level 1, by choice",
                },
            ]),
            Block::Rule(
                "you are not alone down here. every runner who came down stands on the street until they log out: lit and carrying a light while they are looking, dim where they left off while they are somewhere else upstairs. so are you.",
            ),
            Block::Rule(
                "this guide opened by itself the first time you came down, and never will again.",
            ),
        ],
    },
    Section {
        title: "the sheet",
        neon: Neon::Green,
        blocks: &[
            Block::Rule(
                "the strip top right is you: level, signal, rations, bits, what you owe the bits machine, your crystals, the glass in you, and what you carry.",
            ),
            Block::Rule(
                "*signal* is your health, ten a level. at zero you are off the row until the roll, and the street keeps every bit you had on you. the locker keeps the rest.",
            ),
            Block::Rule("*rations* are steps of the road. ten a day, one spent for every step."),
            Block::Rule(
                "*bits* are the city's money. chips never come down here and never buy anything that hits.",
            ),
            Block::Rule(
                "*crystals* are what bits cannot buy. a glyph of your level leaves one about one kill in twelve, a bright one always. a dropped signal never takes them; an Old Signal mark and the ledge do.",
            ),
            Block::Rule(
                "*the roll* is midnight utc: signal and rations refill together, the deck comes clean, the day's glass wears off, a new road is laid, and nothing refills before then.",
            ),
            Block::Rule(
                "upstairs the frame reads your rations and signal for you while you are off the street.",
            ),
        ],
    },
    Section {
        title: "the road",
        neon: Neon::White,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "enter",
                    does: "at the screen: {open} the road",
                },
                Key {
                    key: "f",
                    does: "the same, from anywhere on the street",
                },
                Key {
                    key: "↑↓",
                    does: "{pick} a lane the next step reaches",
                },
                Key {
                    key: "enter",
                    does: "{step}: {fight} the glyph, {rest} and clear the deck, {take} a cache, {cross} a sleeper",
                },
                Key {
                    key: "g",
                    does: "on a glyph: {step down} to the one a level down, half pay",
                },
                Key {
                    key: "s",
                    does: "once the road is over: {copy} the day's card",
                },
            ]),
            Block::Rule(
                "the screen at the end of the row is where the road starts. it is *ten steps* long and *three lanes* wide, the same road for every runner each day, and a new one at the roll.",
            ),
            Block::Rule(
                "a step spends a ration and goes to the lane you stand in or the one beside it. the map shows the whole road: read ahead, a rest two steps on may not be in reach from where the cache is.",
            ),
            Block::Rule(
                "*five steps* of every road are glyphs in every lane, the first and the last always. every road is five fights, whichever way you walk it.",
            ),
            Block::Rule(
                "a {rest} shakes every static card out of your deck. it never mends your signal: that is {patch}'s, once a day, and the ‹siphon›'s in the fight.",
            ),
            Block::Rule(
                "a {cache} is bits for the taking: *three fifths* of what the glyph of your level pays, and no fight.",
            ),
            Block::Rule(
                "under the map is what waits on the lane you picked. for a glyph: its signal, what it hits for, its moves in the order they come in their colors, its pay, and how the fight reads on the `a` key from where you stand, *easy*, *even*, *risky*, or *grim*. play the hand yourself and you beat the word.",
            ),
            Block::Rule(
                "exp levels you whether your gear is ready or not. when the glyph of your level reads grim, the one below still pays: half, but a kill is a kill. it never leaves a crystal.",
            ),
            Block::Rule(
                "*the bright glyph* sits on two nodes of every road, one lane each, so you walk to it or around it: the glyph of your level with *half as much signal again*, and half your level more attack. its defense is the plain glyph's. it pays *double bits*, the same exp, and always *a crystal*. it costs most of a signal to put down, and the day only has the one patch.",
            ),
            Block::Rule(
                "with your signal down or the road walked, the panel is the day's card: the lane you took, lit by how each step went. `s` copies it to paste anywhere.",
            ),
            Block::Rule(
                "a kill pays *bits* and *exp*. exp climbs the levels, up to *15*, and the wire hears every one.",
            ),
            Block::Rule(
                "a dropped signal ends your day where you stand: the street takes the bits on you, you keep most of the exp, and the road is shut until the roll.",
            ),
        ],
    },
    Section {
        title: "the crossing",
        neon: Neon::Magenta,
        blocks: &[
            Block::Rule(
                "one quiet step of every road has a *crossing* on one lane, beside a rest and a cache: another runner, asleep on their feet. the road says who, their level, their numbers, and what they carry. walk past it or take it.",
            ),
            Block::Keys(&[
                Key {
                    key: "enter",
                    does: "on the crossing: {cross}, and fight them for what they carry",
                },
                Key {
                    key: "r",
                    does: "on the road: {answer} the one who crossed you, no ration",
                },
            ]),
            Block::Rule(
                "a crossing costs a *ration*, like any step. the sleeper fights at *full signal* with your numbers against theirs and one mind: {hits}, {hits}, {gathers}, {heavy}. their cards stay in their pocket; yours do not.",
            ),
            Block::Rule(
                "put them down and you take half of what they were carrying. *no exp*, no kill on the sheet: the road is the way up, the crossing is the money and the story. go down and it is the road's full fall: your signal is down for the day, every bit on you goes to them, and you keep most of the exp.",
            ),
            Block::Rule(
                "a sleeper risks only what they carry. their signal, their exp, and their day are untouched. a crossing takes half of what is on them; the locker takes a tenth and keeps the rest safe. carrying is a bet.",
            ),
            Block::Rule(
                "whoever was crossed and lost is owed an *answer*: within two days, `r` on the road fights the one who did it, no ration, for what they took or half of what they hold, whichever is more, out of their locker too. win and it is back; lose and it is the full fall again. one answer per crossing.",
            ),
            Block::Rule(
                "nobody is crossed by a runner they could not answer. the road reads the sleeper's answer back against you before it shows them: if it would read grim, you walk past. the crossing is between equals, or upward.",
            ),
            Block::Figures(&[
                Figure {
                    value: "2",
                    means: "levels either way: the crossing looks only this far, and only at runners with an answer in them",
                },
                Figure {
                    value: "1",
                    means: "crossing on a sleeper a day, and one between any two runners a day",
                },
                Figure {
                    value: "48h",
                    means: "to answer, from the moment it ended",
                },
            ]),
            Block::Rule(
                "nobody who never joined can be crossed. a runner with their signal down, or a glyph waiting on their row, is off the road that night. the wire hears every crossing: who, which step, and what changed hands.",
            ),
        ],
    },
    Section {
        title: "the hand",
        neon: Neon::Cyan,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "1-5",
                    does: "{play} the card in that slot",
                },
                Key {
                    key: "e",
                    does: "{end} your turn (space and enter too)",
                },
                Key {
                    key: "a",
                    does: "{auto}: play the obvious turn and end it",
                },
                Key {
                    key: "r/esc",
                    does: "{run}",
                },
                Key {
                    key: "enter",
                    does: "after the fight: {back} to the road",
                },
            ]),
            Block::Rule(
                "everyone starts with the same ten cards: four ‹strike›, a ‹siphon›, three ‹block›, a ‹surge›, and a ‹wipe›. five are drawn a turn, you have *three energy* to play them, and what you do not play is discarded.",
            ),
            Block::Rule(
                "a ‹strike› hits for your attack less half the glyph's defense. a ‹surge› is two and a half strikes for two energy. a ‹siphon› is a strike that mends you for three quarters of what it hits: the one heal in a fight. the number is on the card, and a better weapon makes it bigger.",
            ),
            Block::Rule(
                "a ‹block› holds a bit over half your defense and *stays up until a hit eats it*. put it up while the glyph gathers and it is still there when the heavy lands.",
            ),
            Block::Rule(
                "the glyph shows its next move before you play: it {hits}; it {gathers}, which is nothing this turn and a {heavy} for double on the next; or it throws {noise}, static cards and no damage: one, and one more every five levels. every glyph has its own order of moves and keeps to it.",
            ),
            Block::Rule(
                "a hit that gets through leaves a ‹static› card in your deck for the rest of the day. it does nothing but take a place in your hand. one energy throws it out for good, a ‹wipe› clears every one in your hand and blocks too, and a {rest} clears the deck. five is the most a deck holds.",
            ),
            Block::Rule(
                "`r` {runs}, and there are no dice in it: what the glyph meant to do this turn lands on your way out, against whatever block is up. run while it gathers and it costs nothing. the step stays spent and pays nothing. there is no other way out of a fight.",
            ),
            Block::Rule(
                "`a` is the {auto} key, a fine way to play, and it plays every card you can draft. when a {heavy} lands it mutes it or puts two blocks up, it hits with everything else, and energy left over goes on a block if something is landing. it never gives up a hit to block a plain one and never thinks a turn ahead. the hand played well takes about a third of the damage.",
            ),
            Block::Rule(
                "a dropped connection finds the fight waiting on the row, the same hand in it, when you step back in.",
            ),
        ],
    },
    Section {
        title: "new cards",
        neon: Neon::Amber,
        blocks: &[
            Block::Rule(
                "at levels *3*, *6*, *9*, and *12* a new card is waiting for you on the road: one of two, the same two for everybody. `1` or `2` takes it, and the road waits until you do. an inked draft asks nothing: `1` takes both.",
            ),
            Block::Rule(
                "the card goes in *in place of* a ‹strike› or a ‹block›, so a draft never grows the deck past ten: only an inked draft's other card and a {pour} at dead air add one. it stays until the mark; the next climb you pick again.",
            ),
            Block::Rule(
                "*level 3*, for a ‹strike›. ‹jab›: free, hits for three quarters of a strike. or ‹brace›: free, holds a block until a hit eats it.",
            ),
            Block::Rule(
                "*level 6*, for a ‹block›. ‹riposte›: hits for a block and a half plus all the block you have up, and the block stays. or ‹bulwark›: two energy, holds two blocks and a half.",
            ),
            Block::Rule(
                "*level 9*, for a ‹strike›, and both put static to work. ‹burn›: free, two more energy this turn, and one more again for every static card in your hand, burned up. or ‹ground›: a strike, plus one more for every static card in your hand, thrown out with it.",
            ),
            Block::Rule(
                "*level 12*, for a ‹strike›. ‹sever›: a strike that hits for two and a half once the glyph is at half its signal or less. or ‹mute›: two energy, and whatever the glyph meant to do this turn does nothing. a glyph that only {gathers} has nothing to mute.",
            ),
            Block::Rule(
                "every number on a new card comes from your strike or your block, so the armorer makes them all bigger.",
            ),
        ],
    },
    Section {
        title: "the old signal",
        neon: Neon::Red,
        blocks: &[
            Block::Rule(
                "at *15*, once you have the exp to leave it, the next glyph you step onto is the Old Signal instead. it {hits}, floods you with {noise}, {gathers}, and comes down {heavy}, and it has more signal than anything on the road: read the hand for this one.",
            ),
            Block::Rule(
                "put it down and you wake at *level 1*: bare hands, fifty bits, an empty locker, no crystals, and a mark. the mark stays and adds a point of attack and defense (up to five). every level costs what it did. the debt stays too.",
            ),
            Block::Rule(
                "a kill pays *40,000 chips*, at most *once every 30 days*: the one way bits ever turn into chips. a second mark inside the month is yours all the same. your face, your tailor's rack, and your badges stay. the first kill earns [SIG].",
            ),
        ],
    },
    Section {
        title: "the ring",
        neon: Neon::Magenta,
        blocks: &[
            Block::Rule(
                "*the ring* is the lit sign beside the blade shop. two runners who put the Old Signal down fight each other card against card, live, and the street bets bits on it. only a runner with a *mark* can call or be called; anyone standing can watch and bet, there and nowhere else. a call nobody takes is fought anyway: you against *their deck*.",
            ),
            Block::Keys(&[
                Key {
                    key: "r",
                    does: "from anywhere on the street: {step up} to the ring",
                },
                Key {
                    key: "↑↓",
                    does: "{pick} a marked runner on the wire who is not away",
                },
                Key {
                    key: "c",
                    does: "{call} them to the ring",
                },
                Key {
                    key: "a",
                    does: "{take} the call to you",
                },
                Key {
                    key: "x",
                    does: "{say no}, or take your own call back",
                },
                Key {
                    key: "1-4",
                    does: "{flip} a pick of the deck you bring",
                },
                Key {
                    key: "←→",
                    does: "with a bout set: {pick} a corner",
                },
                Key {
                    key: "b",
                    does: "{bet} one press on it",
                },
                Key {
                    key: "1-5",
                    does: "in the ropes: {lay} that card in the next slot, or take it back",
                },
                Key {
                    key: "e",
                    does: "{lock} the round (space too)",
                },
            ]),
            Block::Rule(
                "a call gives them *five minutes* to step in. afterglow sends them a DM and mentions them on the wire, so it finds them wherever they are, and the wire mentions you when they take it. one call out at a time, none while the ring is taken, the same runner not rung again until five minutes have passed, and the same two runners fight *once a day*. a runner who is away is not on the list.",
            ),
            Block::Rule(
                "nobody steps in by then and the bout is set all the same: you fight *their deck*, and the ring lays its rounds, the obvious one every time. the panel and the wire say they are *not here*. the bell, the book, the purse, and the gate are a bout's like any other; it stays off both records, and they cannot step in late.",
            ),
            Block::Rule(
                "a call to you, your own call out, a bout set or on: the street says so in a box at its bottom left, with the `r` that takes you there. nothing walks you to the ring.",
            ),
            Block::Rule(
                "your deck at the ring is the ten, *four picks* of your own (one card of every draft, whatever your level), and the other card of every draft you inked. your level, your gear, your mark bonus, and the day's glass stay outside: both corners hit the same, block the same, and start at *45* signal.",
            ),
            Block::Rule(
                "a call taken, or run out, locks both decks in and sets *the bell* a minute out. until it rings the book is open, and whoever is in the ropes can lay round one.",
            ),
            Block::Rule(
                "*four rounds* at most. every round both hands are open to everyone: five cards and *three energy* each, laid into *four slots* in the order they come out. nobody sees your slots until the round comes out.",
            ),
            Block::Rule(
                "then the slots come out one at a time, both corners at once: blocks go up, a ‹mute› cancels the card across from it, and both hits land together. a hit that gets through leaves a ‹static› in the other deck, and a block stays up until a hit eats it, round to round.",
            ),
            Block::Rule(
                "your hand is five cards on the panel: the number on a card is its key, inside is what it does at the ring's numbers, and its bottom edge is what it costs or, once laid, the slot it sits in. the round that came out is told slot by slot: what each card threw, how much of it the block ate, and both signals after.",
            ),
            Block::Rule(
                "signal at zero puts you down. both down in the same slot is a draw. after round four the higher signal takes it on points.",
            ),
            Block::Figures(&[
                Figure {
                    value: "5m",
                    means: "to step in on a call, then their deck fights",
                },
                Figure {
                    value: "1m",
                    means: "from the bout set to the bell: the book is open",
                },
                Figure {
                    value: "45s",
                    means: "to lay a round, plus six to watch the last one come out",
                },
            ]),
            Block::Rule(
                "when the clock runs out, what you laid is locked. lay nothing and the ring plays the obvious round for you. both locked once the bell has rung, the round comes out at once; against a deck, as soon as you lock.",
            ),
            Block::Rule(
                "a press of `b` is *a cache's worth* of bits at your level, *three presses* at most, all on one corner. in the ropes you can only back yourself. not with a glyph waiting on you. while a bet or a bout of yours is out, the ledge will not have you.",
            ),
            Block::Rule(
                "when it ends, *a tenth* of the pool burns, *a tenth* goes to the winner, and the rest is split among the bets on the winner by their size. a draw, or bets on one corner only, hands every stake back.",
            ),
            Block::Rule(
                "with a mark on you, the ring wants *one bout* at levels *3*, *6*, *9*, and *12*. until you fight it the road is shut: no step, no crossing, no answer. win, lose, or draw, one bout opens every gate up to your level. a first climb never owes one; a mark and the ledge start the count again.",
            ),
        ],
    },
    Section {
        title: "the armorer",
        neon: Neon::Red,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "↑↓",
                    does: "{pick} on the wall, tier 1 to 15",
                },
                Key {
                    key: "w",
                    does: "{buy} the picked weapon",
                },
                Key {
                    key: "a",
                    does: "{buy} the picked armor",
                },
            ]),
            Block::Rule(
                "bits only, and only a tier above the one you carry. the piece you hand back comes off the price at *three quarters* of what it cost.",
            ),
            Block::Rule(
                "the whole wall is for sale from day one, if you have the bits, and every tier past your level costs *half as much again*. *a tier behind your level is a fight; two behind is a drop.*",
            ),
        ],
    },
    Section {
        title: "patch",
        neon: Neon::White,
        blocks: &[
            Block::Rule(
                "`p` opens patch from anywhere on the street. `p` again {patches}: your signal back to full. *a bit a point, times your level, once a day*: the roll is the next heal. it does not touch the static in your deck.",
            ),
            Block::Rule(
                "not while the signal is down, not with a glyph waiting on you, not once you are spent for the day (the roll brings it back for nothing), not when there is nothing to fix, and not twice in a day.",
            ),
        ],
    },
    Section {
        title: "the lockers",
        neon: Neon::Cyan,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "d",
                    does: "{lock up} everything on you",
                },
                Key {
                    key: "w",
                    does: "{take out} everything",
                },
            ]),
            Block::Rule(
                "a dropped signal never reaches the locker. it keeps *a tenth* of every deposit, rounded up, so a single bit is not worth the walk. taking it out is free.",
            ),
            Block::Rule(
                "not with a glyph waiting on you. an Old Signal mark empties it, and so does the ledge.",
            ),
        ],
    },
    Section {
        title: "the bits machine",
        neon: Neon::Amber,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "b",
                    does: "{borrow} up to the cap",
                },
                Key {
                    key: "r",
                    does: "{repay} it from what you carry",
                },
            ]),
            Block::Rule(
                "it lends *the price of a piece at your level*, less what you already owe. the blade now, the kills later.",
            ),
            Block::Rule(
                "it adds *a tenth* of every loan to the debt, rounded up, once. the debt never grows after that, and *half* of every glyph's and every cache's bits goes to it until you are square.",
            ),
            Block::Rule("a drop does not clear it. neither does a mark, or the ledge."),
        ],
    },
    Section {
        title: "dead air",
        neon: Neon::Amber,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "s",
                    does: "{static on ice}: attack",
                },
                Key {
                    key: "d",
                    does: "{dead air, neat}: defense",
                },
                Key {
                    key: "t",
                    does: "{test pattern}: more signal, and filled",
                },
                Key {
                    key: "f",
                    does: "{feedback}: a ‹surge› in tonight's deck",
                },
                Key {
                    key: "u",
                    does: "{squelch}: a ‹burn› in tonight's deck",
                },
                Key {
                    key: "o",
                    does: "{sign-off}: a ‹mute› in tonight's deck",
                },
            ]),
            Block::Rule(
                "the bar pours for *a crystal a glass*, *one glass a day*, and it wears off at the roll. the first two add a point and one more every four levels; the test pattern adds two signal a level and fills you.",
            ),
            Block::Rule(
                "a {pour} is a card instead: it rides every deck dealt today. look at the road before you order: a ‹surge› for the bright glyph, a ‹burn› for a day of {noise}, a ‹mute› for a {heavy} hitter.",
            ),
            Block::Rule(
                "not while the signal is down, not with a glyph waiting on you, and not once you are spent for the day.",
            ),
        ],
    },
    Section {
        title: "the blade shop",
        neon: Neon::Red,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "w",
                    does: "{buy} the next weapon up from yours",
                },
                Key {
                    key: "a",
                    does: "{buy} the next armor up from yours",
                },
            ]),
            Block::Rule(
                "the next tier up from what you carry, for *three crystals* and no bits up to your level, and *two more for every tier past it*. the armorer sells the same piece for bits, and the panel shows you what the wall asks. nothing is made past the top of the wall.",
            ),
        ],
    },
    Section {
        title: "ink",
        neon: Neon::White,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "↑↓",
                    does: "{pick} a draft, level 3 to 12",
                },
                Key {
                    key: "i",
                    does: "{ink} the picked draft",
                },
            ]),
            Block::Rule(
                "a draft inked is *both its cards*: the one you picked and the one you did not. inked now, the other joins your deck next fight. a mark takes your cards with the rest, but on every climb after, at that level, `1` on the road gives you both. *ten crystals*, and nothing takes it back: not a mark, not the ledge.",
            ),
            Block::Rule(
                "the needle takes *one draft for every mark you hold, and one more*, four at most, and only a draft your level has reached.",
            ),
        ],
    },
    Section {
        title: "the ledge",
        neon: Neon::White,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "r",
                    does: "at the railing: {lean out}",
                },
                Key {
                    key: "r again",
                    does: "{step off}",
                },
            ]),
            Block::Rule(
                "a step off starts you over: *level 1*, bare hands, nothing on you, no crystals, and nothing in the locker. any other key leans you back in.",
            ),
            Block::Rule(
                "your marks, your inks, your peak, your kills, your face, today's rations and the static in your deck, and the debt come down with you. not while your signal is down, not with nothing to lose, and the wire hears it.",
            ),
        ],
    },
    Section {
        title: "the tailor",
        neon: Neon::Magenta,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "↑↓",
                    does: "{row}: hood, eyes, coat, mark",
                },
                Key {
                    key: "←→",
                    does: "{pick} from its rack",
                },
                Key {
                    key: "t",
                    does: "{tint}: turn it",
                },
                Key {
                    key: "r",
                    does: "{shuffle} the lot",
                },
                Key {
                    key: "s",
                    does: "{wear it}",
                },
                Key {
                    key: "enter/esc",
                    does: "{back}: a draft not worn is dropped",
                },
            ]),
            Block::Rule(
                "the mirror edits your face. the rack opens by level: three pieces a slot and a tint every three levels, white alone at 15. what you have opened stays opened.",
            ),
            Block::Rule(
                "the face is on every message you post in #deadchannel and on your profile.",
            ),
        ],
    },
    Section {
        title: "prints",
        neon: Neon::Cyan,
        blocks: &[
            Block::Keys(&[
                Key {
                    key: "type",
                    does: "{paint} at the cursor, in the brush's colour",
                },
                Key {
                    key: "←↑↓→",
                    does: "{move} the cursor",
                },
                Key {
                    key: "shift+←↑↓→",
                    does: "{select}: typing fills it, ⌫ clears it",
                },
                Key {
                    key: "⌫/del",
                    does: "{erase}",
                },
                Key {
                    key: "enter",
                    does: "{a row down}",
                },
                Key {
                    key: "^c ^x ^v",
                    does: "{copy}, {cut}, {paste} a piece of it, its colours kept",
                },
                Key {
                    key: "^k",
                    does: "{next tint}, or the colour picker once you hold a mark",
                },
                Key {
                    key: "^]",
                    does: "{glyphs}: the picker of every glyph",
                },
                Key {
                    key: "^s",
                    does: "{save it}: it hangs on your profile",
                },
                Key {
                    key: "^d ^d",
                    does: "{burn it}: the second press does it",
                },
                Key {
                    key: "esc",
                    does: "{back}: the picker, the selection, then the street. a poster not saved is dropped",
                },
            ]),
            Block::Rule(
                "the poster is *32 by 12*, free, and yours to paint. it hangs on your profile beside your face, in the terminal and on the web, for anyone who looks. without one your profile shows the test card.",
            ),
            Block::Rule(
                "the brush starts on *the tailor's seven tints*, every one of them, whatever your level. *one Old Signal mark* opens every colour: `^k` opens the picker instead.",
            ),
            Block::Rule(
                "at prints every key paints, `?` and the digits too: `esc` is the way out. a poster that breaks the rules of the house is taken down, like a piece on the artboard.",
            ),
        ],
    },
    Section {
        title: "the rest of the row",
        neon: Neon::Cyan,
        blocks: &[
            Block::Rule("the bands and the board are catalogs. nothing is for sale in them yet."),
            Block::Rule(
                "a shop with its sign lit does something. a shop with its sign dark is *not open yet*, and says so at the door.",
            ),
            Block::Rule(
                "the noodle cart, the umbrella stall, the reader, and the stairs talk when you press `enter`. the railing over the drop shows the lower city until `enter`.",
            ),
        ],
    },
    Section {
        title: "the lounge",
        neon: Neon::Amber,
        blocks: &[
            Block::Rule(
                "now and then a glyph leaks into *#lounge*. only runners see it: it stands in the composer, where you type, and nobody upstairs sees a thing.",
            ),
            Block::Keys(&[Key {
                key: "/hit",
                does: "{hit} it (typed in the composer; never posts)",
            }]),
            Block::Rule(
                "a *flicker* dies to one hit and leaves a cache's worth of bits for whoever landed it. a *howler* takes *three hits from three different runners* and leaves a crystal for each. one hit per runner per glyph: a howler needs the room.",
            ),
            Block::Figures(&[
                Figure {
                    value: "3",
                    means: "flickers a day, one in each eight hours of the UTC day, at a moment the dice pick",
                },
                Figure {
                    value: "1",
                    means: "howler a day, at a moment the dice pick, once two runners are in the lounge",
                },
                Figure {
                    value: "5m / 10m",
                    means: "a flicker and a howler stay that long, then slip away",
                },
            ]),
            Block::Rule(
                "a glyph lands only while a runner is looking at #lounge, and one that nobody puts down in time slips away: the wire says so, and nobody is paid. no exp, ever: the climb's pace stays the road's.",
            ),
            Block::Rule("a dropped signal cannot hit. nothing in the lounge hits back."),
        ],
    },
    Section {
        title: "the wire",
        neon: Neon::Green,
        blocks: &[
            Block::Rule(
                "*#deadchannel* is the game's own log. what happens to runners posts there as news: a signal dropped, a level gained, the Old Signal put down, a step off the ledge, a first kill, a lounge glyph put down, a crossing and what it moved, a call to the ring, a bout set, and how it ended. the wire rings you only when something happens to you: crossed in your sleep, called to the ring, or your call taken or run out.",
            ),
            Block::Rule(
                "your name there wears your mark and your level in the newest tint it opened: grey to 3, phosphor to 6, cyan to 9, magenta to 12, red to 14, white at 15. marks ride behind the Signal's glyph: ▚3╬2.",
            ),
            Block::Rule(
                "`p` on a runner's message opens their profile, and under the bio a runner sees the runner: level, kit, glyphs down. people upstairs do not.",
            ),
            Block::Rule(
                "/leave in #deadchannel shuts the door. the runner keeps its face and waits. /join #deadchannel opens it again.",
            ),
        ],
    },
];
