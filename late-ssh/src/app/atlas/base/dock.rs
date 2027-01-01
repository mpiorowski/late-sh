//! What a captain does at a base, and what it costs. Pure.
//!
//! An order is worked out whole before anything changes ([`quote`]), so a
//! refusal changes nothing and the price beside an order is the price that
//! is paid.

use chrono::NaiveDate;

use super::model::{DockOrder, DockRefusal, Good, OutpostLevel, WareSlot};
use super::{outpost, store, stowage};
use crate::app::atlas::content::hulls::{FIRST_SHIP, HullId};
use crate::app::atlas::content::stations;
use crate::app::atlas::expedition::{Fuel, Salvage, ShipPoints};
use crate::app::atlas::house::model::HouseMap;
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::{Captain, Today, Whereabouts};
use crate::app::atlas::ship::model::{CrewId, Item, Practice, Ship, SystemLevels};
use crate::app::atlas::unit::{CaptainId, Health, HullPoints, Level};
use crate::app::atlas::voyage::model::{Situation, Voyage};
use crate::app::atlas::world::{Coord, Dice, HOME, Stream, World};

/// What a new captain has in the bank: a second gun, or most of one.
pub const FIRST_PURSE: Salvage = Salvage(15);

/// With fewer aboard than this somebody signs on for nothing at home, and
/// down to this nobody is let go: they would only be swapped for free.
const FEWEST_CREW: usize = 2;

/// Hull mended for one salvage, and at a yard.
const HULL_PER_SALVAGE: u32 = 4;
const HULL_PER_SALVAGE_AT_YARD: u32 = 8;
/// A jump of fuel.
const FUEL_PRICE: u32 = 1;

/// The first point of power past the reactor every ship starts with, and
/// how much dearer each is than the one before it.
const FIRST_POWER_PRICE: u32 = 10;
const POWER_PRICE_STEP: u32 = 6;

/// From this level on one costs so many times what it would: the last ones are
/// paid for in the deep, by a house on its way to the source.
const DEAR_FROM: Level = Level(5);
const DEAR: u32 = 3;

/// What an order will cost and do, worked out against the captain as they
/// are.
struct Quote {
    /// `None` for what has no price.
    price: Option<Salvage>,
    change: Change,
}

enum Change {
    Move(Coord),
    Repair {
        free: bool,
    },
    Refuel {
        free: bool,
    },
    Heal,
    /// From the loose things ([`loose`]).
    Fit {
        place: usize,
    },
    TakeOutGun {
        slot: usize,
    },
    TakeOutPart {
        slot: usize,
    },
    Sell {
        locker: usize,
        pays: Salvage,
    },
    Buy {
        base: Coord,
        slot: WareSlot,
        good: Good,
    },
    Level(System),
    Power(ShipPoints),
    Switch(HullId),
    LetGo(CrewId),
}

/// Do one thing at the dock. A refusal changes nothing.
pub fn act(
    captain: &mut Captain,
    map: &HouseMap,
    order: DockOrder,
    today: NaiveDate,
) -> Result<(), DockRefusal> {
    let Quote { price, change } = quote(captain, map, order, today)?;
    let cost = price.unwrap_or(Salvage(0));
    if captain.bank < cost {
        return Err(DockRefusal::NotEnoughSalvage {
            cost,
            have: captain.bank,
        });
    }
    captain.bank = Salvage(captain.bank.0 - cost.0);
    match captain.whereabouts {
        Whereabouts::Docked { .. } => captain.today = had(captain, today),
        // A trip keeps the day it left on (`voyage::hunt`).
        Whereabouts::Voyage(_)
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => {}
    }
    apply(captain, change);
    Ok(())
}

/// What an order would cost right now, for the price beside it: nothing for
/// a free one, `None` for one with no price or that would be refused for
/// anything but its price.
pub fn price(
    captain: &Captain,
    map: &HouseMap,
    order: DockOrder,
    today: NaiveDate,
) -> Option<Salvage> {
    match quote(captain, map, order, today) {
        Ok(quote) => quote.price,
        Err(_) => None,
    }
}

/// The most a system can be built up to.
pub fn level_cap(system: System) -> Level {
    match system {
        System::Guns | System::Shields => Level(8),
        System::Engines => Level(6),
        System::Scanner => Level(4),
        System::Medbay => Level(3),
    }
}

/// What a level costs, for each level it comes to.
fn level_price(system: System, level: Level) -> Salvage {
    let step = match system {
        System::Guns => 4,
        System::Shields => 5,
        System::Engines => 4,
        System::Scanner => 8,
        System::Medbay => 6,
    };
    // Dearer by the level twice over.
    let to = u32::from(level.0);
    let price = step * to * to.div_ceil(2);
    Salvage(match level >= DEAR_FROM {
        true => price * DEAR,
        false => price,
    })
}

/// The next point of power and its price; `None` at the most there is.
fn power_price(reactor: ShipPoints) -> Option<(ShipPoints, Salvage)> {
    let next = ShipPoints::new(reactor.get() + 1)?;
    let built = u32::from(reactor.get() - ShipPoints::START.get());
    Some((next, Salvage(FIRST_POWER_PRICE + POWER_PRICE_STEP * built)))
}

/// What it takes to have a ship built and fitted like this one, from nothing:
/// its power, every level of its systems, its guns and its parts at what they
/// cost new. The hull is left out: a bigger one is only room for these. A new
/// captain's ship is worth 87.
pub(in crate::app::atlas) fn worth(ship: &Ship) -> Salvage {
    let power = (ShipPoints::START.get()..ship.reactor.get())
        .filter_map(ShipPoints::new)
        .filter_map(power_price)
        .map(|(_, price)| price);
    let systems = [
        System::Guns,
        System::Shields,
        System::Engines,
        System::Scanner,
        System::Medbay,
    ];
    let levels = systems.into_iter().flat_map(|system| {
        let built = level(ship.systems, system).0;
        (1..=built).map(move |to| level_price(system, Level(to)))
    });
    let guns = ship.guns.iter().map(|gun| Item::Gun(*gun));
    let parts = ship.parts.iter().map(|part| Item::Part(*part));
    let fitted = guns.chain(parts).filter_map(store::worth);
    let all = power.chain(levels).chain(fitted);
    Salvage(all.map(|price| price.0).sum())
}

/// A captain who has just opened the atlas: `content::hulls::FIRST_SHIP`,
/// whole, with a full tank, docked at home.
pub fn new_captain(world: &World, me: CaptainId, today: NaiveDate) -> Captain {
    let design = FIRST_SHIP.design;
    let (high, low) = me.0.as_u64_pair();
    let mut dice = Dice::new(
        world.dice(Stream::Muster).next() ^ high ^ low,
        Stream::Muster,
    );
    let mut ship = Ship {
        design,
        hull: design.spec().hull,
        reactor: ShipPoints::START,
        systems: FIRST_SHIP.systems,
        guns: FIRST_SHIP.guns.to_vec(),
        parts: FIRST_SHIP.parts.to_vec(),
        crew: Vec::new(),
        tank: Fuel(0),
        spikes: FIRST_SHIP.spikes,
    };
    ship.tank = stowage::tank_size(&ship);
    for skill in FIRST_SHIP.crew {
        let hand = stowage::recruit(*skill, Practice::ABLE, &mut dice);
        stowage::take_aboard(&mut ship, hand);
    }
    Captain {
        bank: FIRST_PURSE,
        ship,
        locker: Vec::new(),
        designs: vec![design],
        whereabouts: Whereabouts::Docked { at: HOME },
        today: nothing_had(today),
        marks: 0,
        been: Vec::new(),
        rumours: Vec::new(),
    }
}

/// Whether this is still no more than the ship every captain starts with:
/// nothing built, nothing bought and nobody hired past the first crew.
pub(in crate::app::atlas) fn is_first_ship(ship: &Ship) -> bool {
    (ship.design, ship.reactor, ship.systems)
        == (FIRST_SHIP.design, ShipPoints::START, FIRST_SHIP.systems)
        && ship.guns.iter().all(|gun| FIRST_SHIP.guns.contains(gun))
        && ship.guns.len() <= FIRST_SHIP.guns.len()
        && ship
            .parts
            .iter()
            .all(|part| FIRST_SHIP.parts.contains(part))
        && ship.crew.len() <= FIRST_SHIP.crew.len()
}

fn nothing_had(day: NaiveDate) -> Today {
    Today {
        day,
        free_repair_used: false,
        free_tank_used: false,
        bought: Vec::new(),
        hunted: Vec::new(),
        tried: Vec::new(),
    }
}

/// What the captain has had of today's: nothing, if what is counted is
/// another day's.
pub(in crate::app::atlas) fn had(captain: &Captain, today: NaiveDate) -> Today {
    match captain.today.day == today {
        true => captain.today.clone(),
        false => {
            let mut fresh = nothing_had(today);
            // From a trip that went on past midnight.
            let tried = captain.today.tried.iter().copied();
            fresh.tried = tried.filter(|(on, _)| *on == today).collect();
            fresh
        }
    }
}

fn quote(
    captain: &Captain,
    map: &HouseMap,
    order: DockOrder,
    today: NaiveDate,
) -> Result<Quote, DockRefusal> {
    let at = match &captain.whereabouts {
        Whereabouts::Docked { at } => *at,
        Whereabouts::Voyage(voyage) => return quote_out(&captain.ship, voyage, order),
        Whereabouts::Expedition(_) | Whereabouts::Homeward(_) | Whereabouts::Adrift(_) => {
            return Err(DockRefusal::NotDocked);
        }
    };
    // From an outpost that has fallen a ship can leave and nothing else.
    if !matches!(order, DockOrder::MoveTo { .. }) && !outpost::is_base(map, at) {
        return Err(DockRefusal::NotABase);
    }
    let ship = &captain.ship;
    let spec = ship.design.spec();
    let had = had(captain, today);
    match order {
        DockOrder::MoveTo { base } => {
            if !outpost::is_base(map, base) {
                Err(DockRefusal::NotABase)
            } else if base == at {
                Err(DockRefusal::NothingToDo)
            } else if !outpost::can_move(map, at, base) {
                Err(DockRefusal::NoLitWay)
            } else {
                Ok(unpriced(Change::Move(base)))
            }
        }
        DockOrder::Repair => {
            let missing = u32::from(spec.hull.0.saturating_sub(ship.hull.0));
            let a_point = match outpost::level_at(map, at) {
                Some(OutpostLevel::Yard | OutpostLevel::Beacon) => HULL_PER_SALVAGE_AT_YARD,
                Some(OutpostLevel::Post) | None => HULL_PER_SALVAGE,
            };
            let free = !had.free_repair_used;
            needed(missing)?;
            Ok(priced(
                match free {
                    true => 0,
                    false => missing.div_ceil(a_point),
                },
                Change::Repair { free },
            ))
        }
        DockOrder::Refuel => {
            let missing = u32::from(stowage::tank_size(ship).0.saturating_sub(ship.tank.0));
            let free = !had.free_tank_used;
            needed(missing)?;
            Ok(priced(
                match free {
                    true => 0,
                    false => missing * FUEL_PRICE,
                },
                Change::Refuel { free },
            ))
        }
        // Never charged for: a captain whose crew is hurt is a captain who
        // is losing, and the medbay's worth is out there.
        DockOrder::Heal => match ship.crew.iter().all(|hand| hand.health >= Health::FULL) {
            true => Err(DockRefusal::NothingToDo),
            false => Ok(priced(0, Change::Heal)),
        },
        DockOrder::Fit { locker } => fit(ship, &captain.locker, locker),
        DockOrder::TakeOutGun { slot } => take_out_gun(ship, slot),
        DockOrder::TakeOutPart { slot } => take_out_part(ship, slot),
        DockOrder::SellSpare { locker } => {
            let locker = usize::from(locker);
            let item = captain.locker.get(locker).ok_or(DockRefusal::NoSuchThing)?;
            Ok(unpriced(Change::Sell {
                locker,
                pays: sells_for(*item),
            }))
        }
        DockOrder::Buy { ware: slot } => {
            let stock = store::stock(map, at, today).ok_or(DockRefusal::NoStore)?;
            let ware = stock
                .wares
                .into_iter()
                .nth(usize::from(slot.0))
                .ok_or(DockRefusal::NoSuchThing)?;
            let bought = had.bought.contains(&(at, slot));
            let mut price = ware.price;
            match &ware.good {
                Good::Item(_) => fresh(bought)?,
                // As often as they are asked for: a rack is filled in one go.
                Good::Spikes(_) => {
                    needed(u32::from(spec.spikes.0.saturating_sub(ship.spikes.0)))?;
                }
                // At home somebody always signs on to a ship that is short of
                // hands, for nothing and however often: a captain who lost
                // everybody and everything can go out again. Not a veteran.
                Good::Crew(_)
                    if at == HOME
                        && ship.crew.len() < FEWEST_CREW
                        && ware.price <= store::ABLE_WAGE =>
                {
                    price = Salvage(0);
                }
                Good::Crew(_) => {
                    fresh(bought)?;
                    if !stowage::has_berth(ship) {
                        return Err(DockRefusal::CrewFull);
                    }
                }
                Good::Design(design) => {
                    if captain.designs.contains(design) {
                        return Err(DockRefusal::Design);
                    }
                }
            }
            Ok(priced(
                price.0,
                Change::Buy {
                    base: at,
                    slot,
                    good: ware.good,
                },
            ))
        }
        DockOrder::UpgradeSystem(system) => {
            let to = Level(level(ship.systems, system).0.saturating_add(1));
            match to <= level_cap(system) {
                true => Ok(priced(level_price(system, to).0, Change::Level(system))),
                false => Err(DockRefusal::FullSize),
            }
        }
        DockOrder::UpgradeReactor => match power_price(ship.reactor) {
            Some((to, price)) => Ok(priced(price.0, Change::Power(to))),
            None => Err(DockRefusal::FullSize),
        },
        DockOrder::SwitchDesign(design) => {
            if design == ship.design || !captain.designs.contains(&design) {
                Err(DockRefusal::Design)
            } else if ship.crew.len() > usize::from(design.spec().crew_limit) {
                Err(DockRefusal::CrewFull)
            } else {
                Ok(unpriced(Change::Switch(design)))
            }
        }
        DockOrder::LetGo { crew } => {
            there(ship.crew.iter().any(|hand| hand.id == crew))?;
            match ship.crew.len() > FEWEST_CREW {
                true => Ok(unpriced(Change::LetGo(crew))),
                false => Err(DockRefusal::LastCrew),
            }
        }
    }
}

/// On a trip: what was found can be fitted on the spot and what is fitted
/// taken out, but not in the middle of something.
fn quote_out(ship: &Ship, voyage: &Voyage, order: DockOrder) -> Result<Quote, DockRefusal> {
    match voyage.now {
        Situation::Clear => {}
        Situation::Event { .. } | Situation::Fight { .. } => return Err(DockRefusal::NotDocked),
    }
    let loose = &voyage.cargo.items;
    let quote = match order {
        DockOrder::Fit { locker } => return fit(ship, loose, locker),
        DockOrder::TakeOutGun { slot } => take_out_gun(ship, slot)?,
        DockOrder::TakeOutPart { slot } => take_out_part(ship, slot)?,
        DockOrder::MoveTo { .. }
        | DockOrder::Repair
        | DockOrder::Refuel
        | DockOrder::Heal
        | DockOrder::SellSpare { .. }
        | DockOrder::Buy { .. }
        | DockOrder::UpgradeSystem(_)
        | DockOrder::UpgradeReactor
        | DockOrder::SwitchDesign(_)
        | DockOrder::LetGo { .. } => return Err(DockRefusal::NotDocked),
    };
    match loose.len() < usize::from(ship.design.spec().hold.items) {
        true => Ok(quote),
        false => Err(DockRefusal::NoFreeSlot),
    }
}

fn fit(ship: &Ship, loose: &[Item], place: u8) -> Result<Quote, DockRefusal> {
    let place = usize::from(place);
    let spec = ship.design.spec();
    let item = *loose.get(place).ok_or(DockRefusal::NoSuchThing)?;
    let is_signature = stations::price(item).is_some();
    if is_signature && ship.has_fitted(item) {
        return Err(DockRefusal::FittedAlready);
    }
    let (fitted, slots) = match item {
        Item::Gun(_) => (ship.guns.len(), spec.gun_slots),
        Item::Part(_) => (ship.parts.len(), spec.part_slots),
    };
    match fitted < usize::from(slots) {
        true => Ok(unpriced(Change::Fit { place })),
        false => Err(DockRefusal::NoFreeSlot),
    }
}

fn take_out_gun(ship: &Ship, slot: u8) -> Result<Quote, DockRefusal> {
    let slot = usize::from(slot);
    there(slot < ship.guns.len())?;
    Ok(unpriced(Change::TakeOutGun { slot }))
}

fn take_out_part(ship: &Ship, slot: u8) -> Result<Quote, DockRefusal> {
    let slot = usize::from(slot);
    there(slot < ship.parts.len())?;
    Ok(unpriced(Change::TakeOutPart { slot }))
}

fn priced(price: u32, change: Change) -> Quote {
    Quote {
        price: Some(Salvage(price)),
        change,
    }
}

fn unpriced(change: Change) -> Quote {
    Quote {
        price: None,
        change,
    }
}

fn needed(missing: u32) -> Result<(), DockRefusal> {
    match missing {
        0 => Err(DockRefusal::NothingToDo),
        _ => Ok(()),
    }
}

fn there(is: bool) -> Result<(), DockRefusal> {
    match is {
        true => Ok(()),
        false => Err(DockRefusal::NoSuchThing),
    }
}

fn fresh(bought: bool) -> Result<(), DockRefusal> {
    match bought {
        true => Err(DockRefusal::BoughtAlready),
        false => Ok(()),
    }
}

/// What a spare is sold for: half of what it costs new.
pub fn sells_for(item: Item) -> Salvage {
    Salvage(store::worth(item).unwrap_or(Salvage(0)).0 / 2)
}

fn apply(captain: &mut Captain, change: Change) {
    let ship = &mut captain.ship;
    let spec = ship.design.spec();
    match change {
        Change::Move(base) => captain.whereabouts = Whereabouts::Docked { at: base },
        Change::Repair { free } => {
            ship.hull = spec.hull;
            captain.today.free_repair_used |= free;
        }
        Change::Refuel { free } => {
            ship.tank = stowage::tank_size(ship);
            captain.today.free_tank_used |= free;
        }
        Change::Heal => {
            for hand in &mut ship.crew {
                hand.health = Health::FULL;
            }
        }
        Change::Fit { place } => {
            match loose(&mut captain.whereabouts, &mut captain.locker).remove(place) {
                Item::Gun(gun) => ship.guns.push(gun),
                Item::Part(part) => ship.parts.push(part),
            }
        }
        Change::TakeOutGun { slot } => {
            let gun = Item::Gun(ship.guns.remove(slot));
            loose(&mut captain.whereabouts, &mut captain.locker).push(gun);
        }
        Change::TakeOutPart { slot } => {
            let part = Item::Part(ship.parts.remove(slot));
            loose(&mut captain.whereabouts, &mut captain.locker).push(part);
            // The part may have been a tank.
            ship.tank = ship.tank.min(stowage::tank_size(ship));
        }
        Change::Sell { locker, pays } => {
            captain.locker.remove(locker);
            captain.bank = Salvage(captain.bank.0.saturating_add(pays.0));
        }
        Change::Buy { base, slot, good } => {
            match good {
                Good::Item(_) | Good::Crew(_) | Good::Design(_) => {
                    if !captain.today.bought.contains(&(base, slot)) {
                        captain.today.bought.push((base, slot));
                    }
                }
                Good::Spikes(_) => {}
            }
            match good {
                Good::Item(item) => captain.locker.push(item),
                Good::Spikes(spikes) => stowage::add_spikes(ship, spikes),
                Good::Crew(recruit) => stowage::take_aboard(ship, recruit),
                Good::Design(design) => captain.designs.push(design),
            }
        }
        Change::Level(system) => {
            let level = level_mut(&mut ship.systems, system);
            *level = Level(level.0 + 1);
        }
        Change::Power(to) => ship.reactor = to,
        Change::Switch(design) => switch(ship, &mut captain.locker, design),
        Change::LetGo(crew) => ship.crew.retain(|hand| hand.id != crew),
    }
}

/// Where things that are not fitted are: in the hold on a trip.
fn loose<'a>(whereabouts: &'a mut Whereabouts, locker: &'a mut Vec<Item>) -> &'a mut Vec<Item> {
    match whereabouts {
        Whereabouts::Voyage(voyage) => &mut voyage.cargo.items,
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => locker,
    }
}

/// Move everything into another hull. What it has no slot for goes to the
/// locker, and it is as battered as the one before it was: never less, so
/// going to and fro mends nothing, and never a wreck that was none.
fn switch(ship: &mut Ship, locker: &mut Vec<Item>, design: HullId) {
    let (old, new) = (ship.design.spec(), design.spec());
    let hull = u32::from(ship.hull.0) * u32::from(new.hull.0);
    ship.design = design;
    let least = ship.hull.min(HullPoints(1));
    ship.hull = HullPoints((hull / u32::from(old.hull.0)) as u16).max(least);
    let guns = usize::from(new.gun_slots).min(ship.guns.len());
    locker.extend(ship.guns.drain(guns..).map(Item::Gun));
    let parts = usize::from(new.part_slots).min(ship.parts.len());
    locker.extend(ship.parts.drain(parts..).map(Item::Part));
    ship.tank = ship.tank.min(stowage::tank_size(ship));
    ship.spikes = ship.spikes.min(new.spikes);
}

fn level(systems: SystemLevels, system: System) -> Level {
    let mut systems = systems;
    *level_mut(&mut systems, system)
}

fn level_mut(systems: &mut SystemLevels, system: System) -> &mut Level {
    match system {
        System::Guns => &mut systems.guns,
        System::Shields => &mut systems.shields,
        System::Engines => &mut systems.engines,
        System::Scanner => &mut systems.scanner,
        System::Medbay => &mut systems.medbay,
    }
}
