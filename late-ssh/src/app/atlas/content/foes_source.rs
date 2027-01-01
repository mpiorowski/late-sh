//! The Old Signal: its four voices and its heart. The hardest fights there
//! are, and met at the source alone.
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

/// - beats the plain approach: three layers, and three drifts at once. What
///   it does to you is take things away, one at a time, to a tune, and the
///   guns of whoever keeps no static out of them are the first to go.
/// - clock: it swells, and static comes down on whatever has power; it dies
///   away, open and silent, and swells again.
/// - two ways: go dark for the swell and be charged when it dies away. Or a
///   hush of your own on the second wave and everything behind it.
/// - weak point: the last wave, three levels, which is how it hears you. It
///   keeps the second whole and lets this one go.
pub(super) static HUM: FoeSpec = FoeSpec {
    name: "the hum",
    blurb: "you had stopped noticing it, and that was the point",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "  ▁▂▃▄▅▆▇█▇▆▅▄▃▂▁▁▂▃▄▅▆▇▆▅▄▃▂▁",
            "▃▄▅▆▇███████▇▆▅▅▆▇███████▇▆▅▄▃▂",
            "▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            " ▅▄▃▂▁▁▂▃▄▅▆▇▆▅▄▃▂▁▁▂▃▄▅▆▇▆▅▄▃",
            " ███▇▆▆▇████████▇▆▆▇████████▇▆",
            " ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "▂▃▄▅▆▇▆▅▄▃▂▁▁▂▃▄▅▆▇▆▅▄▃▂▁▁▂▃▄▅",
            "███████████▇▆▆▇████████▇▆▆▇████",
            "▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "  ▄▃▂▁▁▂▃▄▅▆▇█▇▆▅▄▃▂▁▁▂▃▄▅▆▅▄",
            "  ██▇▆▆▇███████████▇▆▆▇██████",
            "  ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
        ],
        rooms: &[
            system("first wave", Area::new(0, 0, 31, 2), System::Guns),
            system("second wave", Area::new(1, 3, 29, 2), System::Shields),
            room("third wave", Area::new(0, 6, 31, 2), RoomUse::Heart),
            system("last wave", Area::new(2, 9, 27, 2), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 15, y: 2 }, 0, 1),
            door(Tile { x: 15, y: 5 }, 1, 2),
            door(Tile { x: 15, y: 8 }, 2, 3),
        ],
    },
    hull: HullPoints(93),
    reactor: Power(22),
    systems: SystemLevels {
        guns: Level(14),
        shields: Level(6),
        engines: Level(0),
        scanner: Level(3),
        medbay: Level(0),
    },
    guns: &[
        GunId::Drift,
        GunId::Drift,
        GunId::Drift,
        GunId::Tick,
        GunId::Stare,
    ],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Smothers,
    rhythm: &[
        Phase {
            name: "swelling",
            lasts: Beats(60),
            fire: Fire::Fires,
            guard: Guard::Sound,
            air: Air::Thick,
        },
        Phase {
            name: "dying away",
            lasts: Beats(35),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Source,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(90),
        item: Percent(60),
    },
};

/// - beats the plain approach: while it is wound nothing marks it, and when
///   it strikes there are three layers in front of whatever you fire at it,
///   and it turns out of the way of eight shots in ten.
/// - clock: it winds, shut and silent; then it strikes, twice as fast as
///   before, and only then is it open, for as long as one volley takes. Its
///   own guns fire one slow volley a round too, so it is a long fight.
/// - two ways: shots that wait outside while it winds, and come down all
///   together, past the layers, when it opens. Or spikes as it opens: no
///   layer stops them, but a ship has only so many.
/// - weak point: the key in its back, six levels: each one that breaks lets
///   more shots hit, until the click has mended it.
pub(super) static CLICK: FoeSpec = FoeSpec {
    name: "the click",
    blurb: "one of these for every second since the beginning",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "                    ▟▙",
            "          ▄▄▄▄▄▄   ▟██▙",
            "         ▟██████▙ ▐████▌",
            "        ▟█▛────▜█▙ ▜██▛",
            "       ▟█▛ ─ ┼ ─▜█▙ ██",
            "      ▟█▛ ── ┼ ──▜█▙█",
            "     ▟█▛  ─  ┼  ─ ▜█▙",
            "    ▟█▛  ─── ┼ ─── ▜█▙",
            "   ▟█▛▄▄▄▄▄▄▄█▄▄▄▄▄▄▜█▙",
            "  ▟████████████████████▙",
            "  ▐██▌ ▐█▌  ▐██▌  ▐█▌▐██▌",
            "  ▐██████████████████████▌",
            "  ▝▀▀▘                ▝▀▀▘",
        ],
        rooms: &[
            system("scale", Area::new(7, 4, 11, 3), System::Shields),
            system("arm", Area::new(19, 0, 6, 5), System::Guns),
            room("works", Area::new(3, 8, 20, 2), RoomUse::Heart),
            system("key", Area::new(2, 11, 24, 1), System::Engines),
        ],
        doors: &[
            door(Tile { x: 18, y: 4 }, 0, 1),
            door(Tile { x: 12, y: 7 }, 0, 2),
            door(Tile { x: 13, y: 10 }, 2, 3),
        ],
    },
    hull: HullPoints(137),
    reactor: Power(24),
    systems: SystemLevels {
        guns: Level(9),
        shields: Level(5),
        engines: Level(6),
        scanner: Level(0),
        medbay: Level(0),
    },
    guns: &[GunId::Stare, GunId::Stare, GunId::Stare, GunId::Stare],
    parts: &[PartId::LongEar, PartId::WetBlanket],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Shields),
    rhythm: &[
        Phase {
            name: "winding",
            lasts: Beats(40),
            fire: Fire::Holds,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "striking",
            lasts: Beats(20),
            fire: Fire::Pours,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Source,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(90),
        item: Percent(60),
    },
};

/// - beats the plain approach: it is killing the crew, by name, straight
///   through the shields, and two layers of its own stop what is fired
///   back.
/// - clock: it listens, shut; then it speaks, open. People heal more slowly
///   than it does that.
/// - two ways: feed the medbay while it listens, and walk people out of the
///   room it is looking at: scanner three tells you which. Or spikes, which
///   ask its layers nothing, and be quicker.
/// - weak point: the lower lip, three levels. It cannot turn its head without
///   it, and it was never the breath that was easy to hit.
pub(super) static WHISPER: FoeSpec = FoeSpec {
    name: "the whisper",
    blurb: "it knows your name, and it is working through the others",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "           ▄▄▄▄    ▄▄▄▄",
            "       ▄▟█▓▓▓▓▓█▄▄█▓▓▓▓▓█▙▄",
            "    ▄▟█▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▓▓█▙▄",
            "  ▗▟█▓▒▒▒▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▒▒▒▓█▖",
            " ▗▀▀▀▀▀▀                 ▀▀▀▀▀▀▖",
            ". : . : i know your name . : . :",
            " ▝▄▄▄▄▄▄                 ▄▄▄▄▄▄▘",
            "  ▝▜█▓▒▒▒▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▒▒▒▓█▘",
            "    ▀▜█▓▓▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▓▓█▛▀",
            "       ▀▜█▓▓▓▒▒▒▒▒▒▒▒▒▓▓▓█▛▀",
            "           ▀▀▀▜██████▛▀▀▀",
        ],
        rooms: &[
            system("upper lip", Area::new(4, 0, 25, 3), System::Shields),
            system("breath", Area::new(0, 4, 14, 3), System::Guns),
            room("words", Area::new(15, 4, 10, 3), RoomUse::Heart),
            system("corner", Area::new(26, 4, 5, 3), System::Scanner),
            system("lower lip", Area::new(4, 8, 25, 3), System::Engines),
        ],
        doors: &[
            door(Tile { x: 9, y: 3 }, 0, 1),
            door(Tile { x: 20, y: 3 }, 0, 2),
            door(Tile { x: 27, y: 3 }, 0, 3),
            door(Tile { x: 14, y: 5 }, 1, 2),
            door(Tile { x: 25, y: 5 }, 2, 3),
            door(Tile { x: 20, y: 7 }, 2, 4),
        ],
    },
    hull: HullPoints(69),
    reactor: Power(19),
    systems: SystemLevels {
        guns: Level(9),
        shields: Level(4),
        engines: Level(3),
        scanner: Level(4),
        medbay: Level(0),
    },
    guns: &[
        GunId::YourName,
        GunId::YourName,
        GunId::YourName,
        GunId::YourName,
    ],
    parts: &[],
    spikes: Spikes(60),
    habit: Habit::Boards,
    rhythm: &[
        Phase {
            name: "listening",
            lasts: Beats(50),
            fire: Fire::Holds,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "speaking",
            lasts: Beats(80),
            fire: Fire::Fires,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Source,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(90),
        item: Percent(60),
    },
};

/// - beats the plain approach: two broadcasts at a time cross the whole ship
///   and hurt the hull in every room of it, and shields only take the edge
///   off. While they are sent nothing reaches the mast.
/// - clock: on the air it holds its fire and static comes down on whatever
///   has power. Then the broadcast, shut; then it is off the air, and open.
/// - two ways: dark rooms, then hands to mend, then every gun. Or jam the
///   near waves through the shut shell and it never goes out.
/// - weak point: the near waves: nine levels for two broadcasts, and
///   with a few of them gone it can only send the one.
pub(super) static CARRIER: FoeSpec = FoeSpec {
    name: "the carrier",
    blurb: "everything else you heard out here was riding on it",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "   (  (  (     ┃     )  )  )",
            "  (  (  (     ┌╂┐     )  )  )",
            "  (  (  (     │╳│     )  )  )",
            "   (  (  (    ├┼┤    )  )  )",
            "             ┌┘╳└┐",
            "             │╳ ╳│",
            "           ┌─┴┬─┬┴─┐",
            "           │╳ │▓│ ╳│",
            "         ┌─┴──┤▓├──┴─┐",
            "         │ ╳  │▓│  ╳ │",
            "     ▄▄▄▄█▄▄▄▄█▓█▄▄▄▄█▄▄▄▄",
            "    ▐███▌ON AIR █▓▓▓█▐███▌▐█▌",
            "    ▐███▌▀▀▀▀▀▀ █▓▓▓█▐███▌▐█▌",
        ],
        rooms: &[
            system("near waves", Area::new(2, 0, 10, 4), System::Guns),
            system("mast", Area::new(13, 0, 5, 6), System::Shields),
            system("far waves", Area::new(19, 0, 10, 4), System::Engines),
            system("legs", Area::new(9, 7, 13, 3), System::Scanner),
            room("house", Area::new(4, 11, 24, 2), RoomUse::Heart),
        ],
        doors: &[
            door(Tile { x: 12, y: 2 }, 0, 1),
            door(Tile { x: 18, y: 2 }, 1, 2),
            door(Tile { x: 15, y: 6 }, 1, 3),
            door(Tile { x: 15, y: 10 }, 3, 4),
        ],
    },
    hull: HullPoints(51),
    reactor: Power(24),
    systems: SystemLevels {
        guns: Level(9),
        shields: Level(3),
        engines: Level(2),
        scanner: Level(4),
        medbay: Level(0),
    },
    guns: &[GunId::Broadcast, GunId::Broadcast],
    parts: &[PartId::LoadingRail, PartId::WetBlanket],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Engines),
    rhythm: &[
        Phase {
            name: "on the air",
            lasts: Beats(55),
            fire: Fire::Holds,
            guard: Guard::Sound,
            air: Air::Thick,
        },
        Phase {
            name: "broadcasting",
            lasts: Beats(35),
            fire: Fire::Fires,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "off the air",
            lasts: Beats(35),
            fire: Fire::Fires,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Source,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(95),
        item: Percent(60),
    },
};

/// - beats the plain approach: it is all four voices. Whatever you brought
///   for one of them, the others are still talking.
/// - clock: the hum, and static on whatever has power; the count, twice as
///   fast and shut; and then the silence, open, with the first note held in
///   it: half of a good hull.
/// - two ways: dark, then the engines, then everything, and the engines
///   again before the silence ends. Or go into the source and slow all of
///   it.
/// - weak point: the root: every arm aims by it. The source comes next, and
///   slows them all. The near arm is what it wants you to shoot at.
pub(super) static SIGNAL_HEART: FoeSpec = FoeSpec {
    name: "the Old Signal",
    blurb: "it has been talking since before there was anybody to listen",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "        ░▒▓▓▓║██║▓▓▓▒░",
            "      ░▒▓▓▒▒▒║██║▒▒▒▓▓▒░",
            "     ▒▓▓▒▒░░░║██║░░░▒▒▓▓▒",
            "    ▒▓▓▒░░   ║██║   ░░▒▓▓▒",
            "═════════════╝██╚═════════════",
            "█████████████▛▀▀▜█████████████",
            "████████████▌ ╬╬ ▐████████████",
            "█████████████▙▄▄▟█████████████",
            "═════════════╗██╔═════════════",
            "    ▒▓▓▒░░   ║██║   ░░▒▓▓▒",
            "     ▒▓▓▒▒░░░║██║░░░▒▒▓▓▒",
            "      ░▒▓▓▒▒▒║██║▒▒▒▓▓▒░",
            "        ░▒▓▓▓║██║▓▓▓▒░",
        ],
        rooms: &[
            system("near arm", Area::new(0, 5, 11, 3), System::Guns),
            system("crown", Area::new(4, 0, 22, 4), System::Shields),
            room("the source", Area::new(12, 5, 6, 3), RoomUse::Heart),
            system("far arm", Area::new(19, 5, 11, 3), System::Engines),
            system("root", Area::new(4, 9, 22, 4), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 11, y: 6 }, 0, 2),
            door(Tile { x: 15, y: 4 }, 1, 2),
            door(Tile { x: 18, y: 6 }, 2, 3),
            door(Tile { x: 15, y: 8 }, 2, 4),
            door(Tile { x: 7, y: 4 }, 0, 1),
            door(Tile { x: 22, y: 4 }, 3, 1),
        ],
    },
    hull: HullPoints(26),
    reactor: Power(18),
    systems: SystemLevels {
        guns: Level(13),
        shields: Level(6),
        engines: Level(1),
        scanner: Level(3),
        medbay: Level(0),
    },
    guns: &[GunId::FirstNote, GunId::Tick, GunId::LongNote],
    parts: &[PartId::SparePlates],
    spikes: Spikes(0),
    habit: Habit::Hungry,
    rhythm: &[
        Phase {
            name: "the hum",
            lasts: Beats(40),
            fire: Fire::Fires,
            guard: Guard::Sound,
            air: Air::Thick,
        },
        Phase {
            name: "the count",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "the silence",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Source,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(140),
        item: Percent(100),
    },
};
