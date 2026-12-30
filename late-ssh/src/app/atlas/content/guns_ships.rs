//! The guns a ship can carry. None is simply better than another of its
//! family: what one does more of it pays for in power, in time or in what it
//! is stopped by, and `content_test.rs` holds that.

use super::model::{GunAction, GunSpec, Hit, Knack, Market, Tier};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::unit::{Beats, Health, HullPoints, Level, Percent, Power};

// Pulse: shots a layer stops, each its own.

pub(super) static LIGHT_PULSE: GunSpec = GunSpec {
    name: "light pulse",
    blurb: "one quick shot, good for stripping a shield",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(15),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(33),
    market: Market::Ships {
        price: Salvage(12),
        tier: Tier::Near,
    },
};

pub(super) static TWIN_PULSE: GunSpec = GunSpec {
    name: "twin pulse",
    blurb: "two shots: one for the shield, one for what is behind it",
    action: GunAction::Pulse {
        shots: 2,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(10),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(86),
    market: Market::Ships {
        price: Salvage(26),
        tier: Tier::Near,
    },
};

pub(super) static STUTTER: GunSpec = GunSpec {
    name: "stutter",
    blurb: "three thin shots, quickly, to strip a shield",
    action: GunAction::Pulse {
        shots: 3,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(0),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(51),
    market: Market::Ships {
        price: Salvage(24),
        tier: Tier::Near,
    },
};

pub(super) static HEAVY_PULSE: GunSpec = GunSpec {
    name: "heavy pulse",
    blurb: "one shot with weight behind it, wasted on a shield",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(5),
            room: Level(2),
            crew: Health(40),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(48),
    market: Market::Ships {
        price: Salvage(34),
        tier: Tier::Mid,
    },
};

pub(super) static TAR_PULSE: GunSpec = GunSpec {
    name: "tar pulse",
    blurb: "one soft shot that often leaves static behind",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(55),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(34),
    market: Market::Ships {
        price: Salvage(30),
        tier: Tier::Mid,
    },
};

pub(super) static BURST_PULSE: GunSpec = GunSpec {
    name: "burst pulse",
    blurb: "three shots, for ships with power to burn",
    action: GunAction::Pulse {
        shots: 3,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(15),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(77),
    market: Market::Ships {
        price: Salvage(52),
        tier: Tier::Far,
    },
};

pub(super) static HAMMER: GunSpec = GunSpec {
    name: "hammer",
    blurb: "the biggest shot there is, and the longest wait for it",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(12),
            room: Level(3),
            crew: Health(60),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(58),
    market: Market::Ships {
        price: Salvage(58),
        tier: Tier::Far,
    },
};

// Spikes: through shields, one out of the hold each time.

pub(super) static NEEDLE: GunSpec = GunSpec {
    name: "needle",
    blurb: "goes through shields, uses up a spike",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(4),
            room: Level(1),
            crew: Health(15),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(75),
    market: Market::Ships {
        price: Salvage(22),
        tier: Tier::Near,
    },
};

pub(super) static HARPOON: GunSpec = GunSpec {
    name: "harpoon",
    blurb: "goes through shields and breaks what it finds",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(5),
            room: Level(2),
            crew: Health(25),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(76),
    market: Market::Ships {
        price: Salvage(40),
        tier: Tier::Mid,
    },
};

pub(super) static COLD_SPIKE: GunSpec = GunSpec {
    name: "cold spike",
    blurb: "goes through shields, empties a room and stops what it does",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(2),
            room: Level(3),
            crew: Health(75),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(45),
    market: Market::Ships {
        price: Salvage(28),
        tier: Tier::Mid,
    },
};

pub(super) static SPLINTER: GunSpec = GunSpec {
    name: "splinter",
    blurb: "goes through shields and always leaves static",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(3),
            room: Level(2),
            crew: Health(20),
            leaves_static: Percent(100),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(40),
    market: Market::Ships {
        price: Salvage(44),
        tier: Tier::Far,
    },
};

// Cutters: a line across several parts.

pub(super) static LAMP_CUTTER: GunSpec = GunSpec {
    name: "lamp cutter",
    blurb: "a line across several parts, weak against shields",
    action: GunAction::Cutter {
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(10),
            leaves_static: Percent(0),
        },
        weakened: Percent(50),
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(46),
    market: Market::Ships {
        price: Salvage(30),
        tier: Tier::Mid,
    },
};

pub(super) static LONG_WIRE: GunSpec = GunSpec {
    name: "long wire",
    blurb: "a line that breaks parts and hardly marks the hull",
    action: GunAction::Cutter {
        hit: Hit {
            hull: HullPoints(1),
            room: Level(2),
            crew: Health(5),
            leaves_static: Percent(0),
        },
        weakened: Percent(40),
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(68),
    market: Market::Ships {
        price: Salvage(42),
        tier: Tier::Far,
    },
};

pub(super) static TORCH: GunSpec = GunSpec {
    name: "torch",
    blurb: "a hot line, and one shield layer puts it out",
    action: GunAction::Cutter {
        hit: Hit {
            hull: HullPoints(5),
            room: Level(1),
            crew: Health(30),
            leaves_static: Percent(0),
        },
        weakened: Percent(100),
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(54),
    market: Market::Ships {
        price: Salvage(56),
        tier: Tier::Deep,
    },
};

// Jammers: no damage, and a part without its power.

pub(super) static SMALL_JAMMER: GunSpec = GunSpec {
    name: "small jammer",
    blurb: "knocks a little power out of the part it hits",
    action: GunAction::Jammer {
        power: Power(2),
        lasts: Beats(26),
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(29),
    market: Market::Ships {
        price: Salvage(20),
        tier: Tier::Near,
    },
};

pub(super) static BIG_HUSH: GunSpec = GunSpec {
    name: "big hush",
    blurb: "knocks most of the power out of one part, briefly",
    action: GunAction::Jammer {
        power: Power(4),
        lasts: Beats(32),
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(44),
    market: Market::Ships {
        price: Salvage(42),
        tier: Tier::Mid,
    },
};

pub(super) static LONG_HUSH: GunSpec = GunSpec {
    name: "long hush",
    blurb: "knocks power out of a part and keeps it out a long time",
    action: GunAction::Jammer {
        power: Power(3),
        lasts: Beats(80),
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(54),
    market: Market::Ships {
        price: Salvage(38),
        tier: Tier::Far,
    },
};

// Scatter: many shots at parts it picks itself.

pub(super) static SCATTER: GunSpec = GunSpec {
    name: "scatter",
    blurb: "three shots at parts it picks itself",
    action: GunAction::Scatter {
        shots: 3,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(88),
    market: Market::Ships {
        price: Salvage(26),
        tier: Tier::Near,
    },
};

pub(super) static SNOW_GUN: GunSpec = GunSpec {
    name: "snow gun",
    blurb: "three soft shots that leave static all over",
    action: GunAction::Scatter {
        shots: 3,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(0),
            crew: Health(5),
            leaves_static: Percent(20),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(52),
    market: Market::Ships {
        price: Salvage(36),
        tier: Tier::Mid,
    },
};

pub(super) static HAIL: GunSpec = GunSpec {
    name: "hail",
    blurb: "seven shots at once, all over the place",
    action: GunAction::Scatter {
        shots: 7,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(0),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(80),
    market: Market::Ships {
        price: Salvage(60),
        tier: Tier::Deep,
    },
};
