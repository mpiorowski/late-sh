//! Events past the wall.

use super::foes::FoeId;
use super::hulls::HullId;
use super::model::{Effect, EventFoe, EventSpec, Requirement, Tier};
use super::parts::PartId;
use super::short::{ends, needing, open, safe};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Mastery, Skill};
use crate::app::atlas::unit::{Health, HullPoints, Level, Spikes};
use crate::app::atlas::world::Distance;

pub(super) static BURNING_GLASS: EventSpec = EventSpec {
    title: "A ship left on the glass",
    text: &[
        "A ship on the glass, pale, in no hurry. Nothing is out there.",
        "You look away. It is still there when you shut your eyes.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Fly to where it would be",
            &[
                ends(
                    1,
                    "There is a hull under your hands, warm, about as solid as breath. It fits you. It was always going to fit you.",
                    &[Effect::LoseFuel(Fuel(2)), Effect::Design(HullId::Afterglow)],
                ),
                ends(
                    2,
                    "You close your eyes and it is ahead. You open them and it is behind, and it has turned round.",
                    &[
                        Effect::LoseFuel(Fuel(1)),
                        Effect::Fight(EventFoe::Kind(FoeId::Afterimage)),
                    ],
                ),
            ],
        ),
        needing(
            "Hold still and let it come",
            Requirement::Crew {
                skill: Skill::Helm,
                at_least: Mastery::Veteran,
            },
            &[ends(
                1,
                "It settles over your ship like a coat over a chair. When you open your eyes there are two of them, and both are yours.",
                &[Effect::Design(HullId::Afterglow)],
            )],
        ),
    ],
    safe: safe(
        "Blink until it is gone",
        &[ends(
            1,
            "It takes an hour. It leaves a mark on the glass, and the mark points somewhere.",
            &[Effect::Reveal(Distance(2))],
        )],
    ),
};

pub(super) static RINGING_PHONE: EventSpec = EventSpec {
    title: "It is for you",
    text: &[
        "A telephone on a rock. No wire. It is ringing.",
        "It has been ringing for longer than there have been telephones.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Answer it",
            &[
                ends(
                    3,
                    "\"Please hold.\" You hold. Behind the music somebody is reading out positions, and you write until your hand cramps. The last one comes with opening hours.",
                    &[Effect::Reveal(Distance(6)), Effect::Rumour],
                ),
                ends(
                    2,
                    "\"I am putting you through now.\" Whoever is holding the receiver cannot let go of it.",
                    &[
                        Effect::HurtCrew(Health(30)),
                        Effect::Fight(EventFoe::Kind(FoeId::Operators)),
                    ],
                ),
            ],
        ),
        needing(
            "Ring back",
            Requirement::Part(PartId::TuningFork),
            &[ends(
                1,
                "It rings somewhere below. Somebody picks up, says nothing, and sends you what you asked for before you ask. The call is charged to your tank.",
                &[
                    Effect::LoseFuel(Fuel(3)),
                    Effect::AnyItem,
                    Effect::Salvage(Salvage(15)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Let it ring",
        &[ends(
            1,
            "It stops. In the quiet you hear another one, further in.",
            &[Effect::Salvage(Salvage(10))],
        )],
    ),
};

pub(super) static SNOW_ON_THE_DECK: EventSpec = EventSpec {
    title: "It is snowing indoors",
    text: &[
        "Snow, on the bridge. It comes out of the screens and it is not cold.",
        "It is settling on people. They do not brush it off.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Follow the prints in it",
            &[
                ends(
                    1,
                    "They lead to a wall. You take the panel off, and somebody has been keeping house in there for years.",
                    &[Effect::Salvage(Salvage(38)), Effect::Repair(HullPoints(4))],
                ),
                ends(
                    1,
                    "They lead round the ship and up behind you, and one wall they went through is an outside wall.",
                    &[
                        Effect::Damage(HullPoints(6)),
                        Effect::Fight(EventFoe::Kind(FoeId::Snow)),
                    ],
                ),
            ],
        ),
        open(
            "Turn off every screen",
            &[ends(
                1,
                "One by one. The last does not want to go, and it does not let go of whoever is at the switch. When it does, the rest stretch as if they had slept a week.",
                &[
                    Effect::HurtCrew(Health(45)),
                    Effect::Learn {
                        skill: Skill::Shields,
                        practice: 15,
                    },
                    Effect::Repair(HullPoints(5)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Sweep it out of the hatch",
        &[ends(
            1,
            "It hangs behind the ship in the shape of the ship.",
            &[],
        )],
    ),
};

pub(super) static LAST_OUTPOST: EventSpec = EventSpec {
    title: "Somebody got here first",
    text: &[
        "An outpost. A real one: beacon, yard, flag. On no map.",
        "The builders' names are on the plate. All of them are yours, spelled wrong.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Dock",
            &[
                ends(
                    1,
                    "The yard works. Nobody runs it. You leave mended, fuelled, and a little ashamed of how fast you left.",
                    &[Effect::Repair(HullPoints(8)), Effect::Fuel(Fuel(4))],
                ),
                ends(
                    1,
                    "The yard works. It starts with the crew. You pull out with the clamps still on.",
                    &[Effect::HurtCrew(Health(60)), Effect::Damage(HullPoints(4))],
                ),
            ],
        ),
        open(
            "Spell one of them right",
            &[
                ends(
                    1,
                    "You scratch it in. Behind the plate a drawer opens. Whoever built this had wanted to be corrected.",
                    &[Effect::AnyItem, Effect::AnyItem],
                ),
                ends(
                    1,
                    "You scratch it in. Behind the plate a drawer opens, very fast. Whoever built this had not wanted to be corrected.",
                    &[Effect::Damage(HullPoints(9))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Salute the flag and go on",
        &[ends(
            1,
            "The beacon follows you for a long way, like a hand on a back.",
            &[Effect::Reveal(Distance(2))],
        )],
    ),
};

pub(super) static ROLL_CALL: EventSpec = EventSpec {
    title: "It has been keeping a list",
    text: &[
        "A voice, close, reading names. Every captain who came this way.",
        "It reads them the way you would read a menu.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Shout over it",
            &[
                ends(
                    1,
                    "It stops. It has never been interrupted before. You feel it turn, and then you feel it lean.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::Fight(EventFoe::Local),
                    ],
                ),
                ends(
                    1,
                    "It stops, loses its place, and has to start again from the top. By then you are through its pockets and gone.",
                    &[Effect::Salvage(Salvage(46))],
                ),
            ],
        ),
        open(
            "Teach it a wrong name",
            &[
                ends(
                    1,
                    "It repeats it, pleased. It will be looking for that person for a long time. It pays for the name.",
                    &[Effect::Salvage(Salvage(34))],
                ),
                ends(
                    1,
                    "It repeats it. \"No,\" it says, \"that is not you.\" It takes its time finding out who is.",
                    &[Effect::HurtCrew(Health(60))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Wait until it has read yours, and go",
        &[ends(
            1,
            "It says your name correctly. You did not expect to mind.",
            &[Effect::Reveal(Distance(2))],
        )],
    ),
};

pub(super) static DIVERS_ROPE: EventSpec = EventSpec {
    title: "A rope going down",
    text: &[
        "A rope, tied to nothing, going straight down into the dark.",
        "It is wet. There is weight on it.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Haul",
            &[
                ends(
                    2,
                    "A diver, dry as a bone. \"Took you long enough.\" The diver went down before you were born, and has not been bored once.",
                    &[
                        Effect::Recruit(Skill::Fighting),
                        Effect::Salvage(Salvage(15)),
                    ],
                ),
                ends(
                    1,
                    "It is a long rope. What is on the end has been climbing it too, and it is at the top before you are done.",
                    &[Effect::HurtCrew(Health(30)), Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        open(
            "Climb down it",
            &[
                ends(
                    1,
                    "At the bottom there is a floor, and on the floor a lamp, and in the lamp a view of everything for days around. It is a hard thing to be pulled away from.",
                    &[Effect::Reveal(Distance(7)), Effect::HurtCrew(Health(60))],
                ),
                ends(
                    1,
                    "At the bottom is another end, neatly cut. You bring up what the last climber dropped. What cut the rope comes up beside you as far as the hull.",
                    &[Effect::Salvage(Salvage(40)), Effect::Damage(HullPoints(5))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Tie a lamp to it and let it out",
        &[ends(
            1,
            "The light goes down for an hour. Then something very gently unties it and says thank you, on the rope.",
            &[Effect::Salvage(Salvage(12))],
        )],
    ),
};

pub(super) static BIG_TEETH: EventSpec = EventSpec {
    title: "Something died here",
    text: &[
        "Ribs, taller than towers, and a jaw you could dock in.",
        "Whatever it was, it had eaten well.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Go in through the jaw",
            &[
                ends(
                    1,
                    "A street's worth of ships, all in there, one inside the other. You take the best of each.",
                    &[Effect::Salvage(Salvage(40)), Effect::AnyItem],
                ),
                ends(
                    1,
                    "It was not dead. It was between meals. The jaw comes down on you first.",
                    &[
                        Effect::Damage(HullPoints(8)),
                        Effect::Fight(EventFoe::Kind(FoeId::Maw)),
                    ],
                ),
            ],
        ),
        open(
            "Take a tooth",
            &[ends(
                1,
                "It rings like a bell when it comes loose, and it goes through plate like butter, yours too. You break it up for spikes.",
                &[Effect::Damage(HullPoints(4)), Effect::Spikes(Spikes(10))],
            )],
        ),
    ],
    safe: safe(
        "Go round, quietly",
        &[ends(
            1,
            "One rib has carving on it. Somebody lived long enough in there to get good at it.",
            &[Effect::Salvage(Salvage(10))],
        )],
    ),
};

pub(super) static ONE_WARM_ROOM: EventSpec = EventSpec {
    title: "One warm room",
    text: &[
        "A door in the dark, standing open. Behind it: a room. A lamp. A rug.",
        "It is your room. The one you had when you were small.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Go in",
            &[
                ends(
                    1,
                    "You sleep for what feels like a year. When you wake the worst of the ship is mended and nobody will say by whom.",
                    &[Effect::Repair(HullPoints(10))],
                ),
                ends(
                    1,
                    "You are in the doorway when you notice the shadow of the bed is wrong. It has noticed who went in first.",
                    &[
                        Effect::HurtCrew(Health(40)),
                        Effect::Fight(EventFoe::Kind(FoeId::Tangle)),
                    ],
                ),
            ],
        ),
        open(
            "Reach in and take one thing",
            &[ends(
                1,
                "You take the thing from under the pillow. It was not there when you were small. It hums in your pocket, and the arm that went in for it has no feeling in it at all.",
                &[
                    Effect::HurtCrew(Health(60)),
                    Effect::AnyItem,
                    Effect::Salvage(Salvage(12)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Close the door, gently",
        &[ends(
            1,
            "You hear the lamp click off. Behind the door somebody small says good night.",
            &[Effect::Learn {
                skill: Skill::Helm,
                practice: 15,
            }],
        )],
    ),
};

pub(super) static FIRST_WORD: EventSpec = EventSpec {
    title: "The first word",
    text: &[
        "The dark is thin here. Behind it something is talking, very slowly.",
        "It has been saying one word since before you were here. It is halfway.",
    ],
    tier: Tier::Deep,
    bold: &[
        open(
            "Stay for the rest of it",
            &[
                ends(
                    3,
                    "You stay. When it ends you find you have drawn a map, with your eyes shut, with somebody else's hand. It steers better than yours did.",
                    &[
                        Effect::Reveal(Distance(8)),
                        Effect::Learn {
                            skill: Skill::Helm,
                            practice: 20,
                        },
                    ],
                ),
                ends(
                    2,
                    "You stay. Something notices that somebody is listening, and shuts the door on you.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::Fight(EventFoe::Local),
                    ],
                ),
            ],
        ),
        needing(
            "Say it back to it",
            Requirement::System {
                system: System::Scanner,
                at_least: Level(4),
            },
            &[ends(
                1,
                "You play the half you have. There is a pause. It is the kind of pause a person makes. Then the dark ahead clears its throat, and every plate on the ship moves.",
                &[
                    Effect::Damage(HullPoints(5)),
                    Effect::Reveal(Distance(6)),
                    Effect::AnyItem,
                    Effect::Salvage(Salvage(10)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Stop your ears and fly",
        &[ends(
            1,
            "You only heard a little of it. It sounded like: come.",
            &[Effect::Salvage(Salvage(10))],
        )],
    ),
};
