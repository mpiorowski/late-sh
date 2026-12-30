use super::arena_test::{Kit, first_ship, ship};
use super::model::{Aim, Fight, FightEnd, FightSetup, Side, Trigger};
use super::{engine, gauge, habit};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{GunAction, Habit};
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::blueprint::RoomUse;
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power, Spikes};

fn against(foe: FoeId) -> Fight {
    let kit = Kit {
        hull: HullId::Skiff,
        guns: vec![GunId::LightPulse],
        part: None,
    };
    engine::start(&FightSetup {
        ship: ship(foe.spec().tier, &kit),
        foe,
        condition: None,
        luck: RollSeed(3),
    })
}

#[test]
fn a_hunter_aims_at_what_it_hunts() {
    for foe in FoeId::ALL {
        let Habit::Hunts(system) = foe.spec().habit else {
            continue;
        };
        let mut fight = against(foe);
        engine::beat(&mut fight);
        let hunted = fight
            .captain
            .design
            .blueprint()
            .rooms
            .iter()
            .position(|room| room.holds == RoomUse::System(system));
        for gun in &fight.foe.guns {
            // Motes go where the crew are thinnest, whoever throws them.
            if matches!(gun.gun.spec().action, GunAction::Brood { .. }) {
                continue;
            }
            match gun.aim {
                Aim::Room(room) | Aim::Line { from: room, .. } => {
                    assert_eq!(Some(usize::from(room.0)), hunted, "{foe:?}");
                }
                // A scatter gun picks for itself.
                Aim::Body => {}
            }
        }
    }
}

/// What goes through a shield is for the crew, and it finishes what it began:
/// it goes for whoever is hurt worst, and for another once that one is not.
#[test]
fn the_whisper_calls_whoever_is_hurt_worst() {
    let mut fight = against(FoeId::Whisper);
    let crew = fight.captain.people.len();
    let mut called = Vec::new();
    for sore in 0..crew {
        for (place, person) in fight.captain.people.iter_mut().enumerate() {
            person.health = Health(if place == sore { 30 } else { 90 });
        }
        fight.beat = Beats(0);
        habit::play(&mut fight);
        let stands = gauge::room_with(&fight.captain, &fight.captain.people[sore]);
        let room = stands.expect("the crew start in a room");
        let spikes = fight
            .foe
            .guns
            .iter()
            .filter(|gun| matches!(gun.gun.spec().action, GunAction::Spike { .. }));
        let aims: Vec<Aim> = spikes.map(|gun| gun.aim).collect();
        assert!(!aims.is_empty());
        assert!(aims.iter().all(|aim| *aim == Aim::Room(room)), "{aims:?}");
        called.push(room);
    }
    called.dedup();
    assert!(called.len() > 1, "one room holds everybody: {called:?}");
}

#[test]
fn a_heavy_shot_waits_for_the_last_layer_to_go() {
    let mut fight = against(FoeId::Reel);
    let heavy = fight
        .foe
        .guns
        .iter()
        .position(|gun| gun.gun == GunId::Scream)
        .expect("a reel screams");
    for (layers, trigger) in [(2, Trigger::Free), (1, Trigger::Held), (0, Trigger::Free)] {
        fight.beat = Beats(0);
        fight.captain.shields.up = Layers(layers);
        habit::play(&mut fight);
        assert_eq!(fight.foe.guns[heavy].trigger, trigger, "{layers} up");
    }
}

#[test]
fn a_runner_charges_its_drive_only_once_it_is_hurt_and_then_goes() {
    let mut fight = engine::start(&FightSetup {
        ship: first_ship(),
        foe: FoeId::Flicker,
        condition: None,
        luck: RollSeed(3),
    });
    for _ in 0..60 {
        engine::beat(&mut fight);
    }
    assert_eq!(fight.foe.drive.charge, Percent(0));
    fight.foe.hull = HullPoints(2);
    for _ in 0..120 {
        engine::beat(&mut fight);
    }
    assert_eq!(fight.end, Some(FightEnd::FoeLeft));
}

/// Its heart hurt, a body feeds what matters most to it and lets the rest go
/// dark.
#[test]
fn a_body_short_of_power_feeds_its_guns_first() {
    let mut fight = against(FoeId::Lurk);
    fight.foe.reactor = Power(1);
    engine::beat(&mut fight);
    let foe = fight.vessel(Side::Foe);
    assert!(foe.guns[0].on);
    assert_eq!(foe.systems.shields.asked, Power(0));
    assert_eq!(foe.systems.engines.asked, Power(0));
}

#[test]
fn a_storm_takes_the_foes_aim_as_it_takes_the_captains() {
    let mut fight = against(FoeId::Lurk);
    fight.condition = Some(ConditionId::StaticStorm);
    engine::beat(&mut fight);
    assert_eq!(fight.foe.guns[0].aim, Aim::Body);
}

/// Its spikes gone, what a spike gun took feeds the next.
#[test]
fn an_empty_spike_gun_starves_no_other() {
    let mut fight = against(FoeId::GhostFrame);
    fight.foe.spikes = Spikes(0);
    fight.foe.systems.guns = Level(1);
    engine::beat(&mut fight);
    let on: Vec<(GunId, bool)> = fight.foe.guns.iter().map(|gun| (gun.gun, gun.on)).collect();
    assert_eq!(on, [(GunId::ColdHand, false), (GunId::Flick, true)]);
}
