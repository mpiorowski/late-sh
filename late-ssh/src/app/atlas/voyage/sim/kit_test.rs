use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::kit::{Job, Outfit, Rig, best_parts, is_of_use, missing, owned, rig, to_buy};
use crate::app::atlas::base::dock;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::stations::{Kept, StationId};
use crate::app::atlas::expedition::{Salvage, ShipPoints};
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::{Item, Ship, SystemLevels};
use crate::app::atlas::unit::{CaptainId, Level, Spikes};
use crate::app::atlas::world::{World, WorldSeed};

/// Of a barge.
const A_FULL_RACK: Spikes = Spikes(12);

/// In the first ship, with a gun room that feeds two big guns.
fn captain() -> Captain {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let me = CaptainId(Uuid::from_u128(1));
    let mut captain = dock::new_captain(&World::new(WorldSeed(1)), me, today);
    captain.ship.systems.guns = Level(7);
    captain
}

/// With nothing left to build.
fn build_up(ship: &mut Ship) {
    ship.reactor = ShipPoints::CAP;
    ship.systems = SystemLevels {
        guns: Level(8),
        shields: Level(8),
        engines: Level(6),
        scanner: Level(4),
        medbay: Level(3),
    };
}

/// The guns they go with, of these and nothing else.
fn best_guns(ship: &Ship, guns: &[GunId], hand: Hand, job: &Job) -> Vec<GunId> {
    let mut captain = captain();
    captain.ship = ship.clone();
    captain.ship.guns = guns.to_vec();
    rig(&captain, hand, job).guns
}

fn job(foe: FoeId, first: &[Item]) -> Job {
    Job {
        foes: vec![foe],
        first: first.to_vec(),
    }
}

/// The hum has layers up, which something thin has to take down, and a flicker
/// has none. A careless captain flies the dearest guns at both.
#[test]
fn guns_are_picked_by_what_the_foe_shows() {
    let owned = [
        GunId::Hammer,
        GunId::Stutter,
        GunId::Hail,
        GunId::HeavyPulse,
    ];
    let ship = captain().ship;
    let picks = |hand, foe| best_guns(&ship, &owned, hand, &job(foe, &[]));
    let dearest = [GunId::Hammer, GunId::Hail];
    assert!(picks(Hand::Timing, FoeId::Hum).contains(&GunId::Stutter));
    assert_eq!(
        picks(Hand::Timing, FoeId::Flicker),
        [GunId::Hammer, GunId::HeavyPulse]
    );
    assert_eq!(picks(Hand::Careless, FoeId::Hum), dearest);
    assert_eq!(picks(Hand::Careless, FoeId::Flicker), dearest);
}

/// In the ship they have by then. The hail strips more than the hum has up, and
/// whatever goes with it waits for it.
#[test]
fn nobody_takes_the_hail_to_the_hum_who_has_something_quicker() {
    let mut ship = captain().ship;
    ship.design = HullId::Barge;
    build_up(&mut ship);
    for quick in [GunId::Stutter, GunId::SnowGun] {
        let owned = [GunId::Hail, GunId::Hammer, quick];
        let guns = best_guns(&ship, &owned, Hand::Timing, &job(FoeId::Hum, &[]));
        assert!(!guns.contains(&GunId::Hail), "{guns:?}");
    }
}

/// The stutter is a little better at the hum than the hail they have.
#[test]
fn a_little_is_paid_for_against_a_voice_or_with_nothing_left_to_build() {
    let stutter = Item::Gun(GunId::Stutter);
    let buys = |captain: &Captain, foes: &[FoeId]| {
        let job = Job {
            foes: foes.to_vec(),
            first: Vec::new(),
        };
        is_of_use(captain, stutter, Hand::Timing, &job)
    };
    let mut captain = captain();
    captain.ship.guns = vec![GunId::Hail, GunId::Hammer];
    let some_of_them = [FoeId::Hum, FoeId::Hum];
    assert!(buys(&captain, &[FoeId::Hum]));
    assert!(!buys(&captain, &some_of_them));
    build_up(&mut captain.ship);
    assert!(buys(&captain, &some_of_them));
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

/// The knocks that hang outside the shut shell pass its layers and leave them
/// up. It is open for one volley, and too few of that find it to get through
/// them, so what goes beside the knock is a gun that no layer stops.
#[test]
fn what_no_layer_stops_goes_beside_the_patient_knock() {
    let owned = [
        GunId::Hail,
        GunId::Hammer,
        GunId::Needle,
        GunId::SnowGun,
        GunId::Stutter,
        GunId::PatientKnock,
    ];
    let mut ship = captain().ship;
    ship.design = HullId::Barge;
    build_up(&mut ship);
    let job = job(FoeId::Click, &[Item::Gun(GunId::PatientKnock)]);
    let guns = best_guns(&ship, &owned, Hand::Timing, &job);
    assert_eq!(guns, [GunId::Needle, GunId::PatientKnock]);
}

/// Everywhere else a second gun needs no spikes if there is one, and at the
/// source a ship goes with whatever the fight asks for.
#[test]
fn at_the_source_a_gun_is_not_left_out_for_what_it_is() {
    let owned = [GunId::Splinter, GunId::Splinter, GunId::LightPulse];
    let mut ship = captain().ship;
    ship.design = HullId::Barge;
    build_up(&mut ship);
    let picks = |foe| best_guns(&ship, &owned, Hand::Timing, &job(foe, &[]));
    assert!(picks(FoeId::Flicker).contains(&GunId::LightPulse));
    assert_eq!(picks(FoeId::Whisper), [GunId::Splinter, GunId::Splinter]);
}

fn for_sale(item: Item, price: u32) -> Kept {
    Kept {
        item,
        price: Salvage(price),
    }
}

/// What is on a shelf is picked as far as the purse goes, each thing once for
/// every one there is, and only that is still to be bought.
#[test]
fn a_ship_for_the_source_is_put_together_within_the_purse() {
    let mut captain = captain();
    build_up(&mut captain.ship);
    captain.ship.design = HullId::Barge;
    captain.ship.guns = vec![GunId::Splinter];
    let splinter = Item::Gun(GunId::Splinter);
    let ear = Item::Part(PartId::LongEar);
    let owned = owned(&captain);
    let have = [&owned[..], &[for_sale(splinter, 40), for_sale(ear, 30)]].concat();
    let whisper = job(FoeId::Whisper, &[]);
    let with = |purse| {
        let outfit = Outfit::new(
            &captain.ship,
            HullId::Barge,
            A_FULL_RACK,
            &have,
            Salvage(purse),
            &whisper,
        );
        let rig = outfit.best();
        (missing(&rig, &owned), outfit.chance(&rig))
    };
    let (nothing, now) = with(20);
    assert!(nothing.is_empty(), "{nothing:?}");
    let (both, then) = with(70);
    assert_eq!(both, [splinter, ear]);
    assert!(then > now, "{now} {then}");
}

/// The best with a spike gun, a jammer and hail are on the short list whatever
/// the estimate makes of them, and so is what somebody won with, for whoever has
/// it. What they cannot have is not, and nothing is there twice.
#[test]
fn a_short_list_has_more_on_it_than_the_estimate_likes() {
    let mut captain = captain();
    build_up(&mut captain.ship);
    captain.ship.design = HullId::Barge;
    captain.ship.guns = vec![
        GunId::Stutter,
        GunId::Torch,
        GunId::SnowGun,
        GunId::Hammer,
        GunId::Needle,
        GunId::BigHush,
        GunId::Hail,
        GunId::Scatter,
        GunId::TwinPulse,
    ];
    let have = owned(&captain);
    let hum = job(FoeId::Hum, &[]);
    let won = |guns: [GunId; 2]| Rig {
        guns: guns.to_vec(),
        parts: vec![PartId::LongEar],
    };
    let winners = [
        won([GunId::Scatter, GunId::TwinPulse]),
        won([GunId::Splinter, GunId::Splinter]),
    ];
    let outfit = Outfit::new(
        &captain.ship,
        HullId::Barge,
        A_FULL_RACK,
        &have,
        Salvage(0),
        &hum,
    );
    let list: Vec<Vec<GunId>> = outfit
        .short_list(&winners)
        .into_iter()
        .map(|rig| rig.guns)
        .collect();
    for gun in [GunId::Needle, GunId::BigHush, GunId::Hail] {
        assert!(list.iter().any(|guns| guns.contains(&gun)), "{gun:?}");
    }
    let times = |set: &[GunId]| {
        let is_it = |guns: &&Vec<GunId>| set.iter().all(|gun| guns.contains(gun));
        list.iter().filter(is_it).count()
    };
    assert_eq!(times(&[GunId::Scatter, GunId::TwinPulse]), 1, "{list:?}");
    assert_eq!(times(&[GunId::Splinter]), 0, "{list:?}");
    assert_eq!(times(&outfit.best().guns), 1, "{list:?}");
}

/// Parts are looked at with the guns: the same guns are on the list with one set
/// of parts and with another, and what has to be aboard is in both.
#[test]
fn a_short_list_has_the_same_guns_with_other_parts() {
    let mut captain = captain();
    build_up(&mut captain.ship);
    captain.ship.design = HullId::Barge;
    captain.ship.guns = vec![GunId::Torch, GunId::BigHush];
    let curtain = PartId::LeadCurtain;
    captain.locker = [
        curtain,
        PartId::LoadingRail,
        PartId::SparePlates,
        PartId::HotStart,
    ]
    .map(Item::Part)
    .to_vec();
    let have = owned(&captain);
    let whisper = job(FoeId::Whisper, &[Item::Part(curtain)]);
    let outfit = Outfit::new(
        &captain.ship,
        HullId::Barge,
        A_FULL_RACK,
        &have,
        Salvage(0),
        &whisper,
    );
    let list = outfit.short_list(&[]);
    let both = [GunId::Torch, GunId::BigHush];
    let mut with: Vec<&Rig> = list.iter().collect();
    with.retain(|rig| both.iter().all(|gun| rig.guns.contains(gun)));
    with.retain(|rig| rig.parts.contains(&curtain));
    assert!(with.len() > 1, "{list:?}");
    assert!(with.iter().all(|rig| rig.parts.len() == 3), "{list:?}");
}

/// Whether the answer is worth its slot is for the trials to say, so there is
/// something on the list with it and something without.
#[test]
fn a_short_list_has_something_without_the_answer() {
    let mut captain = captain();
    build_up(&mut captain.ship);
    captain.ship.design = HullId::Barge;
    captain.ship.guns = vec![GunId::Splinter, GunId::Splinter, GunId::PatientKnock];
    let have = owned(&captain);
    let click = job(FoeId::Click, &[Item::Gun(GunId::PatientKnock)]);
    let outfit = Outfit::new(
        &captain.ship,
        HullId::Barge,
        A_FULL_RACK,
        &have,
        Salvage(0),
        &click,
    );
    let list = outfit.short_list(&[]);
    let has_it = |rig: &Rig| rig.guns.contains(&GunId::PatientKnock);
    assert!(list.iter().any(has_it), "{list:?}");
    assert!(!list.iter().all(has_it), "{list:?}");
    assert!(has_it(&outfit.best()));
}

/// A ship that was flown is there for whoever can have all of it, and with what
/// only earns in the slots that are left.
#[test]
fn a_ship_that_is_known_is_put_together_as_it_was() {
    let mut captain = captain();
    build_up(&mut captain.ship);
    captain.ship.design = HullId::Barge;
    captain.ship.guns = vec![GunId::Hammer];
    captain.ship.parts = vec![PartId::DiggingClaw, PartId::SparePlates];
    let owned = owned(&captain);
    let have = [&owned[..], &[for_sale(Item::Gun(GunId::Hammer), 40)]].concat();
    let flown = Rig {
        guns: vec![GunId::Hammer; 2],
        parts: Vec::new(),
    };
    let hum = job(FoeId::Hum, &[]);
    let with = |purse| {
        let outfit = Outfit::new(
            &captain.ship,
            HullId::Barge,
            A_FULL_RACK,
            &have,
            Salvage(purse),
            &hum,
        );
        outfit.as_it_is(&flown)
    };
    assert_eq!(with(39), None);
    let expected = Rig {
        parts: vec![PartId::DiggingClaw],
        ..flown.clone()
    };
    assert_eq!(with(40), Some(expected));
}

/// What the knock fires at a shut shell waits outside, and is there once and not
/// twice when it opens: a hammer does more to a hive.
#[test]
fn a_shot_that_waits_outside_is_counted_once() {
    let owned = [GunId::Stutter, GunId::Hammer, GunId::PatientKnock];
    let guns = best_guns(
        &captain().ship,
        &owned,
        Hand::Timing,
        &job(FoeId::Hive, &[]),
    );
    assert_eq!(guns, [GunId::Stutter, GunId::Hammer]);
}

/// What hangs outside a shut shell adds up over all the time that is shut, though
/// it is shut for less than the knock takes to charge with nobody at it.
#[test]
fn the_knock_counts_against_a_shell_that_is_not_shut_for_long() {
    let owned = [GunId::TwinPulse, GunId::HeavyPulse, GunId::PatientKnock];
    let ship = captain().ship;
    for foe in [FoeId::TestCard, FoeId::Snow] {
        let guns = best_guns(&ship, &owned, Hand::Timing, &job(foe, &[]));
        assert_eq!(guns, [GunId::TwinPulse, GunId::PatientKnock], "{foe:?}");
    }
}

/// Nobody goes to a voice with an empty slot because all they have is of no use
/// there.
#[test]
fn guns_that_stand_no_chance_are_fitted_all_the_same() {
    let mut ship = captain().ship;
    ship.design = HullId::Barge;
    build_up(&mut ship);
    let owned = [GunId::Splinter; 2];
    let guns = best_guns(&ship, &owned, Hand::Timing, &job(FoeId::Click, &[]));
    assert_eq!(guns, owned);
}

/// A part that the fight shows comes first, then whatever fights there, which a
/// storm sail does not, and what does nothing has the slot that is left.
#[test]
fn a_part_for_the_source_comes_before_one_that_earns() {
    let mut captain = captain();
    build_up(&mut captain.ship);
    captain.ship.guns = vec![GunId::Stutter, GunId::Torch];
    let claw = PartId::DiggingClaw;
    captain.ship.parts = vec![claw];
    captain.locker = [PartId::StormSail, PartId::HotStart, PartId::FireDoors]
        .map(Item::Part)
        .to_vec();
    let carrier = job(FoeId::Carrier, &[]);
    let parts = |captain: &Captain| -> Vec<PartId> {
        let Rig { parts, .. } = rig(captain, Hand::Aim, &carrier);
        parts
    };
    assert_eq!(parts(&captain), [PartId::FireDoors, PartId::HotStart]);
    captain.locker.clear();
    assert_eq!(parts(&captain), [claw]);
}

#[test]
fn a_part_that_only_earns_makes_room_once_the_ship_is_built() {
    let mut captain = captain();
    captain.ship.parts = vec![PartId::DiggingClaw, PartId::LongEar];
    let hot_start = Item::Part(PartId::HotStart);
    let kinds = job(FoeId::Flicker, &[]);
    let is_of_use = |captain: &_| is_of_use(captain, hot_start, Hand::Timing, &kinds);
    assert!(!is_of_use(&captain));
    let ship = &captain.ship;
    assert_eq!(best_parts(ship, &[hot_start], &[]), ship.parts);

    build_up(&mut captain.ship);
    assert!(is_of_use(&captain));
    assert_eq!(
        best_parts(&captain.ship, &[hot_start], &[]),
        [PartId::LongEar, PartId::HotStart]
    );

    // An answer in the locker goes into that slot, and a second part that was
    // paid for would be sold again.
    captain.locker.push(Item::Part(PartId::SaltLine));
    assert!(!is_of_use(&captain));
}

/// One of a signature gun, however many of it lie there.
#[test]
fn nobody_fits_the_same_signature_gun_twice() {
    let knock = GunId::PatientKnock;
    let job = job(FoeId::Click, &[Item::Gun(knock)]);
    let owned = [knock, GunId::Needle, knock];
    let guns = best_guns(&captain().ship, &owned, Hand::Timing, &job);
    assert_eq!(guns.iter().filter(|gun| **gun == knock).count(), 1);
    assert_eq!(guns.len(), 2);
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
