use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::dock;
use super::stowage::{has_berth, recruit, take_aboard};
use crate::app::atlas::content::model::Hold;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::model::{CrewId, Item, Practice, Skill};
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::model::Cargo;
use crate::app::atlas::world::{Dice, Stream, World, WorldSeed};

#[test]
fn a_hold_takes_what_fits_and_says_what_that_was() {
    let part = Item::Part(PartId::ALL[0]);
    let hold = Hold {
        salvage: Salvage(20),
        items: 2,
    };
    let mut cargo = Cargo {
        salvage: Salvage(14),
        items: vec![part],
    };
    let more = Cargo {
        salvage: Salvage(10),
        items: vec![part, part],
    };
    assert_eq!(
        cargo.stow(more, hold),
        Cargo {
            salvage: Salvage(6),
            items: vec![part]
        }
    );
    assert_eq!(
        cargo,
        Cargo {
            salvage: Salvage(20),
            items: vec![part, part]
        }
    );
}

#[test]
fn a_new_hand_has_a_number_and_a_name_of_their_own() {
    let world = World::new(WorldSeed(1));
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let mut ship = dock::new_captain(&world, CaptainId(Uuid::from_u128(1)), today).ship;
    // Somebody left, and their number is free again.
    ship.crew.remove(0);
    let mut hand = recruit(
        Skill::Repair,
        Practice::ABLE,
        &mut Dice::new(1, Stream::Voyage),
    );
    hand.name = ship.crew[0].name.clone();
    assert!(has_berth(&ship));
    take_aboard(&mut ship, hand);
    assert_eq!(ship.crew[1].id, CrewId(0));
    assert_ne!(ship.crew[1].name, ship.crew[0].name);
    assert_eq!(ship.crew[1].skills.repair, Practice::ABLE);
}
