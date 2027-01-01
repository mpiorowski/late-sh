//! The glyphs half way to the wall. Each takes away something the ones
//! nearer home let you keep.
//!
//! Above each foe is its lock: what beats firing everything at its hull,
//! what gets worse with time, two ways through and the part worth finding.

use super::guns::GunId;
use super::model::{Air, Fire, FoeSpec, Guard, Habit, Loot, Nature, Phase, Rank, Tier};
use super::parts::PartId;
use super::short::{door, room, system};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::blueprint::{Area, Blueprint, RoomUse, System, Tile};
use crate::app::atlas::ship::model::SystemLevels;
use crate::app::atlas::unit::{Beats, HullPoints, Level, Percent, Power, Spikes};

/// - beats the plain approach: most of it is empty pane: an unaimed shot
///   goes through the window and breaks nothing that matters. Your shields
///   do not stop its hand.
/// - clock: your crew. The hand is for people, and it reaches in every
///   twenty seconds.
/// - two ways: outlast it: it has eight hands in it and no more. Or put out
///   its title and it reaches past you.
/// - weak point: the title, one level deep: that is what it reads you with.
///   The near edge comes back while you watch.
pub(super) static GHOST_FRAME: FoeSpec = FoeSpec {
    name: "ghost frame",
    blurb: "a window somebody left open, with nobody in it, looking out",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "╔══════════════════════════╗░",
            "║:: ─ ──── ──       [_][x] ║▒░",
            "╠══╤════════════════════╤══╣▒░",
            "║▓▓│                    │▒▒║▒░",
            "║▓<│    ▗▖        ▗▖    │▒▒║▒░",
            "║<<│    ▝▘        ▝▘    │▒▒║▒░",
            "║▓<│                    │▒▒║▒",
            "║▓▓│      ▁▂▂▂▂▂▂▁      │▒▒║░",
            "╟──┴────────────────────┴──╢",
            "║░▒▓▒░░▒▓▒░░▒▓▒░░▒▓▒░░▒▓▒░░║",
            "╚═══  ═══════ ═══ ════  ═══╝",
        ],
        rooms: &[
            system("title", Area::new(1, 1, 26, 1), System::Scanner),
            system("near edge", Area::new(1, 3, 2, 5), System::Guns),
            room("window", Area::new(4, 3, 20, 5), RoomUse::Plain),
            room("far edge", Area::new(25, 3, 2, 5), RoomUse::Heart),
            system("shadow", Area::new(28, 1, 2, 5), System::Engines),
            system("sill", Area::new(1, 9, 26, 1), System::Shields),
        ],
        doors: &[
            door(Tile { x: 2, y: 2 }, 0, 1),
            door(Tile { x: 14, y: 2 }, 0, 2),
            door(Tile { x: 3, y: 5 }, 1, 2),
            door(Tile { x: 24, y: 5 }, 2, 3),
            door(Tile { x: 27, y: 4 }, 3, 4),
            door(Tile { x: 14, y: 8 }, 2, 5),
            door(Tile { x: 2, y: 8 }, 1, 5),
            door(Tile { x: 26, y: 8 }, 3, 5),
        ],
    },
    hull: HullPoints(19),
    reactor: Power(8),
    systems: SystemLevels {
        guns: Level(4),
        shields: Level(3),
        engines: Level(1),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::ColdHand, GunId::Flick],
    parts: &[],
    spikes: Spikes(8),
    habit: Habit::Hungry,
    rhythm: &[],
    tier: Tier::Mid,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(18),
        item: Percent(14),
    },
};

/// - beats the plain approach: it stands by, shut, just when your guns come
///   round, and two layers are back up by the next tone.
/// - clock: it holds the tone, open and silent, and then sends all of it at
///   your shield room. With that gone there is nothing between you and the
///   stare.
/// - two ways: save up one volley for the tone and be on the engines when it
///   ends. Or hush the grey bar while it stands by: a jam goes through.
/// - weak point: the dim bar, a single level: it is what moves the picture
///   out of the way of your shots.
pub(super) static TEST_CARD: FoeSpec = FoeSpec {
    name: "test card",
    blurb: "five bars and a request, and the request is not kind",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            " ┌────┬────┬────┬────┬────┐",
            " │████│▓▓▓▓│||||│▒▒▒▒│░░░░│",
            " │████│▓▓▓▓│||||│▒▒▒▒│░░░░│",
            " │█  █│▓▓▓▓│|<>|│▒▒▒▒│░  ░│",
            " │█  █│▓▓▓▓│|<>|│▒▒▒▒│░  ░│",
            " │████│▓▓▓▓│||||│▒▒▒▒│░░░░│",
            " │████│▓▓▓▓│||||│▒▒▒▒│░░░░│",
            " ├────┴────┴────┴────┴────┤",
            " │ PLEASE   STAND   BY    │",
            " └─┬──┬──────────────┬──┬─┘",
            "   │  │              │  │",
            "   ╵  ╵              ╵  ╵",
        ],
        rooms: &[
            system("white bar", Area::new(2, 1, 4, 6), System::Guns),
            system("grey bar", Area::new(7, 1, 4, 6), System::Shields),
            room("black bar", Area::new(12, 1, 4, 6), RoomUse::Heart),
            system("dim bar", Area::new(17, 1, 4, 6), System::Engines),
            system("faint bar", Area::new(22, 1, 4, 6), System::Scanner),
            room("caption", Area::new(2, 8, 24, 1), RoomUse::Plain),
        ],
        doors: &[
            door(Tile { x: 6, y: 4 }, 0, 1),
            door(Tile { x: 11, y: 4 }, 1, 2),
            door(Tile { x: 16, y: 4 }, 2, 3),
            door(Tile { x: 21, y: 4 }, 3, 4),
            door(Tile { x: 14, y: 7 }, 2, 5),
        ],
    },
    hull: HullPoints(25),
    reactor: Power(13),
    systems: SystemLevels {
        guns: Level(8),
        shields: Level(3),
        engines: Level(1),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::TestTone, GunId::Stare],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Shields),
    rhythm: &[
        Phase {
            name: "holding the tone",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "standing by",
            lasts: Beats(35),
            fire: Fire::Fires,
            guard: Guard::Shut,
            air: Air::Clear,
        },
    ],
    tier: Tier::Mid,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(20),
        item: Percent(14),
    },
};

/// - beats the plain approach: it folds its wings and nothing marks it, and
///   it dodges half of the rest. It takes your eyes first, so soon you are
///   firing at a shape.
/// - clock: wings shut, it saves up its dust; then it flutters, open, and
///   all of the dust is on you at once.
/// - two ways: count the wingbeats and have the volley land on the first of
///   them. Or scatter, which needs no eyes.
/// - weak point: the far wing. On one wing it is a slow thing in the air,
///   and every gun you have finds it.
pub(super) static MOTH: FoeSpec = FoeSpec {
    name: "moth",
    blurb: "wants your lamp, and does not know what it does to lamps",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            r"           \   /",
            r"  ▄▄▄▄      \ /      ▄▄▄▄",
            " ▟▒▒▒▒▀▄▄   o o   ▄▄▀▒▒▒▒▙",
            " ▌▒▄▄▒▒▒▒▀▄▐▓▓▓▌▄▀▒▒▒▒▄▄▒▐",
            " ▌▒▀▀▒▒▒░░▒▐▒▒▒▌▒░░▒▒▒▀▀▒▐",
            " ▝▙▒▒▒░░▒▒▟▐▓▓▓▌▙▒▒░░▒▒▒▟▘",
            "   ▀▀▀▄▒▒▟ ▐▒▒▒▌ ▙▒▒▄▀▀▀",
            "    ▟░▒▒▟  ▝▓▓▓▘  ▙▒▒░▙",
            "    ▜▒▒▛    ▝▓▘    ▜▒▒▛",
            "     ▀▀             ▀▀",
        ],
        rooms: &[
            system("feelers", Area::new(11, 0, 5, 3), System::Scanner),
            system("near wing", Area::new(1, 2, 10, 4), System::Guns),
            room("heart", Area::new(12, 4, 3, 4), RoomUse::Heart),
            system("far wing", Area::new(16, 2, 10, 4), System::Engines),
        ],
        doors: &[
            door(Tile { x: 11, y: 3 }, 0, 1),
            door(Tile { x: 13, y: 3 }, 0, 2),
            door(Tile { x: 15, y: 3 }, 0, 3),
            door(Tile { x: 11, y: 5 }, 1, 2),
            door(Tile { x: 15, y: 5 }, 2, 3),
        ],
    },
    hull: HullPoints(25),
    reactor: Power(11),
    systems: SystemLevels {
        guns: Level(7),
        shields: Level(0),
        engines: Level(3),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::Dust, GunId::TestTone, GunId::Spit],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Scanner),
    rhythm: &[
        Phase {
            name: "wings shut",
            lasts: Beats(30),
            fire: Fire::Holds,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "fluttering",
            lasts: Beats(45),
            fire: Fire::Fires,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Mid,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(18),
        item: Percent(16),
    },
};

/// - beats the plain approach: it is shut while it broods, and what you fire
///   at the wax is gone. It hardly shoots, and by the time you notice there
///   are four of them in your engine room.
/// - clock: it broods, shut, and then it swarms, twice as fast and wide
///   open. The second wave comes whether you are done with the first or not.
/// - two ways: let the crew meet the wave and shoot into the open gate over
///   their heads. Or spikes, all through the brooding.
/// - weak point: the scouts, one level: blind, half of each wave misses the
///   ship. The queen behind them, for a slow and thin one.
pub(super) static HIVE: FoeSpec = FoeSpec {
    name: "hive",
    blurb: "a great many rooms, all let",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "         __    __    __",
            r"   ▄▄ __/oo\__/  \__/o.\__",
            r"  ▟▀▙/..\__/o.\__/oo\__/..\",
            r" ▐▌ ▐\__/  \__/oo\__/  \__/",
            r" ▐▌ ▐/oo\__/##\__/##\__/o.\",
            r"  ▜▄▛\__/oo\__/##\__/oo\__/",
            r"   ▀▀/..\__/##\__/##\__/..\",
            r"     \__/  \__/oo\__/  \__/",
            r"     /o.\__/o.\__/oo\__/oo\",
            r"     \__/  \__/..\__/  \__/",
            r"        \__/  \__/  \__/",
        ],
        rooms: &[
            system("gate", Area::new(1, 1, 4, 6), System::Guns),
            room("cells", Area::new(6, 4, 4, 3), RoomUse::Plain),
            system("wax", Area::new(9, 0, 16, 3), System::Shields),
            room("queen", Area::new(11, 4, 12, 3), RoomUse::Heart),
            system("scouts", Area::new(8, 8, 16, 3), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 5, y: 5 }, 0, 1),
            door(Tile { x: 10, y: 5 }, 1, 3),
            door(Tile { x: 17, y: 3 }, 2, 3),
            door(Tile { x: 17, y: 7 }, 3, 4),
        ],
    },
    hull: HullPoints(29),
    reactor: Power(8),
    systems: SystemLevels {
        guns: Level(5),
        shields: Level(3),
        engines: Level(0),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::Hatch, GunId::Spit],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Boards,
    rhythm: &[
        Phase {
            name: "brooding",
            lasts: Beats(50),
            fire: Fire::Holds,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "swarming",
            lasts: Beats(45),
            fire: Fire::Pours,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Mid,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(30),
        item: Percent(30),
    },
};

/// - beats the plain approach: five layers deep on the first beat. A volley
///   saved for the opening is a volley wasted.
/// - clock: it burns in, and static comes down on whatever aboard has power;
///   then it cools, open and silent, and hides behind the glass.
/// - two ways: dark rooms while it burns, everything while it cools. Or
///   needles, which go through glass.
/// - weak point: the mouth, three levels and nobody to mend them: it is the
///   glass this one looks after.
pub(super) static BURN_IN: FoeSpec = FoeSpec {
    name: "burn-in",
    blurb: "read the news so long that the glass kept the face",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            " ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒",
            " ▒▒▒▒▒▒▒▒▒░░░░░░░░▒▒▒▒▒▒▒▒▒",
            " ▒▒▒▒▒▒▒░░▓▓▓▓▓▓▓▓░░▒▒▒▒▒▒▒",
            " ▒▒▒▒▒▒░░▓░░░░░░░░▓░░▒▒▒▒▒▒",
            " ▒▒▒▒▒▒░░▓░▀▀░░▀▀░▓░░▒▒▒▒▒▒",
            " ▒▒▒▒▒▒░░░░▐▌░░▐▌░░░░▒▒▒▒▒▒",
            " ▒▒▒▒▒▒▒░░░░░▄▄░░░░░▒▒▒▒▒▒▒",
            " ▒▒▒▒▒▒▒▒░░▀▀▀▀▀▀░░▒▒▒▒▒▒▒▒",
            " ▒▒▒▒▒▒▓▓▓▓░░▚▞░░▓▓▓▓▒▒▒▒▒▒",
            " ▒▒▒▒▓▓▓▓▓▓▓▓▐▌▓▓▓▓▓▓▓▓▒▒▒▒",
            "┌──────────────────────────┐",
            "│ LATE NEWS   stay with us │",
            "└──────────────────────────┘",
        ],
        rooms: &[
            system("glass", Area::new(1, 0, 26, 3), System::Shields),
            system("eyes", Area::new(9, 4, 10, 2), System::Scanner),
            system("mouth", Area::new(9, 7, 10, 1), System::Guns),
            room("tie", Area::new(8, 9, 12, 1), RoomUse::Heart),
            room("caption", Area::new(1, 11, 26, 1), RoomUse::Plain),
        ],
        doors: &[
            door(Tile { x: 14, y: 3 }, 0, 1),
            door(Tile { x: 14, y: 6 }, 1, 2),
            door(Tile { x: 14, y: 8 }, 2, 3),
            door(Tile { x: 14, y: 10 }, 3, 4),
        ],
    },
    hull: HullPoints(21),
    reactor: Power(12),
    systems: SystemLevels {
        guns: Level(3),
        shields: Level(5),
        engines: Level(0),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::Scorch, GunId::Stare],
    parts: &[PartId::SparePlates],
    spikes: Spikes(0),
    habit: Habit::Smothers,
    rhythm: &[
        Phase {
            name: "burning in",
            lasts: Beats(45),
            fire: Fire::Fires,
            guard: Guard::Sound,
            air: Air::Thick,
        },
        Phase {
            name: "cooling",
            lasts: Beats(40),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Mid,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(30),
        item: Percent(30),
    },
};
