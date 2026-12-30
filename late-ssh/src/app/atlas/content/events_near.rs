//! Events around home.

use super::foes::FoeId;
use super::model::{Effect, EventFoe, EventSpec, Requirement, Tier};
use super::parts::PartId;
use super::short::{ends, needing, open, safe};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Mastery, Skill};
use crate::app::atlas::unit::{Health, HullPoints, Level, Spikes};
use crate::app::atlas::world::Distance;

pub(super) static TAPPING_HULL: EventSpec = EventSpec {
    title: "Something is tapping",
    text: &[
        "A dead hull, turning slowly. No lights.",
        "Something inside it is tapping, evenly, and it stops when you listen.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Dock and open it",
            &[
                ends(
                    1,
                    "Two cold hands and a very long story. They can fix engines.",
                    &[Effect::Recruit(Skill::Engines), Effect::Salvage(Salvage(5))],
                ),
                ends(
                    1,
                    "It was not somebody. It was something, and it had the airlock half off before you were through it.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::Fight(EventFoe::Local),
                    ],
                ),
            ],
        ),
        needing(
            "Listen first",
            Requirement::System {
                system: System::Scanner,
                at_least: Level(2),
            },
            &[ends(
                1,
                "Only a loose valve. The tank behind it is full.",
                &[Effect::Fuel(Fuel(2)), Effect::Salvage(Salvage(6))],
            )],
        ),
    ],
    safe: safe(
        "Mark it and take what is drifting outside",
        &[ends(
            1,
            "You leave a light on it. The tapping starts again behind you.",
            &[Effect::Salvage(Salvage(4))],
        )],
    ),
};

pub(super) static LIT_WINDOW: EventSpec = EventSpec {
    title: "One window, lit",
    text: &[
        "A bar, out where nobody has lit anything. The door is open.",
        "One stool is pulled out. The glass in front of it is still cold.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Go in and sit down",
            &[
                ends(
                    2,
                    "An old pilot talks until the bottle is empty. Your helm has never been so steady. You pay for both.",
                    &[
                        Effect::Learn {
                            skill: Skill::Helm,
                            practice: 18,
                        },
                        Effect::LoseSalvage(Salvage(3)),
                    ],
                ),
                ends(
                    1,
                    "The bartender turns round. There is no front to it. It has already poured one of yours a drink.",
                    &[Effect::HurtCrew(Health(20)), Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        open(
            "Ask who is looking for work",
            &[
                ends(
                    2,
                    "A hand goes up in the corner. It has its own wrench, and its owner does not ask where you are going.",
                    &[
                        Effect::Recruit(Skill::Repair),
                        Effect::LoseSalvage(Salvage(8)),
                    ],
                ),
                ends(
                    1,
                    "Nobody looks up. On the way out you notice nobody has a glass, either. One of them follows you to the door and is not gentle about closing it.",
                    &[Effect::HurtCrew(Health(30))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Leave a coin on the step",
        &[ends(
            1,
            "The window blinks twice. There is a can of fuel by the back door, with your coin on it.",
            &[Effect::Fuel(Fuel(1))],
        )],
    ),
};

pub(super) static WRONG_BUOY: EventSpec = EventSpec {
    title: "A buoy that lies",
    text: &[
        "A marker buoy, reading out a position in a tired voice.",
        "It is not the position it is at.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Go to the place it reads out",
            &[
                ends(
                    1,
                    "It is a hold full of somebody's savings, and a note: sorry, had to be sure you were listening.",
                    &[Effect::Salvage(Salvage(14)), Effect::LoseFuel(Fuel(1))],
                ),
                ends(
                    1,
                    "There is a rock there, and you find it with the port side. On the way back the buoy is reading out a new position. It is yours.",
                    &[
                        Effect::LoseFuel(Fuel(1)),
                        Effect::Damage(HullPoints(6)),
                        Effect::Reveal(Distance(2)),
                    ],
                ),
            ],
        ),
        needing(
            "Open it up and read its memory",
            Requirement::Crew {
                skill: Skill::Repair,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "Forty years of ships passing. You burn a jump of fuel keeping it awake, and copy the ones that never passed back.",
                &[
                    Effect::LoseFuel(Fuel(1)),
                    Effect::Reveal(Distance(3)),
                    Effect::Salvage(Salvage(4)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Write the position down and go on",
        &[ends(
            1,
            "You mark it for whoever has fuel to waste.",
            &[Effect::Reveal(Distance(1))],
        )],
    ),
};

pub(super) static OPEN_LIFEBOAT: EventSpec = EventSpec {
    title: "A lifeboat, door open",
    text: &[
        "A lifeboat for six. The lamp still works.",
        "Five belts hang loose. The sixth is fastened, around nobody.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Unfasten it",
            &[
                ends(
                    3,
                    "The belt was holding the locker shut. Rations, spikes, and a watch that runs backwards.",
                    &[Effect::Salvage(Salvage(10)), Effect::Spikes(Spikes(2))],
                ),
                ends(
                    2,
                    "Something gets up out of the seat. You never do see it, but it takes the door with it and one of yours is bleeding.",
                    &[Effect::HurtCrew(Health(40)), Effect::Damage(HullPoints(4))],
                ),
            ],
        ),
        needing(
            "Tow it home as it is",
            Requirement::Part(PartId::TowHook),
            &[ends(
                1,
                "You do not touch the belt. It tows heavy, for an empty boat. The yard pays well for it and asks no questions either.",
                &[Effect::LoseFuel(Fuel(1)), Effect::Salvage(Salvage(14))],
            )],
        ),
    ],
    safe: safe(
        "Take the lamp and leave the seat alone",
        &[ends(
            1,
            "You take the lamp. As you pull away the belt lets go, all by itself.",
            &[Effect::Salvage(Salvage(4))],
        )],
    ),
};

pub(super) static HONEST_SCALES: EventSpec = EventSpec {
    title: "Honest scales",
    text: &[
        "A trader's raft, more rope than raft. The trader weighs you with a look.",
        "\"Everything has a price. I only write down the ones I like.\"",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Trade ten salvage for fuel",
            &[ends(
                1,
                "The scales tip your way, a little. The trader pretends not to see.",
                &[Effect::LoseSalvage(Salvage(10)), Effect::Fuel(Fuel(4))],
            )],
        ),
        open(
            "Trade ten salvage for spikes",
            &[ends(
                1,
                "They are old and somebody has sharpened them by hand. All of them, the same way.",
                &[Effect::LoseSalvage(Salvage(10)), Effect::Spikes(Spikes(5))],
            )],
        ),
        open(
            "Ask what is under the blanket",
            &[ends(
                1,
                "\"That one is not for sale.\" You leave with it anyway, and lighter.",
                &[Effect::LoseSalvage(Salvage(18)), Effect::AnyItem],
            )],
        ),
    ],
    safe: safe(
        "Swap news and go on",
        &[ends(
            1,
            "You tell the trader what you lit. The trader tells you what to leave dark.",
            &[Effect::Reveal(Distance(1))],
        )],
    ),
};

pub(super) static RADIO_AHEAD: EventSpec = EventSpec {
    title: "A radio, a second ahead",
    text: &[
        "A radio in a dead cockpit is playing your own voice.",
        "It says what you say, one second before you say it.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Ask it what happens next",
            &[
                ends(
                    2,
                    "It answers in your voice, very calmly, sector by sector.",
                    &[Effect::Reveal(Distance(3))],
                ),
                ends(
                    1,
                    "It says: duck. You are a second late.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::HurtCrew(Health(20)),
                        Effect::Reveal(Distance(2)),
                    ],
                ),
            ],
        ),
        open(
            "Say nothing, and see what it says",
            &[
                ends(
                    2,
                    "It goes quiet. Then it reads out, slowly, where you were going to hide the money.",
                    &[Effect::Salvage(Salvage(10))],
                ),
                ends(
                    1,
                    "It goes quiet. So do your engines, one second later, and you drift into the dead cockpit nose first.",
                    &[Effect::Damage(HullPoints(6))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Switch it off",
        &[ends(
            1,
            "You reach for the switch. It has already clicked.",
            &[Effect::Salvage(Salvage(3))],
        )],
    ),
};

pub(super) static LOOSE_CRATES: EventSpec = EventSpec {
    title: "Crates, a long way from a ship",
    text: &[
        "Eleven crates in a line, all pointing the same way.",
        "The nearest one is warm.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Open the warm one",
            &[
                ends(
                    3,
                    "Bread. It was bread. Behind the bread, somebody's whole tool wall.",
                    &[Effect::Salvage(Salvage(13))],
                ),
                ends(
                    2,
                    "It is warm because it is breathing. It breathes out, all over whoever has the crowbar.",
                    &[
                        Effect::HurtCrew(Health(25)),
                        Effect::Fight(EventFoe::Kind(FoeId::Burr)),
                    ],
                ),
            ],
        ),
        open(
            "Follow the line to where it points",
            &[
                ends(
                    1,
                    "At the end of the line is what was throwing crates overboard to go faster. It did not go fast enough.",
                    &[
                        Effect::LoseFuel(Fuel(1)),
                        Effect::Salvage(Salvage(8)),
                        Effect::AnyItem,
                    ],
                ),
                ends(
                    1,
                    "At the end of the line is what they were throwing crates at. It has kept a few, and it is a better shot.",
                    &[
                        Effect::LoseFuel(Fuel(1)),
                        Effect::Damage(HullPoints(3)),
                        Effect::Fight(EventFoe::Local),
                    ],
                ),
            ],
        ),
    ],
    safe: safe(
        "Take the two on the end",
        &[ends(
            1,
            "Screws and lamp oil. Honest cargo, and nobody asks for it back.",
            &[Effect::Salvage(Salvage(6))],
        )],
    ),
};

pub(super) static STOWAWAY: EventSpec = EventSpec {
    title: "There is somebody in the hold",
    text: &[
        "They have been there since the last base.",
        "They have eaten the good biscuits and mended the pump, in that order.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Put them to work",
            &[
                ends(
                    2,
                    "They shake your hand with the hand that has the wrench in it.",
                    &[Effect::Recruit(Skill::Repair)],
                ),
                ends(
                    1,
                    "They shake your hand with the hand that has the wrench in it. In the morning they are gone, and so is the wrench, and a good deal else.",
                    &[Effect::LoseFuel(Fuel(2)), Effect::LoseSalvage(Salvage(4))],
                ),
            ],
        ),
        open(
            "Ask what they are running from",
            &[
                ends(
                    2,
                    "They draw it for you. It has a lot of teeth and it is two sectors from here. You put the drawing on the wall.",
                    &[Effect::Reveal(Distance(2)), Effect::Salvage(Salvage(3))],
                ),
                ends(
                    1,
                    "They will not say. That night something with a lot of teeth takes a bite out of the ship, and they point at it.",
                    &[
                        Effect::Damage(HullPoints(3)),
                        Effect::Fight(EventFoe::Local),
                    ],
                ),
            ],
        ),
        needing(
            "Make them show you how they beat the lock",
            Requirement::Crew {
                skill: Skill::Fighting,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "It takes an afternoon and costs you a door. Nobody will do it to you twice.",
                &[
                    Effect::Learn {
                        skill: Skill::Fighting,
                        practice: 15,
                    },
                    Effect::Damage(HullPoints(2)),
                ],
            )],
        ),
    ],
    safe: safe(
        "Set them down at the first light",
        &[ends(
            1,
            "They leave the pump running better than it ever has, and a tin of biscuits, half full.",
            &[Effect::Repair(HullPoints(2))],
        )],
    ),
};

pub(super) static PATIENT_LINE: EventSpec = EventSpec {
    title: "They are still in line",
    text: &[
        "Twelve dead hulls, nose to tail, all facing the same patch of nothing.",
        "There is a gap behind the last one. It is about your size.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Pull into the gap and wait",
            &[
                ends(
                    3,
                    "Nothing happens, for hours. Then the whole line moves up by one. In front of you is an open hold.",
                    &[Effect::Salvage(Salvage(16)), Effect::LoseFuel(Fuel(1))],
                ),
                ends(
                    2,
                    "The hull behind you was not there a minute ago. It moves up by one, into you.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::Fight(EventFoe::Local),
                    ],
                ),
            ],
        ),
        open(
            "Go to the front and see what they wait for",
            &[ends(
                1,
                "A gate that was never built. The plans are nailed to a post, with every sector around it drawn in. Getting out of the line costs you a jump of fuel. They do not make room.",
                &[Effect::LoseFuel(Fuel(1)), Effect::Reveal(Distance(3))],
            )],
        ),
    ],
    safe: safe(
        "Take what has fallen off the last one",
        &[ends(
            1,
            "You say excuse me. It seemed right.",
            &[Effect::Salvage(Salvage(5))],
        )],
    ),
};

pub(super) static PAINTED_DOOR: EventSpec = EventSpec {
    title: "A door painted on a rock",
    text: &[
        "A rock, a big one. Somebody has painted a door on it, handle and all.",
        "The paint is good. There is even a light under it.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Knock",
            &[
                ends(
                    2,
                    "A hatch opens a hand's width beside the painted one. \"Nobody ever knocks,\" it says, and gives you soup and fuel.",
                    &[Effect::Fuel(Fuel(3))],
                ),
                ends(
                    1,
                    "Something knocks back, from right behind you, on whoever is nearest.",
                    &[Effect::HurtCrew(Health(20)), Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        needing(
            "Cut round it",
            Requirement::Part(PartId::CuttingArm),
            &[ends(
                1,
                "Behind the painted door is a real one. Behind the real one is what the painter did not want found, and a good deal of loose rock.",
                &[
                    Effect::Damage(HullPoints(4)),
                    Effect::Salvage(Salvage(8)),
                    Effect::AnyItem,
                ],
            )],
        ),
    ],
    safe: safe(
        "Admire it and move along",
        &[ends(
            1,
            "You sign the rock, small, in the corner. You are the ninth.",
            &[Effect::Salvage(Salvage(2))],
        )],
    ),
};

pub(super) static SLEEPING_LURK: EventSpec = EventSpec {
    title: "A small one, asleep",
    text: &[
        "A lurk, folded up on a wreck like a cat on a stove.",
        "It is snoring. The wreck under it looks like it still has its cargo.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Take the cargo from under it",
            &[
                ends(
                    3,
                    "It rolls over once and holds on to your boot. You leave it the boot.",
                    &[Effect::Salvage(Salvage(14))],
                ),
                ends(
                    2,
                    "It opens one eye. Then the other three. It is quicker out of bed than you are.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::Fight(EventFoe::Kind(FoeId::Lurk)),
                    ],
                ),
            ],
        ),
        needing(
            "Drift past with everything off",
            Requirement::Crew {
                skill: Skill::Helm,
                at_least: Mastery::Able,
            },
            &[
                ends(
                    2,
                    "You go by close enough to count its teeth. In the dark, with the engines cold, your hands learn something.",
                    &[
                        Effect::Learn {
                            skill: Skill::Helm,
                            practice: 15,
                        },
                        Effect::Salvage(Salvage(4)),
                    ],
                ),
                ends(
                    1,
                    "You go by close enough to count its teeth. In the dark, with the engines cold, your hands learn something. So does the wing you leave on the wreck.",
                    &[
                        Effect::Learn {
                            skill: Skill::Helm,
                            practice: 15,
                        },
                        Effect::Damage(HullPoints(6)),
                    ],
                ),
            ],
        ),
    ],
    safe: safe(
        "Let it sleep",
        &[ends(
            1,
            "You leave it to it. There was a little cargo further out, where it had kicked it in a dream.",
            &[Effect::Salvage(Salvage(4))],
        )],
    ),
};

pub(super) static STRING_OF_BELLS: EventSpec = EventSpec {
    title: "Bells on a string",
    text: &[
        "Somebody has hung bells across the dark, hundreds, on one long wire.",
        "They ring when something goes through. They are ringing.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Follow the ringing",
            &[
                ends(
                    3,
                    "It leads round in a wide circle to a hut full of wire, bells and very good gin.",
                    &[Effect::Salvage(Salvage(9)), Effect::Fuel(Fuel(1))],
                ),
                ends(
                    2,
                    "You catch up with it. It had been hoping you would, and it has a length of wire across the way.",
                    &[
                        Effect::Damage(HullPoints(4)),
                        Effect::Fight(EventFoe::Kind(FoeId::Flicker)),
                    ],
                ),
            ],
        ),
        needing(
            "Read which bells rang, and when",
            Requirement::System {
                system: System::Scanner,
                at_least: Level(2),
            },
            &[ends(
                1,
                "Every nest around here has touched this wire at least once.",
                &[Effect::Reveal(Distance(3))],
            )],
        ),
    ],
    safe: safe(
        "Take one bell and go under",
        &[ends(
            1,
            "It does not ring for the rest of the trip. You find that you are listening to it anyway.",
            &[Effect::Salvage(Salvage(3))],
        )],
    ),
};

pub(super) static LOST_POST: EventSpec = EventSpec {
    title: "Undelivered",
    text: &[
        "A post sack, tied to a rock with a good knot.",
        "The letters are for captains. Some of the names you know.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Open one",
            &[
                ends(
                    1,
                    "It is a map to where he buried it, and he says he is not angry any more.",
                    &[Effect::Salvage(Salvage(12))],
                ),
                ends(
                    1,
                    "It is for you. It has no stamp and it is dated next week. It says it is sorry about the port side. Then something hits the port side.",
                    &[Effect::Damage(HullPoints(6))],
                ),
            ],
        ),
        open(
            "Take the sack to the next base, unopened",
            &[ends(
                1,
                "Two people cry and one hits whoever is carrying the sack, twice. The postmaster pays in fuel, by weight, and says where the ones with no address go.",
                &[
                    Effect::Fuel(Fuel(3)),
                    Effect::HurtCrew(Health(30)),
                    Effect::Rumour,
                ],
            )],
        ),
    ],
    safe: safe(
        "Retie the knot and leave it",
        &[ends(1, "You add one of your own. It is short.", &[])],
    ),
};

pub(super) static LEAKING_TANKER: EventSpec = EventSpec {
    title: "A leaking tanker",
    text: &[
        "A tanker with a hole in it, bleeding fuel in a long bright thread.",
        "It has been doing that for a while. The thread goes back out of sight.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Get under the hole with a bucket",
            &[
                ends(
                    2,
                    "It is slow, cold and stupid, and it works.",
                    &[Effect::Fuel(Fuel(4))],
                ),
                ends(
                    1,
                    "It works until somebody's lamp gets too near.",
                    &[
                        Effect::Fuel(Fuel(2)),
                        Effect::Damage(HullPoints(6)),
                        Effect::HurtCrew(Health(25)),
                    ],
                ),
            ],
        ),
        needing(
            "Patch it, and take the captain's thanks",
            Requirement::Crew {
                skill: Skill::Repair,
                at_least: Mastery::Able,
            },
            &[ends(
                1,
                "It takes six salvage of your own plate. There is a captain. He had been bailing with a cup. He gives you half of what is left.",
                &[
                    Effect::LoseSalvage(Salvage(6)),
                    Effect::Fuel(Fuel(5)),
                    Effect::Learn {
                        skill: Skill::Repair,
                        practice: 10,
                    },
                ],
            )],
        ),
    ],
    safe: safe(
        "Fill what you can reach from outside",
        &[ends(1, "A tankful of drips.", &[Effect::Fuel(Fuel(1))])],
    ),
};

pub(super) static COLD_STOVE: EventSpec = EventSpec {
    title: "The stove is on",
    text: &[
        "A cabin adrift, no ship round it. Table, two chairs, a stove.",
        "The stove is lit and the soup is for four. You are not four.",
    ],
    tier: Tier::Near,
    bold: &[
        open(
            "Eat",
            &[
                ends(
                    2,
                    "It is the best soup of your life. Nobody comes. The engines sound better afterwards, or you do.",
                    &[Effect::Repair(HullPoints(5))],
                ),
                ends(
                    1,
                    "You are halfway down the bowl when the others come home. One of yours is in somebody's chair.",
                    &[Effect::HurtCrew(Health(20)), Effect::Fight(EventFoe::Local)],
                ),
            ],
        ),
        open(
            "Wait for whoever cooked it",
            &[
                ends(
                    1,
                    "Somebody walks in from outside with no suit on, says you are late, and asks which way the ship is.",
                    &[Effect::Recruit(Skill::Shields)],
                ),
                ends(
                    1,
                    "Somebody walks in from outside with no suit on, says you are late, and is not at all careful with the hot pan.",
                    &[Effect::HurtCrew(Health(40))],
                ),
            ],
        ),
    ],
    safe: safe(
        "Turn the stove down and go",
        &[ends(
            1,
            "You turn the stove down so it does not catch. There is fuel stacked by the door, and the cook would want you to.",
            &[Effect::Fuel(Fuel(1))],
        )],
    ),
};
