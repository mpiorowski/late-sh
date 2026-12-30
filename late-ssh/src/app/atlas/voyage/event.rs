//! The event engine: which choices a ship has, and what one does. Pure.
//!
//! Resolving a choice and the effects of an opened lock are private to
//! `voyage/`: `flight::act` is the way in.

use super::encounter;
use super::model::{Cargo, ChoiceId};
use super::rumour::{self, Rumour};
use super::spoils::{self, Came};
use crate::app::atlas::base::stowage;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{Choice, Effect, EventFoe, EventOutcome, Requirement};
use crate::app::atlas::expedition::{Fuel, Salvage, Survey};
use crate::app::atlas::house::model::{Deed, HouseMap};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Item, Practice, Ship};
use crate::app::atlas::unit::{Health, HullPoints};
use crate::app::atlas::world::{Coord, Dice};

/// What a design is worth to a captain who has it already.
const DESIGN_AGAIN: Salvage = Salvage(40);

/// What a ship is short of for a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    Needs(Requirement),
    /// What it costs, in the hold.
    Salvage(Salvage),
    /// What it costs, in the tank.
    Fuel(Fuel),
}

/// One thing a choice takes, whatever comes of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Price {
    Fuel(Fuel),
    Salvage(Salvage),
    Hull(HullPoints),
    /// Somebody of the crew, picked by luck.
    HurtHand,
}

/// Why this ship cannot take a bold choice, if it cannot.
pub fn lack(choice: &Choice, ship: &Ship, cargo: &Cargo) -> Option<Lack> {
    if let Some(needs) = choice.needs.filter(|needs| !meets(ship, *needs)) {
        return Some(Lack::Needs(needs));
    }
    let salvage = costs(choice.outcomes, lost_salvage).max();
    let fuel = costs(choice.outcomes, lost_fuel).max();
    let salvage = salvage.filter(|cost| cargo.salvage < *cost);
    let fuel = fuel.filter(|cost| ship.tank < *cost);
    salvage.map(Lack::Salvage).or(fuel.map(Lack::Fuel))
}

/// What a choice takes however it turns out: of each thing the least that is
/// sure. A ship is asked to have the most (`lack`), so the two differ where
/// one outcome takes more than another.
pub(in crate::app::atlas) fn sure_prices(outcomes: &[EventOutcome]) -> Vec<Price> {
    let fuel = costs(outcomes, lost_fuel).min().map(Price::Fuel);
    let salvage = costs(outcomes, lost_salvage).min().map(Price::Salvage);
    let hull = costs(outcomes, lost_hull).min().map(Price::Hull);
    let hurt = costs(outcomes, lost_health).min().map(|_| Price::HurtHand);
    [fuel, salvage, hull, hurt].into_iter().flatten().collect()
}

/// What each outcome takes of one thing, if every one of them takes some.
/// What only some take is bad luck, and no price: then there is nothing here.
fn costs<T: Ord>(
    outcomes: &[EventOutcome],
    takes: fn(&Effect) -> Option<T>,
) -> impl Iterator<Item = T> {
    let each: Option<Vec<T>> = outcomes
        .iter()
        .map(|outcome| outcome.effects.iter().filter_map(takes).max())
        .collect();
    each.into_iter().flatten()
}

fn lost_salvage(effect: &Effect) -> Option<Salvage> {
    if let Effect::LoseSalvage(salvage) = effect {
        Some(*salvage)
    } else {
        None
    }
}

fn lost_fuel(effect: &Effect) -> Option<Fuel> {
    if let Effect::LoseFuel(fuel) = effect {
        Some(*fuel)
    } else {
        None
    }
}

fn lost_hull(effect: &Effect) -> Option<HullPoints> {
    if let Effect::Damage(hull) = effect {
        Some(*hull)
    } else {
        None
    }
}

fn lost_health(effect: &Effect) -> Option<Health> {
    if let Effect::HurtCrew(health) = effect {
        Some(*health)
    } else {
        None
    }
}

/// The choices open to this ship with `cargo` aboard, in order, the safe one
/// last.
pub fn choices(event: EventId, ship: &Ship, cargo: &Cargo) -> Vec<ChoiceId> {
    let bold = event
        .spec()
        .bold
        .iter()
        .zip(0..)
        .filter(|(choice, _)| lack(choice, ship, cargo).is_none())
        .map(|(_, place)| ChoiceId::Bold(place));
    bold.chain([ChoiceId::Safe]).collect()
}

/// Whether a ship has what a choice or a lock asks for.
pub fn meets(ship: &Ship, needs: Requirement) -> bool {
    match needs {
        Requirement::Part(part) => ship.parts.contains(&part),
        Requirement::System { system, at_least } => {
            let built = match system {
                System::Guns => ship.systems.guns,
                System::Shields => ship.systems.shields,
                System::Engines => ship.systems.engines,
                // As far as it looks, a part's level included.
                System::Scanner => stowage::scanner(ship),
                System::Medbay => ship.systems.medbay,
            };
            built >= at_least
        }
        Requirement::Crew { skill, at_least } => ship
            .crew
            .iter()
            .any(|hand| hand.skills.practice(skill).mastery() >= at_least),
    }
}

/// How a choice turns out: one of its outcomes, by their weights. `None`
/// when the choice is not open to this ship.
pub(super) fn outcome(
    event: EventId,
    choice: ChoiceId,
    ship: &Ship,
    cargo: &Cargo,
    dice: &mut Dice,
) -> Option<&'static EventOutcome> {
    if !choices(event, ship, cargo).contains(&choice) {
        return None;
    }
    let outcomes = match choice {
        ChoiceId::Safe => event.spec().safe.outcomes,
        ChoiceId::Bold(place) => event.spec().bold.get(usize::from(place))?.outcomes,
    };
    let whole: u64 = outcomes.iter().map(|one| u64::from(one.weight)).sum();
    let mut roll = dice.below(whole);
    outcomes.iter().find(|one| {
        let weight = u64::from(one.weight);
        let is_it = roll < weight;
        roll = roll.saturating_sub(weight);
        is_it
    })
}

/// Who is out there and what they have on them, for effects to change.
pub(super) struct Scene<'a> {
    pub map: &'a HouseMap,
    pub at: Coord,
    pub ship: &'a mut Ship,
    pub designs: &'a mut Vec<HullId>,
    pub rumours: &'a mut Vec<Rumour>,
    pub cargo: &'a mut Cargo,
    pub dice: &'a mut Dice,
}

/// Do every effect, in order. A fight among them is only named: starting it
/// is the trip's.
pub(super) fn apply(effects: &[Effect], scene: &mut Scene<'_>) -> (Came, Option<FoeId>) {
    let mut came = Came::nothing();
    let mut fight = None;
    for effect in effects {
        match one(*effect, scene) {
            Did::Gained(more) => {
                let hold = spoils::hold(scene.ship);
                came.gained.add(scene.cargo.stow(more, hold));
            }
            Did::Told(deeds) => came.deeds.extend(deeds),
            Did::Fight(foe) => fight = Some(foe),
            Did::Done => {}
        }
    }
    (came, fight)
}

enum Did {
    Done,
    Gained(Cargo),
    Told(Vec<Deed>),
    Fight(FoeId),
}

fn one(effect: Effect, scene: &mut Scene<'_>) -> Did {
    let ship = &mut *scene.ship;
    match effect {
        Effect::Salvage(salvage) => return Did::Gained(loose(salvage, None)),
        Effect::LoseSalvage(salvage) => {
            let held = &mut scene.cargo.salvage;
            *held = Salvage(held.0.saturating_sub(salvage.0));
        }
        Effect::Fuel(fuel) => stowage::fill_tank(ship, fuel),
        Effect::LoseFuel(fuel) => ship.tank = Fuel(ship.tank.0.saturating_sub(fuel.0)),
        Effect::Spikes(spikes) => stowage::add_spikes(ship, spikes),
        Effect::Item(item) => return Did::Gained(loose(Salvage(0), Some(item))),
        Effect::AnyItem => {
            let item = spoils::any_item(scene.map, scene.at, scene.dice);
            return Did::Gained(loose(Salvage(0), Some(item)));
        }
        Effect::Design(design) => match scene.designs.contains(&design) {
            true => return Did::Gained(loose(DESIGN_AGAIN, None)),
            false => scene.designs.push(design),
        },
        Effect::Repair(points) => {
            let whole = ship.design.spec().hull;
            ship.hull = HullPoints(ship.hull.0.saturating_add(points.0)).min(whole);
        }
        Effect::Damage(points) => {
            ship.hull = HullPoints(ship.hull.0.saturating_sub(points.0)).max(HullPoints(1));
        }
        Effect::HurtCrew(_) if ship.crew.is_empty() => {}
        Effect::HurtCrew(by) => {
            let picked = scene.dice.below(ship.crew.len() as u64) as usize;
            let health = &mut ship.crew[picked].health;
            *health = Health(health.0.saturating_sub(by.0)).max(Health(1));
        }
        Effect::Recruit(skill) => {
            if stowage::has_berth(ship) {
                let recruit = stowage::recruit(skill, Practice::ABLE, scene.dice);
                stowage::take_aboard(ship, recruit);
            }
        }
        Effect::Learn { skill, practice } => {
            let best = ship
                .crew
                .iter_mut()
                .max_by_key(|hand| hand.skills.practice(skill));
            if let Some(hand) = best {
                let done = stowage::practised(&mut hand.skills, skill);
                *done = Practice(done.0.saturating_add(practice));
            }
        }
        Effect::Reveal(reach) => {
            let near = Coord::all().filter(|at| *at != scene.at && at.distance(scene.at) <= reach);
            return Did::Told(near.filter_map(|at| scouted(scene.map, at)).collect());
        }
        Effect::Rumour => rumour::hear(scene.rumours, scene.map, scene.at, scene.dice),
        Effect::Fight(EventFoe::Kind(foe)) => return Did::Fight(foe),
        Effect::Fight(EventFoe::Local) => {
            let foes = encounter::locals(&scene.map.world, scene.at);
            return Did::Fight(*scene.dice.pick(&foes));
        }
    }
    Did::Done
}

/// The deed of learning what is at `at`; nothing when it is known, and nothing
/// where there is only static. Every way a ship can find the source goes
/// through here; the fix is the other (`house::bearing::taken`).
pub(super) fn scouted(map: &HouseMap, at: Coord) -> Option<Deed> {
    if encounter::is_static(map, at) {
        return None;
    }
    match map.chart.survey(at) {
        Survey::Dark => Some(Deed::Scouted { at }),
        Survey::Scouted | Survey::Lit { .. } | Survey::Taken { .. } => None,
    }
}

fn loose(salvage: Salvage, item: Option<Item>) -> Cargo {
    Cargo {
        salvage,
        items: item.into_iter().collect(),
    }
}
