//! Events up to the wall.

use super::foes::FoeId;
use super::model::{Effect, EventFoe, EventSpec, Requirement, Tier};
use super::parts::PartId;
use super::short::{ends, needing, open, safe};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Mastery, Skill};
use crate::app::atlas::unit::{Health, HullPoints, Level, Spikes};
use crate::app::atlas::world::Distance;

pub(super) static NAMES_ON_THE_WALL: EventSpec = EventSpec {
    title: "They all signed it",
    text: &[
        "The wall is close here. You can hear it: like rain on a tent.",
        "Names are scratched all along the near side, thousands. No dates.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Follow the names to where they stop",
            &[
                ends(
                    2,
                    "The last one is half a name. Below it, all their gear, stacked very neatly.",
                    &[Effect::Salvage(Salvage(24)), Effect::AnyItem],
                ),
                ends(
                    1,
                    "The last one is half a name. It is being written.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        needing(
            "Run a hand along it, end to end",
            Requirement::Crew {
                skill: Skill::Helm,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "There is a seam. You learn the feel of it, and what the ships that found it were doing at the time.",
                &[
                    Effect::Reveal(Distance(5)),
                    Effect::Learn {
                        skill: Skill::Helm,
                        practice: 12,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Sign it",
        &[ends(
            1,
            "You sign it. The rain stops while you do, and starts again after.",
            &[Effect::Salvage(Salvage(6))],
        )],
    ),
};

pub(super) static HOLIDAY_FILM: EventSpec = EventSpec {
    title: "Somebody's holiday",
    text: &[
        "A tin of film, drifting. On the label: SUMMER.",
        "You have a lamp, and a white wall.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Watch it",
            &[
                ends(
                    2,
                    "A beach. A dog. At the very end the camera turns round and you see how they moored so deep.",
                    &[
                        Effect::Reveal(Distance(4)),
                        Effect::Learn {
                            skill: Skill::Engines,
                            practice: 12,
                        },
                    ],
                ),
                ends(
                    1,
                    "A beach. A dog. The dog stops, looks at the camera, and keeps looking.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Reel))],
                ),
            ],
        ),
        open(
            "Sell it unwatched",
            &[ends(
                1,
                "There is a man who buys these. He never asks what is on them. He asks if you looked.",
                &[Effect::Salvage(Salvage(26))],
            )],
        ),
    ],
    safe: safe(
        "Leave it to drift",
        &[ends(
            1,
            "You could swear you heard a dog.",
            &[Effect::Salvage(Salvage(5))],
        )],
    ),
};

pub(super) static UNDERSTUDY: EventSpec = EventSpec {
    title: "One too many",
    text: &[
        "You count the crew at supper and get one more than you hired.",
        "Everybody remembers hiring them. Everybody remembers it differently.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Let them stay",
            &[
                ends(
                    2,
                    "They are very good. They never sleep, but plenty of people do not.",
                    &[Effect::Recruit(Skill::Fighting)],
                ),
                ends(
                    1,
                    "Two of your people wake up in one bunk room with the same face. It gets loud.",
                    &[Effect::HurtCrew(Health(40))],
                ),
            ],
        ),
        needing(
            "Ask each of them the same question",
            Requirement::Crew {
                skill: Skill::Fighting,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "Four answers and an echo. The echo leaves by the hatch, politely, and forgets its luggage.",
                &[
                    Effect::Salvage(Salvage(25)),
                    Effect::Learn {
                        skill: Skill::Fighting,
                        practice: 10,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Set a place, and lock the galley",
        &[ends(
            1,
            "In the morning the plate is washed and there is one less of you again.",
            &[Effect::Salvage(Salvage(8))],
        )],
    ),
};

pub(super) static GUN_DECK: EventSpec = EventSpec {
    title: "All hands to quarters",
    text: &[
        "A gunboat, holed, dark, guns run out and still pointing at something.",
        "The magazine door is open. So is the powder.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Empty the magazine",
            &[
                ends(
                    2,
                    "You carry it out in your arms like bread, and nobody breathes until the last one.",
                    &[Effect::Spikes(Spikes(8)), Effect::Salvage(Salvage(10))],
                ),
                ends(
                    1,
                    "A bell rings. All the guns come round.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Gunboat))],
                ),
            ],
        ),
        needing(
            "Look at what they were pointing at",
            Requirement::System {
                system: System::Scanner,
                at_least: Level(3),
            },
            &[ends(
                1,
                "You sight along the barrels. All of them, at one place. You draw a wide circle round it.",
                &[Effect::Reveal(Distance(5)), Effect::Spikes(Spikes(4))],
            )],
        ),
    ],
    safe: safe(
        "Close the door and back off",
        &[ends(
            1,
            "You shut the powder in. It is the least you can do for the next one.",
            &[Effect::Spikes(Spikes(2))],
        )],
    ),
};

pub(super) static HULL_SINGS: EventSpec = EventSpec {
    title: "The hull is singing",
    text: &[
        "One note, very low, in every wall at once.",
        "The cups have moved to the edge of the table. All to the same edge.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Turn the way the cups point",
            &[
                ends(
                    1,
                    "The note climbs until it is nearly a word. Then it stops, and in front of you is what was singing.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
                ends(
                    1,
                    "The note climbs until it is nearly a word. You are above a wreck so old it is made of wood.",
                    &[Effect::Salvage(Salvage(32))],
                ),
            ],
        ),
        needing(
            "Answer it",
            Requirement::Part(PartId::TuningFork),
            &[ends(
                1,
                "You strike the fork and the two notes lie down together. Every door on the wreck below comes open.",
                &[Effect::Salvage(Salvage(30)), Effect::AnyItem],
            )],
        ),
    ],
    safe: safe(
        "Wedge the cups and sit it out",
        &[ends(
            1,
            "It passes. Every loose bolt on the ship has turned itself tight.",
            &[Effect::Repair(HullPoints(6))],
        )],
    ),
};

pub(super) static GLASS_ORCHARD: EventSpec = EventSpec {
    title: "The orchard",
    text: &[
        "Rows of antennas, planted by hand, higher than the ship.",
        "Something has grown on them. Glass, pear shaped, each with a light in it.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Pick some",
            &[
                ends(
                    2,
                    "They come away with a small click, like a call ending. They sell by the light.",
                    &[Effect::Salvage(Salvage(28))],
                ),
                ends(
                    1,
                    "You pick one and every light in the orchard goes out. Then on. Then they are eyes.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Chorus))],
                ),
            ],
        ),
        needing(
            "Prune it properly",
            Requirement::Crew {
                skill: Skill::Repair,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "You take the dead wood and leave the fruit. In the morning there is a basket by the hatch.",
                &[
                    Effect::Salvage(Salvage(22)),
                    Effect::Fuel(Fuel(3)),
                    Effect::Learn {
                        skill: Skill::Repair,
                        practice: 10,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Pick up a windfall",
        &[ends(
            1,
            "It lights the galley for a week and hums when somebody lies.",
            &[Effect::Salvage(Salvage(9))],
        )],
    ),
};

pub(super) static SLEEPERS_ROW: EventSpec = EventSpec {
    title: "Do not wake",
    text: &[
        "A long hull full of glass beds. Most are dark. A few are not.",
        "On every lid, in the same hand: DO NOT WAKE.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Wake one",
            &[
                ends(
                    2,
                    "The sleeper asks the year, says a short word, and asks who is on your guns, having seen better.",
                    &[Effect::Recruit(Skill::Guns)],
                ),
                ends(
                    1,
                    "The sleeper sits up. It goes on sitting up. There is a great deal of it.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Leech))],
                ),
            ],
        ),
        open(
            "Read the chart at the end of the row",
            &[ends(
                1,
                "They put themselves to sleep to wait for something. It says what, and it says where.",
                &[Effect::Reveal(Distance(5))],
            )],
        ),
    ],
    safe: safe(
        "Dim the lights and go",
        &[ends(
            1,
            "Somebody has left an envelope: for whoever let us sleep.",
            &[Effect::Salvage(Salvage(12))],
        )],
    ),
};

pub(super) static TOMORROWS_PAPER: EventSpec = EventSpec {
    title: "Tomorrow's paper",
    text: &[
        "Newspapers, a drift of them, pressed against the hull like snow.",
        "They are dated tomorrow. You are on page four.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Read page four",
            &[
                ends(
                    2,
                    "It says what you did right. You do it, in that order.",
                    &[
                        Effect::Learn {
                            skill: Skill::Guns,
                            practice: 15,
                        },
                        Effect::Reveal(Distance(3)),
                    ],
                ),
                ends(
                    1,
                    "It says how badly the hull was hit. You look up.",
                    &[Effect::Damage(HullPoints(8)), Effect::Reveal(Distance(3))],
                ),
            ],
        ),
        open(
            "Read only the shipping news",
            &[ends(
                1,
                "Three wrecks, positions and cargo. One of them has not sunk yet, so you wait for it.",
                &[Effect::Salvage(Salvage(27))],
            )],
        ),
    ],
    safe: safe(
        "Use them to stop the draught",
        &[ends(
            1,
            "It is a good warm paper. Nobody reads it, out loud.",
            &[Effect::Repair(HullPoints(4))],
        )],
    ),
};

pub(super) static STOPPED_CLOCKS: EventSpec = EventSpec {
    title: "Ten past four",
    text: &[
        "Every clock on the ship has stopped at ten past four.",
        "So has a small red ship just ahead, halfway through blowing up.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Walk through the blast and look around",
            &[
                ends(
                    2,
                    "The sparks hang there like fruit. You take the cargo, and step over the crew, who are all looking at the same dial.",
                    &[Effect::Salvage(Salvage(34))],
                ),
                ends(
                    1,
                    "You are in the hold when your watch starts to tick.",
                    &[
                        Effect::Damage(HullPoints(7)),
                        Effect::HurtCrew(Health(25)),
                        Effect::Salvage(Salvage(34)),
                    ],
                ),
            ],
        ),
        needing(
            "Turn the dial they are looking at",
            Requirement::Crew {
                skill: Skill::Engines,
                at_least: Mastery::Veteran,
            },
            &[ends(
                1,
                "A quarter turn. Four eleven. The ship is whole, the crew are whole, and they owe you everything they have.",
                &[
                    Effect::Recruit(Skill::Engines),
                    Effect::Salvage(Salvage(20)),
                    Effect::Fuel(Fuel(4)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Leave before it gets later",
        &[ends(
            1,
            "Two sectors on, behind you, a very small light. Your clocks start.",
            &[],
        )],
    ),
};

pub(super) static TOW_LINE: EventSpec = EventSpec {
    title: "A pull on the line",
    text: &[
        "The tow line goes tight. You are not towing anything.",
        "It pulls twice, and waits. It feels like a question.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Pull back twice",
            &[
                ends(
                    2,
                    "It takes in line all night. In the morning a sealed locker is tied on the end, with a very good bow.",
                    &[Effect::AnyItem, Effect::Salvage(Salvage(12))],
                ),
                ends(
                    1,
                    "It takes in line all night. In the morning you are a good deal closer to it.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        needing(
            "Haul it in, whatever it is",
            Requirement::Part(PartId::TowHook),
            &[ends(
                1,
                "Half a freighter, and the hook does not even complain.",
                &[Effect::Salvage(Salvage(36))],
            )],
        ),
    ],
    safe: safe(
        "Cut the line",
        &[ends(
            1,
            "The end floats there. After a while somebody has tied it in a bow.",
            &[Effect::Fuel(Fuel(1))],
        )],
    ),
};

pub(super) static LOCKED_HORNS: EventSpec = EventSpec {
    title: "Two hulls, one hole",
    text: &[
        "A freighter and a gunboat, each with its nose in the other.",
        "Neither crew ever let go. Both holds are shut.",
    ],
    tier: Tier::Far,
    bold: &[
        open(
            "Cut the freighter loose",
            &[
                ends(
                    2,
                    "It comes away sighing. Flour, cable, and a crate the bill of lading calls a gift.",
                    &[Effect::Salvage(Salvage(14)), Effect::AnyItem],
                ),
                ends(
                    1,
                    "The gunboat had only been waiting for the freighter to move.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Gunboat))],
                ),
            ],
        ),
        needing(
            "Read both logs, side by side",
            Requirement::Part(PartId::ReadingLamp),
            &[ends(
                1,
                "Each says the other rang first. Both give the same position for what rang.",
                &[Effect::Reveal(Distance(4)), Effect::Salvage(Salvage(10))],
            )],
        ),
    ],
    safe: safe(
        "Take what is caught between them",
        &[ends(
            1,
            "Mostly glass, a little brass, one glove.",
            &[Effect::Salvage(Salvage(8))],
        )],
    ),
};
