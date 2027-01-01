//! Every hull design. They differ in layout before they differ in numbers:
//! where static can go, how far the crew run, what is behind what. All of
//! them are drawn in `gallery.txt`.

use serde::{Deserialize, Serialize};

use super::guns::GunId;
use super::model::{FirstShip, Hold, HullFrom, HullSpec, Tier};
use super::short::{door, room, system};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::{Area, Blueprint, RoomUse, System, Tile};
use crate::app::atlas::ship::model::{Skill, SystemLevels};
use crate::app::atlas::unit::{HullPoints, Level, Spikes};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HullId {
    Skiff,
    Lantern,
    Barge,
    Knife,
    Outrigger,
    Bell,
    Afterglow,
}

impl HullId {
    pub const ALL: [HullId; 7] = [
        HullId::Skiff,
        HullId::Lantern,
        HullId::Barge,
        HullId::Knife,
        HullId::Outrigger,
        HullId::Bell,
        HullId::Afterglow,
    ];

    pub fn spec(self) -> &'static HullSpec {
        match self {
            HullId::Skiff => &SKIFF,
            HullId::Lantern => &LANTERN,
            HullId::Barge => &BARGE,
            HullId::Knife => &KNIFE,
            HullId::Outrigger => &OUTRIGGER,
            HullId::Bell => &BELL,
            HullId::Afterglow => &AFTERGLOW,
        }
    }
}

/// More levels than the first reactor can feed, on purpose: with both guns,
/// the shields and the engines on there is nothing left to see with. The
/// needle has five shots in it, for the fights where a pulse is not enough.
pub static FIRST_SHIP: FirstShip = FirstShip {
    design: HullId::Skiff,
    systems: SystemLevels {
        guns: Level(2),
        shields: Level(2),
        engines: Level(2),
        scanner: Level(1),
        medbay: Level(1),
    },
    guns: &[GunId::LightPulse, GunId::Needle],
    parts: &[],
    crew: &[Skill::Helm, Skill::Guns],
    spikes: Spikes(5),
};

/// Two short rows with a ladder of doors between them: static has two ways
/// out of every room, and so do the crew. The bunks are the one gap in it.
static SKIFF: HullSpec = HullSpec {
    name: "skiff",
    blurb: "small, honest, and everyone's first",
    blueprint: Blueprint {
        art: &[
            "    ┌─────┬─────┬─────┐",
            "▐███│     │     │     ├─────╮",
            "▐███│                       ╰╮",
            "    ├── ──┼── ──┼─────┤      ╞══",
            "▐███│     │                 ╭╯",
            "▐███│           │     ├─────╯",
            "    └─────┴─────┴─────┘",
        ],
        rooms: &[
            system("engines", Area::new(5, 1, 5, 2), System::Engines),
            system("shields", Area::new(11, 1, 5, 2), System::Shields),
            system("guns", Area::new(17, 1, 5, 2), System::Guns),
            system("medbay", Area::new(5, 4, 5, 2), System::Medbay),
            room("bunks", Area::new(11, 4, 5, 2), RoomUse::Plain),
            system("scanner", Area::new(17, 4, 5, 2), System::Scanner),
            room("helm", Area::new(23, 2, 5, 3), RoomUse::Helm),
        ],
        doors: &[
            door(Tile { x: 10, y: 2 }, 0, 1),
            door(Tile { x: 16, y: 2 }, 1, 2),
            door(Tile { x: 22, y: 2 }, 2, 6),
            door(Tile { x: 7, y: 3 }, 0, 3),
            door(Tile { x: 13, y: 3 }, 1, 4),
            door(Tile { x: 16, y: 4 }, 4, 5),
            door(Tile { x: 22, y: 4 }, 5, 6),
            door(Tile { x: 10, y: 5 }, 3, 4),
        ],
    },
    hull: HullPoints(30),
    crew_limit: 3,
    gun_slots: 2,
    part_slots: 2,
    tank: Fuel(10),
    hold: Hold {
        salvage: Salvage(60),
        items: 2,
    },
    spikes: Spikes(8),
    from: HullFrom::Start,
};

/// One corridor, seven rooms in a line. Static has only one way to go and
/// the bunks stop it, but from the engines to the lamp is a long run and
/// there is no way round whatever is in between. Farthest legs of all.
static LANTERN: HullSpec = HullSpec {
    name: "lantern",
    blurb: "a long thin ship with a very large lamp",
    blueprint: Blueprint {
        art: &[
            "         ╷                   ╷   ╭─────╮",
            "  ▄▄┌────┼────┬────┬────┬────┼───┤     │▒",
            " ▐██│    │    │    │    │    │   │     │▓▒",
            " ▐██│                                  │▓▒",
            "  ▀▀└────┼────┴────┴────┴────┼───┤     │▒",
            "     ╰───╯                   ╰╮  ╰┬───┬╯",
            "                              ╰───╯   ╵",
        ],
        rooms: &[
            system("engines", Area::new(5, 2, 4, 2), System::Engines),
            system("medbay", Area::new(10, 2, 4, 2), System::Medbay),
            room("bunks", Area::new(15, 2, 4, 2), RoomUse::Plain),
            system("shields", Area::new(20, 2, 4, 2), System::Shields),
            system("guns", Area::new(25, 2, 4, 2), System::Guns),
            room("helm", Area::new(30, 2, 3, 2), RoomUse::Helm),
            system("lamp room", Area::new(34, 1, 5, 4), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 9, y: 3 }, 0, 1),
            door(Tile { x: 14, y: 3 }, 1, 2),
            door(Tile { x: 19, y: 3 }, 2, 3),
            door(Tile { x: 24, y: 3 }, 3, 4),
            door(Tile { x: 29, y: 3 }, 4, 5),
            door(Tile { x: 33, y: 3 }, 5, 6),
        ],
    },
    hull: HullPoints(28),
    crew_limit: 3,
    gun_slots: 3,
    part_slots: 3,
    tank: Fuel(15),
    hold: Hold {
        salvage: Salvage(70),
        items: 3,
    },
    spikes: Spikes(8),
    from: HullFrom::Sold {
        price: Salvage(90),
        tier: Tier::Near,
    },
};

/// Every room opens on one gangway and none on another room, and the gangway
/// takes no power: static stays where it lands. The price is legs.
/// Everything is far from everything, and two guns is all it will ever have.
static BARGE: HullSpec = HullSpec {
    name: "barge",
    blurb: "carries everything, hurries for nobody",
    blueprint: Blueprint {
        art: &[
            "   ┌──────┬──────┬──────┬──────┐",
            "███│      │      │      │      │",
            "███│      │      │      │      ├─────╮",
            "   ├── ───┴── ───┴── ───┴── ───┤     ╰╮",
            "   │                                  ╞═",
            "   ├── ───┬── ───┬── ───┬── ───┤     ╭╯",
            "███│      │      │      │      ├─────╯",
            "███│      │      │      │      │",
            "   └─┬──┬─┴─┬──┬─┴─┬──┬─┴─┬──┬─┘",
            "     ╰──╯   ╰──╯   ╰──╯   ╰──╯",
        ],
        rooms: &[
            system("engines", Area::new(4, 1, 6, 2), System::Engines),
            room("near hold", Area::new(11, 1, 6, 2), RoomUse::Plain),
            system("shields", Area::new(18, 1, 6, 2), System::Shields),
            system("guns", Area::new(25, 1, 6, 2), System::Guns),
            room("gangway", Area::new(4, 4, 27, 1), RoomUse::Plain),
            room("helm", Area::new(32, 3, 5, 3), RoomUse::Helm),
            room("bunks", Area::new(4, 6, 6, 2), RoomUse::Plain),
            system("medbay", Area::new(11, 6, 6, 2), System::Medbay),
            room("far hold", Area::new(18, 6, 6, 2), RoomUse::Plain),
            system("scanner", Area::new(25, 6, 6, 2), System::Scanner),
        ],
        doors: &[
            door(Tile { x: 6, y: 3 }, 0, 4),
            door(Tile { x: 13, y: 3 }, 1, 4),
            door(Tile { x: 20, y: 3 }, 2, 4),
            door(Tile { x: 27, y: 3 }, 3, 4),
            door(Tile { x: 31, y: 4 }, 4, 5),
            door(Tile { x: 6, y: 5 }, 4, 6),
            door(Tile { x: 13, y: 5 }, 4, 7),
            door(Tile { x: 20, y: 5 }, 4, 8),
            door(Tile { x: 27, y: 5 }, 4, 9),
        ],
    },
    hull: HullPoints(44),
    crew_limit: 4,
    gun_slots: 2,
    part_slots: 3,
    tank: Fuel(12),
    hold: Hold {
        salvage: Salvage(160),
        items: 6,
    },
    spikes: Spikes(12),
    from: HullFrom::Sold {
        price: Salvage(140),
        tier: Tier::Mid,
    },
};

/// No spare room anywhere: every system shares a door with two others, and
/// nothing between them is dark. Crew are anywhere in a few beats. So is
/// static.
static KNIFE: HullSpec = HullSpec {
    name: "knife",
    blurb: "four guns, and a ship wrapped tightly round them",
    blueprint: Blueprint {
        art: &[
            "  ▗▄▄▄▄▄▖",
            "   ▝▜████▙▄▄▄▄▄▄▄▖",
            "▐███┌─────┬─────┐▜██▙▄▖",
            "▐███│     │     ├────┬▜█▙▄▄▖",
            "▐███│                │    ╰──╮",
            "    ├── ──┼── ──┤            ╰──────",
            "▐███│                │    ╭──╯",
            "▐███│     │     ├────┴▟█▛▀▀▘",
            "▐███└─────┴─────┘▟██▛▀▘",
            "   ▗▟████▛▀▀▀▀▀▀▀▘",
            "  ▝▀▀▀▀▀▘",
        ],
        rooms: &[
            system("engines", Area::new(5, 3, 5, 2), System::Engines),
            system("shields", Area::new(11, 3, 5, 2), System::Shields),
            system("medbay", Area::new(5, 6, 5, 2), System::Medbay),
            system("scanner", Area::new(11, 6, 5, 2), System::Scanner),
            system("guns", Area::new(17, 4, 4, 3), System::Guns),
            room("helm", Area::new(22, 4, 4, 3), RoomUse::Helm),
        ],
        doors: &[
            door(Tile { x: 10, y: 4 }, 0, 1),
            door(Tile { x: 16, y: 4 }, 1, 4),
            door(Tile { x: 7, y: 5 }, 0, 2),
            door(Tile { x: 13, y: 5 }, 1, 3),
            door(Tile { x: 21, y: 5 }, 4, 5),
            door(Tile { x: 10, y: 6 }, 2, 3),
            door(Tile { x: 16, y: 6 }, 3, 4),
        ],
    },
    hull: HullPoints(26),
    crew_limit: 3,
    gun_slots: 4,
    part_slots: 1,
    tank: Fuel(9),
    hold: Hold {
        salvage: Salvage(60),
        items: 2,
    },
    spikes: Spikes(12),
    from: HullFrom::Sold {
        price: Salvage(170),
        tier: Tier::Mid,
    },
};

/// Guns and shields in one hull, helm and engines in the other, one bridge
/// between. What goes wrong in one never reaches the other, and neither does
/// help, unless somebody was already there.
static OUTRIGGER: HullSpec = HullSpec {
    name: "outrigger",
    blurb: "two hulls that agree on most things",
    blueprint: Blueprint {
        art: &[
            "      ┌─────┬─────┬─────┐",
            " ▐▓███│     │     │     ├────▄▄▖",
            " ▐▓███│                 │▒▒▒▒▒▒▒▀▀▄▖",
            "      └─────┼── ──┼─────┴────▀▀▀▀▀▀▘",
            "            │     │",
            "            │     │",
            "            │     │",
            "      ┌─────┼── ──┼─────┬─────╮",
            " ▐▓███│     │     │     │     ╰╮",
            " ▐▓███│                        ╞═══",
            "      └─────┴─────┴─────┴──────╯",
        ],
        rooms: &[
            system("shields", Area::new(7, 1, 5, 2), System::Shields),
            room("bunks", Area::new(13, 1, 5, 2), RoomUse::Plain),
            system("guns", Area::new(19, 1, 5, 2), System::Guns),
            room("bridge", Area::new(13, 4, 5, 3), RoomUse::Plain),
            system("engines", Area::new(7, 8, 5, 2), System::Engines),
            system("medbay", Area::new(13, 8, 5, 2), System::Medbay),
            system("scanner", Area::new(19, 8, 5, 2), System::Scanner),
            room("helm", Area::new(25, 8, 5, 2), RoomUse::Helm),
        ],
        doors: &[
            door(Tile { x: 12, y: 2 }, 0, 1),
            door(Tile { x: 18, y: 2 }, 1, 2),
            door(Tile { x: 15, y: 3 }, 1, 3),
            door(Tile { x: 15, y: 7 }, 3, 5),
            door(Tile { x: 12, y: 9 }, 4, 5),
            door(Tile { x: 18, y: 9 }, 5, 6),
            door(Tile { x: 24, y: 9 }, 6, 7),
        ],
    },
    hull: HullPoints(26),
    crew_limit: 5,
    gun_slots: 3,
    part_slots: 3,
    tank: Fuel(12),
    hold: Hold {
        salvage: Salvage(100),
        items: 4,
    },
    spikes: Spikes(12),
    from: HullFrom::Sold {
        price: Salvage(230),
        tier: Tier::Far,
    },
};

/// A ring round a long medbay that opens on everything. Six berths, two
/// guns: nobody is ever far from healing, and most of them are not shooting.
/// While it is powered static uses it as a street, and the captain has to
/// choose which of the two it is.
static BELL: HullSpec = HullSpec {
    name: "bell",
    blurb: "round, warm, and built for a crowd",
    blueprint: Blueprint {
        art: &[
            "            ▄▄██████▄▄",
            "         ╭──────┬──────╮",
            "     ╭───┤      │      ├───╮",
            "    ▟│   │             │   ╰─╮",
            "  ▐██│   ├── ───┴─── ──┤     ╰╮",
            "  ▐██│                        ╞══",
            "  ▐██│   ├── ───┬─── ──┤     ╭╯",
            "    ▜│   │             │   ╭─╯",
            "     ╰───┤      │      ├───╯",
            "         ╰──────┴──────╯",
            "            ▀▀██████▀▀",
        ],
        rooms: &[
            system("engines", Area::new(6, 3, 3, 5), System::Engines),
            system("shields", Area::new(10, 2, 6, 2), System::Shields),
            system("guns", Area::new(17, 2, 6, 2), System::Guns),
            system("medbay", Area::new(10, 5, 13, 1), System::Medbay),
            room("bunks", Area::new(10, 7, 6, 2), RoomUse::Plain),
            system("scanner", Area::new(17, 7, 6, 2), System::Scanner),
            room("helm", Area::new(24, 3, 3, 5), RoomUse::Helm),
        ],
        doors: &[
            door(Tile { x: 16, y: 3 }, 1, 2),
            door(Tile { x: 12, y: 4 }, 1, 3),
            door(Tile { x: 20, y: 4 }, 2, 3),
            door(Tile { x: 9, y: 5 }, 0, 3),
            door(Tile { x: 23, y: 5 }, 3, 6),
            door(Tile { x: 12, y: 6 }, 3, 4),
            door(Tile { x: 20, y: 6 }, 3, 5),
            door(Tile { x: 16, y: 7 }, 4, 5),
        ],
    },
    hull: HullPoints(44),
    crew_limit: 6,
    gun_slots: 2,
    part_slots: 3,
    tank: Fuel(11),
    hold: Hold {
        salvage: Salvage(90),
        items: 3,
    },
    spikes: Spikes(12),
    from: HullFrom::Found,
};

/// Two pairs of rooms with the helm between them. The helm takes no power,
/// so static never crosses it, and everybody who crosses has to. More parts
/// than any ship and hardly a hull to hold them.
static AFTERGLOW: HullSpec = HullSpec {
    name: "afterglow",
    blurb: "not all here, and faster for it",
    blueprint: Blueprint {
        art: &[
            "       ░▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░",
            "  ░▒▓┌─────┐░▒▒▒░┌─────┐▒░",
            " ░▒▓█│     ├─────┤     ├────╮▒░",
            "░▒▓▓█│                      ╰╮▓▒░",
            " ░▒▓█├─────┤     ├─────┤     ╞▒▒░─",
            "░▒▓▓█│                      ╭╯▓▒░",
            " ░▒▓█│     ├─────┤     ├────╯▒░",
            "  ░▒▓└─────┘░▒▒▒░└─────┘▒░",
            "       ░▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒░",
        ],
        rooms: &[
            system("engines", Area::new(6, 2, 5, 2), System::Engines),
            system("shields", Area::new(6, 5, 5, 2), System::Shields),
            room("helm", Area::new(12, 3, 5, 3), RoomUse::Helm),
            system("scanner", Area::new(18, 2, 5, 2), System::Scanner),
            system("medbay", Area::new(18, 5, 5, 2), System::Medbay),
            system("guns", Area::new(24, 3, 4, 3), System::Guns),
        ],
        doors: &[
            door(Tile { x: 11, y: 3 }, 0, 2),
            door(Tile { x: 17, y: 3 }, 2, 3),
            door(Tile { x: 23, y: 3 }, 3, 5),
            door(Tile { x: 11, y: 5 }, 1, 2),
            door(Tile { x: 17, y: 5 }, 2, 4),
            door(Tile { x: 23, y: 5 }, 4, 5),
        ],
    },
    hull: HullPoints(22),
    crew_limit: 3,
    gun_slots: 3,
    part_slots: 4,
    tank: Fuel(14),
    hold: Hold {
        salvage: Salvage(70),
        items: 3,
    },
    spikes: Spikes(10),
    from: HullFrom::Found,
};
