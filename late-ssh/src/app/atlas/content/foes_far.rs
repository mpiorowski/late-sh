//! The glyphs up to the wall.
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

/// - beats the plain approach: it has no eyes to blind and no aim to spoil.
///   It hits four rooms at once and does not care which.
/// - clock: small damage in every room, faster than one pair of hands can
///   walk.
/// - two ways: a cutter from the top band to the low one, or let the unused
///   rooms burn and crew only what you need.
/// - weak point: the solid band. All four bands hang on it, and with it
///   broken the bright one hits half as often.
pub(super) static INTERFERENCE: FoeSpec = FoeSpec {
    name: "interference",
    blurb: "the picture between two pictures",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "         ─ ── ───── ── ─ ─",
            "     ▓▓▓▒▒▓▓▓▓▓▒▒▓▓▓▓▓▓▒▓▓▓▓",
            "     ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "─ ── ─── ── ──── ─ ─── ──",
            " ▒▒░▒(O)▒░▒▒(O)▒▒░▒▒▒",
            " ▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄▄",
            "    ─── ── ───── ── ─ ──── ─ ──",
            "        ████ █████████ ████████",
            "        ████ █████████ ████████",
            "  ── ─ ──── ── ── ──── ─ ──",
            "   ▒▒▓▒▒▒▓▓▒▒▒▒▓▒▒▒▒▓",
            "   ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "       ─ ── ─ ─── ── ─",
        ],
        rooms: &[
            system("top band", Area::new(5, 1, 23, 2), System::Shields),
            system("bright band", Area::new(1, 4, 20, 2), System::Guns),
            room("solid band", Area::new(8, 7, 23, 2), RoomUse::Heart),
            system("low band", Area::new(3, 10, 18, 2), System::Engines),
        ],
        doors: &[
            door(Tile { x: 13, y: 3 }, 0, 1),
            door(Tile { x: 14, y: 6 }, 1, 2),
            door(Tile { x: 14, y: 9 }, 2, 3),
        ],
    },
    hull: HullPoints(29),
    reactor: Power(8),
    systems: SystemLevels {
        guns: Level(6),
        shields: Level(3),
        engines: Level(1),
        scanner: Level(0),
        medbay: Level(0),
    },
    guns: &[GunId::Crackle, GunId::Flick],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hungry,
    rhythm: &[],
    tier: Tier::Far,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(28),
        item: Percent(16),
    },
};

/// - beats the plain approach: more shields are no answer: it pulls the
///   power out of them and bites the room.
/// - clock: each bite takes a level of shields, and a shield room with no
///   levels never comes back.
/// - two ways: starve it: take the power out of your shields before the
///   latch lands and spend it on dodging. Or outgun it.
/// - weak point: the sucker does both, and it is not what a leech looks
///   after. Four levels and it can only hold on.
pub(super) static LEECH: FoeSpec = FoeSpec {
    name: "leech",
    blurb: "finds the warm part, holds on, and drinks",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "    ▄▄▄▄",
            "  ▄█▛▀▀▜█▄  ▄▄▄▄▄  ▄▄▄▄▄",
            " ▟█ V  V █▙▟▓▒▒▒▓▙▟▓▒▒▒▓▙ ▄▄▄",
            " █▌>  ()  █▓▒▒▒▒▒▓▓▒▒▒▒▒▓█▓▒▒▙▄▖",
            " █▌>  ()  █▓▒▒▒▒▒▓▓▒▒▒▒▒▓█▓▒▒▛▀▘",
            " ▜█ ^  ^ █▛▜▓▒▒▒▓▛▜▓▒▒▒▓▛ ▀▀▀",
            "  ▀█▙▄▄▟█▀  ▀▀▀▀▀  ▀▀▀▀▀",
            "    ▀▀▀▀",
        ],
        rooms: &[
            system("sucker", Area::new(1, 1, 9, 6), System::Guns),
            system("gorge", Area::new(11, 1, 6, 6), System::Shields),
            room("heart", Area::new(18, 1, 6, 6), RoomUse::Heart),
            system("tail", Area::new(25, 2, 6, 4), System::Engines),
        ],
        doors: &[
            door(Tile { x: 10, y: 4 }, 0, 1),
            door(Tile { x: 17, y: 4 }, 1, 2),
            door(Tile { x: 24, y: 4 }, 2, 3),
        ],
    },
    hull: HullPoints(42),
    reactor: Power(14),
    systems: SystemLevels {
        guns: Level(4),
        shields: Level(4),
        engines: Level(1),
        scanner: Level(0),
        medbay: Level(0),
    },
    guns: &[GunId::Latch, GunId::Bite, GunId::Flick],
    parts: &[PartId::LongEar],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Shields),
    rhythm: &[],
    tier: Tier::Far,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(30),
        item: Percent(16),
    },
};

/// - beats the plain approach: ten thin shots a round. No shield holds that,
///   and one more layer is one shot in ten.
/// - clock: it draws breath, wide open, and then sings: both verses at once,
///   and the next one hard behind.
/// - two ways: sing over it while it breathes, and give the engines
///   everything for the verse. Or hush the middle row as the breath runs
///   out.
/// - weak point: the back row, one level: without eyes they sing past you.
///   The middle row never misses for long.
pub(super) static CHORUS: FoeSpec = FoeSpec {
    name: "chorus",
    blurb: "they only know one song, and you are in it",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "       .-.   .-.   .-.",
            "      ( O ) ( o ) ( O )",
            "       '-'   '-'   '-'",
            "  .-.   .-.   .-.   .-.   .-.",
            " ( o ) ( O ) ( O ) ( o ) ( O )",
            "  '-'   '-'   '-'   '-'   '-'",
            "    .-.   .-.   .-.   .-.",
            "   ( O ) ( o ) ( O ) ( o )",
            "    '-'   '-'   '-'   '-'",
            "   ▟▓▓▓▙ ▟▓▓▓▙ ▟▓▓▓▙ ▟▓▓▓▙",
            "  ▐▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▌",
        ],
        rooms: &[
            system("back row", Area::new(6, 0, 17, 2), System::Scanner),
            system("middle row", Area::new(1, 3, 29, 2), System::Guns),
            system("front row", Area::new(3, 6, 23, 2), System::Shields),
            room("robes", Area::new(2, 9, 25, 2), RoomUse::Heart),
        ],
        doors: &[
            door(Tile { x: 14, y: 2 }, 0, 1),
            door(Tile { x: 14, y: 5 }, 1, 2),
            door(Tile { x: 14, y: 8 }, 2, 3),
        ],
    },
    hull: HullPoints(42),
    reactor: Power(13),
    systems: SystemLevels {
        guns: Level(8),
        shields: Level(4),
        engines: Level(0),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::Verse, GunId::Verse],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hungry,
    rhythm: &[
        Phase {
            name: "drawing breath",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "singing",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Sound,
            air: Air::Clear,
        },
    ],
    tier: Tier::Far,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(30),
        item: Percent(18),
    },
};

/// - beats the plain approach: while it plays it is shut, and the scream
///   waits, ready, behind a spark that picks at your last layer.
/// - clock: it winds back, open; then it plays, at twice the speed, and
///   there is a scream somewhere in it: a third of a good hull.
/// - two ways: be charged and held when it starts to wind. Or hush the first
///   frame through the shut gate, and it has nothing to play.
/// - weak point: the first frame, five levels. Two down and the scream
///   starts again from nothing, and it is slow to be wound back.
pub(super) static REEL: FoeSpec = FoeSpec {
    name: "reel",
    blurb: "the same three seconds, and in the first of them it screams",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            " ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄ ▄",
            "█▀█▀█▀█▀█▀█▀█▀█▀█▀█▀█▀█▀█▀█▀█",
            "█┌──────┐█┌──────┐█┌──────┐█",
            "█│ >  < │█│ o  o │█│ -  - │█▄",
            "█│  __  │█│      │█│      │█▀",
            "█│ (__) │█│  --  │█│  ..  │█▄",
            "█└──────┘█└──────┘█└──────┘█",
            "█▄█▄█▄█▄█▄█▄█▄█▄█▄█▄█▄█▄█▄█▄█",
            " ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀ ▀",
        ],
        rooms: &[
            system("first frame", Area::new(1, 3, 8, 3), System::Guns),
            room("second frame", Area::new(10, 3, 8, 3), RoomUse::Heart),
            system("last frame", Area::new(19, 3, 8, 3), System::Engines),
            system("top holes", Area::new(1, 0, 27, 2), System::Shields),
            system("low holes", Area::new(1, 7, 27, 2), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 9, y: 4 }, 0, 1),
            door(Tile { x: 18, y: 4 }, 1, 2),
            door(Tile { x: 5, y: 2 }, 0, 3),
            door(Tile { x: 14, y: 2 }, 1, 3),
            door(Tile { x: 23, y: 2 }, 2, 3),
            door(Tile { x: 14, y: 6 }, 1, 4),
        ],
    },
    hull: HullPoints(27),
    reactor: Power(16),
    systems: SystemLevels {
        guns: Level(5),
        shields: Level(4),
        engines: Level(2),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::Scream, GunId::Flick],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Guns),
    rhythm: &[
        Phase {
            name: "winding back",
            lasts: Beats(50),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "playing",
            lasts: Beats(40),
            fire: Fire::Pours,
            guard: Guard::Shut,
            air: Air::Clear,
        },
    ],
    tier: Tier::Far,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(32),
        item: Percent(18),
    },
};

/// - beats the plain approach: the rip runs through your rooms in a line,
///   and shields only thin it. It knits itself shut between two of them.
/// - clock: it knits, shut and silent, and then it tears, twice as fast,
///   three rooms at a time. It is open only while it does that.
/// - two ways: guns or engines while it tears, and it is never clear which.
///   Or spikes into the dark while it knits.
/// - weak point: the dark. It touches every other part, and the edges close
///   again while that stays open.
pub(super) static TEAR: FoeSpec = FoeSpec {
    name: "tear",
    blurb: "where the dark has worn through",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "      ▒▓▓██▛  ▐█▓▓▒▒",
            "     ░▒▓▓█▛   ▟█▓▓▒▒░",
            "    ░▒▓▓██▌   ▜██▓▓▒▒░",
            "     ░▒▓▓██▙   ▜██▓▓▒▒░",
            "      ░▒▓▓██▙   ▜██▓▓▒▒░",
            "     ░▒▓▓██▛  _  ▐██▓▓▓▒▒░",
            "    ░▒▓▓██▛  <o> ▟██▓▓▓▒▒░",
            "   ░▒▓▓██▛   <o>▟██▓▓▓▒▒░",
            "    ░▒▓▓██▙   ~  ▜██▓▓▒▒░",
            "     ░▒▓▓██▙   ▜██▓▓▒▒░",
            "      ░▒▓▓██▌  ▜██▓▒▒░",
            "       ░▒▓██▙  ▐██▓▒░",
            "         ░▒▓█▌ ▟█▓▒",
        ],
        rooms: &[
            system("near edge", Area::new(3, 4, 8, 5), System::Guns),
            room("the dark", Area::new(12, 4, 4, 5), RoomUse::Heart),
            system("far edge", Area::new(17, 4, 8, 5), System::Shields),
            system("top seam", Area::new(5, 0, 16, 3), System::Scanner),
            system("low seam", Area::new(6, 10, 15, 3), System::Engines),
        ],
        doors: &[
            door(Tile { x: 11, y: 6 }, 0, 1),
            door(Tile { x: 16, y: 6 }, 1, 2),
            door(Tile { x: 14, y: 3 }, 3, 1),
            door(Tile { x: 14, y: 9 }, 1, 4),
        ],
    },
    hull: HullPoints(19),
    reactor: Power(10),
    systems: SystemLevels {
        guns: Level(6),
        shields: Level(3),
        engines: Level(2),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::Rip, GunId::Crackle],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hungry,
    rhythm: &[
        Phase {
            name: "knitting",
            lasts: Beats(35),
            fire: Fire::Holds,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "tearing",
            lasts: Beats(45),
            fire: Fire::Pours,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Far,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(46),
        item: Percent(35),
    },
};
