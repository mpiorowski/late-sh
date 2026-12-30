//! What bodies fire. No ship carries one and no store sells one.

use super::model::{GunAction, GunSpec, Hit, Knack, Market};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Level, Percent, Power};

pub(super) static SPIT: GunSpec = GunSpec {
    name: "spit",
    blurb: "a gob of noise that sometimes sticks",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(10),
            leaves_static: Percent(25),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(23),
    market: Market::Bodies,
};

pub(super) static FLICK: GunSpec = GunSpec {
    name: "flick",
    blurb: "a spark, and then another",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(18),
    market: Market::Bodies,
};

pub(super) static BREATH: GunSpec = GunSpec {
    name: "breath",
    blurb: "a long wet breath of static",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(0),
            room: Level(0),
            crew: Health(5),
            leaves_static: Percent(100),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(58),
    market: Market::Bodies,
};

pub(super) static SEED: GunSpec = GunSpec {
    name: "seed",
    blurb: "a burr with something alive in it",
    action: GunAction::Brood { motes: 1 },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(84),
    market: Market::Bodies,
};

pub(super) static HOWL: GunSpec = GunSpec {
    name: "howl",
    blurb: "it breathes in for a very long time",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(9),
            room: Level(2),
            crew: Health(40),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(120),
    market: Market::Bodies,
};

pub(super) static COLD_HAND: GunSpec = GunSpec {
    name: "cold hand",
    blurb: "reaches in without opening anything",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(25),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(48),
    market: Market::Bodies,
};

pub(super) static TEST_TONE: GunSpec = GunSpec {
    name: "test tone",
    blurb: "two flat notes, one after the other",
    action: GunAction::Pulse {
        shots: 2,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(30),
    market: Market::Bodies,
};

pub(super) static DUST: GunSpec = GunSpec {
    name: "dust",
    blurb: "wing dust, thick enough to dim a lamp",
    action: GunAction::Jammer {
        power: Power(2),
        lasts: Beats(26),
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(38),
    market: Market::Bodies,
};

pub(super) static HATCH: GunSpec = GunSpec {
    name: "hatch",
    blurb: "two at a time, and they are hungry",
    action: GunAction::Brood { motes: 2 },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(84),
    market: Market::Bodies,
};

pub(super) static SCORCH: GunSpec = GunSpec {
    name: "scorch",
    blurb: "a slow burn that stays in the glass",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(80),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(42),
    market: Market::Bodies,
};

pub(super) static STARE: GunSpec = GunSpec {
    name: "stare",
    blurb: "it looks at one room until the room gives",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(4),
            room: Level(2),
            crew: Health(20),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(56),
    market: Market::Bodies,
};

pub(super) static CRACKLE: GunSpec = GunSpec {
    name: "crackle",
    blurb: "noise in every room at once",
    action: GunAction::Scatter {
        shots: 4,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(15),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(50),
    market: Market::Bodies,
};

pub(super) static LATCH: GunSpec = GunSpec {
    name: "latch",
    blurb: "clamps on and pulls the power out",
    action: GunAction::Jammer {
        power: Power(5),
        lasts: Beats(26),
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(46),
    market: Market::Bodies,
};

pub(super) static BITE: GunSpec = GunSpec {
    name: "bite",
    blurb: "rows of small teeth, all at once",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(5),
            room: Level(1),
            crew: Health(25),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(54),
    market: Market::Bodies,
};

pub(super) static VERSE: GunSpec = GunSpec {
    name: "verse",
    blurb: "five voices, one after the other",
    action: GunAction::Pulse {
        shots: 5,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(0),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(48),
    market: Market::Bodies,
};

pub(super) static SCREAM: GunSpec = GunSpec {
    name: "scream",
    blurb: "the whole frame opens its mouth",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(12),
            room: Level(3),
            crew: Health(50),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(4),
    charge: Beats(130),
    market: Market::Bodies,
};

pub(super) static RIP: GunSpec = GunSpec {
    name: "rip",
    blurb: "a tear that runs from one side of you to the other",
    action: GunAction::Cutter {
        hit: Hit {
            hull: HullPoints(1),
            room: Level(2),
            crew: Health(15),
            leaves_static: Percent(0),
        },
        weakened: Percent(30),
    },
    knack: Knack::Plain,
    power: Power(3),
    charge: Beats(84),
    market: Market::Bodies,
};

pub(super) static DRIFT: GunSpec = GunSpec {
    name: "drift",
    blurb: "snow, coming in under the doors",
    action: GunAction::Scatter {
        shots: 5,
        hit: Hit {
            hull: HullPoints(1),
            room: Level(0),
            crew: Health(5),
            leaves_static: Percent(45),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(52),
    market: Market::Bodies,
};

pub(super) static CROSSED_LINE: GunSpec = GunSpec {
    name: "crossed line",
    blurb: "your power, put through to somebody else",
    action: GunAction::Jammer {
        power: Power(4),
        lasts: Beats(30),
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(54),
    market: Market::Bodies,
};

pub(super) static WRONG_NUMBER: GunSpec = GunSpec {
    name: "wrong number",
    blurb: "a voice in one room, asking for somebody by name",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(3),
            room: Level(1),
            crew: Health(35),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(50),
    market: Market::Bodies,
};

pub(super) static LIVE_PLUG: GunSpec = GunSpec {
    name: "live plug",
    blurb: "it finds a socket in you",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(2),
            room: Level(2),
            crew: Health(10),
            leaves_static: Percent(40),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(46),
    market: Market::Bodies,
};

pub(super) static JAWS_SHUT: GunSpec = GunSpec {
    name: "jaws shut",
    blurb: "everything in front of it, once",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(18),
            room: Level(3),
            crew: Health(60),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(5),
    charge: Beats(150),
    market: Market::Bodies,
};

pub(super) static SWALLOW: GunSpec = GunSpec {
    name: "swallow",
    blurb: "what it ate comes out to meet you",
    action: GunAction::Brood { motes: 3 },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(96),
    market: Market::Bodies,
};

pub(super) static GLARE: GunSpec = GunSpec {
    name: "glare",
    blurb: "three looks, very quick",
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
    charge: Beats(44),
    market: Market::Bodies,
};

pub(super) static LONG_NOTE: GunSpec = GunSpec {
    name: "long note",
    blurb: "one note, until the lights go down",
    action: GunAction::Jammer {
        power: Power(5),
        lasts: Beats(40),
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(60),
    market: Market::Bodies,
};

pub(super) static TICK: GunSpec = GunSpec {
    name: "tick",
    blurb: "again. again. again.",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(2),
    charge: Beats(12),
    market: Market::Bodies,
};

pub(super) static YOUR_NAME: GunSpec = GunSpec {
    name: "your name",
    blurb: "it says it very softly, very near",
    action: GunAction::Spike {
        hit: Hit {
            hull: HullPoints(4),
            room: Level(0),
            crew: Health(60),
            leaves_static: Percent(10),
        },
    },
    knack: Knack::Plain,
    power: Power(1),
    charge: Beats(40),
    market: Market::Bodies,
};

pub(super) static BROADCAST: GunSpec = GunSpec {
    name: "broadcast",
    blurb: "all of you, all at once, at full power",
    action: GunAction::Cutter {
        hit: Hit {
            hull: HullPoints(8),
            room: Level(3),
            crew: Health(10),
            leaves_static: Percent(0),
        },
        weakened: Percent(6),
    },
    knack: Knack::Plain,
    power: Power(4),
    charge: Beats(46),
    market: Market::Bodies,
};

pub(super) static FIRST_NOTE: GunSpec = GunSpec {
    name: "first note",
    blurb: "what everything else is an echo of",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(20),
            room: Level(4),
            crew: Health(70),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Plain,
    power: Power(5),
    charge: Beats(150),
    market: Market::Bodies,
};
