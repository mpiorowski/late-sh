use std::collections::HashMap;

use chrono::{DateTime, Duration, TimeZone, Utc};
use uuid::Uuid;

use super::watch::{is_behind, step};
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::service::rows::{HouseSnapshot, ShipOut, Trip};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::world::{HOME, World, WorldSeed};

const ME: CaptainId = CaptainId(Uuid::from_u128(1));
const OTHER: CaptainId = CaptainId(Uuid::from_u128(2));
const DOCKED: Whereabouts = Whereabouts::Docked { at: HOME };

fn noon() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap()
}

fn house(out: Vec<ShipOut>, log: Vec<LogLine>) -> HouseSnapshot {
    HouseSnapshot {
        map: ending::open(World::new(WorldSeed(7)), 2),
        opened_at: noon(),
        finds: HashMap::new(),
        plates: HashMap::new(),
        defenders: HashMap::new(),
        memorials: HashMap::new(),
        keepers: HashMap::new(),
        out,
        log,
        last_page: Vec::new(),
        captains: HashMap::new(),
    }
}

fn flying_home(captain: CaptainId, lands_at: DateTime<Utc>) -> ShipOut {
    ShipOut {
        captain,
        trip: Trip::Homeward {
            from: HOME,
            to: HOME,
            left_at: noon(),
            lands_at,
        },
    }
}

fn fuel_to(to: CaptainId, by: CaptainId) -> LogLine {
    LogLine {
        at: noon(),
        captain: Some(by),
        deed: Deed::FuelPassed {
            at: HOME,
            to,
            fuel: Fuel(2),
        },
    }
}

#[test]
fn a_captain_is_read_again_for_what_others_did_and_not_for_the_rest() {
    let before = house(vec![], vec![]);
    let behind = |new: &HouseSnapshot| is_behind(&DOCKED, Some(&before), new, ME);

    assert!(!behind(&before));
    assert!(!behind(&house(vec![flying_home(OTHER, noon())], vec![])));
    assert!(behind(&house(vec![flying_home(ME, noon())], vec![])));
    assert!(behind(&house(vec![], vec![fuel_to(ME, OTHER)])));
    assert!(!behind(&house(vec![], vec![fuel_to(OTHER, ME)])));

    // Their own gift, which another replica answered.
    let gift = |by| LogLine {
        at: noon(),
        captain: Some(by),
        deed: Deed::OutpostGiven {
            at: HOME,
            salvage: Salvage(5),
        },
    };
    assert!(behind(&house(vec![], vec![gift(ME)])));
    assert!(!behind(&house(vec![], vec![gift(OTHER)])));

    // A line is news once.
    let told = house(vec![], vec![fuel_to(ME, OTHER)]);
    assert!(!is_behind(&DOCKED, Some(&told), &told, ME));
    assert!(!is_behind(&DOCKED, None, &told, ME));
}

#[test]
fn a_map_steps_by_the_minute_and_by_the_second_when_a_ship_is_near() {
    let lands_at = noon() + Duration::minutes(30);
    let out = house(vec![flying_home(OTHER, lands_at)], vec![]);
    let second = Duration::seconds(1);
    let moves = |at: DateTime<Utc>| step(&out, at) != step(&out, at + second);

    assert!(!moves(noon()));
    assert_ne!(
        step(&out, noon()),
        step(&out, noon() + Duration::minutes(1))
    );
    assert!(moves(lands_at - Duration::minutes(5)));
    assert_eq!(step(&out, lands_at), None, "nothing is on its way");
    assert_eq!(step(&house(vec![], vec![]), noon()), None);
}

/// The dark comes at midnight, and the pages count down to it.
#[test]
fn a_dim_sector_moves_the_clock() {
    let mut front = house(vec![], vec![]);
    let near = HOME.neighbours().next().expect("a sector beside home");
    front.map.chart.light(near);
    assert_eq!(step(&front, noon()), None);
    front.map.chart.dim(near);
    let later = noon() + Duration::minutes(1);
    assert_ne!(step(&front, noon()), step(&front, later));
}
