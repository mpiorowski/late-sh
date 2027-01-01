use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::kit::{Job, best_guns, best_parts, to_buy};
use crate::app::atlas::base::dock;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{CaptainId, Level};
use crate::app::atlas::world::{World, WorldSeed};

/// In the first ship, with a gun room that feeds two big guns.
fn captain() -> Captain {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let me = CaptainId(Uuid::from_u128(1));
    let mut captain = dock::new_captain(&World::new(WorldSeed(1)), me, today);
    captain.ship.systems.guns = Level(7);
    captain
}

fn job(foe: FoeId, first: &[Item]) -> Job {
    Job {
        foes: vec![foe],
        first: first.to_vec(),
    }
}

/// The hum has four layers up, which takes many shots, and a flicker has none.
/// A careless captain flies the dearest guns at both.
#[test]
fn guns_are_picked_by_what_the_foe_shows() {
    let owned = [
        GunId::Hammer,
        GunId::Stutter,
        GunId::Hail,
        GunId::LightPulse,
    ];
    let ship = captain().ship;
    let picks = |hand, foe| best_guns(&ship, &owned, hand, &job(foe, &[]));
    let many_shots = [GunId::Hammer, GunId::Hail];
    assert_eq!(picks(Hand::Timing, FoeId::Hum), many_shots);
    assert_eq!(
        picks(Hand::Timing, FoeId::Flicker),
        [GunId::Hammer, GunId::Stutter]
    );
    assert_eq!(picks(Hand::Careless, FoeId::Hum), many_shots);
    assert_eq!(picks(Hand::Careless, FoeId::Flicker), many_shots);
}

#[test]
fn an_answer_is_fitted_before_anything_else() {
    let knock = Item::Gun(GunId::PatientKnock);
    let owned = [GunId::Hammer, GunId::PatientKnock, GunId::Hail];
    let mut ship = captain().ship;
    let guns = best_guns(&ship, &owned, Hand::Aim, &job(FoeId::Hum, &[knock]));
    assert!(guns.contains(&GunId::PatientKnock), "{guns:?}");

    // Two slots, both taken.
    ship.parts = vec![PartId::LongEar, PartId::CuttingArm];
    let salt = Item::Part(PartId::SaltLine);
    assert_eq!(best_parts(&ship, &[salt], &[]), ship.parts);
    assert_eq!(
        best_parts(&ship, &[salt], &[salt]),
        [PartId::SaltLine, PartId::LongEar]
    );
}

/// All they have goes for an answer they are after. Anything else has to be of
/// use and leave what they put by.
#[test]
fn an_answer_is_worth_the_whole_purse() {
    let mut captain = captain();
    captain.bank = Salvage(80);
    let keeps = StationId::SaltHouse.spec().keeps;
    let salt = keeps[0].item;
    let job = job(FoeId::Hum, &[]);
    let buys = |captain: &Captain, after: &[Item], put_by| {
        let bought = to_buy(captain, keeps, after, Salvage(put_by), Hand::Timing, &job);
        bought.map(|kept| kept.item)
    };
    assert_eq!(buys(&captain, &[salt], 25), Some(salt));
    assert_eq!(buys(&captain, &[], 25), None);
    assert_eq!(buys(&captain, &[], 10), Some(salt));
    captain.locker.push(salt);
    assert_eq!(buys(&captain, &[salt], 0), None);
}
