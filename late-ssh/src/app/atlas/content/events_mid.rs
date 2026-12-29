//! Events half way to the wall.

use super::foes::FoeId;
use super::model::{Effect, EventFoe, EventSpec, Requirement, Tier};
use super::parts::PartId;
use super::short::{ends, needing, open, safe};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Mastery, Skill};
use crate::app::atlas::unit::{Health, HullPoints, Level, Spikes};
use crate::app::atlas::world::Distance;

pub(super) static UNFINISHED_GAME: EventSpec = EventSpec {
    title: "Your move",
    text: &[
        "A wreck with a table in it, and a board on the table.",
        "White is losing. White's chair is pulled out, and it is the only one.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Sit down and play it",
            &[
                ends(
                    2,
                    "You lose in nine, and you see every step of it. You will not be flanked like that again.",
                    &[Effect::Learn {
                        skill: Skill::Shields,
                        practice: 16,
                    }],
                ),
                ends(
                    1,
                    "You win. Across the table something that had been sitting very still gets up.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        open(
            "Turn the board round",
            &[ends(
                1,
                "Now black is losing. There is a drawer on this side. Nobody thinks to look on the winning side.",
                &[Effect::Salvage(Salvage(16))],
            )],
        ),
    ],
    safe: safe(
        "Move one pawn and leave",
        &[ends(
            1,
            "You hear a piece slide on the board as the door closes.",
            &[Effect::Salvage(Salvage(5))],
        )],
    ),
};

pub(super) static WEATHER_REPORT: EventSpec = EventSpec {
    title: "And now the weather",
    text: &[
        "A clear voice on a dead band, reading the weather for the dark.",
        "It is quite accurate. It has started to mention you.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Ask her about tomorrow",
            &[
                ends(
                    2,
                    "\"Cold, with teeth to the north.\" She gives you the bearings.",
                    &[Effect::Reveal(Distance(4))],
                ),
                ends(
                    1,
                    "\"Static,\" she says, \"from about now.\"",
                    &[Effect::Damage(HullPoints(5)), Effect::Reveal(Distance(2))],
                ),
            ],
        ),
        open(
            "Ask her what she needs",
            &[ends(
                1,
                "\"A new bulb.\" You change it. It takes all day and it is the brightest thing for ten sectors.",
                &[
                    Effect::LoseSalvage(Salvage(4)),
                    Effect::Reveal(Distance(4)),
                    Effect::Repair(HullPoints(4)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Listen to the end and note it down",
        &[ends(
            1,
            "She signs off with your name, and wishes you a good evening.",
            &[Effect::Reveal(Distance(2))],
        )],
    ),
};

pub(super) static HONEST_TOLL: EventSpec = EventSpec {
    title: "Pay what is fair",
    text: &[
        "A gate across the dark. Nobody in the booth.",
        "A sign: pay what you think is fair. Under it, a jar.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Pay twelve",
            &[ends(
                1,
                "The gate lifts. Behind it somebody has put out fuel, spikes and a clean towel.",
                &[
                    Effect::LoseSalvage(Salvage(12)),
                    Effect::Fuel(Fuel(3)),
                    Effect::Spikes(Spikes(4)),
                    Effect::Repair(HullPoints(3)),
                ],
            )],
        ),
        open(
            "Take the jar",
            &[
                ends(
                    1,
                    "It is heavier than it looks. The gate lifts for you as well.",
                    &[Effect::Salvage(Salvage(18))],
                ),
                ends(
                    1,
                    "The gate comes down. So does what holds it up.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
    ],
    safe: safe(
        "Go round the gate",
        &[ends(
            1,
            "You go round. It is only a gate. You look back at it more than you need to.",
            &[Effect::Salvage(Salvage(3))],
        )],
    ),
};

pub(super) static LAMP_CIRCLE: EventSpec = EventSpec {
    title: "Something is circling the lamp",
    text: &[
        "Every time your lamp comes round, a wing goes through the light.",
        "It is large. It does not seem to be able to stop.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Leave the lamp on and get ready",
            &[ends(
                1,
                "It comes in to the light.",
                &[Effect::Fight(EventFoe::Kind(FoeId::Moth))],
            )],
        ),
        open(
            "Throw the lamp overboard",
            &[
                ends(
                    2,
                    "It goes after the lamp, all the way down. Its nest is full of other people's lamps.",
                    &[Effect::Salvage(Salvage(18))],
                ),
                ends(
                    1,
                    "It goes after the lamp. You fly the next hour by hand and by swearing.",
                    &[
                        Effect::Learn {
                            skill: Skill::Helm,
                            practice: 14,
                        },
                        Effect::Damage(HullPoints(3)),
                    ],
                ),
            ],
        ),
        needing(
            "Teach it to circle something else",
            Requirement::Part(PartId::TuningFork),
            &[ends(
                1,
                "You ring the fork and hang it on a wreck. The two of them will be happy there.",
                &[
                    Effect::Salvage(Salvage(14)),
                    Effect::Learn {
                        skill: Skill::Shields,
                        practice: 8,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Put the lights out and wait",
        &[ends(
            1,
            "It bumps along the hull for a while, softly, like somebody looking for a switch.",
            &[],
        )],
    ),
};

pub(super) static HOSPITAL_SHIP: EventSpec = EventSpec {
    title: "Visiting hours",
    text: &[
        "A hospital ship, all lights on, every bed made.",
        "One doctor. She has your crew's names on her list already.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Let her look at the crew",
            &[
                ends(
                    2,
                    "She taps, listens, and shows your best how to hold a broken thing so it wants to mend.",
                    &[Effect::Learn {
                        skill: Skill::Repair,
                        practice: 18,
                    }],
                ),
                ends(
                    1,
                    "She keeps something of everybody's. A little. She says you will not miss it.",
                    &[Effect::HurtCrew(Health(25)), Effect::Salvage(Salvage(20))],
                ),
            ],
        ),
        open(
            "Ask her to come with you",
            &[ends(
                1,
                "\"They are all discharged anyway.\" The lights go off room by room, and somebody with a bag is at your hatch.",
                &[
                    Effect::Recruit(Skill::Repair),
                    Effect::LoseSalvage(Salvage(8)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Leave flowers and go",
        &[ends(
            1,
            "She walks you to the door, and somebody has waxed the hull while you were in.",
            &[Effect::Repair(HullPoints(5))],
        )],
    ),
};

pub(super) static WARM_CORE: EventSpec = EventSpec {
    title: "A core, still warm",
    text: &[
        "Somebody's reactor, on its own, humming. No ship.",
        "It has been keeping a small patch of dark warm for years.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Hook it up to the ship",
            &[
                ends(
                    2,
                    "Everything aboard comes up bright. What was bent straightens.",
                    &[Effect::Repair(HullPoints(8)), Effect::Fuel(Fuel(2))],
                ),
                ends(
                    1,
                    "Everything aboard comes up bright. Then very bright.",
                    &[
                        Effect::Damage(HullPoints(6)),
                        Effect::HurtCrew(Health(20)),
                        Effect::Fuel(Fuel(4)),
                    ],
                ),
            ],
        ),
        needing(
            "Tune it down before you touch it",
            Requirement::Crew {
                skill: Skill::Engines,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "It purrs. You could keep a town going on this, or one ship for a good while.",
                &[
                    Effect::Fuel(Fuel(5)),
                    Effect::Repair(HullPoints(5)),
                    Effect::Learn {
                        skill: Skill::Engines,
                        practice: 8,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Warm your hands and take the casing",
        &[ends(
            1,
            "Everybody stands around it for a minute with their gloves off.",
            &[Effect::Salvage(Salvage(7))],
        )],
    ),
};

pub(super) static LISTENING_POST: EventSpec = EventSpec {
    title: "The listening post",
    text: &[
        "A dish the size of a street, pointed at the deep. One chair.",
        "The tape is still running. There is a queue of tape on the floor.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Play the tape from the start",
            &[
                ends(
                    2,
                    "Years of nothing, then a hum, then a man saying: oh. You write down where the dish was pointing.",
                    &[Effect::Reveal(Distance(4))],
                ),
                ends(
                    1,
                    "You should have started from the end.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        needing(
            "Turn the dish yourself",
            Requirement::System {
                system: System::Scanner,
                at_least: Level(3),
            },
            &[ends(
                1,
                "You turn it one hand's width and the whole sky changes its mind.",
                &[Effect::Reveal(Distance(5)), Effect::Salvage(Salvage(6))],
            )],
        ),
    ],
    safe: safe(
        "Take a spare tape and tiptoe out",
        &[ends(
            1,
            "The tape is blank. The dealer says that is the expensive kind.",
            &[Effect::Salvage(Salvage(9))],
        )],
    ),
};

pub(super) static LIGHTHOUSE_KEEPER: EventSpec = EventSpec {
    title: "The keeper is asleep",
    text: &[
        "A lighthouse, turning. The keeper is asleep on the switch.",
        "One slip and it stops. From the look of the walls, things wait for that.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Take the watch",
            &[
                ends(
                    2,
                    "You turn it till morning. The keeper wakes, checks the log, and pays you a night's wage to the penny.",
                    &[Effect::Salvage(Salvage(17))],
                ),
                ends(
                    1,
                    "You blink. It is a long blink.",
                    &[Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        open(
            "Wake the keeper",
            &[ends(
                1,
                "The keeper has not been off this rock in thirty years, and is packed in four minutes.",
                &[Effect::Recruit(Skill::Helm)],
            )],
        ),
    ],
    safe: safe(
        "Put a brick on the switch",
        &[ends(
            1,
            "The keeper stirs, sees the brick, and goes back to sleep smiling. There is a tip jar.",
            &[Effect::Salvage(Salvage(6))],
        )],
    ),
};

pub(super) static BROKEN_CONVOY: EventSpec = EventSpec {
    title: "Room for some of us",
    text: &[
        "Three hulls lashed together. Two are dead and the third is full.",
        "They do not ask for a tow. They ask how many of them you can carry.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Take the ones who can work",
            &[ends(
                1,
                "They argue it out among themselves, quietly. The one they send over can shoot.",
                &[Effect::Recruit(Skill::Guns), Effect::LoseFuel(Fuel(1))],
            )],
        ),
        open(
            "Give them fuel to make it home",
            &[ends(
                1,
                "They give you what they were saving for the end. You hope they are right not to need it.",
                &[
                    Effect::LoseFuel(Fuel(3)),
                    Effect::AnyItem,
                    Effect::Salvage(Salvage(6)),
                ],
            )],
        ),
        needing(
            "Fix their engine where it hangs",
            Requirement::Crew {
                skill: Skill::Engines,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "It coughs, it catches, and forty people cheer at a pump. They leave you everything they can lift.",
                &[
                    Effect::Salvage(Salvage(22)),
                    Effect::Learn {
                        skill: Skill::Engines,
                        practice: 10,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Mark them on the map and call it in",
        &[ends(
            1,
            "Somebody will come. You leave your spare lamp burning so they know it too.",
            &[Effect::Salvage(Salvage(3))],
        )],
    ),
};

pub(super) static WAVING_SUIT: EventSpec = EventSpec {
    title: "Somebody is waving",
    text: &[
        "A suit on the hull of a wreck, waving. Slow, wide, both arms.",
        "There is nobody in the suit.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Wave back",
            &[
                ends(
                    2,
                    "It stops, points under its own feet, and lies down. There is a hatch there.",
                    &[Effect::Salvage(Salvage(19))],
                ),
                ends(
                    1,
                    "It stops. All the other suits start.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Ferry))],
                ),
            ],
        ),
        open(
            "Cut it loose",
            &[ends(
                1,
                "It drifts off, still waving, and you would swear it looks relieved. In the glove is a key. In the wreck is the lock.",
                &[Effect::Salvage(Salvage(12)), Effect::Spikes(Spikes(3))],
            )],
        ),
    ],
    safe: safe(
        "Take the long way round",
        &[ends(
            1,
            "It waves until you are out of sight. You feel bad about it for a day.",
            &[],
        )],
    ),
};

pub(super) static LAST_BOARDING_CALL: EventSpec = EventSpec {
    title: "Last boarding call",
    text: &[
        "A ferry at a dock that is not there. All doors open, lights warm.",
        "A voice is reading out a passenger list. It is getting near the end.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Go aboard and stop the voice",
            &[ends(
                1,
                "The doors close. \"Thank you for waiting,\" it says.",
                &[Effect::Fight(EventFoe::Kind(FoeId::Ferry))],
            )],
        ),
        open(
            "Answer to a name that is not yours",
            &[
                ends(
                    2,
                    "\"Seat fourteen.\" There is a bag on seat fourteen. You take it and walk off again, backwards.",
                    &[Effect::Salvage(Salvage(20))],
                ),
                ends(
                    1,
                    "\"Seat fourteen.\" The seat has straps, and they are quick.",
                    &[Effect::HurtCrew(Health(35)), Effect::Salvage(Salvage(20))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Hold the dock lights until it leaves",
        &[ends(
            1,
            "It leaves on time. It is the only thing out here that ever has.",
            &[Effect::Fuel(Fuel(1))],
        )],
    ),
};

pub(super) static DICE_MAN: EventSpec = EventSpec {
    title: "Dice with a dead man",
    text: &[
        "A captain at the helm of a wreck, long dead, dice in one hand.",
        "His hold is full. In front of him, in chalk: ONE ROLL.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Roll for the hold",
            &[
                ends(
                    1,
                    "Sixes. The hold unlocks with a sound like a laugh.",
                    &[Effect::Salvage(Salvage(30))],
                ),
                ends(
                    1,
                    "Ones. Something on your ship goes out, and in his hold a light comes on.",
                    &[Effect::LoseSalvage(Salvage(12))],
                ),
            ],
        ),
        needing(
            "Look at the dice first",
            Requirement::Crew {
                skill: Skill::Fighting,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "Loaded. You swap them for yours, roll, and nobody can say it was not fair.",
                &[Effect::Salvage(Salvage(24))],
            )],
        ),
    ],
    safe: safe(
        "Close his eyes and move along",
        &[ends(
            1,
            "Under the lids, two coins. He had already paid. You leave them.",
            &[Effect::Salvage(Salvage(4))],
        )],
    ),
};

pub(super) static SAME_SHIP: EventSpec = EventSpec {
    title: "Your own ship",
    text: &[
        "A ship ahead, dark. Your lines, your paint, your dent in the nose.",
        "It has your name on it. The paint is older than yours.",
    ],
    tier: Tier::Mid,
    bold: &[
        open(
            "Hail it",
            &[
                ends(
                    2,
                    "You hear yourself pick up. You sound tired. You tell yourself where not to go.",
                    &[Effect::Reveal(Distance(3))],
                ),
                ends(
                    1,
                    "You hear yourself pick up. You are not pleased.",
                    &[Effect::Fight(EventFoe::Kind(FoeId::Ferry))],
                ),
            ],
        ),
        open(
            "Dock, and go to your own cabin",
            &[
                ends(
                    2,
                    "Everything is where you would have put it, so you know where the money is.",
                    &[Effect::Salvage(Salvage(14))],
                ),
                ends(
                    1,
                    "Somebody has been scratching days on the wall by your bunk. There are more than you would like.",
                    &[
                        Effect::Salvage(Salvage(5)),
                        Effect::Learn {
                            skill: Skill::Helm,
                            practice: 12,
                        },
                    ],
                ),
            ],
        ),
    ],
    safe: safe(
        "Turn your lights off until it has gone by",
        &[ends(1, "As it goes by, its lights go off too.", &[])],
    ),
};
