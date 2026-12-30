use chrono::{DateTime, Utc};

use super::captain::{Captain, Today, Whereabouts};
use super::model::{CrewId, CrewMember, CrewName, Item, Practice, Ship, Skills};
use crate::app::atlas::base::model::WareSlot;
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::{FIRST_SHIP, HullId};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::{Fuel, Salvage, ShipPoints};
use crate::app::atlas::fight::model::{
    Aim, Design, Doing, Drive, Fed, Fight, GunState, Jam, Person, PersonId, RoomState, Shields,
    Shot, Side, Static, Systems, Trigger, Vessel, Who,
};
use crate::app::atlas::ship::blueprint::{RoomId, Tile};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power, Spikes};
use crate::app::atlas::voyage::model::{Cargo, Situation, Stakes, Voyage};
use crate::app::atlas::world::{Coord, Dice, HOME, Stream};

/// Practised at nothing.
const GREEN: Skills = Skills {
    helm: Practice(0),
    engines: Practice(0),
    shields: Practice(0),
    guns: Practice(0),
    repair: Practice(0),
    fighting: Practice(0),
};

fn vessel(design: Design) -> Vessel {
    let fed = |level, asked| Fed {
        level: Level(level),
        asked: Power(asked),
    };
    Vessel {
        design,
        hull: HullPoints(9),
        hull_max: HullPoints(30),
        reactor: Power(6),
        shields: Shields {
            spare: Layers(1),
            up: Layers(1),
            charge: Beats(4),
        },
        systems: Systems {
            guns: Level(2),
            shields: fed(2, 2),
            engines: fed(2, 1),
            scanner: fed(1, 1),
            medbay: fed(1, 0),
        },
        rooms: vec![RoomState {
            damage: Level(1),
            mending: Beats(3),
            jam: Some(Jam {
                power: Power(1),
                left: Beats(5),
            }),
            noise: Some(Static {
                strength: Percent(60),
                crawls_in: Beats(7),
            }),
        }],
        guns: vec![GunState {
            gun: GunId::LightPulse,
            on: true,
            charge: Beats(11),
            aim: Aim::Line {
                from: RoomId(0),
                to: RoomId(2),
            },
            trigger: Trigger::Held,
        }],
        parts: vec![PartId::LongEar],
        spikes: Spikes(2),
        drive: Drive {
            charge: Percent(40),
            leaving: false,
        },
        turning: Level(1),
        coming_up: Beats(3),
        people: vec![
            Person {
                id: PersonId(0),
                side: Side::Captain,
                who: Who::Crew {
                    id: CrewId(0),
                    name: CrewName("Osk".to_string()),
                    skills: GREEN,
                    learned: Practice(6),
                },
                health: Health(55),
                at: Tile { x: 24, y: 3 },
                going: Some(RoomId(5)),
                doing: Doing::Walking,
            },
            Person {
                id: PersonId(1),
                side: Side::Foe,
                who: Who::Mote,
                health: Health::FULL,
                at: Tile { x: 12, y: 1 },
                going: None,
                doing: Doing::Wrecking,
            },
        ],
        lost: vec![CrewId(1)],
    }
}

/// A captain in the middle of everything there is to be in the middle of.
fn mid_fight() -> Captain {
    let now = DateTime::<Utc>::UNIX_EPOCH;
    let at = Coord::new(40, 13).expect("on the map");
    let fight = Fight {
        beat: Beats(120),
        condition: Some(ConditionId::StaticStorm),
        captain: vessel(Design::Hull(HullId::Skiff)),
        foe: vessel(Design::Foe(FoeId::Lurk)),
        against: FoeId::Lurk,
        sight: Level(1),
        shots: vec![Shot {
            from: Side::Foe,
            gun: GunId::Spit,
            aim: Aim::Body,
            lands_in: Beats(2),
            has_waited: false,
        }],
        end: None,
        // As big as a seed gets: the store must not round it.
        dice: Dice::new(u64::MAX, Stream::Fight),
    };
    Captain {
        bank: Salvage(31),
        ship: Ship {
            design: FIRST_SHIP.design,
            hull: HullPoints(20),
            reactor: ShipPoints::START,
            systems: FIRST_SHIP.systems,
            guns: FIRST_SHIP.guns.to_vec(),
            parts: vec![PartId::LongEar],
            crew: vec![CrewMember {
                id: CrewId(0),
                name: CrewName("Osk".to_string()),
                skills: GREEN,
                health: Health(80),
            }],
            tank: Fuel(4),
            spikes: Spikes(2),
        },
        locker: vec![Item::Part(PartId::CuttingArm)],
        designs: vec![HullId::Skiff],
        whereabouts: Whereabouts::Voyage(Box::new(Voyage {
            from: HOME,
            at,
            came_from: Coord::new(39, 13).expect("on the map"),
            cargo: Cargo {
                salvage: Salvage(18),
                items: vec![Item::Gun(GunId::LightPulse)],
            },
            now: Situation::Fight {
                fight: Box::new(fight),
                stakes: Stakes::Nest,
            },
            lit: vec![at],
            launched_at: now,
            dice: Dice::new(7, Stream::Voyage),
        })),
        today: Today {
            day: now.date_naive(),
            free_repair_used: true,
            free_tank_used: false,
            bought: vec![(HOME, WareSlot(2))],
            hunted: vec![],
            tried: vec![],
        },
        marks: 0,
        been: vec![StationId::SaltHouse],
        rumours: vec![],
    }
}

#[test]
fn a_captain_in_a_fight_is_stored_and_read_back_whole() {
    let captain = mid_fight();
    let stored = serde_json::to_value(&captain).expect("a captain can be stored");
    let read: Captain = serde_json::from_value(stored).expect("and read back");
    assert_eq!(read, captain);
}

/// A row from before there were stations.
#[test]
fn a_captain_stored_without_stations_has_been_to_none() {
    let mut stored = serde_json::to_value(mid_fight()).expect("a captain can be stored");
    let fields = stored.as_object_mut().expect("a captain is an object");
    for new in ["been", "rumours"] {
        fields.remove(new).expect("it is stored");
    }
    let read: Captain = serde_json::from_value(stored).expect("and read back");
    let expected = Captain {
        been: vec![],
        ..mid_fight()
    };
    assert_eq!(read, expected);
}

#[test]
fn a_stored_captain_that_cannot_be_is_not_read() {
    let stored = serde_json::to_value(mid_fight()).expect("a captain can be stored");
    for (place, wrong) in [
        ("/whereabouts/voyage/at", serde_json::json!([64, 0])),
        ("/ship/reactor", serde_json::json!(17)),
        ("/ship/design", serde_json::json!("dreadnought")),
    ] {
        let mut stored = stored.clone();
        *stored.pointer_mut(place).expect("it is stored there") = wrong;
        assert!(
            serde_json::from_value::<Captain>(stored).is_err(),
            "{place}"
        );
    }
}
