//! The trip flown by hand, from the launch to the dock, and every other way
//! a ship gets home. Pure: the captain and the map in, the captain changed
//! and the deeds out.
//!
//! Rules the types do not say:
//! - a sector is lit when what it holds is dealt with: a nest beaten, an
//!   event chosen (and its fight won), or at once when it is still. The
//!   captain who lights it finds its main site;
//! - jumping away from a fight, or the foe getting away, leaves the sector
//!   scouted and the ship where it came from (`Voyage::came_from`);
//! - a dim sector is crossed like any lit one, and its shade is fought by
//!   asking for it (`HelmOrder::Hold`). In one the dark took, the shade
//!   fights whoever jumps in, as a nest does. What a win pays goes by which
//!   of the two it began as, what it does to the map by the sector as it is
//!   when the fight ends;
//! - clearing a sector recovers every wreck in it, and so does coming to one
//!   that is lit, or to the source;
//! - until the house has its fix (`house::bearing`) the source is static: a
//!   ship can jump in, look at it and leave, on fuel as anywhere, and learns
//!   nothing (`Told::Static`);
//! - a ship with an empty tank that is not at a base is adrift as soon as
//!   nothing else is going on. That is always in the deeds; it is what the
//!   captain is told when a jump met nothing or a fight ended it, and else
//!   it stands beside what the order came to;
//! - the autopilot takes a ship home on half a jump of fuel a sector, so
//!   handing over is a way out only while there is some left;
//! - a wrecked ship with an empty hold is a `Deed::Wrecked` with no cargo:
//!   news, and no wreck on the map;
//! - a ship stands at a station once it is in its sector, the sector is lit
//!   and nothing else is going on. The first time, its keeper has a rumour
//!   for the captain;
//! - a base the dark cut off sends a ship home for nothing over as many hours
//!   as an expedition that far (`HelmOrder::TowHome`), fit to fly or not, so
//!   nobody has to fly the gap;
//! - a captain who left or lost one of the house's fights, a wave of a siege
//!   or a part of the Old Signal, has that one again the next day (UTC);
//! - no captain is ever anywhere with no order that leads out: with an empty
//!   tank a ship is at a base or adrift, also when its base falls under it
//!   (`base_fell`), and the safe choice of an event is always open;
//! - and no captain whose ship is at a base has to wait for tomorrow to
//!   leave it: a tow patches the hull, every way in leaves some fuel in the
//!   tank (`moor`), and home finds a crew for nothing (`dock`);
//! - in a finished world a ship can get home and nothing else, and nothing
//!   it does is a deed or pays.

use chrono::{DateTime, Utc};

use super::encounter;
use super::event::{self, Scene};
use super::hunt;
use super::model::{
    Adrift, Cargo, ChoiceId, Clock, Encounter, Expedition, Facing, HelmDone, HelmOrder,
    HelmRefusal, Homeward, Shade, SharedFight, Situation, Stakes, Told, Voyage, VoyageEnd,
};
use super::rumour::{self, Rumour};
use super::spoils::{self, Came};
use super::station;
use crate::app::atlas::base::{dock, outpost, stowage};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::signal::HEART_FOE;
use crate::app::atlas::expedition::{Flight, Fuel, Hours, RollSeed, Salvage, Survey};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, FightEnd, FightSetup};
use crate::app::atlas::house::bearing;
use crate::app::atlas::house::model::{Deed, HouseMap, WorldPhase};
use crate::app::atlas::house::siege;
use crate::app::atlas::house::signal::{self, Stand};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, HullPoints, SiegeId};
use crate::app::atlas::world::{Coord, Dice, Distance, HOME, Stream};

/// How long a ship adrift waits for its tow.
const TOW_AFTER: Hours = Hours(12);
/// One part in this many of the hull is there after a tow, and of the tank
/// after coming in to a base.
const PATCHED: u16 = 3;
const GIVEN: u8 = 3;
/// What lighting a sector puts back in the tank.
const JUMP_BACK: Fuel = Fuel(1);

/// Do what the captain asks. `luck` is drawn fresh for every call and used
/// only by the orders that start something: a launch, an expedition, a
/// shared fight. A refusal changes nothing.
pub fn act(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    order: HelmOrder,
    clock: Clock,
    luck: RollSeed,
) -> Result<HelmDone, HelmRefusal> {
    let knew = captain.rumours.clone();
    let (deeds, told) = match order {
        HelmOrder::Launch { from } => launch(captain, me, map, from, clock, luck)?,
        HelmOrder::Jump { to } => jump(captain, me, map, to)?,
        HelmOrder::Scan { at } => scan(captain, map, at)?,
        HelmOrder::Choose(choice) => choose(captain, me, map, choice)?,
        HelmOrder::OpenLock => open_lock(captain, map)?,
        HelmOrder::Dock => dock(captain, map)?,
        HelmOrder::HandOver => hand_over(captain, map, clock)?,
        HelmOrder::AbandonCargo => abandon_cargo(captain, map)?,
        HelmOrder::SendOut { id, target } => send_out(captain, map, id, target, clock, luck)?,
        HelmOrder::Defend { siege } => defend(captain, me, map, siege, clock, luck)?,
        HelmOrder::Hold => hold(captain, map, luck)?,
        HelmOrder::Face(facing) => face(captain, me, map, facing, clock, luck)?,
        HelmOrder::Buy { item } => buy(captain, me, map, item)?,
        HelmOrder::TowHome => tow_home(captain, map, clock)?,
    };
    Ok(finish(captain, me, map, clock, &knew, deeds, told))
}

/// The fight the ship is in has ended as `fight`: hull and crew come back to
/// the ship, and what was at stake is won or lost. `None` when the ship is
/// in no fight or `fight` has not ended.
pub fn fight_over(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    fight: &Fight,
    clock: Clock,
) -> Option<HelmDone> {
    let end = fight.end?;
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        return None;
    };
    let Situation::Fight { stakes, .. } = &voyage.now else {
        return None;
    };
    let stakes = *stakes;
    let at = voyage.at;
    let knew = captain.rumours.clone();
    let after = engine::aftermath(fight, &captain.ship);
    let before = std::mem::replace(&mut captain.ship, after);
    let ship = &mut captain.ship;
    let mut deeds: Vec<Deed> = before
        .crew
        .iter()
        .filter(|hand| fight.captain.lost.contains(&hand.id))
        .map(|hand| Deed::CrewLost {
            at,
            name: hand.name.clone(),
        })
        .collect();
    voyage.now = Situation::Clear;
    if let Some(one) = shared(stakes)
        && end != FightEnd::Won
    {
        let day = clock.now.date_naive();
        let tried = &mut captain.today.tried;
        tried.retain(|(on, _)| *on == day);
        tried.push((day, one));
    }
    let (gained, ended) = match end {
        FightEnd::Won => {
            let foe = fight.against;
            let mut came = won(map, me, stakes, voyage, ship, foe, clock.now);
            deeds.append(&mut came.deeds);
            if stakes == Stakes::Hunt {
                captain.today.hunted.push(at);
            }
            (came.gained, None)
        }
        FightEnd::Left | FightEnd::FoeLeft => {
            deeds.extend(left_dark(map, at, stakes));
            // There it stays if it leaves another fight from where it is now.
            voyage.at = voyage.came_from;
            (Cargo::EMPTY, None)
        }
        FightEnd::HullLost | FightEnd::CrewLost => {
            let by = fight.against;
            deeds.extend(left_dark(map, at, stakes));
            deeds.push(Deed::Wrecked {
                at,
                by,
                cargo: voyage.cargo.clone(),
            });
            let towed_to = outpost::shelter(map, voyage.from);
            captain.ship.hull = HullPoints(0);
            tow(captain, towed_to, Cargo::EMPTY);
            (Cargo::EMPTY, Some(VoyageEnd::Wrecked { at, by }))
        }
    };
    let told = Told::Fought { end, gained, ended };
    Some(finish(captain, me, map, clock, &knew, deeds, told))
}

/// Give fuel to the ship adrift where this one is, as much of it as fits,
/// and never the last of it: that would only swap the two.
pub fn pass_fuel(
    captain: &mut Captain,
    stranded: &mut Captain,
    phase: WorldPhase,
    to: CaptainId,
    fuel: Fuel,
) -> Result<HelmDone, HelmRefusal> {
    match phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => return Err(HelmRefusal::WorldClosed),
    }
    let Helm { ship, voyage, .. } = helm(captain)?;
    let Whereabouts::Adrift(adrift) = &stranded.whereabouts else {
        return Err(HelmRefusal::NobodyAdrift);
    };
    if adrift.voyage.at != voyage.at {
        return Err(HelmRefusal::NobodyAdrift);
    }
    if fuel == Fuel(0) || fuel >= ship.tank {
        return Err(HelmRefusal::NoFuel);
    }
    let resumed = adrift.voyage.clone();
    let had = stranded.ship.tank;
    stowage::fill_tank(&mut stranded.ship, fuel);
    let passed = Fuel(stranded.ship.tank.0.saturating_sub(had.0));
    stranded.whereabouts = Whereabouts::Voyage(Box::new(resumed));
    ship.tank = Fuel(ship.tank.0 - passed.0);
    Ok(HelmDone {
        deeds: vec![Deed::FuelPassed {
            at: voyage.at,
            to,
            fuel: passed,
        }],
        told: Told::FuelPassed { fuel: passed },
        heard: Vec::new(),
    })
}

/// Bring in a ship whose time has come: one on its way home on autopilot, or
/// one adrift whose tow is here. `None` when nothing is due. An expedition
/// lands by `expedition::land`.
///
/// It is not given the map: a base that has fallen since is for whoever
/// calls this to move the ship on from (`outpost::shelter`), as for every
/// docked captain.
pub fn come_home(captain: &mut Captain, now: DateTime<Utc>) -> Option<VoyageEnd> {
    match &captain.whereabouts {
        Whereabouts::Homeward(homeward) if homeward.lands_at <= now => {
            let (to, cargo) = (homeward.to, homeward.cargo.clone());
            Some(moor(captain, to, cargo))
        }
        Whereabouts::Adrift(adrift) if adrift.tow_at <= now => {
            let (from, cargo) = (adrift.voyage.from, spoils::half(&adrift.voyage.cargo));
            Some(tow(captain, from, cargo))
        }
        Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_)
        | Whereabouts::Docked { .. }
        | Whereabouts::Voyage(_)
        | Whereabouts::Expedition(_) => None,
    }
}

/// The base at `fallen` is none any more. A ship docked there is taken in at
/// home, and one that is out there by hand with an empty tank is adrift: at
/// the base it was not, and nothing else would ever come for it.
pub fn base_fell(
    captain: &mut Captain,
    map: &HouseMap,
    fallen: Coord,
    clock: Clock,
) -> Option<Deed> {
    if let Whereabouts::Docked { at } = &mut captain.whereabouts
        && *at == fallen
    {
        *at = outpost::shelter(map, fallen);
    }
    run_dry(captain, map, clock).map(|at| Deed::WentAdrift { at })
}

/// Towed in to `at`, with what is left of the cargo. The hull is patched for
/// nothing to a third of what it was built with, if it is worse than that.
fn tow(captain: &mut Captain, at: Coord, cargo: Cargo) -> VoyageEnd {
    let ship = &mut captain.ship;
    let patched = HullPoints(ship.design.spec().hull.0.div_ceil(PATCHED));
    ship.hull = ship.hull.max(patched);
    moor(captain, at, cargo)
}

/// Dock at `at` and bank `cargo`. Whoever comes in with less than a third of
/// a tank is given that much, so no ship lies at a base that cannot leave it.
pub(super) fn moor(captain: &mut Captain, at: Coord, cargo: Cargo) -> VoyageEnd {
    captain.bank = Salvage(captain.bank.0.saturating_add(cargo.salvage.0));
    captain.locker.extend(cargo.items.iter().copied());
    captain.whereabouts = Whereabouts::Docked { at };
    let ship = &mut captain.ship;
    let given = Fuel(stowage::tank_size(ship).0.div_ceil(GIVEN));
    ship.tank = ship.tank.max(given);
    VoyageEnd::Docked { at, banked: cargo }
}

/// What one order does: the deeds, and what the captain is told.
type Done = Result<(Vec<Deed>, Told), HelmRefusal>;

/// A captain with the ship out and in their own hands.
struct Helm<'a> {
    ship: &'a mut Ship,
    designs: &'a mut Vec<HullId>,
    rumours: &'a mut Vec<Rumour>,
    voyage: &'a mut Voyage,
}

/// The helm of a ship with nothing going on.
fn helm(captain: &mut Captain) -> Result<Helm<'_>, HelmRefusal> {
    let voyage = match &mut captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage,
        Whereabouts::Adrift(_) => return Err(HelmRefusal::NoFuel),
        Whereabouts::Docked { .. } | Whereabouts::Expedition(_) | Whereabouts::Homeward(_) => {
            return Err(HelmRefusal::NotOut);
        }
    };
    match voyage.now {
        Situation::Clear => Ok(Helm {
            ship: &mut captain.ship,
            designs: &mut captain.designs,
            rumours: &mut captain.rumours,
            voyage,
        }),
        Situation::Event { .. } | Situation::Fight { .. } => Err(HelmRefusal::Busy),
    }
}

/// The base a ship is docked at, if it is fit to leave it.
fn ready(captain: &Captain) -> Result<Coord, HelmRefusal> {
    let Whereabouts::Docked { at } = captain.whereabouts else {
        return Err(HelmRefusal::NotDocked);
    };
    if captain.ship.hull == HullPoints(0) {
        Err(HelmRefusal::NeedsRepair)
    } else if captain.ship.crew.is_empty() {
        Err(HelmRefusal::NoCrew)
    } else {
        Ok(at)
    }
}

fn open(map: &HouseMap) -> Result<(), HelmRefusal> {
    match map.phase {
        WorldPhase::Open => Ok(()),
        WorldPhase::Closed { .. } => Err(HelmRefusal::WorldClosed),
    }
}

fn launch(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    from: Coord,
    clock: Clock,
    luck: RollSeed,
) -> Done {
    open(map)?;
    let docked = ready(captain)?;
    if !outpost::is_base(map, from) {
        return Err(HelmRefusal::NotABase { at: from });
    }
    if !outpost::reaches(map, docked, from) {
        return Err(HelmRefusal::NoLitWay { to: from });
    }
    if captain.ship.tank == Fuel(0) {
        return Err(HelmRefusal::NoFuel);
    }
    let mut voyage = leave(from, clock, luck);
    let came = spoils::recover(map, me, from, &captain.ship, &mut voyage.cargo);
    captain.whereabouts = Whereabouts::Voyage(Box::new(voyage));
    captain.today = dock::had(captain, clock.now.date_naive());
    Ok((came.deeds, Told::Launched))
}

/// A trip that has not gone anywhere yet.
fn leave(from: Coord, clock: Clock, luck: RollSeed) -> Voyage {
    Voyage {
        from,
        at: from,
        came_from: from,
        cargo: Cargo::EMPTY,
        now: Situation::Clear,
        lit: Vec::new(),
        launched_at: clock.now,
        dice: Dice::new(luck.0, Stream::Voyage),
    }
}

fn jump(captain: &mut Captain, me: CaptainId, map: &HouseMap, to: Coord) -> Done {
    open(map)?;
    let hunt = hunt::waiting(map, me, captain, to);
    let Helm { ship, voyage, .. } = helm(captain)?;
    if voyage.at.distance(to) != Distance(1) {
        return Err(HelmRefusal::NotBeside { to });
    }
    burn(ship, Fuel(1))?;
    voyage.came_from = voyage.at;
    voyage.at = to;
    if let Some(hunt) = hunt {
        let luck = RollSeed(voyage.dice.next());
        voyage.now = fight(ship, hunt.foe, hunt.condition, luck, Stakes::Hunt);
        return Ok((Vec::new(), Told::Faced { foe: hunt.foe }));
    }
    if map.chart.is_lit(to) {
        let came = spoils::recover(map, me, to, ship, &mut voyage.cargo);
        return Ok((came.deeds, Told::Arrived { met: None }));
    }
    // What it held is gone since the house was there.
    if let Some(shade) = encounter::shade(map, to) {
        let foe = shade.foe;
        if voyage.dice.chance(stowage::map_parts(ship).slips_past) {
            return Ok((Vec::new(), Told::SlippedPast { foe }));
        }
        let luck = RollSeed(voyage.dice.next());
        voyage.now = fight(ship, foe, shade.condition, luck, Stakes::TakeBack);
        return Ok((Vec::new(), Told::Faced { foe }));
    }
    let holds = encounter::holds(&map.world, to);
    let met = Some(holds.encounter);
    match holds.encounter {
        Encounter::Nest(foe) => {
            if voyage.dice.chance(stowage::map_parts(ship).slips_past) {
                return Ok((Vec::new(), Told::SlippedPast { foe }));
            }
            let luck = RollSeed(voyage.dice.next());
            voyage.now = fight(ship, foe, holds.condition, luck, Stakes::Nest);
            Ok((Vec::new(), Told::Arrived { met }))
        }
        Encounter::Event(event) => {
            voyage.now = Situation::Event { event };
            Ok((Vec::new(), Told::Arrived { met }))
        }
        Encounter::Still => {
            let came = light(map, me, ship, voyage);
            Ok((came.deeds, Told::Arrived { met }))
        }
        Encounter::OldSignal => {
            let mut deeds: Vec<Deed> = event::scouted(map, to).into_iter().collect();
            deeds.extend(spoils::recover(map, me, to, ship, &mut voyage.cargo).deeds);
            let told = match encounter::is_static(map, to) {
                true => Told::Static,
                false => Told::Arrived { met },
            };
            Ok((deeds, told))
        }
    }
}

/// Take `fuel` out of the tank, or say there is not enough.
fn burn(ship: &mut Ship, fuel: Fuel) -> Result<(), HelmRefusal> {
    match ship.tank >= fuel {
        true => {
            ship.tank = Fuel(ship.tank.0 - fuel.0);
            Ok(())
        }
        false => Err(HelmRefusal::NoFuel),
    }
}

/// What the ship is in is dealt with (`spoils::clear`), and the trip
/// remembers that it lit it. A sector just lit gives the jump into it back:
/// a trip ends when the hull or the nerve gives out, and the tank is for the
/// way there and home.
fn light(map: &HouseMap, me: CaptainId, ship: &mut Ship, voyage: &mut Voyage) -> Came {
    let at = voyage.at;
    let came = spoils::clear(map, me, at, ship, &mut voyage.cargo);
    if came.deeds.iter().any(|deed| lights(deed, at)) {
        voyage.lit.push(at);
        stowage::fill_tank(ship, JUMP_BACK);
    }
    came
}

/// Whether a sector that was dark is lit by this.
fn lights(deed: &Deed, at: Coord) -> bool {
    *deed == Deed::Lit { at } || *deed == Deed::TakenBack { at }
}

fn fight(
    ship: &Ship,
    foe: FoeId,
    condition: Option<ConditionId>,
    luck: RollSeed,
    stakes: Stakes,
) -> Situation {
    Situation::Fight {
        fight: Box::new(engine::start(&FightSetup {
            ship: ship.clone(),
            foe,
            condition,
            luck,
        })),
        stakes,
    }
}

fn scan(captain: &mut Captain, map: &HouseMap, at: Coord) -> Done {
    open(map)?;
    let Helm { ship, voyage, .. } = helm(captain)?;
    if at == voyage.at {
        // Whether both are found is on the map; whether there is one more is
        // not, so an empty sector is searched like any other.
        if at == HOME || spoils::next_hidden(map, at).is_none() {
            return Err(HelmRefusal::NothingToScan);
        }
        burn(ship, Fuel(1))?;
        let (site, came) = spoils::search(map, at, ship, &mut voyage.cargo, &mut voyage.dice);
        return Ok((came.deeds, Told::Searched { site }));
    }
    if voyage.at.distance(at) != Distance(1) {
        return Err(HelmRefusal::NotBeside { to: at });
    }
    let scouted = event::scouted(map, at);
    let is_static = encounter::is_static(map, at);
    if scouted.is_none() && !is_static {
        return Err(HelmRefusal::NothingToScan);
    }
    let needs = encounter::scan_needs(encounter::tier(&map.world, at));
    if stowage::scanner(ship) < needs {
        return Err(HelmRefusal::WeakScanner { needs });
    }
    if !outpost::under_beacon(map, at) {
        burn(ship, Fuel(1))?;
    }
    let told = match is_static {
        true => Told::Static,
        false => Told::Scanned(encounter::holds(&map.world, at)),
    };
    Ok((scouted.into_iter().collect(), told))
}

fn choose(captain: &mut Captain, me: CaptainId, map: &HouseMap, choice: ChoiceId) -> Done {
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        return Err(HelmRefusal::NotOut);
    };
    let Situation::Event { event } = voyage.now else {
        return Err(HelmRefusal::NoSuchChoice);
    };
    let ship = &mut captain.ship;
    let is_gone = match (map.phase, map.chart.survey(voyage.at)) {
        (WorldPhase::Open, Survey::Dark | Survey::Scouted) => false,
        (WorldPhase::Open, Survey::Lit { .. } | Survey::Taken { .. })
        | (WorldPhase::Closed { .. }, _) => true,
    };
    if is_gone {
        voyage.now = Situation::Clear;
        // What lies in a lit sector is there for whoever comes, all the same.
        // One the dark took since gives nothing up but to a fight.
        let came = match map.chart.is_lit(voyage.at) {
            true => spoils::clear(map, me, voyage.at, ship, &mut voyage.cargo),
            false => Came::nothing(),
        };
        return Ok((came.deeds, Told::EventGone));
    }
    let Some(outcome) = event::outcome(event, choice, ship, &voyage.cargo, &mut voyage.dice) else {
        return Err(HelmRefusal::NoSuchChoice);
    };
    let (mut came, foe) = event::apply(
        outcome.effects,
        &mut Scene {
            map,
            at: voyage.at,
            ship,
            designs: &mut captain.designs,
            rumours: &mut captain.rumours,
            cargo: &mut voyage.cargo,
            dice: &mut voyage.dice,
        },
    );
    match foe {
        Some(foe) => {
            let condition = encounter::holds(&map.world, voyage.at).condition;
            let luck = RollSeed(voyage.dice.next());
            voyage.now = fight(ship, foe, condition, luck, Stakes::Event { event });
        }
        None => {
            voyage.now = Situation::Clear;
            came.add(light(map, me, ship, voyage));
        }
    }
    Ok((
        came.deeds,
        Told::Chosen {
            text: outcome.text,
            gained: came.gained,
        },
    ))
}

fn open_lock(captain: &mut Captain, map: &HouseMap) -> Done {
    open(map)?;
    let Helm {
        ship,
        designs,
        rumours,
        voyage,
    } = helm(captain)?;
    let at = voyage.at;
    let Some(lock) = encounter::shut(map, at) else {
        return Err(HelmRefusal::NoLock);
    };
    if !event::meets(ship, lock.spec().needs) {
        return Err(HelmRefusal::LockWants(lock));
    }
    // No lock has a fight in it.
    let (came, _) = event::apply(
        lock.spec().inside,
        &mut Scene {
            map,
            at,
            ship,
            designs,
            rumours,
            cargo: &mut voyage.cargo,
            dice: &mut voyage.dice,
        },
    );
    let mut deeds = vec![Deed::LockOpened { at, lock }];
    deeds.extend(came.deeds);
    Ok((
        deeds,
        Told::Unlocked {
            lock,
            gained: came.gained,
        },
    ))
}

fn dock(captain: &mut Captain, map: &HouseMap) -> Done {
    let Helm { voyage, .. } = helm(captain)?;
    let at = voyage.at;
    if !outpost::is_base(map, at) {
        return Err(HelmRefusal::NotABase { at });
    }
    let cargo = voyage.cargo.clone();
    Ok((Vec::new(), Told::Ended(moor(captain, at, cargo))))
}

fn hand_over(captain: &mut Captain, map: &HouseMap, clock: Clock) -> Done {
    let Helm { ship, voyage, .. } = helm(captain)?;
    if outpost::is_base(map, voyage.at) {
        return dock(captain, map);
    }
    let (to, distance) = outpost::bases(map).nearest(voyage.at);
    match map.phase {
        WorldPhase::Open => burn(ship, Fuel(distance.0.div_ceil(2)))?,
        // Nobody is left out there with a tank too low to come back on.
        WorldPhase::Closed { .. } => {}
    }
    let lands_at = after(clock, Flight::over(distance).hours_home());
    let homeward = Homeward {
        to,
        from: voyage.at,
        cargo: voyage.cargo.clone(),
        left_at: clock.now,
        lands_at,
    };
    captain.whereabouts = Whereabouts::Homeward(homeward);
    Ok((Vec::new(), Told::HandedOver { lands_at }))
}

fn abandon_cargo(captain: &mut Captain, map: &HouseMap) -> Done {
    let Whereabouts::Adrift(adrift) = &captain.whereabouts else {
        return Err(HelmRefusal::NotAdrift);
    };
    let home = outpost::shelter(map, adrift.voyage.from);
    Ok((Vec::new(), Told::Ended(tow(captain, home, Cargo::EMPTY))))
}

fn send_out(
    captain: &mut Captain,
    map: &HouseMap,
    id: ExpeditionId,
    target: Coord,
    clock: Clock,
    luck: RollSeed,
) -> Done {
    open(map)?;
    let from = ready(captain)?;
    if !outpost::is_base(map, from) {
        return Err(HelmRefusal::NotABase { at: from });
    }
    if outpost::is_base(map, target) {
        return Err(HelmRefusal::NothingThere);
    }
    let distance = from.distance(target);
    let tank = captain.ship.tank;
    if tank < Fuel(distance.0) {
        return Err(HelmRefusal::OutOfRange { distance, tank });
    }
    captain.ship.tank = Fuel(tank.0 - distance.0);
    let lands_at = after(clock, Flight::over(distance).hours());
    captain.whereabouts = Whereabouts::Expedition(Expedition {
        id,
        from,
        target,
        luck,
        left_at: clock.now,
        lands_at,
    });
    Ok((Vec::new(), Told::SentOut { lands_at }))
}

fn defend(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    id: SiegeId,
    clock: Clock,
    luck: RollSeed,
) -> Done {
    open(map)?;
    let at = match &captain.whereabouts {
        Whereabouts::Docked { .. } => ready(captain)?,
        Whereabouts::Voyage(_)
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => helm(captain)?.voyage.at,
    };
    let siege = map
        .sieges
        .iter()
        .find(|siege| siege.id == id && siege.at == at && siege::goes_on(siege, clock.now))
        .ok_or(HelmRefusal::NoSiege)?;
    if siege.won_by.contains(&me) {
        return Err(HelmRefusal::AlreadyWon);
    }
    untried(captain, SharedFight::Siege { siege: id }, clock)?;
    if let Whereabouts::Docked { at } = captain.whereabouts {
        captain.whereabouts = Whereabouts::Voyage(Box::new(leave(at, clock, luck)));
        captain.today = dock::had(captain, clock.now.date_naive());
    }
    let Helm { ship, voyage, .. } = helm(captain)?;
    // The outpost's own sector is lit, so no storm bends it.
    let condition = encounter::sheltered(at);
    let stakes = Stakes::Siege { siege: id };
    voyage.now = fight(ship, siege.foe, condition, luck, stakes);
    Ok((Vec::new(), Told::Faced { foe: siege.foe }))
}

fn hold(captain: &mut Captain, map: &HouseMap, luck: RollSeed) -> Done {
    open(map)?;
    let Helm { ship, voyage, .. } = helm(captain)?;
    let shade = match map.chart.is_dim(voyage.at) {
        true => encounter::shade(map, voyage.at),
        false => None,
    };
    let Shade { foe, condition } = shade.ok_or(HelmRefusal::NotDim)?;
    voyage.now = fight(ship, foe, condition, luck, Stakes::Hold);
    Ok((Vec::new(), Told::Faced { foe }))
}

fn face(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    facing: Facing,
    clock: Clock,
    luck: RollSeed,
) -> Done {
    open(map)?;
    let (foe, stakes, shared) = match facing {
        Facing::Voice(voice) => (
            voice.foe(),
            Stakes::Voice { voice },
            SharedFight::Voice { voice },
        ),
        Facing::Heart => (HEART_FOE, Stakes::Heart, SharedFight::Heart),
    };
    let at = helm(captain)?.voyage.at;
    if !map.world.is_source(at) {
        return Err(HelmRefusal::NothingThere);
    }
    if encounter::is_static(map, at) {
        return Err(HelmRefusal::NoFix);
    }
    match signal::stands(&map.signal, me, facing, map.active, clock.now) {
        Stand::Sings => {}
        Stand::Won => return Err(HelmRefusal::AlreadyWon),
        Stand::Not => return Err(HelmRefusal::NotSinging),
    }
    untried(captain, shared, clock)?;
    let condition = encounter::holds(&map.world, at).condition;
    let Helm { ship, voyage, .. } = helm(captain)?;
    voyage.now = fight(ship, foe, condition, luck, stakes);
    Ok((Vec::new(), Told::Faced { foe }))
}

fn buy(captain: &mut Captain, me: CaptainId, map: &HouseMap, item: Item) -> Done {
    open(map)?;
    let have = captain.bank;
    let is_in_locker = captain.locker.contains(&item);
    let mut theirs = map.wrecks.iter().filter(|lost| lost.owner == Some(me));
    let is_in_a_wreck = theirs.any(|lost| lost.wreck.cargo.items.contains(&item));
    let Helm { ship, voyage, .. } = helm(captain)?;
    let station = station::open_at(map, voyage.at).ok_or(HelmRefusal::NoStation)?;
    let mut keeps = station.spec().keeps.iter();
    let kept = keeps
        .find(|kept| kept.item == item)
        .ok_or(HelmRefusal::NotKept)?;
    let is_aboard = ship.has_fitted(item) || voyage.cargo.items.contains(&item);
    if is_aboard || is_in_locker || is_in_a_wreck {
        return Err(HelmRefusal::HaveOne);
    }
    let price = kept.price;
    if have < price {
        return Err(HelmRefusal::NotEnoughSalvage { cost: price, have });
    }
    let loose = &mut voyage.cargo.items;
    if loose.len() >= usize::from(spoils::hold(ship).items) {
        return Err(HelmRefusal::HoldFull);
    }
    loose.push(item);
    captain.bank = Salvage(have.0 - price.0);
    Ok((Vec::new(), Told::Bought { item, price }))
}

fn tow_home(captain: &mut Captain, map: &HouseMap, clock: Clock) -> Done {
    let Whereabouts::Docked { at } = captain.whereabouts else {
        return Err(HelmRefusal::NotDocked);
    };
    if outpost::can_move(map, at, HOME) {
        return Err(HelmRefusal::RoadHome);
    }
    let lands_at = after(clock, Flight::over(at.distance(HOME)).hours());
    captain.whereabouts = Whereabouts::Homeward(Homeward {
        to: HOME,
        from: at,
        cargo: Cargo::EMPTY,
        left_at: clock.now,
        lands_at,
    });
    Ok((Vec::new(), Told::Towed { lands_at }))
}

/// The fight of the house's that this is one captain's part in.
fn shared(stakes: Stakes) -> Option<SharedFight> {
    match stakes {
        Stakes::Siege { siege } => Some(SharedFight::Siege { siege }),
        Stakes::Voice { voice } => Some(SharedFight::Voice { voice }),
        Stakes::Heart => Some(SharedFight::Heart),
        Stakes::Nest | Stakes::Event { .. } | Stakes::Hunt | Stakes::Hold | Stakes::TakeBack => {
            None
        }
    }
}

/// One of those is fought once a day by a captain who does not win it.
fn untried(captain: &Captain, one: SharedFight, clock: Clock) -> Result<(), HelmRefusal> {
    let today = (clock.now.date_naive(), one);
    match captain.today.tried.contains(&today) {
        true => Err(HelmRefusal::TriedToday),
        false => Ok(()),
    }
}

/// What a fight won was for. A win that comes too late, against a siege
/// that is over or a voice gone silent, still leaves its loot. In a finished
/// world there is nothing to win.
fn won(
    map: &HouseMap,
    me: CaptainId,
    stakes: Stakes,
    voyage: &mut Voyage,
    ship: &mut Ship,
    foe: FoeId,
    now: DateTime<Utc>,
) -> Came {
    match map.phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => return Came::nothing(),
    }
    let at = voyage.at;
    let stands = |what| signal::stands(&map.signal, me, what, map.active, now);
    let mut came = Came::nothing();
    let (cargo, dice) = (&mut voyage.cargo, &mut voyage.dice);
    came.gained = match stakes {
        Stakes::Hunt | Stakes::Hold => spoils::trophy(map, at, foe, ship, cargo, dice),
        Stakes::Nest
        | Stakes::Event { .. }
        | Stakes::TakeBack
        | Stakes::Siege { .. }
        | Stakes::Voice { .. }
        | Stakes::Heart => spoils::loot(map, at, foe, ship, cargo, dice),
    };
    match stakes {
        Stakes::Hunt => came.add(spoils::recover(map, me, at, ship, &mut voyage.cargo)),
        Stakes::Hold => came.add(spoils::keep(map, me, at, ship, &mut voyage.cargo)),
        Stakes::Nest | Stakes::Event { .. } | Stakes::TakeBack => {
            came.add(light(map, me, ship, voyage))
        }
        Stakes::Siege { siege } => {
            let counts = map
                .sieges
                .iter()
                .any(|on| on.id == siege && siege::goes_on(on, now) && !on.won_by.contains(&me));
            if counts {
                came.deeds.push(Deed::WaveBeaten { siege, at });
            }
            came.add(spoils::recover(map, me, at, ship, &mut voyage.cargo));
        }
        Stakes::Voice { voice } => match stands(Facing::Voice(voice)) {
            Stand::Sings => came.deeds.push(Deed::VoiceBeaten { voice }),
            Stand::Won | Stand::Not => {}
        },
        Stakes::Heart => match stands(Facing::Heart) {
            Stand::Sings => {
                came.deeds.push(Deed::HeartBeaten);
                if signal::falls_to_next(&map.signal, map.active, now) {
                    came.add(light(map, me, ship, voyage));
                }
            }
            Stand::Won | Stand::Not => {}
        },
    }
    came
}

/// What the house learns of a sector whose fight was not won.
fn left_dark(map: &HouseMap, at: Coord, stakes: Stakes) -> Option<Deed> {
    match stakes {
        Stakes::Nest | Stakes::Event { .. } => event::scouted(map, at),
        // Where a shade is, it is known.
        Stakes::Siege { .. }
        | Stakes::Hunt
        | Stakes::Hold
        | Stakes::TakeBack
        | Stakes::Voice { .. }
        | Stakes::Heart => None,
    }
}

/// The end of every order: new ground past the wall gives its bearing, what
/// there was to hear is heard, a ship left with an empty tank is adrift, and in
/// a finished world nothing is a deed.
fn finish(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    clock: Clock,
    knew: &[Rumour],
    mut deeds: Vec<Deed>,
    told: Told,
) -> HelmDone {
    match map.phase {
        WorldPhase::Open => {
            deeds.extend(bearing::taken(map, &deeds, clock.now.date_naive()));
            listen(captain, me, map, &deeds);
        }
        WorldPhase::Closed { .. } => {}
    }
    let told = match run_dry(captain, map, clock) {
        None => told,
        Some(at) => {
            deeds.push(Deed::WentAdrift { at });
            match told {
                Told::Arrived { met: None } => Told::Ended(VoyageEnd::Adrift { at }),
                Told::Fought {
                    end,
                    gained,
                    ended: None,
                } => Told::Fought {
                    end,
                    gained,
                    ended: Some(VoyageEnd::Adrift { at }),
                },
                told => told,
            }
        }
    };
    match map.phase {
        WorldPhase::Open => {}
        WorldPhase::Closed { .. } => deeds.clear(),
    }
    HelmDone {
        deeds,
        told,
        heard: rumour::news(knew, &captain.rumours),
    }
}

/// Read the logs of the wrecks an order brought in, and call on the keeper
/// of the station the ship has come to stand at.
fn listen(captain: &mut Captain, me: CaptainId, map: &HouseMap, deeds: &[Deed]) {
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        return;
    };
    let (at, dice) = (voyage.at, &mut voyage.dice);
    rumour::read_logs(&mut captain.rumours, map, me, deeds, at, dice);
    match voyage.now {
        Situation::Clear => {}
        Situation::Event { .. } | Situation::Fight { .. } => return,
    }
    // The map is as it was before the order.
    let is_lit = map.chart.is_lit(at) || deeds.iter().any(|deed| lights(deed, at));
    if let Some(station) = map.world.station(at)
        && is_lit
        && !captain.been.contains(&station)
    {
        captain.been.push(station);
        rumour::hear(&mut captain.rumours, map, at, dice);
    }
}

/// Set a ship adrift that has no fuel, no base and nothing else going on.
fn run_dry(captain: &mut Captain, map: &HouseMap, clock: Clock) -> Option<Coord> {
    if captain.ship.tank > Fuel(0) {
        return None;
    }
    let voyage = match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage,
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => return None,
    };
    let at = voyage.at;
    match voyage.now {
        Situation::Clear if !outpost::is_base(map, at) => {}
        Situation::Clear | Situation::Event { .. } | Situation::Fight { .. } => return None,
    }
    captain.whereabouts = Whereabouts::Adrift(Adrift {
        voyage: (**voyage).clone(),
        since: clock.now,
        tow_at: after(clock, TOW_AFTER),
    });
    Some(at)
}

fn after(clock: Clock, hours: Hours) -> DateTime<Utc> {
    clock.now + clock.hour * hours.0
}
