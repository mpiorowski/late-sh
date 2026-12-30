use chrono::{DateTime, Days, NaiveDate, Utc};
use uuid::Uuid;

use super::dock::{act, level_cap, new_captain, price, sells_for, worth};
use super::model::{DockOrder, DockRefusal, Good, OutpostLevel, OutpostState, WareSlot};
use super::{store, stowage};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::{FIRST_SHIP, HullId};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage, ShipPoints};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{HouseMap, OutpostOnMap};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::{Captain, Today, Whereabouts};
use crate::app::atlas::ship::model::{CrewId, Item, Ship};
use crate::app::atlas::unit::{CaptainId, Health, HullPoints, Level, Spikes};
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{Clock, HelmOrder, Situation};
use crate::app::atlas::world::{Coord, HOME, World, WorldSeed};

const SYSTEMS: [System; 5] = [
    System::Guns,
    System::Shields,
    System::Engines,
    System::Scanner,
    System::Medbay,
];

fn day(n: u64) -> NaiveDate {
    DateTime::<Utc>::UNIX_EPOCH.date_naive() + Days::new(n)
}

fn house() -> HouseMap {
    ending::open(World::new(WorldSeed(1)), 1)
}

fn captain(bank: u32) -> Captain {
    Captain {
        bank: Salvage(bank),
        ..new_captain(
            &World::new(WorldSeed(1)),
            CaptainId(Uuid::from_u128(1)),
            day(0),
        )
    }
}

fn battered(bank: u32) -> Captain {
    let mut captain = captain(bank);
    captain.ship.hull = HullPoints(captain.ship.hull.0 - 7);
    captain.ship.tank = Fuel(captain.ship.tank.0 - 4);
    captain.ship.crew[0].health = Health(12);
    captain
}

#[test]
fn a_new_captain_can_leave_at_once() {
    let captain = captain(0);
    let spec = FIRST_SHIP.design.spec();
    assert_eq!(captain.ship.hull, spec.hull);
    assert_eq!(captain.ship.tank, stowage::tank_size(&captain.ship));
    assert_eq!(captain.ship.crew.len(), FIRST_SHIP.crew.len());
    assert_ne!(captain.ship.crew[0].name, captain.ship.crew[1].name);
    assert_eq!(captain.whereabouts, Whereabouts::Docked { at: HOME });
}

/// Repairs and fuel cost nothing the first time each day and salvage after
/// that, and mending the crew never does.
#[test]
fn the_first_repair_and_tank_of_each_day_are_free() {
    let map = house();
    let mut captain = battered(20);
    let whole = Ship {
        hull: captain.ship.design.spec().hull,
        tank: stowage::tank_size(&captain.ship),
        ..self::captain(0).ship
    };
    for order in [DockOrder::Repair, DockOrder::Refuel, DockOrder::Heal] {
        assert_eq!(price(&captain, &map, order, day(0)), Some(Salvage(0)));
        assert_eq!(act(&mut captain, &map, order, day(0)), Ok(()));
        assert_eq!(
            act(&mut captain, &map, order, day(0)),
            Err(DockRefusal::NothingToDo)
        );
    }
    assert_eq!(
        captain,
        Captain {
            ship: whole.clone(),
            today: Today {
                day: day(0),
                free_repair_used: true,
                free_tank_used: true,
                bought: vec![],
                hunted: vec![],
                tried: vec![],
            },
            ..self::captain(20)
        }
    );

    captain.ship = battered(0).ship;
    for (order, cost) in [
        (DockOrder::Repair, 2),
        (DockOrder::Refuel, 4),
        (DockOrder::Heal, 0),
    ] {
        assert_eq!(price(&captain, &map, order, day(0)), Some(Salvage(cost)));
        assert_eq!(price(&captain, &map, order, day(1)), Some(Salvage(0)));
        assert_eq!(act(&mut captain, &map, order, day(0)), Ok(()));
    }
    assert_eq!((captain.bank, captain.ship), (Salvage(14), whole));
}

#[test]
fn a_yard_repairs_for_less() {
    let mut map = house();
    let yard = Coord::new(38, 16).expect("on the map");
    map.outposts.push(OutpostOnMap {
        at: yard,
        state: OutpostState::Standing {
            level: OutpostLevel::Yard,
            toward_next: Salvage(0),
        },
    });
    let mut captain = battered(20);
    captain.today.free_repair_used = true;
    let at_home = price(&captain, &map, DockOrder::Repair, day(0));
    captain.whereabouts = Whereabouts::Docked { at: yard };
    assert!(price(&captain, &map, DockOrder::Repair, day(0)) < at_home);
}

#[test]
fn guns_and_parts_go_between_the_slots_and_the_locker() {
    let map = house();
    let mut captain = captain(0);
    let spare = Item::Gun(GunId::LightPulse);
    captain.ship.guns = vec![GunId::LightPulse];
    captain.ship.parts = vec![];
    captain.locker = vec![Item::Part(PartId::LongEar), spare, spare];
    let slots = captain.ship.design.spec().gun_slots;
    let fit = |captain: &mut Captain, locker| act(captain, &map, DockOrder::Fit { locker }, day(0));
    assert_eq!(fit(&mut captain, 0), Ok(()));
    assert_eq!(captain.ship.parts, [PartId::LongEar]);
    for _ in 1..slots {
        assert_eq!(fit(&mut captain, 0), Ok(()));
    }
    captain.locker.push(spare);
    assert_eq!(fit(&mut captain, 0), Err(DockRefusal::NoFreeSlot));
    assert_eq!(fit(&mut captain, 9), Err(DockRefusal::NoSuchThing));

    let before = captain.locker.len();
    let out = DockOrder::TakeOutGun { slot: 0 };
    assert_eq!(act(&mut captain, &map, out, day(0)), Ok(()));
    let out = DockOrder::TakeOutPart { slot: 0 };
    assert_eq!(act(&mut captain, &map, out, day(0)), Ok(()));
    assert_eq!(captain.locker.len(), before + 2);
    assert_eq!(
        act(&mut captain, &map, out, day(0)),
        Err(DockRefusal::NoSuchThing)
    );

    let last = captain.locker.len() as u8 - 1;
    let sell = DockOrder::SellSpare { locker: last };
    assert_eq!(act(&mut captain, &map, sell, day(0)), Ok(()));
    assert_eq!(captain.bank, sells_for(Item::Part(PartId::LongEar)));
    assert!(captain.bank.0 > 0);
}

/// However the captain came by the second. What stores sell goes in twice.
#[test]
fn a_ship_fits_one_of_each_signature_thing() {
    let map = house();
    for thing in [Item::Gun(GunId::PatientKnock), Item::Part(PartId::SaltLine)] {
        let mut captain = captain(0);
        captain.ship.guns = vec![];
        captain.ship.parts = vec![];
        captain.locker = vec![thing, thing];
        let fit = DockOrder::Fit { locker: 0 };
        assert_eq!(act(&mut captain, &map, fit, day(0)), Ok(()));
        let before = captain.clone();
        assert_eq!(
            act(&mut captain, &map, fit, day(0)),
            Err(DockRefusal::FittedAlready)
        );
        assert_eq!(captain, before);

        let out = match thing {
            Item::Gun(_) => DockOrder::TakeOutGun { slot: 0 },
            Item::Part(_) => DockOrder::TakeOutPart { slot: 0 },
        };
        assert_eq!(act(&mut captain, &map, out, day(0)), Ok(()));
        assert_eq!(act(&mut captain, &map, fit, day(0)), Ok(()));
    }
}

/// Out on a trip the loose things are the ones in the hold, and the locker is
/// at home. Nothing is fitted in the middle of something.
#[test]
fn what_a_trip_turns_up_is_fitted_on_the_spot() {
    let map = house();
    let mut captain = captain(100);
    captain.ship.guns = vec![GunId::LightPulse];
    captain.ship.parts = vec![];
    captain.locker = vec![Item::Gun(GunId::Needle)];
    let clock = Clock {
        now: DateTime::<Utc>::UNIX_EPOCH,
        hour: std::time::Duration::from_secs(3600),
    };
    let me = CaptainId(Uuid::from_u128(1));
    let launch = HelmOrder::Launch { from: HOME };
    flight::act(&mut captain, me, &map, launch, clock, RollSeed(1)).expect("a new ship flies");
    let hold = |captain: &mut Captain| match &mut captain.whereabouts {
        Whereabouts::Voyage(voyage) => std::mem::take(&mut voyage.cargo.items),
        elsewhere => panic!("not out: {elsewhere:?}"),
    };
    let stow = |captain: &mut Captain, items: Vec<Item>| match &mut captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage.cargo.items = items,
        elsewhere => panic!("not out: {elsewhere:?}"),
    };
    stow(&mut captain, vec![Item::Part(PartId::LongEar)]);

    // Another day by now, and the trip keeps the one it left on.
    let today = captain.today.clone();
    let fit = DockOrder::Fit { locker: 0 };
    assert_eq!(act(&mut captain, &map, fit, day(1)), Ok(()));
    assert_eq!(captain.today, today);
    assert_eq!(captain.ship.parts, [PartId::LongEar]);
    assert_eq!(
        act(&mut captain, &map, fit, day(1)),
        Err(DockRefusal::NoSuchThing)
    );
    let out = DockOrder::TakeOutGun { slot: 0 };
    assert_eq!(act(&mut captain, &map, out, day(1)), Ok(()));
    assert_eq!(hold(&mut captain), [Item::Gun(GunId::LightPulse)]);
    assert_eq!(captain.locker, [Item::Gun(GunId::Needle)]);

    let full = usize::from(captain.ship.design.spec().hold.items);
    stow(&mut captain, vec![Item::Gun(GunId::Needle); full]);
    let out = DockOrder::TakeOutPart { slot: 0 };
    let refused = |captain: &Captain, order| {
        let mut after = captain.clone();
        let refusal = act(&mut after, &map, order, day(1)).expect_err("it should be refused");
        assert_eq!(&after, captain);
        refusal
    };
    assert_eq!(refused(&captain, out), DockRefusal::NoFreeSlot);
    for order in [
        DockOrder::Repair,
        DockOrder::SellSpare { locker: 0 },
        DockOrder::UpgradeReactor,
    ] {
        assert_eq!(refused(&captain, order), DockRefusal::NotDocked);
    }
    if let Whereabouts::Voyage(voyage) = &mut captain.whereabouts {
        voyage.now = Situation::Event {
            event: EventId::ALL[0],
        };
    }
    assert_eq!(refused(&captain, fit), DockRefusal::NotDocked);
}

#[test]
fn a_ware_is_bought_once_a_day() {
    let map = house();
    let mut captain = captain(500);
    let wares = store::stock(&map, HOME, day(0)).expect("home sells").wares;
    let (slot, ware) = wares
        .iter()
        .zip(0..)
        .find_map(|(ware, slot)| match &ware.good {
            Good::Item(item) => Some((WareSlot(slot), (*item, ware.price))),
            Good::Spikes(_) | Good::Crew(_) | Good::Design(_) => None,
        })
        .expect("home sells guns");
    let buy = DockOrder::Buy { ware: slot };
    assert_eq!(price(&captain, &map, buy, day(0)), Some(ware.1));
    assert_eq!(act(&mut captain, &map, buy, day(0)), Ok(()));
    assert_eq!(captain.locker, [ware.0]);
    assert_eq!(captain.bank, Salvage(500 - ware.1.0));
    let again = captain.clone();
    assert_eq!(
        act(&mut captain, &map, buy, day(0)),
        Err(DockRefusal::BoughtAlready)
    );
    captain.bank = Salvage(0);
    captain.today.bought.clear();
    assert_eq!(
        act(&mut captain, &map, buy, day(0)),
        Err(DockRefusal::NotEnoughSalvage {
            cost: ware.1,
            have: Salvage(0)
        })
    );
    assert_eq!(captain.ship, again.ship);
}

/// Spikes are there as often as they are asked for, until the rack is full, and
/// nothing else is. A bundle is sold whole, also to a rack with less room.
#[test]
fn a_rack_is_filled_in_one_day_at_one_store() {
    let map = house();
    let mut captain = captain(500);
    captain.ship.design = HullId::Barge;
    captain.ship.spikes = Spikes(0);
    assert_eq!(HullId::Barge.spec().spikes, Spikes(12));
    let wares = store::stock(&map, HOME, day(0)).expect("home sells").wares;
    let buy = |wanted: fn(&Good) -> bool| {
        let slot = wares.iter().position(|ware| wanted(&ware.good));
        let slot = slot.expect("home always has it") as u8;
        DockOrder::Buy {
            ware: WareSlot(slot),
        }
    };
    let spikes = buy(|good| matches!(good, Good::Spikes(_)));
    let gun = buy(|good| matches!(good, Good::Item(Item::Gun(_))));
    assert_eq!(act(&mut captain, &map, gun, day(0)), Ok(()));

    for carried in [3, 6, 9, 12] {
        let bank = captain.bank;
        let cost = price(&captain, &map, spikes, day(0)).expect("for sale");
        assert_eq!(act(&mut captain, &map, spikes, day(0)), Ok(()));
        assert_eq!(captain.ship.spikes, Spikes(carried));
        assert_eq!(captain.bank, Salvage(bank.0 - cost.0));
    }
    let full = captain.clone();
    for (order, refusal) in [
        (spikes, DockRefusal::NothingToDo),
        (gun, DockRefusal::BoughtAlready),
    ] {
        assert_eq!(act(&mut captain, &map, order, day(0)), Err(refusal));
        assert_eq!(captain, full);
    }

    captain.ship.spikes = Spikes(11);
    assert_eq!(act(&mut captain, &map, spikes, day(0)), Ok(()));
    assert_eq!(captain.ship.spikes, Spikes(12));
    assert_eq!(captain.bank, Salvage(full.bank.0 - 6));
}

/// The way back for a captain who lost their crew and every salvage: at home
/// somebody signs on for nothing, as often as it takes, until there are two.
#[test]
fn a_ship_short_of_two_finds_somebody_for_nothing() {
    let map = house();
    let mut captain = captain(0);
    let wares = store::stock(&map, HOME, day(0)).expect("home sells").wares;
    let recruit = wares
        .iter()
        .zip(0..)
        .find_map(|(ware, slot)| match ware.good {
            Good::Crew(_) => Some(WareSlot(slot)),
            Good::Item(_) | Good::Spikes(_) | Good::Design(_) => None,
        })
        .expect("home always has somebody");
    let hire = |captain: &mut Captain| act(captain, &map, DockOrder::Buy { ware: recruit }, day(0));
    let buy = DockOrder::Buy { ware: recruit };
    for _ in 0..2 {
        captain.ship.crew.clear();
        for aboard in 1..=2 {
            assert_eq!(price(&captain, &map, buy, day(0)), Some(Salvage(0)));
            assert_eq!(hire(&mut captain), Ok(()));
            assert_eq!(captain.ship.crew.len(), aboard);
            let one = DockOrder::LetGo { crew: CrewId(0) };
            assert_eq!(
                act(&mut captain, &map, one, day(0)),
                Err(DockRefusal::LastCrew)
            );
        }
        let [one, two] = &captain.ship.crew[..] else {
            panic!("two aboard");
        };
        assert_ne!(one.name, two.name);
        assert_eq!(hire(&mut captain), Err(DockRefusal::BoughtAlready));
        assert_eq!(captain.today.bought, [(HOME, recruit)], "once is enough");
    }
    captain.today.bought.clear();
    assert!(matches!(
        hire(&mut captain),
        Err(DockRefusal::NotEnoughSalvage { .. })
    ));

    captain.bank = Salvage(500);
    while stowage::has_berth(&captain.ship) {
        captain.today.bought.clear();
        assert_eq!(hire(&mut captain), Ok(()));
    }
    captain.today.bought.clear();
    assert_eq!(hire(&mut captain), Err(DockRefusal::CrewFull));
    let third = DockOrder::LetGo { crew: CrewId(2) };
    assert_eq!(act(&mut captain, &map, third, day(0)), Ok(()));
}

#[test]
fn every_level_costs_more_than_the_one_before_up_to_the_last() {
    let map = house();
    for order in SYSTEMS
        .map(DockOrder::UpgradeSystem)
        .into_iter()
        .chain([DockOrder::UpgradeReactor])
    {
        let mut captain = captain(1_000_000);
        let mut last = Salvage(0);
        while let Some(cost) = price(&captain, &map, order, day(0)) {
            assert!(cost > last, "{order:?}: {cost:?} after {last:?}");
            last = cost;
            let had = captain.bank;
            assert_eq!(act(&mut captain, &map, order, day(0)), Ok(()));
            assert_eq!(captain.bank, Salvage(had.0 - cost.0));
        }
        assert_eq!(
            act(&mut captain, &map, order, day(0)),
            Err(DockRefusal::FullSize)
        );
        match order {
            DockOrder::UpgradeSystem(System::Shields) => {
                assert_eq!(captain.ship.systems.shields, level_cap(System::Shields));
            }
            DockOrder::UpgradeReactor => assert_eq!(captain.ship.reactor, ShipPoints::CAP),
            _ => {}
        }
    }
}

/// The last ones are for a captain who has the deep to pay for them.
#[test]
fn levels_are_three_times_as_dear_from_the_fifth_on() {
    let map = house();
    let costs = |system| {
        let mut captain = captain(1_000_000);
        let order = DockOrder::UpgradeSystem(system);
        let mut costs = Vec::new();
        while let Some(cost) = price(&captain, &map, order, day(0)) {
            costs.push(cost.0);
            act(&mut captain, &map, order, day(0)).expect("it is rich");
        }
        costs
    };
    // From what the first ship has: two of each, and one of the last two.
    assert_eq!(costs(System::Guns), [24, 32, 180, 216, 336, 384]);
    assert_eq!(costs(System::Shields), [30, 40, 225, 270, 420, 480]);
    assert_eq!(costs(System::Engines), [24, 32, 180, 216]);
    assert_eq!(costs(System::Scanner), [16, 48, 64]);
    assert_eq!(costs(System::Medbay), [12, 36]);
}

/// A ship is worth what was paid for it: every level, every point of power
/// and what is fitted, and nothing for what is in the locker.
#[test]
fn a_ship_is_worth_what_was_put_into_it() {
    let map = house();
    let mut captain = captain(1_000_000);
    assert_eq!(worth(&captain.ship), Salvage(87));
    for order in SYSTEMS
        .map(DockOrder::UpgradeSystem)
        .into_iter()
        .chain([DockOrder::UpgradeReactor])
    {
        while price(&captain, &map, order, day(0)).is_some() {
            let (bank, before) = (captain.bank, worth(&captain.ship));
            act(&mut captain, &map, order, day(0)).expect("it is rich");
            let paid = bank.0 - captain.bank.0;
            assert_eq!(worth(&captain.ship).0 - before.0, paid, "{order:?}");
        }
    }
    let armed = worth(&captain.ship);
    let gun = Item::Gun(captain.ship.guns[0]);
    act(
        &mut captain,
        &map,
        DockOrder::TakeOutGun { slot: 0 },
        day(0),
    )
    .expect("it comes out");
    let new = store::worth(gun).expect("a store sells it");
    assert_eq!(worth(&captain.ship), Salvage(armed.0 - new.0));

    // From a store, and from the counters of stations.
    for (thing, new) in [
        (Item::Part(PartId::LongEar), 30),
        (Item::Part(PartId::SaltLine), 70),
        (Item::Gun(GunId::Borrower), 65),
    ] {
        captain.ship.guns.clear();
        captain.ship.parts.clear();
        let bare = worth(&captain.ship);
        captain.locker = vec![thing];
        assert_eq!(worth(&captain.ship), bare, "not in the locker");
        let fit = DockOrder::Fit { locker: 0 };
        act(&mut captain, &map, fit, day(0)).expect("there is a slot");
        assert_eq!(worth(&captain.ship), Salvage(bare.0 + new), "{thing:?}");
    }
}

#[test]
fn a_ship_in_the_wrong_place_is_refused_and_nothing_changes() {
    let map = house();
    let lit = Coord::new(33, 16).expect("on the map");
    let mut captain = battered(100);
    captain.whereabouts = Whereabouts::Docked { at: lit };
    let before = captain.clone();
    assert_eq!(
        act(&mut captain, &map, DockOrder::Repair, day(0)),
        Err(DockRefusal::NotABase),
        "an outpost that fell"
    );
    assert_eq!(captain, before);
    let home = DockOrder::MoveTo { base: HOME };
    assert_eq!(act(&mut captain, &map, home, day(0)), Ok(()));
    assert_eq!(
        act(&mut captain, &map, DockOrder::MoveTo { base: lit }, day(0)),
        Err(DockRefusal::NotABase)
    );
}

/// Every design into every other: what has no slot is in the locker, and a
/// wreck stays a wreck.
#[test]
fn another_hull_takes_over_all_it_has_room_for() {
    let map = house();
    for (from, to) in HullId::ALL
        .into_iter()
        .flat_map(|from| HullId::ALL.map(|to| (from, to)))
        .filter(|(from, to)| from != to)
    {
        let mut captain = captain(0);
        let (old, new) = (from.spec(), to.spec());
        captain.designs = vec![from, to];
        captain.ship.design = from;
        captain.ship.hull = HullPoints(0);
        captain.ship.guns = vec![GunId::LightPulse; usize::from(old.gun_slots)];
        captain.ship.parts = vec![PartId::LongEar; usize::from(old.part_slots)];
        captain.ship.tank = old.tank;
        captain.ship.systems.shields = Level(5);
        let things = captain.ship.guns.len() + captain.ship.parts.len();
        let order = DockOrder::SwitchDesign(to);
        assert_eq!(act(&mut captain, &map, order, day(0)), Ok(()));
        let ship = &captain.ship;
        assert_eq!((ship.design, ship.hull), (to, HullPoints(0)));
        assert_eq!(ship.systems.shields, Level(5));
        assert!(ship.guns.len() <= usize::from(new.gun_slots));
        assert!(ship.parts.len() <= usize::from(new.part_slots));
        assert!(ship.tank <= stowage::tank_size(ship));
        assert_eq!(
            ship.guns.len() + ship.parts.len() + captain.locker.len(),
            things
        );
    }
    let mut captain = captain(0);
    let own = DockOrder::SwitchDesign(captain.ship.design);
    assert_eq!(
        act(&mut captain, &map, own, day(0)),
        Err(DockRefusal::Design)
    );
}

#[test]
fn changing_hulls_mends_nothing() {
    let map = house();
    let mut captain = captain(0);
    captain.designs = HullId::ALL.to_vec();
    let first = captain.ship.design;
    captain.ship.hull = HullPoints(16);
    for other in HullId::ALL.into_iter().filter(|other| *other != first) {
        for design in [other, first] {
            let order = DockOrder::SwitchDesign(design);
            assert_eq!(act(&mut captain, &map, order, day(0)), Ok(()));
        }
        assert!(captain.ship.hull <= HullPoints(16), "by way of {other:?}");
        assert!(captain.ship.hull > HullPoints(0), "by way of {other:?}");
    }
}
