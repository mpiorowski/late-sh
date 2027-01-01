use chrono::{DateTime, Days, Utc};
use uuid::Uuid;

use super::event::{Lack, Scene, apply, choices, lack, meets, outcome};
use super::model::{Cargo, ChoiceId};
use crate::app::atlas::base::{dock, stowage};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{Choice, Effect, EventFoe, Requirement};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, HouseMap};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::{Item, Mastery, Practice, Skill};
use crate::app::atlas::unit::{CaptainId, Health, HullPoints, Level};
use crate::app::atlas::world::{Coord, Dice, Distance, HOME, Stream, World, WorldSeed};

fn captain() -> Captain {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let me = CaptainId(Uuid::from_u128(1));
    dock::new_captain(&World::new(WorldSeed(1)), me, today)
}

/// Enough aboard for whatever a choice costs.
fn purse() -> Cargo {
    Cargo {
        salvage: Salvage(60),
        items: vec![],
    }
}

/// `effects` done to a captain with `cargo` aboard, beside home.
fn done(
    captain: &mut Captain,
    cargo: &mut Cargo,
    effects: &[Effect],
) -> (Cargo, Vec<Deed>, Option<FoeId>) {
    let map = ending::open(World::new(WorldSeed(1)), 1);
    let (came, foe) = apply(
        effects,
        &mut Scene {
            map: &map,
            at: Coord::new(33, 16).expect("on the map"),
            ship: &mut captain.ship,
            designs: &mut captain.designs,
            rumours: &mut captain.rumours,
            cargo,
            dice: &mut Dice::new(1, Stream::Voyage),
        },
    );
    (came.gained, came.deeds, foe)
}

#[test]
fn a_ship_is_asked_for_what_it_has() {
    let mut ship = captain().ship;
    ship.systems.scanner = Level(1);
    ship.parts = vec![];
    let scanner = Requirement::System {
        system: System::Scanner,
        at_least: Level(2),
    };
    let arm = Requirement::Part(PartId::CuttingArm);
    let hands = |at_least| Requirement::Crew {
        skill: Skill::Guns,
        at_least,
    };
    assert!(!meets(&ship, scanner) && !meets(&ship, arm));
    assert!(meets(&ship, hands(Mastery::Able)) && !meets(&ship, hands(Mastery::Veteran)));
    // A long ear is a level of scanner here as in a fight.
    ship.parts = vec![PartId::LongEar, PartId::CuttingArm];
    assert!(meets(&ship, scanner) && meets(&ship, arm));
}

#[test]
fn every_event_offers_what_the_ship_can_do_and_the_safe_way_last() {
    let bare = captain().ship;
    for event in EventId::ALL {
        let offered = choices(event, &bare, &purse());
        assert_eq!(offered.last(), Some(&ChoiceId::Safe), "{event:?}");
        for (place, choice) in (0..).zip(event.spec().bold) {
            let choice_id = ChoiceId::Bold(place);
            let can = choice.needs.is_none_or(|needs| meets(&bare, needs));
            assert_eq!(offered.contains(&choice_id), can, "{event:?} {place}");
            let mut dice = Dice::new(1, Stream::Voyage);
            assert_eq!(
                outcome(event, choice_id, &bare, &purse(), &mut dice).is_some(),
                can,
                "{event:?} {place}"
            );
        }
    }
}

/// Every outcome of every event turns up, near enough as often as it is
/// weighed.
#[test]
fn outcomes_come_by_their_weights() {
    let ship = captain().ship;
    let mut dice = Dice::new(1, Stream::Voyage);
    for event in EventId::ALL {
        for (choice, outcomes) in choices(event, &ship, &purse()).into_iter().map(|choice| {
            let outcomes = match choice {
                ChoiceId::Safe => event.spec().safe.outcomes,
                ChoiceId::Bold(place) => event.spec().bold[usize::from(place)].outcomes,
            };
            (choice, outcomes)
        }) {
            let whole: u32 = outcomes.iter().map(|one| u32::from(one.weight)).sum();
            let mut seen = vec![0u32; outcomes.len()];
            for _ in 0..2_000 {
                let came =
                    outcome(event, choice, &ship, &purse(), &mut dice).expect("it was offered");
                let place = outcomes.iter().position(|one| one == came);
                seen[place.expect("one of its own")] += 1;
            }
            for (one, seen) in outcomes.iter().zip(seen) {
                let expected = 2_000 * u32::from(one.weight) / whole;
                assert!(
                    seen.abs_diff(expected) < 150,
                    "{event:?} {choice:?}: {seen} of {expected}"
                );
            }
        }
    }
}

#[test]
fn effects_change_the_ship_and_never_ruin_it() {
    let mut captain = captain();
    let mut cargo = Cargo {
        salvage: Salvage(3),
        items: vec![],
    };
    let hull = captain.ship.hull;
    captain.ship.tank = Fuel(2);
    let mut expected = captain.clone();
    let part = Item::Part(PartId::LongEar);
    let gained = done(
        &mut captain,
        &mut cargo,
        &[
            Effect::LoseSalvage(Salvage(50)),
            Effect::Salvage(Salvage(8)),
            Effect::Item(part),
            Effect::Fuel(Fuel(200)),
            Effect::LoseFuel(Fuel(1)),
            Effect::Damage(HullPoints(5)),
            Effect::Repair(HullPoints(2)),
            Effect::Learn {
                skill: Skill::Guns,
                practice: 9,
            },
        ],
    );
    let took = Cargo {
        salvage: Salvage(8),
        items: vec![part],
    };
    assert_eq!(gained, (took.clone(), vec![], None));
    assert_eq!(cargo, took);
    expected.ship.tank = Fuel(stowage::tank_size(&captain.ship).0 - 1);
    expected.ship.hull = HullPoints(hull.0 - 3);
    let gunner = expected
        .ship
        .crew
        .iter_mut()
        .find(|hand| hand.skills.guns >= Practice::ABLE)
        .expect("a new crew has a gunner");
    gunner.skills.guns = Practice(Practice::ABLE.0 + 9);
    assert_eq!(captain, expected);

    done(
        &mut captain,
        &mut cargo,
        &[
            Effect::Damage(HullPoints(900)),
            Effect::HurtCrew(Health(200)),
            Effect::HurtCrew(Health(200)),
            Effect::HurtCrew(Health(200)),
        ],
    );
    assert_eq!(captain.ship.hull, HullPoints(1));
    assert_eq!(captain.ship.crew.len(), expected.ship.crew.len());
    assert!(captain.ship.crew.iter().all(|hand| hand.health > Health(0)));
}

#[test]
fn a_full_ship_leaves_people_behind_and_a_design_again_is_scrap() {
    let mut captain = captain();
    let mut cargo = Cargo::EMPTY;
    let limit = usize::from(captain.ship.design.spec().crew_limit);
    let hands = [Effect::Recruit(Skill::Repair); 9];
    done(&mut captain, &mut cargo, &hands);
    assert_eq!(captain.ship.crew.len(), limit);

    let own = captain.ship.design;
    let (gained, _, _) = done(&mut captain, &mut cargo, &[Effect::Design(own)]);
    assert_eq!(captain.designs, [own]);
    assert!(gained.salvage > Salvage(0));
    if let Some(new) = HullId::ALL.into_iter().find(|design| *design != own) {
        let (gained, _, _) = done(&mut captain, &mut cargo, &[Effect::Design(new)]);
        assert_eq!((gained, &captain.designs), (Cargo::EMPTY, &vec![own, new]));
    }
}

#[test]
fn a_look_around_scouts_the_dark_and_a_fight_is_named() {
    let effects = [
        Effect::Reveal(Distance(1)),
        Effect::Fight(EventFoe::Kind(FoeId::ALL[0])),
    ];
    let mut cargo = Cargo::EMPTY;
    let (_, deeds, foe) = done(&mut captain(), &mut cargo, &effects);
    assert_eq!(foe, Some(FoeId::ALL[0]));
    // Eight around it, home among them and lit.
    assert_eq!(deeds.len(), 7);
    assert!(!deeds.contains(&Deed::Scouted { at: HOME }));
}

/// Eyes that see the sectors around are no way round the bearings.
#[test]
fn a_look_around_beside_the_source_shows_it_once_there_is_a_fix() {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let mut map = ending::open(World::new(WorldSeed(1)), 1);
    let source = Coord::all().find(|at| map.world.is_source(*at));
    let source = source.expect("a world has one");
    let beside = source.neighbours().next().expect("it has neighbours");
    let seen = |map: &HouseMap| {
        let mut captain = captain();
        let (came, _) = apply(
            &[Effect::Reveal(Distance(1))],
            &mut Scene {
                map,
                at: beside,
                ship: &mut captain.ship,
                designs: &mut captain.designs,
                rumours: &mut captain.rumours,
                cargo: &mut Cargo::EMPTY.clone(),
                dice: &mut Dice::new(1, Stream::Voyage),
            },
        );
        came.deeds
    };
    let all_but_it = seen(&map);
    let scouted = Deed::Scouted { at: source };
    assert_eq!(all_but_it.len(), 7);
    assert!(!all_but_it.contains(&scouted));
    for n in 0..50 {
        map.bearings.take(today + Days::new(n));
    }
    assert_eq!(seen(&map).len(), 8);
    assert!(seen(&map).contains(&scouted));
}

/// From a few choices, and never as the whole of what came of one: there may
/// be no station left to hear of.
#[test]
fn some_choices_tell_of_a_station() {
    let mut captain = captain();
    done(&mut captain, &mut Cargo::EMPTY.clone(), &[Effect::Rumour]);
    assert_eq!(captain.rumours.len(), 1);

    let tells = |choice: &&Choice| {
        let mut outcomes = choice.outcomes.iter();
        outcomes.any(|outcome| outcome.effects.contains(&Effect::Rumour))
    };
    let all = || EventId::ALL.into_iter().flat_map(|event| event.spec().bold);
    assert_eq!(all().filter(tells).count(), 4);
    for outcome in all().flat_map(|choice| choice.outcomes) {
        assert_ne!(outcome.effects, [Effect::Rumour], "{}", outcome.text);
    }
}

/// What every outcome takes is a price, and what only bad luck takes is not.
#[test]
fn a_choice_the_ship_cannot_pay_for_is_not_open() {
    let mut ship = captain().ship;
    let scales = EventId::HonestScales;
    let first = &scales.spec().bold[0];
    let holds = |salvage| Cargo {
        salvage: Salvage(salvage),
        items: vec![],
    };
    assert_eq!(
        lack(first, &ship, &holds(9)),
        Some(Lack::Salvage(Salvage(10)))
    );
    assert_eq!(choices(scales, &ship, &holds(9)), [ChoiceId::Safe]);
    assert_eq!(lack(first, &ship, &holds(10)), None);

    let every = || EventId::ALL.into_iter().flat_map(|event| event.spec().bold);
    let takes = |choice: &&Choice| {
        choice.outcomes.iter().all(|outcome| {
            let mut effects = outcome.effects.iter();
            effects.any(|effect| matches!(effect, Effect::LoseFuel(_)))
        })
    };
    let fuel = every().find(takes).expect("some choice costs fuel");
    ship.tank = Fuel(0);
    assert!(matches!(
        lack(fuel, &ship, &holds(60)),
        Some(Lack::Fuel(_) | Lack::Needs(_))
    ));
}

#[test]
fn nobody_is_hurt_on_an_empty_ship() {
    let mut captain = captain();
    captain.ship.crew.clear();
    let before = captain.clone();
    let hurt = [Effect::HurtCrew(Health(20))];
    done(&mut captain, &mut Cargo::EMPTY.clone(), &hurt);
    assert_eq!(captain, before);
}
