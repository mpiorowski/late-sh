//! Every part. Each bends a different rule, but for the keys, and each of
//! those opens something else. The last seven are signature parts: a station
//! keeps each (`stations.rs`), and nobody finds one.

use serde::{Deserialize, Serialize};

use super::model::{PartEffect, PartFrom, PartSpec, Tier};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::unit::{Health, Layers, Level, Percent, Power};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartId {
    /// For a ship that would rather feed its guns than look.
    LongEar,
    /// Sealed holds, and the odd painted door.
    CuttingArm,
    /// Logs are sold by the page.
    ReadingLamp,
    /// Worth most in a short fight and nothing in a long one.
    SparePlates,
    /// For a captain who knows when to leave.
    HotStart,
    /// Nothing against a gun, everything against a hiss.
    WetBlanket,
    /// For ships that get hit. Every ship gets hit.
    PatchKit,
    /// Dead weight until there is a wreck to fetch.
    TowHook,
    /// Dead weight in clear weather.
    StormSail,
    /// More of whatever you already do, right or wrong.
    LoadingRail,
    /// Buried doors.
    DiggingClaw,
    /// Pays for itself if you come home, and wins no fight.
    SalvageArm,
    /// Farther out and longer back.
    SpareTank,
    /// For what is locked with a note.
    TuningFork,
    /// Gets you there. Lights nothing on the way.
    QuietDrive,

    // Signature parts, each kept by one kind of station.
    /// The guns go on through the thickest air. Nothing where the air is
    /// clear.
    SaltLine,
    /// Go dark with the volley ready, or lend one gun's power to another.
    SlowCoil,
    /// Dodge the one shot that matters and give the power back. Nothing
    /// against what cannot be dodged.
    LooseFlywheel,
    /// Trades a layer for a life. Nothing against what stops at a layer.
    LeadCurtain,
    /// Against whatever draws lines, and nothing else ever.
    FireDoors,
    /// Leave it burning: every room lost is a power won. Cold in clear air.
    StaticStove,
    /// Boarders in a dark room do not last. An empty pipe against anything
    /// that keeps its motes to itself.
    BilgeValve,
}

impl PartId {
    pub const ALL: [PartId; 22] = [
        PartId::LongEar,
        PartId::CuttingArm,
        PartId::ReadingLamp,
        PartId::SparePlates,
        PartId::HotStart,
        PartId::WetBlanket,
        PartId::PatchKit,
        PartId::TowHook,
        PartId::StormSail,
        PartId::LoadingRail,
        PartId::DiggingClaw,
        PartId::SalvageArm,
        PartId::SpareTank,
        PartId::TuningFork,
        PartId::QuietDrive,
        PartId::SaltLine,
        PartId::SlowCoil,
        PartId::LooseFlywheel,
        PartId::LeadCurtain,
        PartId::FireDoors,
        PartId::StaticStove,
        PartId::BilgeValve,
    ];

    pub fn spec(self) -> &'static PartSpec {
        match self {
            PartId::LongEar => &LONG_EAR,
            PartId::CuttingArm => &CUTTING_ARM,
            PartId::ReadingLamp => &READING_LAMP,
            PartId::SparePlates => &SPARE_PLATES,
            PartId::HotStart => &HOT_START,
            PartId::WetBlanket => &WET_BLANKET,
            PartId::PatchKit => &PATCH_KIT,
            PartId::TowHook => &TOW_HOOK,
            PartId::StormSail => &STORM_SAIL,
            PartId::LoadingRail => &LOADING_RAIL,
            PartId::DiggingClaw => &DIGGING_CLAW,
            PartId::SalvageArm => &SALVAGE_ARM,
            PartId::SpareTank => &SPARE_TANK,
            PartId::TuningFork => &TUNING_FORK,
            PartId::QuietDrive => &QUIET_DRIVE,
            PartId::SaltLine => &SALT_LINE,
            PartId::SlowCoil => &SLOW_COIL,
            PartId::LooseFlywheel => &LOOSE_FLYWHEEL,
            PartId::LeadCurtain => &LEAD_CURTAIN,
            PartId::FireDoors => &FIRE_DOORS,
            PartId::StaticStove => &STATIC_STOVE,
            PartId::BilgeValve => &BILGE_VALVE,
        }
    }
}

static LONG_EAR: PartSpec = PartSpec {
    name: "long ear",
    blurb: "a level of scanner for no power",
    effect: PartEffect::FreeScanner(Level(1)),
    from: PartFrom::Stores {
        price: Salvage(30),
        tier: Tier::Near,
    },
};

static CUTTING_ARM: PartSpec = PartSpec {
    name: "cutting arm",
    blurb: "opens sealed holds",
    effect: PartEffect::Key,
    from: PartFrom::Stores {
        price: Salvage(25),
        tier: Tier::Near,
    },
};

static READING_LAMP: PartSpec = PartSpec {
    name: "reading lamp",
    blurb: "reads what a dead ship's log still remembers",
    effect: PartEffect::Key,
    from: PartFrom::Stores {
        price: Salvage(20),
        tier: Tier::Near,
    },
};

static SPARE_PLATES: PartSpec = PartSpec {
    name: "spare plates",
    blurb: "two shield layers over the rest, until they are shot off",
    effect: PartEffect::SpareLayers(Layers(2)),
    from: PartFrom::Stores {
        price: Salvage(32),
        tier: Tier::Near,
    },
};

static HOT_START: PartSpec = PartSpec {
    name: "hot start",
    blurb: "the jump drive charges much faster",
    effect: PartEffect::FasterDrive(Percent(60)),
    from: PartFrom::Stores {
        price: Salvage(22),
        tier: Tier::Near,
    },
};

static WET_BLANKET: PartSpec = PartSpec {
    name: "wet blanket",
    blurb: "static crawls out of a room half as fast",
    effect: PartEffect::SlowerStatic(Percent(50)),
    from: PartFrom::Stores {
        price: Salvage(26),
        tier: Tier::Near,
    },
};

static PATCH_KIT: PartSpec = PartSpec {
    name: "patch kit",
    blurb: "crew repair much faster",
    effect: PartEffect::FasterRepair(Percent(75)),
    from: PartFrom::Stores {
        price: Salvage(24),
        tier: Tier::Near,
    },
};

static TOW_HOOK: PartSpec = PartSpec {
    name: "tow hook",
    blurb: "brings a wreck's cargo home whole",
    effect: PartEffect::CarriesWrecks,
    from: PartFrom::Stores {
        price: Salvage(24),
        tier: Tier::Near,
    },
};

static STORM_SAIL: PartSpec = PartSpec {
    name: "storm sail",
    blurb: "a storm's condition counts half for you",
    effect: PartEffect::HalvesCondition,
    from: PartFrom::Stores {
        price: Salvage(28),
        tier: Tier::Mid,
    },
};

static LOADING_RAIL: PartSpec = PartSpec {
    name: "loading rail",
    blurb: "guns charge a sixth faster",
    effect: PartEffect::FasterGuns(Percent(16)),
    from: PartFrom::Stores {
        price: Salvage(46),
        tier: Tier::Mid,
    },
};

static DIGGING_CLAW: PartSpec = PartSpec {
    name: "digging claw",
    blurb: "opens what has been buried",
    effect: PartEffect::Key,
    from: PartFrom::Stores {
        price: Salvage(30),
        tier: Tier::Mid,
    },
};

static SALVAGE_ARM: PartSpec = PartSpec {
    name: "salvage arm",
    blurb: "a quarter more salvage from everything",
    effect: PartEffect::MoreSalvage(Percent(25)),
    from: PartFrom::Stores {
        price: Salvage(40),
        tier: Tier::Mid,
    },
};

static SPARE_TANK: PartSpec = PartSpec {
    name: "spare tank",
    blurb: "four more jumps in the tank",
    effect: PartEffect::BiggerTank(Fuel(4)),
    from: PartFrom::Stores {
        price: Salvage(34),
        tier: Tier::Mid,
    },
};

static TUNING_FORK: PartSpec = PartSpec {
    name: "tuning fork",
    blurb: "answers what sings, and opens it",
    effect: PartEffect::Key,
    from: PartFrom::Stores {
        price: Salvage(36),
        tier: Tier::Far,
    },
};

static QUIET_DRIVE: PartSpec = PartSpec {
    name: "quiet drive",
    blurb: "sometimes slips past a nest unseen",
    effect: PartEffect::SlipsPast(Percent(35)),
    from: PartFrom::Stores {
        price: Salvage(44),
        tier: Tier::Far,
    },
};

static SALT_LINE: PartSpec = PartSpec {
    name: "salt line",
    blurb: "static never gets into the gun room",
    effect: PartEffect::KeepsStaticOut(System::Guns),
    from: PartFrom::Stations,
};

static SLOW_COIL: PartSpec = PartSpec {
    name: "slow coil",
    blurb: "a gun you switch off goes on charging, half as fast",
    effect: PartEffect::GunsKeepCharge,
    from: PartFrom::Stations,
};

static LOOSE_FLYWHEEL: PartSpec = PartSpec {
    name: "loose flywheel",
    blurb: "engines turn as fast as you feed them, at once",
    effect: PartEffect::EnginesAtOnce,
    from: PartFrom::Stations,
};

static LEAD_CURTAIN: PartSpec = PartSpec {
    name: "lead curtain",
    blurb: "a shot through the shields takes a layer and not a life",
    effect: PartEffect::LayersForCrew,
    from: PartFrom::Stations,
};

static FIRE_DOORS: PartSpec = PartSpec {
    name: "fire doors",
    blurb: "a line across the ship stops in the first room",
    effect: PartEffect::StopsLines,
    from: PartFrom::Stations,
};

static STATIC_STOVE: PartSpec = PartSpec {
    name: "static stove",
    blurb: "every room lost to static gives two power, up to four",
    effect: PartEffect::StaticPowers(Power(4)),
    from: PartFrom::Stations,
};

static BILGE_VALVE: PartSpec = PartSpec {
    name: "bilge valve",
    blurb: "boarders choke where a system has no power",
    effect: PartEffect::ChokesBoarders(Health(6)),
    from: PartFrom::Stations,
};
