//! Dead ships: hulls the static took. Ship rules on both sides, and a crew
//! of motes that mends what you break.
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

/// - beats the plain approach: its crew of motes mend what you break, so
///   damage spread thin is damage undone.
/// - clock: it reloads with its doors open, and then both guns fire twice as
///   fast as guns should.
/// - two ways: sink it while it reloads and dodge while it fires. Or leave
///   the hull and empty the rooms: with nobody aboard it stops.
/// - weak point: the scanner room, one level: blind, its guns go wide while
///   the motes walk over to mend it. Then the guns.
pub(super) static FERRY: FoeSpec = FoeSpec {
    name: "lost ferry",
    blurb: "still taking passengers",
    nature: Nature::DeadShip { motes: 3 },
    body: Blueprint {
        art: &[
            "         ▄█▄█▄█▄█▄█▄",
            "      ┌─────┬─────┬─────┐ ░",
            " ╭────┤     │     │     │██▓▒",
            "╭╯          │           │██▒░",
            "═╡    ├── ──┼── ▒░┼── ──┤ ▒",
            "╰╮                      │██▓▒",
            " ╰────┤     │     │     │██▓░",
            "      └──▒░─┴─────┴─░▒──┘ ░",
            "        ░ ▒            ▒ ░",
        ],
        rooms: &[
            room("helm", Area::new(2, 3, 4, 3), RoomUse::Helm),
            system("guns", Area::new(7, 2, 5, 2), System::Guns),
            system("scanner", Area::new(13, 2, 5, 2), System::Scanner),
            system("engines", Area::new(19, 2, 5, 2), System::Engines),
            room("cabin", Area::new(7, 5, 5, 2), RoomUse::Plain),
            system("shields", Area::new(13, 5, 5, 2), System::Shields),
            system("medbay", Area::new(19, 5, 5, 2), System::Medbay),
        ],
        doors: &[
            door(Tile { x: 6, y: 3 }, 0, 1),
            door(Tile { x: 18, y: 3 }, 2, 3),
            door(Tile { x: 9, y: 4 }, 1, 4),
            door(Tile { x: 15, y: 4 }, 2, 5),
            door(Tile { x: 21, y: 4 }, 3, 6),
            door(Tile { x: 6, y: 5 }, 0, 4),
            door(Tile { x: 12, y: 5 }, 4, 5),
            door(Tile { x: 18, y: 5 }, 5, 6),
        ],
    },
    hull: HullPoints(15),
    reactor: Power(10),
    systems: SystemLevels {
        guns: Level(5),
        shields: Level(2),
        engines: Level(5),
        scanner: Level(1),
        medbay: Level(1),
    },
    guns: &[GunId::LightPulse, GunId::LightPulse],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hungry,
    rhythm: &[
        Phase {
            name: "reloading",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "firing",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Sound,
            air: Air::Clear,
        },
    ],
    tier: Tier::Mid,
    rank: Rank::Plain,
    loot: Loot {
        salvage: Salvage(22),
        item: Percent(18),
    },
};

/// - beats the plain approach: it does what you do, with more guns. Trading
///   shots with it is losing slowly.
/// - clock: it runs its guns out, and it is open while it does; then the
///   broadside, and it takes your gun room first.
/// - two ways: hit it while the ports are open and be somewhere else for the
///   broadside. Or cold spikes for the crew, one room at a time.
/// - weak point: the scanner room, two levels: a blind broadside goes wide.
///   Then the guns, and the hands that come to mend them.
pub(super) static GUNBOAT: FoeSpec = FoeSpec {
    name: "dead gunboat",
    blurb: "went down with all guns run out, and nobody told the guns",
    nature: Nature::DeadShip { motes: 4 },
    body: Blueprint {
        art: &[
            "     ╔═════╦═════╦══▒░═╗ ░",
            "▄▄▄▄▄╣     ║     ║     ║██▓▒",
            "▀▀▀▀▀╣           ║     ║██▒░",
            "     ╠══ ══╬══ ══╬══ ══╣ ▒",
            "     ║     ║     ║     ║██▓▒",
            "▄▄▄▄▄╣           ║     ▒██▒░",
            "▀▀▀▀▀╣     ║           ░██▓▒",
            "     ╚═════╩══░▒═╩═════╝ ░",
            "       ▒░        ░▒",
        ],
        rooms: &[
            system("guns", Area::new(6, 1, 5, 2), System::Guns),
            system("shields", Area::new(12, 1, 5, 2), System::Shields),
            system("engines", Area::new(18, 1, 5, 2), System::Engines),
            room("helm", Area::new(6, 4, 5, 3), RoomUse::Helm),
            room("magazine", Area::new(12, 4, 5, 3), RoomUse::Plain),
            system("scanner", Area::new(18, 4, 5, 3), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 11, y: 2 }, 0, 1),
            door(Tile { x: 8, y: 3 }, 0, 3),
            door(Tile { x: 14, y: 3 }, 1, 4),
            door(Tile { x: 20, y: 3 }, 2, 5),
            door(Tile { x: 11, y: 5 }, 3, 4),
            door(Tile { x: 17, y: 6 }, 4, 5),
        ],
    },
    hull: HullPoints(33),
    reactor: Power(13),
    systems: SystemLevels {
        guns: Level(5),
        shields: Level(3),
        engines: Level(3),
        scanner: Level(2),
        medbay: Level(0),
    },
    guns: &[GunId::HeavyPulse, GunId::TwinPulse],
    parts: &[],
    spikes: Spikes(0),
    habit: Habit::Hunts(System::Guns),
    rhythm: &[
        Phase {
            name: "running out",
            lasts: Beats(45),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
        Phase {
            name: "broadside",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Sound,
            air: Air::Clear,
        },
    ],
    tier: Tier::Far,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(48),
        item: Percent(40),
    },
};

/// - beats the plain approach: five pairs of hands and a good patch kit.
///   What you break is whole again in no time.
/// - clock: three songs: one played at you, one by the full band behind shut
///   doors, and then the pause, when everything stands open.
/// - two ways: save it all for the pause and sit out the full band on the
///   engines. Or cold spikes, which no door stops, and patience.
/// - weak point: the helm at the bow. It is the shallowest room aboard, and
///   a liner nobody steers is there for every shot.
pub(super) static LINER: FoeSpec = FoeSpec {
    name: "drowned liner",
    blurb: "eight hundred berths, all taken, and the band still plays",
    nature: Nature::DeadShip { motes: 5 },
    body: Blueprint {
        art: &[
            "         ▄▄  ▄▄  ▄▄",
            "         ██  ██  ██   ░",
            "      ╔═════╦═════╦══░▒═╗ ▒",
            "      ║     ║           ║  ░",
            " ╔════╣           ║     ╠════╗",
            "╔╝    ╠══ ══╬══ ══╬══ ══╣    ║▓▒",
            "▐▌          ║     ║     ║    ║█▓",
            "╚╗    ║           ║          ║▓▒",
            " ╚════╩═══▒░╩═════╩═░▒══╩════╝",
            "    ░ ▒       ░  ▒     ░   ▒",
        ],
        rooms: &[
            room("helm", Area::new(2, 5, 4, 3), RoomUse::Helm),
            system("guns", Area::new(7, 3, 5, 2), System::Guns),
            system("scanner", Area::new(13, 3, 5, 2), System::Scanner),
            room("ballroom", Area::new(19, 3, 5, 2), RoomUse::Plain),
            system("shields", Area::new(7, 6, 5, 2), System::Shields),
            system("medbay", Area::new(13, 6, 5, 2), System::Medbay),
            room("cabins", Area::new(19, 6, 5, 2), RoomUse::Plain),
            system("engines", Area::new(25, 5, 4, 3), System::Engines),
        ],
        doors: &[
            door(Tile { x: 18, y: 3 }, 2, 3),
            door(Tile { x: 12, y: 4 }, 1, 2),
            door(Tile { x: 9, y: 5 }, 1, 4),
            door(Tile { x: 15, y: 5 }, 2, 5),
            door(Tile { x: 21, y: 5 }, 3, 6),
            door(Tile { x: 6, y: 6 }, 0, 4),
            door(Tile { x: 12, y: 7 }, 4, 5),
            door(Tile { x: 24, y: 7 }, 6, 7),
        ],
    },
    hull: HullPoints(27),
    reactor: Power(16),
    systems: SystemLevels {
        guns: Level(8),
        shields: Level(3),
        engines: Level(5),
        scanner: Level(3),
        medbay: Level(2),
    },
    guns: &[GunId::BurstPulse, GunId::Harpoon],
    parts: &[PartId::PatchKit],
    spikes: Spikes(10),
    habit: Habit::Hungry,
    rhythm: &[
        Phase {
            name: "first song",
            lasts: Beats(45),
            fire: Fire::Fires,
            guard: Guard::Sound,
            air: Air::Clear,
        },
        Phase {
            name: "full band",
            lasts: Beats(35),
            fire: Fire::Pours,
            guard: Guard::Shut,
            air: Air::Clear,
        },
        Phase {
            name: "between songs",
            lasts: Beats(40),
            fire: Fire::Holds,
            guard: Guard::Open,
            air: Air::Clear,
        },
    ],
    tier: Tier::Deep,
    rank: Rank::Strong,
    loot: Loot {
        salvage: Salvage(82),
        item: Percent(50),
    },
};
