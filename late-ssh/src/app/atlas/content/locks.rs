//! Every kind of lock a lit sector can keep. Whoever brings the key has
//! done the work: what is inside is never a fight.

use serde::{Deserialize, Serialize};

use super::hulls::HullId;
use super::model::{Effect, LockSpec, Requirement};
use super::parts::PartId;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Mastery, Skill};
use crate::app::atlas::unit::{HullPoints, Level, Spikes};
use crate::app::atlas::world::Distance;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LockId {
    SealedHold,
    DeadLog,
    BuriedDoor,
    SingingDoor,
    SunkTanker,
    EyeOfTheStorm,
    FaintLight,
    ColdCore,
    SleepingGuard,
    NarrowPass,
    BrokenBridge,
}

impl LockId {
    pub const ALL: [LockId; 11] = [
        LockId::SealedHold,
        LockId::DeadLog,
        LockId::BuriedDoor,
        LockId::SingingDoor,
        LockId::SunkTanker,
        LockId::EyeOfTheStorm,
        LockId::FaintLight,
        LockId::ColdCore,
        LockId::SleepingGuard,
        LockId::NarrowPass,
        LockId::BrokenBridge,
    ];

    pub fn spec(self) -> &'static LockSpec {
        match self {
            LockId::SealedHold => &SEALED_HOLD,
            LockId::DeadLog => &DEAD_LOG,
            LockId::BuriedDoor => &BURIED_DOOR,
            LockId::SingingDoor => &SINGING_DOOR,
            LockId::SunkTanker => &SUNK_TANKER,
            LockId::EyeOfTheStorm => &EYE_OF_THE_STORM,
            LockId::FaintLight => &FAINT_LIGHT,
            LockId::ColdCore => &COLD_CORE,
            LockId::SleepingGuard => &SLEEPING_GUARD,
            LockId::NarrowPass => &NARROW_PASS,
            LockId::BrokenBridge => &BROKEN_BRIDGE,
        }
    }
}

static SEALED_HOLD: LockSpec = LockSpec {
    name: "sealed hold",
    wants: "needs a cutting arm",
    needs: Requirement::Part(PartId::CuttingArm),
    opened: "The arm goes round the door once and it falls in.",
    inside: &[Effect::Salvage(Salvage(30)), Effect::AnyItem],
};

static DEAD_LOG: LockSpec = LockSpec {
    name: "dead log",
    wants: "needs a reading lamp",
    needs: Requirement::Part(PartId::ReadingLamp),
    opened: "Under the lamp the pages come up one line at a time. The last entry is a list of places.",
    inside: &[Effect::Reveal(Distance(5)), Effect::Salvage(Salvage(16))],
};

static BURIED_DOOR: LockSpec = LockSpec {
    name: "buried door",
    wants: "needs a digging claw",
    needs: Requirement::Part(PartId::DiggingClaw),
    opened: "Four metres down there is a handle, polished by use. From the inside.",
    inside: &[Effect::Salvage(Salvage(36)), Effect::AnyItem],
};

static SINGING_DOOR: LockSpec = LockSpec {
    name: "singing door",
    wants: "needs a tuning fork",
    needs: Requirement::Part(PartId::TuningFork),
    opened: "You strike the fork. The door finds the note, and then finds that it is open.",
    inside: &[
        Effect::AnyItem,
        Effect::AnyItem,
        Effect::Salvage(Salvage(20)),
    ],
};

static SUNK_TANKER: LockSpec = LockSpec {
    name: "sunk tanker",
    wants: "needs a tow hook",
    needs: Requirement::Part(PartId::TowHook),
    opened: "It comes up slowly, on its side, still full to the neck.",
    inside: &[Effect::Fuel(Fuel(8)), Effect::Salvage(Salvage(22))],
};

static EYE_OF_THE_STORM: LockSpec = LockSpec {
    name: "eye of the storm",
    wants: "needs a storm sail",
    needs: Requirement::Part(PartId::StormSail),
    opened: "You lean on the sail and slide in sideways. In the middle it is dead quiet, and somebody has been storing things.",
    inside: &[Effect::Salvage(Salvage(40)), Effect::Spikes(Spikes(6))],
};

static FAINT_LIGHT: LockSpec = LockSpec {
    name: "faint light",
    wants: "needs scanner level 4",
    needs: Requirement::System {
        system: System::Scanner,
        at_least: Level(4),
    },
    opened: "At the fourth click of the dial it stops being a smudge and starts being a window.",
    inside: &[Effect::Reveal(Distance(6)), Effect::AnyItem],
};

static COLD_CORE: LockSpec = LockSpec {
    name: "cold core",
    wants: "needs a veteran at engines",
    needs: Requirement::Crew {
        skill: Skill::Engines,
        at_least: Mastery::Veteran,
    },
    opened: "Two hours of quiet swearing, then a cough, then a hum. Every light in the wreck comes on.",
    inside: &[
        Effect::Fuel(Fuel(6)),
        Effect::Repair(HullPoints(12)),
        Effect::Salvage(Salvage(24)),
    ],
};

static SLEEPING_GUARD: LockSpec = LockSpec {
    name: "sleeping guard",
    wants: "needs a veteran at fighting",
    needs: Requirement::Crew {
        skill: Skill::Fighting,
        at_least: Mastery::Veteran,
    },
    opened: "You hear about ten seconds of it through the wall. Then a knock: all clear, mind the floor.",
    inside: &[Effect::Salvage(Salvage(34)), Effect::AnyItem],
};

static NARROW_PASS: LockSpec = LockSpec {
    name: "narrow pass",
    wants: "needs a veteran at the helm",
    needs: Requirement::Crew {
        skill: Skill::Helm,
        at_least: Mastery::Veteran,
    },
    opened: "There is a hand of room on either side, then a finger, then a bay with one ship in it, round as a bell.",
    inside: &[Effect::Design(HullId::Bell)],
};

static BROKEN_BRIDGE: LockSpec = LockSpec {
    name: "broken bridge",
    wants: "needs a veteran at repair",
    needs: Requirement::Crew {
        skill: Skill::Repair,
        at_least: Mastery::Veteran,
    },
    opened: "It holds. It should not, but it holds, and at the other end of it nobody has been for a very long time.",
    inside: &[
        Effect::Salvage(Salvage(32)),
        Effect::Spikes(Spikes(4)),
        Effect::Learn {
            skill: Skill::Repair,
            practice: 10,
        },
    ],
};
