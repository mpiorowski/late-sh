//! Every way a place bends the fights in it: the storms, and the water around
//! home.

use serde::{Deserialize, Serialize};

use super::model::{ConditionRule, ConditionSpec};
use crate::app::atlas::unit::{Beats, Percent, Power};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionId {
    /// Aim by memory. The fight for a long ear or a scatter gun.
    StaticStorm,
    /// Heavy single shots all land, theirs too. What lived by its tail is
    /// done for.
    DeadCalm,
    /// A small gift, and the other side opens theirs as well.
    Surge,
    /// Every gun is a quicker gun. Whoever fires first fires most.
    PowerFlood,
    /// What strips a shell keeps it stripped.
    ThinAir,
    /// What breaks stays broken. The first part to go decides.
    LongCold,
    /// Close the gaps: a dark room stops it.
    CracklingAir,
    /// Static comes from outside: somebody has to walk, on both sides.
    Snowfall,
    /// Around home, and no storm: time to find out what the keys do.
    ShelteredWater,
    Shallows,
}

impl ConditionId {
    pub const ALL: [ConditionId; 10] = [
        ConditionId::StaticStorm,
        ConditionId::DeadCalm,
        ConditionId::Surge,
        ConditionId::PowerFlood,
        ConditionId::ThinAir,
        ConditionId::LongCold,
        ConditionId::CracklingAir,
        ConditionId::Snowfall,
        ConditionId::ShelteredWater,
        ConditionId::Shallows,
    ];

    /// The ones a storm can bring.
    pub const STORMS: [ConditionId; 8] = [
        ConditionId::StaticStorm,
        ConditionId::DeadCalm,
        ConditionId::Surge,
        ConditionId::PowerFlood,
        ConditionId::ThinAir,
        ConditionId::LongCold,
        ConditionId::CracklingAir,
        ConditionId::Snowfall,
    ];

    pub fn spec(self) -> &'static ConditionSpec {
        match self {
            ConditionId::StaticStorm => &STATIC_STORM,
            ConditionId::DeadCalm => &DEAD_CALM,
            ConditionId::Surge => &SURGE,
            ConditionId::PowerFlood => &POWER_FLOOD,
            ConditionId::ThinAir => &THIN_AIR,
            ConditionId::LongCold => &LONG_COLD,
            ConditionId::CracklingAir => &CRACKLING_AIR,
            ConditionId::Snowfall => &SNOWFALL,
            ConditionId::ShelteredWater => &SHELTERED_WATER,
            ConditionId::Shallows => &SHALLOWS,
        }
    }
}

static STATIC_STORM: ConditionSpec = ConditionSpec {
    name: "static storm",
    blurb: "scanners see half as far",
    rule: ConditionRule::HalfSight,
};

static DEAD_CALM: ConditionSpec = ConditionSpec {
    name: "dead calm",
    blurb: "nobody dodges",
    rule: ConditionRule::NoDodging,
};

static SURGE: ConditionSpec = ConditionSpec {
    name: "surge",
    blurb: "both reactors give one more",
    rule: ConditionRule::MorePower(Power(1)),
};

static POWER_FLOOD: ConditionSpec = ConditionSpec {
    name: "power flood",
    blurb: "every gun charges a third faster",
    rule: ConditionRule::FasterGuns(Percent(33)),
};

static THIN_AIR: ConditionSpec = ConditionSpec {
    name: "thin air",
    blurb: "shield layers are half as slow again to return",
    rule: ConditionRule::SlowerShields(Percent(50)),
};

static LONG_COLD: ConditionSpec = ConditionSpec {
    name: "long cold",
    blurb: "nothing mends at more than half the pace",
    rule: ConditionRule::SlowerMending(Percent(100)),
};

static CRACKLING_AIR: ConditionSpec = ConditionSpec {
    name: "crackling air",
    blurb: "static crawls at twice the pace",
    rule: ConditionRule::FasterStatic(Percent(100)),
};

static SNOWFALL: ConditionSpec = ConditionSpec {
    name: "snowfall",
    blurb: "static settles in a room of each side, over and over",
    rule: ConditionRule::FallingStatic(Beats(130)),
};

static SHELTERED_WATER: ConditionSpec = ConditionSpec {
    name: "sheltered water",
    blurb: "what lives here is half as fast, and slow to run",
    rule: ConditionRule::DrowsyFoe {
        slower: Percent(100),
        slower_away: Percent(250),
    },
};

static SHALLOWS: ConditionSpec = ConditionSpec {
    name: "shallows",
    blurb: "what lives here is over a third slower",
    rule: ConditionRule::DrowsyFoe {
        slower: Percent(60),
        slower_away: Percent(60),
    },
};
