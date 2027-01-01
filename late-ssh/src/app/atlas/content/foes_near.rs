//! The glyphs around home. They teach: a shell, a dodge, static, boarders,
//! and one very big gun.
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

/// - beats the plain approach: a layer that is back almost as soon as one
///   light gun has taken it down, and two small throats to answer you.
/// - clock: every spit may leave static, and static crawls. A tie is a fight
///   lost slowly.
/// - two ways: put what the engines take into the guns: they charge faster
///   than the shell grows. Or needle past it.
/// - weak point: the throat, two levels: each one off it is a shot it has to
///   start again. It looks after its eyes and nothing else, so what breaks
///   here stays broken.
pub(super) static LURK: FoeSpec = FoeSpec {
    name: "lurk",
    blurb: "sits where the light stops and spits at what comes near",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "          .:%%%%%%%%:.",
            "    (@)(@):%%%%%%%%%%:.",
            "   /(@)(@):%%%%%%%%%%%:",
            r#"  /  ::   ":"::::":"  `"#,
            " <VVVVVV:{{{{<3}}}:~=~~=~-_",
            "  ^^^^^^:{{{{{}}}}:=~~=~~-",
            r"    \\ \\    // //",
        ],
        rooms: &[
            system("eyes", Area::new(4, 1, 6, 2), System::Scanner),
            system("shell", Area::new(11, 0, 10, 3), System::Shields),
            system("throat", Area::new(2, 4, 6, 2), System::Guns),
            room("heart", Area::new(9, 4, 9, 2), RoomUse::Heart),
            system("tail", Area::new(19, 4, 7, 2), System::Engines),
        ],
        doors: &[
            door(Tile { x: 10, y: 2 }, 0, 1),
            door(Tile { x: 6, y: 3 }, 0, 2),
            door(Tile { x: 14, y: 3 }, 1, 3),
            door(Tile { x: 8, y: 5 }, 2, 3),
            door(Tile { x: 18, y: 5 }, 3, 4),
        ],
    },
    hull: HullPoints(23),
    reactor: Power(6),
    systems: SystemLevels {
        guns: Level(2),
        shields: Level(2),
        engines: Level(1),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::Spit, GunId::Flick],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Shields),
    rhythm: &[],
    tier: Tier::Near,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(10),
        item: Percent(10),
    },
};

/// - beats the plain approach: it is not where the shot lands, nearly every
///   other time, and it has no shell to bother with.
/// - clock: hurt it and it runs, with the loot, on engines that are nearly
///   all it is.
/// - two ways: flood it with thin shots, or break the tail and then take
///   your time.
/// - weak point: the tail. Broken, it neither dodges nor gets away, and it
///   is slow to grow back. The spark is what it looks after.
pub(super) static FLICKER: FoeSpec = FoeSpec {
    name: "flicker",
    blurb: "a loose spark with somewhere better to be",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "            ▗▖   ▝▘   ▖",
            "      ▗▄▞▀▀▚▄▖  ▘   ▝",
            "    ▗▞▘      ▝▚▖▞▚▄▖  ▗  ▖",
            "   ▐▌  ▟▀▀▙   ▐▌▞▚▞▚▞▚ ▞▚▞▘▝",
            "  ▗█▌  ▙▄▄▟   ▐█▚▞▚▞▚▞▚▝▚▞▚▖▗ ▘",
            "   ▝▚▖      ▗▞▘▞▚▞▚▞▘ ▝▘▞▚▘  ▖",
            "     ▝▀▚▄▄▞▀▘ ▝▀▚▞▘ ▗   ▘",
            "         ▝▘     ▘     ▝",
        ],
        rooms: &[
            system("spark", Area::new(2, 3, 3, 3), System::Guns),
            system("eye", Area::new(6, 2, 8, 4), System::Scanner),
            room("heart", Area::new(15, 2, 8, 4), RoomUse::Heart),
            system("tail", Area::new(24, 2, 7, 4), System::Engines),
        ],
        doors: &[
            door(Tile { x: 5, y: 4 }, 0, 1),
            door(Tile { x: 14, y: 4 }, 1, 2),
            door(Tile { x: 23, y: 4 }, 2, 3),
        ],
    },
    hull: HullPoints(23),
    reactor: Power(6),
    systems: SystemLevels {
        guns: Level(2),
        shields: Level(0),
        engines: Level(3),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::Flick],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Runs { under: Percent(35) },
    rhythm: &[],
    tier: Tier::Near,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(9),
        item: Percent(12),
    },
};

/// - beats the plain approach: its shots hardly mark the hull, so a captain
///   watching the hull loses the ship from inside.
/// - clock: static: a new breath before the last one is cleared, and a shell
///   that thickens while you mop.
/// - two ways: keep a layer up and let the breath break on it, or let the
///   room go dark and shoot on.
/// - weak point: the heart: every level off it slows the breath and the coil
///   together, and it mends the coil while the heart bleeds.
pub(super) static HISS: FoeSpec = FoeSpec {
    name: "hiss",
    blurb: "coils round a warm hull and breathes on it",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "        ░░▒▒▓▓▓▓▒▒░░",
            "     ░▒▓▓▀▀░░░░░░▀▀▓▓▒░",
            "  ▗▄▄▒▓▀  ssSSSSss  ▀▓▒░",
            " ▐▀ ▀▓▓  sSS▓▓▓▓SSs  ▓▓▒",
            " ▐▄ ▄▓▓▄  ssSSSSss  ▄▓▒░",
            "~~< ░▒▓▓▄▄░░░░░░▄▄▓▓▒░",
            "~<     ░░▒▒▓▓▓▓▒▒░░  ░░▒▒▒░",
            "            ▀▀▓▓▒▒▒▒▒▒▒▓▓▀▀",
        ],
        rooms: &[
            system("throat", Area::new(0, 2, 7, 4), System::Guns),
            system("coil", Area::new(7, 0, 13, 2), System::Shields),
            room("heart", Area::new(8, 3, 11, 2), RoomUse::Heart),
            system("tail", Area::new(16, 6, 11, 2), System::Engines),
        ],
        doors: &[
            door(Tile { x: 7, y: 2 }, 0, 1),
            door(Tile { x: 7, y: 4 }, 0, 2),
            door(Tile { x: 13, y: 2 }, 1, 2),
            door(Tile { x: 17, y: 5 }, 2, 3),
        ],
    },
    hull: HullPoints(16),
    reactor: Power(5),
    systems: SystemLevels {
        guns: Level(3),
        shields: Level(3),
        engines: Level(1),
        scanner: Level(0),
        medbay: Level(0),
    },
    guns: &[GunId::Breath, GunId::Spit],
    parts: &[PartId::LongEar],
    spikes: Spikes(0),
    habit: Habit::Smothers,
    rhythm: &[],
    tier: Tier::Near,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(11),
        item: Percent(12),
    },
};

/// - beats the plain approach: the spark takes your layer down just before
///   the seed lands. Shields alone do not keep it out.
/// - clock: seeds: every one that gets in ties up a pair of hands.
/// - two ways: meet each mote with two of the crew and grind it down, or jam
///   the sac when the seed is nearly ripe.
/// - weak point: the feelers, a single level: blind, half of what it throws
///   goes wide. The sac closes again as fast as it is torn.
pub(super) static BURR: FoeSpec = FoeSpec {
    name: "burr",
    blurb: "a ball of hooks with something small inside each one",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            r"       \  \  |  /  /",
            r"    `.  \▄▄█████▄▄/  .'",
            "   -- ▄█▓▒▒▒▒▒▒▒▒▒▓█▄ --",
            "  --▄█▒ .o. .o. .o. ▒█▄--",
            " ---█▓▒ o.:o.o.o:.o ▒▓█---",
            "  --▀█▒ 'o' 'o' 'o' ▒█▀--",
            "   -- ▀█▓▒▒▒▒▒▒▒▒▒▓█▀ --",
            r"    .'  /▀▀█████▀▀\  `.",
            r"       /  /  |  \  \",
        ],
        rooms: &[
            system("feelers", Area::new(2, 3, 4, 3), System::Scanner),
            system("spines", Area::new(7, 0, 13, 2), System::Shields),
            system("sac", Area::new(7, 3, 13, 3), System::Guns),
            room("heart", Area::new(21, 3, 4, 3), RoomUse::Heart),
            system("roots", Area::new(7, 7, 13, 2), System::Engines),
        ],
        doors: &[
            door(Tile { x: 6, y: 4 }, 0, 2),
            door(Tile { x: 13, y: 2 }, 1, 2),
            door(Tile { x: 20, y: 4 }, 2, 3),
            door(Tile { x: 13, y: 6 }, 2, 4),
        ],
    },
    hull: HullPoints(14),
    reactor: Power(6),
    systems: SystemLevels {
        guns: Level(3),
        shields: Level(1),
        engines: Level(1),
        scanner: Level(1),
        medbay: Level(0),
    },
    guns: &[GunId::Flick, GunId::Seed],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Boards,
    rhythm: &[],
    tier: Tier::Near,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(12),
        item: Percent(12),
    },
};

/// - beats the plain approach: half of the time its skull is shut and your
///   shots ring on it. Fire as you come ready and half of what you have is
///   gone.
/// - clock: it breathes in, wide open, and then howls: the breath it held,
///   and more behind it while the skull is shut. Every howl is longer than
///   your shields.
/// - two ways: everything you have while it breathes in, and into the
///   engines before it lets go. Or needles, which go through a skull.
/// - weak point: the lungs. The throat is six levels of muscle; short of air
///   it howls late, and behind a thinner shell.
pub(super) static HOWLER: FoeSpec = FoeSpec {
    name: "howler",
    blurb: "all throat, and it has been breathing in since you arrived",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "            ▄▄▄█████▄▄▄",
            "         ▄███▓▓▓▓▓▓▓▓███▄",
            "    )  ▄██▀▄▄▄▄▄▄▄▄▄▓▓▓▓██▄",
            "  )  )▟█▀▟▀ ┌────┐ ▀▙▓▓▓▓██▙",
            ")  ) )██▐▌ ┌┘(())└┐ ▐▌▓█▓█▓██▓▒░",
            ")  ) )██▐▌ │((()))│ ▐▌▓▓▀▓▓██▓▒░",
            ")  ) )██▐▌ └┐(())┌┘ ▐▌▓█▄█▓██▓▒░",
            "  )  )▜█▄▜▄ └────┘ ▄▛▓▓▓▓██▛",
            "    )  ▀██▄▀▀▀▀▀▀▀▀▀▓▓▓▓██▀",
            "         ▀███▓▓▓▓▓▓▓▓███▀",
            "            ▀▀▀█████▀▀▀",
        ],
        rooms: &[
            system("throat", Area::new(10, 3, 11, 5), System::Guns),
            system("skull", Area::new(10, 0, 14, 2), System::Shields),
            room("lungs", Area::new(22, 3, 5, 5), RoomUse::Heart),
            system("ears", Area::new(10, 9, 14, 2), System::Scanner),
            system("haunch", Area::new(28, 4, 4, 3), System::Engines),
        ],
        doors: &[
            door(Tile { x: 15, y: 2 }, 1, 0),
            door(Tile { x: 21, y: 5 }, 0, 2),
            door(Tile { x: 15, y: 8 }, 0, 3),
            door(Tile { x: 27, y: 5 }, 2, 4),
        ],
    },
    hull: HullPoints(17),
    reactor: Power(7),
    systems: SystemLevels {
        guns: Level(6),
        shields: Level(2),
        engines: Level(1),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::Howl, GunId::Flick],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Shields),
    rhythm: &[
        Phase {
            name: "breathing in",
            lasts: Beats(55),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "howling",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Shut,
            air: Air::Clear,
        },
    ],
    tier: Tier::Near,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(18),
        item: Percent(25),
    },
};
