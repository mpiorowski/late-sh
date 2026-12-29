//! The glyphs past the wall.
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

/// - beats the plain approach: in the whiteout there is nothing to hit, and
///   every flake that finds a warm room stays.
/// - clock: whiteout: it is shut, and static comes down on whatever has
///   power. Then a lull, open and silent, and then thicker than before.
/// - two ways: choose the rooms you will keep and let the others go dark: it
///   starves there. Then everything into the lull. Or spikes, through the
///   snow.
/// - weak point: the drifts, two levels and all of its dodging. It thickens
///   its flurry instead of mending them.
pub(super) static SNOW: FoeSpec = FoeSpec {
    name: "snow",
    blurb: "it is only snow",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "        .   *  . '  .   *  .",
            "    * . ░░*▒▒.▒░*░▒░.░ * .   '",
            "  .  ░▒*▓▒▒▓▓▒*▓▒▒▓▓*▒▒░ .",
            " '  ░▒▓▓▒*▒▒▒▒▒▒▒*▒▒▒▓▓▒░  * .",
            " . ░▒▓▒▒▄▄▒▒*▒▒▄▄▒▒▒*▒▓▒▒░",
            "  *░▒▒▒▐  ▌▒▒▒▐  ▌▒▒▒▒▒*▓▒░ .",
            " . ░▒*▒▐  ▌▒*▒▐  ▌▒*▒▒▒▒▓▒░",
            "   ░▒▓▒▒▀▀▒▒▒▒▒▀▀▒▒▒▒*▒▓▓░ '",
            " *  ░▒▓▒*▒▒░░░░▒▒*▒▒▒▓▒░  .",
            "  .  ░▒▒▓▒▒*░░░▒▒▓▒▒*░  *",
            "    '  ░*░▒▒░░▒*▒░░ .  .",
            "  .   *  .  '   .   *    '",
        ],
        rooms: &[
            system("flurry", Area::new(7, 0, 16, 3), System::Shields),
            system("drift", Area::new(3, 4, 5, 4), System::Guns),
            system("eyes", Area::new(9, 4, 9, 4), System::Scanner),
            room("heart", Area::new(19, 4, 6, 4), RoomUse::Heart),
            system("drifts", Area::new(8, 9, 14, 2), System::Engines),
        ],
        doors: &[
            door(Tile { x: 13, y: 3 }, 0, 2),
            door(Tile { x: 8, y: 6 }, 1, 2),
            door(Tile { x: 18, y: 6 }, 2, 3),
            door(Tile { x: 13, y: 8 }, 2, 4),
        ],
    },
    hull: HullPoints(28),
    reactor: Power(16),
    systems: SystemLevels {
        guns: Level(4),
        shields: Level(4),
        engines: Level(2),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::Drift, GunId::Drift],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Smothers,
    rhythm: &[
        Phase {
            name: "whiteout",
            lasts: Beats(45),
            fire: Fire::Fires,
            guard: Guard::Shut,
            air: Air::Thick,
        },
        Phase {
            name: "lull",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Deep,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(48),
        item: Percent(20),
    },
};

/// - beats the plain approach: the first unplugs your guns as they come
///   ready, and the voice after it goes through any shield.
/// - clock: they plug in, silent, and then all lines are open: every wrong
///   number is somebody hurt. They are open then themselves.
/// - two ways: hold the volley for the open lines and take the calls. Or be
///   done with the second of them, the shield, while they plug in.
/// - weak point: the first of them: a level off her is a line that stays
///   closed. It is the third they look after.
pub(super) static OPERATORS: FoeSpec = FoeSpec {
    name: "operators",
    blurb: "will put you through, whether you called or not",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "  ┼─┼┼─┼   ┼─┼┼─┼   ┼─┼┼─┼",
            " ▐██████▌ ▐██████▌ ▐██████▌",
            " ▐█ ██ █▌ ▐█ ██ █▌ ▐█ ██ █▌",
            " ▐██▄▄██▌ ▐██▄▄██▌ ▐██▄▄██▌",
            "  ▜▓▓▓▓▛   ▜▓▓▓▓▛   ▜▓▓▓▓▛",
            " ▟▓▓▒▒▓▓▙ ▟▓▓▒▒▓▓▙ ▟▓▓▒▒▓▓▙",
            "╞══╪══╪════╪══╪══╪═══╪══╪══╡",
            "│ o│ .│o  .│ o│ .│ o │. │o │",
            "│ .└──┼─┐ o│ .└──┼───┘ o│. │",
            "│ o .o│ └──┘ o . └───┐. └o │",
            "╘═════╧══════════════╧═════╛",
        ],
        rooms: &[
            system("first", Area::new(1, 1, 8, 5), System::Guns),
            system("second", Area::new(10, 1, 8, 5), System::Shields),
            system("third", Area::new(19, 1, 8, 5), System::Scanner),
            room("board", Area::new(1, 7, 26, 3), RoomUse::Heart),
        ],
        doors: &[
            door(Tile { x: 9, y: 3 }, 0, 1),
            door(Tile { x: 18, y: 3 }, 1, 2),
            door(Tile { x: 5, y: 6 }, 0, 3),
            door(Tile { x: 14, y: 6 }, 1, 3),
            door(Tile { x: 23, y: 6 }, 2, 3),
        ],
    },
    hull: HullPoints(60),
    reactor: Power(12),
    systems: SystemLevels {
        guns: Level(7),
        shields: Level(4),
        engines: Level(0),
        scanner: Level(3),
        medbay: Level(0),
    },
    guns: &[GunId::CrossedLine, GunId::WrongNumber],
    parts: &[],
    spikes: Spikes(16),
    habit: Habit::Hunts(System::Guns),
    rhythm: &[
        Phase {
            name: "plugging in",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Sound,
            air: Air::Clear,
        },
        Phase {
            name: "all lines open",
            lasts: Beats(40),
            fire: Fire::Pours,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Deep,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(50),
        item: Percent(20),
    },
};

/// - beats the plain approach: it is mostly loops, and four shots in ten go
///   through one.
/// - clock: each plug that finds a socket breaks two levels and may leave
///   the room humming.
/// - two ways: cut the loops it hides in and be done first. Or count them:
///   it has twelve, and then it is only wire.
/// - weak point: the far loops, slack at three levels. With them down it is
///   wire on a floor, and the plugs still have to find you.
pub(super) static TANGLE: FoeSpec = FoeSpec {
    name: "tangle",
    blurb: "every wire that was ever cut, looking for the other end",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "      ╭──────╮   ╭───╮  ╭────╮",
            "    ╭─┼──╮ ╭─┼───┼─╮ ╰──┼─╮  │",
            " ▄▄ │ │╭─┼─┼─┼─╮ │ ╰─╮╭─┼─┼──╯",
            "▐██╞╪═╪╪═╪═╪═╪╗│╭┼───┼┼─╯ │",
            " ▀▀ │ ╰┼╮│ │ │║╰┼┼─╮ ││╭──┼──╮",
            " ▄▄ ╰──┼┼╯╭┼─┼╫─╯│▟▙▟▙││  │  │",
            "▐██╞═══╪╪═╪╪╗│║  │▜██▛╰┼──┼─╮│",
            " ▀▀ ╭──┼╯ ││╚╪╝╭─┼─▜▛──┼╮ ╰─┼╯",
            " ▄▄ │ ╭┼──┼╯ ╰─┼─╯╭┼╮  ││╭──╯",
            "▐██╞╪═╪╪══╪════╪══╪╯╰──┼╯│",
            " ▀▀ ╰─┼╯╭─┼────╯  ╰────╯ ╰──╮",
            "      ╰─┼─╯  ╰──╮  ╭──╮     │",
            "        ╰───────┴──╯  ╰─────╯",
        ],
        rooms: &[
            system("plugs", Area::new(0, 2, 4, 9), System::Guns),
            system("near loops", Area::new(5, 1, 11, 10), System::Shields),
            room("knot", Area::new(17, 4, 6, 5), RoomUse::Heart),
            system("far loops", Area::new(24, 1, 6, 10), System::Engines),
        ],
        doors: &[
            door(Tile { x: 4, y: 6 }, 0, 1),
            door(Tile { x: 16, y: 6 }, 1, 2),
            door(Tile { x: 23, y: 6 }, 2, 3),
        ],
    },
    hull: HullPoints(31),
    reactor: Power(14),
    systems: SystemLevels {
        guns: Level(8),
        shields: Level(4),
        engines: Level(3),
        scanner: Level(0),
        medbay: Level(0),
    },
    guns: &[GunId::LivePlug, GunId::Latch, GunId::Spit],
    parts: &[PartId::LongEar],
    spikes: Spikes(12),
    habit: Habit::Hungry,
    rhythm: &[],
    tier: Tier::Deep,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(52),
        item: Percent(22),
    },
};

/// - beats the plain approach: a third of the time there is only a lid, and
///   three shots in ten land where it was.
/// - clock: lid down, then it stares, twice as fast as anything looks; then
///   it is dazzled, and open. When it has had enough it is gone, with
///   everything.
/// - two ways: engines for the stare, guns for what comes after it. Or fill
///   the air with hail and trust to numbers.
/// - weak point: the echo, two levels: all of the dodging and all of the way
///   out. After that the white can be taken in peace.
pub(super) static AFTERIMAGE: FoeSpec = FoeSpec {
    name: "afterimage",
    blurb: "you saw it a moment ago, and it is still there",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "       ▄▄▄████▄▄▄   ░░▒▒▒░░",
            "    ▄▟██▀▀    ▀▀██▙▄  ░░▒▒▒▒░",
            "  ▄██▀    ▄▄▄▄    ▀██▄   ░▒▒▒░",
            " ▟█▀    ▟██████▙    ▀█▙▒▒  ░▒▒░",
            "▟█▘    ▟██▛▀▀▜██▙    ▝█▙▒▒▒ ░▒▒░",
            "██     ███    ███     ██▒ ▒▒ ▒▒░",
            "██     ███  ▀▀███     ██▒ ▒▒ ▒▒░",
            "▜█▖    ▜██▙▄▄▟██▛    ▗█▛▒▒▒ ░▒▒░",
            " ▜█▄    ▜██████▛    ▄█▛▒▒  ░▒▒░",
            "  ▀██▄    ▀▀▀▀    ▄██▀   ░▒▒▒░",
            "    ▀▜██▄▄    ▄▄██▛▀  ░░▒▒▒▒░",
            "       ▀▀▀████▀▀▀   ░░▒▒▒░░",
        ],
        rooms: &[
            system("white", Area::new(0, 3, 6, 6), System::Guns),
            room("pupil", Area::new(7, 3, 10, 6), RoomUse::Heart),
            system("lid", Area::new(2, 0, 21, 2), System::Shields),
            system("echo", Area::new(24, 1, 7, 10), System::Engines),
            system("lash", Area::new(2, 10, 21, 2), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 6, y: 6 }, 0, 1),
            door(Tile { x: 12, y: 2 }, 1, 2),
            door(Tile { x: 12, y: 9 }, 1, 4),
            door(Tile { x: 23, y: 1 }, 2, 3),
            door(Tile { x: 23, y: 10 }, 4, 3),
        ],
    },
    hull: HullPoints(44),
    reactor: Power(14),
    systems: SystemLevels {
        guns: Level(5),
        shields: Level(3),
        engines: Level(2),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::Glare],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Runs { under: Percent(25) },
    rhythm: &[
        Phase {
            name: "lid down",
            lasts: Beats(25),
            fire: Fire::Holds,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "staring",
            lasts: Beats(30),
            fire: Fire::Pours,
            guard: Guard::Sound,
            air: Air::Clear,
        },
        Phase {
            name: "dazzled",
            lasts: Beats(35),
            fire: Fire::Fires,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Deep,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(76),
        item: Percent(45),
    },
};

/// - beats the plain approach: there is more of it than you have shots for,
///   and what you fire at shut teeth is gone.
/// - clock: it gapes, and then it bites down: your layers first, and then
///   the jaws, which are half a hull. What it swallowed keeps your hands
///   full meanwhile.
/// - two ways: all you have into the gape, and out of the way of the bite.
///   Or hush the teeth while they are shut.
/// - weak point: the gums. The teeth are eleven levels and grow back like
///   teeth; the gums do not, and what is behind them is soft.
pub(super) static MAW: FoeSpec = FoeSpec {
    name: "maw",
    blurb: "you are already further in than you think",
    nature: Nature::Glyph,
    body: Blueprint {
        art: &[
            "                  ▄▄▄▟███▙▄▄",
            "        ▄▄▄▟████████▓▓▓▓▓▓███▙▄",
            "  ▄▄▟███████▓▓▓▓▓▓▓▓▓▓▒▒▒▒▓▓▓██▙",
            "▟████▛▜███▛▜███▛▜█▓▓▓▒▒▒▒▒▒▒▓▓██",
            "▀▜█▛▘  ▜█▛  ▜█▛  ▜█▌▒▒░░░░░▒▒▓██",
            "   ▘    ▀    ▀    ▜▌▒░(@@)░▒▒▓██",
            "   ▖    ▄    ▄    ▟▌▒░(@@)░▒▒▓██",
            "▄▟█▙▖  ▟█▙  ▟█▙  ▟█▌▒▒░░░░░▒▒▓██",
            "▜████▙▟███▙▟███▙▟█▓▓▓▒▒▒▒▒▒▒▓▓██",
            "  ▀▀▜███████▓▓▓▓▓▓▓▓▓▓▒▒▒▒▓▓▓██▛",
            "        ▀▀▀▜████████▓▓▓▓▓▓███▛▀",
            "                  ▀▀▀▜███▛▀▀",
        ],
        rooms: &[
            system("teeth", Area::new(0, 3, 18, 6), System::Guns),
            system("gums", Area::new(2, 0, 30, 2), System::Shields),
            room("gullet", Area::new(19, 3, 8, 6), RoomUse::Heart),
            room("hide", Area::new(28, 3, 4, 6), RoomUse::Plain),
            system("belly", Area::new(2, 10, 29, 2), System::Engines),
        ],
        doors: &[
            door(Tile { x: 18, y: 6 }, 0, 2),
            door(Tile { x: 23, y: 2 }, 1, 2),
            door(Tile { x: 27, y: 6 }, 2, 3),
            door(Tile { x: 23, y: 9 }, 2, 4),
        ],
    },
    hull: HullPoints(50),
    reactor: Power(20),
    systems: SystemLevels {
        guns: Level(11),
        shields: Level(3),
        engines: Level(1),
        scanner: Level(0),
        medbay: Level(0),
    },
    guns: &[GunId::JawsShut, GunId::Crackle, GunId::Swallow],
    parts: &[PartId::LongEar],
    spikes: Spikes(0),
    habit: Habit::Boards,
    rhythm: &[
        Phase {
            name: "gaping",
            lasts: Beats(55),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "biting down",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Shut,
            air: Air::Clear,
        },
    ],
    tier: Tier::Deep,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(80),
        item: Percent(45),
    },
};
