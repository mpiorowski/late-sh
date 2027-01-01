//! The signature guns: each kept by one kind of station (`stations.rs`) and
//! had nowhere else. What one of them hits with is less than a plain gun of
//! its power does; the [`Knack`] is what it is bought for.

use super::model::{GunAction, GunSpec, Hit, Knack, Market};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power};

pub(super) static PATIENT_KNOCK: GunSpec = GunSpec {
    name: "patient knock",
    blurb: "its shots wait outside a shut shell until it opens",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(3),
            room: Level(1),
            crew: Health(15),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::WaitsOutside,
    power: Power(1),
    charge: Beats(48),
    market: Market::Stations,
};

pub(super) static RETURN_POST: GunSpec = GunSpec {
    name: "return post",
    blurb: "turns their heaviest shot in the air back at them",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(10),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::TurnsBack,
    power: Power(1),
    charge: Beats(40),
    market: Market::Stations,
};

pub(super) static BORROWER: GunSpec = GunSpec {
    name: "borrower",
    blurb: "takes a layer off their shield and puts it on yours",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(2),
            room: Level(1),
            crew: Health(5),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::Borrows { most: Layers(2) },
    power: Power(1),
    charge: Beats(46),
    market: Market::Stations,
};

pub(super) static TALLY: GunSpec = GunSpec {
    name: "tally",
    blurb: "held ready it saves up to three shots for one volley",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(3),
            room: Level(1),
            crew: Health(15),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::SavesUp { most: 3 },
    power: Power(1),
    charge: Beats(42),
    market: Market::Stations,
};

pub(super) static BONE_GUN: GunSpec = GunSpec {
    name: "bone gun",
    blurb: "takes no power, and one off your own hull a shot",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(3),
            room: Level(1),
            crew: Health(20),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::BurnsHull(HullPoints(1)),
    power: Power(0),
    charge: Beats(40),
    market: Market::Stations,
};

pub(super) static SKELETON_KEY: GunSpec = GunSpec {
    name: "skeleton key",
    blurb: "what it breaks, it breaks behind every door as well",
    action: GunAction::Pulse {
        shots: 1,
        hit: Hit {
            hull: HullPoints(3),
            room: Level(1),
            crew: Health(10),
            leaves_static: Percent(0),
        },
    },
    knack: Knack::GoesNextDoor,
    power: Power(1),
    charge: Beats(44),
    market: Market::Stations,
};
