use super::arena_test::first_ship;
use super::engine;
use super::model::{Aim, Fight, FightSetup, Moment, Shot, Side, Trigger};
use super::rhythm::now;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{Air, Fire, Guard, Nature, Phase, Rank, Tier};
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse};
use crate::app::atlas::unit::{Beats, Layers, Level, Power};

/// The first beat a foe is in a phase like this, and the phase.
fn first(foe: FoeId, like: impl Fn(&Phase) -> bool) -> (Beats, &'static Phase) {
    let mut from = 0;
    for phase in foe.spec().rhythm {
        if like(phase) {
            return (Beats(from), phase);
        }
        from += phase.lasts.0;
    }
    panic!("{foe:?} has no such phase");
}

/// The first ship against a foe with its shell down, on this beat.
fn at(foe: FoeId, beat: Beats) -> Fight {
    let mut fight = engine::start(&FightSetup {
        ship: first_ship(),
        foe,
        condition: None,
        luck: RollSeed(3),
    });
    fight.beat = beat;
    fight.foe.shields.up = Layers(0);
    fight.foe.systems.shields.asked = Power(0);
    fight.foe.systems.engines.asked = Power(0);
    fight
}

/// What a shot of ours takes off its hull and leaves of its layers, landing
/// in its heart on this beat.
fn struck(foe: FoeId, beat: Beats, gun: GunId, layers: u8) -> (u16, u8) {
    let mut fight = at(foe, beat);
    fight.foe.shields.up = Layers(layers);
    fight.foe.shields.spare = Layers(layers);
    let rooms = fight.foe.design.blueprint().rooms;
    let heart = rooms.iter().position(|room| room.holds == RoomUse::Heart);
    fight.shots = vec![Shot {
        from: Side::Captain,
        gun,
        aim: Aim::Room(RoomId(heart.expect("it has one") as u8)),
        lands_in: Beats(1),
        has_waited: false,
    }];
    let before = fight.foe.hull.0;
    engine::beat(&mut fight);
    (before - fight.foe.hull.0, fight.foe.shields.up.0)
}

#[test]
fn the_phases_follow_one_another_and_come_round() {
    let [breath, howl] = FoeId::Howler.spec().rhythm else {
        panic!("the howler has two");
    };
    let round = breath.lasts.0 + howl.lasts.0;
    let fight = at(FoeId::Howler, Beats(0));
    let told = |beat: u32| {
        let sight = now(&fight.foe, Beats(beat)).expect("it has a rhythm");
        (sight.now.name, sight.left, sight.next.name)
    };
    assert_eq!(told(0), (breath.name, breath.lasts, howl.name));
    assert_eq!(told(breath.lasts.0 - 1), (breath.name, Beats(1), howl.name));
    assert_eq!(told(breath.lasts.0), (howl.name, howl.lasts, breath.name));
    assert_eq!(told(round * 3), told(0));
    let steady = at(FoeId::Lurk, Beats(0));
    assert_eq!(now(&steady.foe, Beats(0)), None);
    assert_eq!(now(&fight.captain, Beats(0)), None);
}

#[test]
fn a_foe_that_holds_its_fire_lets_go_of_all_of_it_with_the_next_phase() {
    let (from, phase) = first(FoeId::Chorus, |phase| phase.fire == Fire::Holds);
    let mut fight = at(FoeId::Chorus, from);
    for gun in &mut fight.foe.guns {
        gun.charge = gun.gun.spec().charge;
        gun.trigger = Trigger::Free;
    }
    let fired = |told: Vec<Moment>| {
        told.iter()
            .filter(|moment| matches!(moment, Moment::Fired { side, .. } if *side == Side::Foe))
            .count()
    };
    let held: usize = (0..phase.lasts.0)
        .map(|_| fired(engine::beat(&mut fight)))
        .sum();
    assert_eq!(held, 0);
    assert_eq!(fired(engine::beat(&mut fight)), fight.foe.guns.len());
}

#[test]
fn a_foe_that_pours_charges_twice_as_fast() {
    let charged = |like: Fire| {
        let (from, _) = first(FoeId::Howler, |phase| phase.fire == like);
        let mut fight = at(FoeId::Howler, from);
        for _ in 0..10 {
            engine::beat(&mut fight);
        }
        fight.foe.guns[0].charge.0
    };
    assert_eq!(charged(Fire::Pours), 2 * charged(Fire::Holds));
}

#[test]
fn a_shut_shell_stops_all_but_spikes_and_an_open_one_takes_double() {
    let (shut, _) = first(FoeId::Reel, |phase| phase.guard == Guard::Shut);
    let (open, _) = first(FoeId::Reel, |phase| phase.guard == Guard::Open);
    let (sound, _) = first(FoeId::Chorus, |phase| phase.guard == Guard::Sound);
    // A shot of five: nothing, not even a layer; ten; five.
    assert_eq!(struck(FoeId::Reel, shut, GunId::HeavyPulse, 1), (0, 1));
    assert_eq!(struck(FoeId::Reel, open, GunId::HeavyPulse, 0), (10, 0));
    assert_eq!(struck(FoeId::Chorus, sound, GunId::HeavyPulse, 0), (5, 0));
    // A spike of four goes through, for half.
    assert_eq!(struck(FoeId::Reel, shut, GunId::Needle, 1), (2, 1));
}

#[test]
fn static_out_of_thick_air_finds_nothing_on_a_dark_ship() {
    let (from, phase) = first(FoeId::Snow, |phase| phase.air == Air::Thick);
    let took = |dark: bool| {
        let mut fight = at(FoeId::Snow, from);
        fight.foe.systems.guns = Level(0);
        if dark {
            fight.captain.reactor = Power(0);
        }
        let told: Vec<Moment> = (0..phase.lasts.0)
            .flat_map(|_| engine::beat(&mut fight))
            .collect();
        told.iter()
            .filter(
                |moment| matches!(moment, Moment::StaticTook { on, .. } if *on == Side::Captain),
            )
            .count()
    };
    assert!(took(false) > 0);
    assert_eq!(took(true), 0);
}

/// Whoever has met a kind can count along: a phase is long enough to do
/// something about, and the strong, the dead and the signal all have some.
#[test]
fn whoever_should_have_a_rhythm_has_one_to_count() {
    for foe in FoeId::ALL {
        let spec = foe.spec();
        let dead = matches!(spec.nature, Nature::DeadShip { .. });
        if dead || spec.rank == Rank::Strong || spec.tier == Tier::Source {
            assert!(!spec.rhythm.is_empty(), "{foe:?} is the same all along");
        }
        assert_ne!(spec.rhythm.len(), 1, "{foe:?} has one phase");
        for phase in spec.rhythm {
            assert!(phase.lasts >= Beats(20), "{foe:?} {}", phase.name);
        }
    }
}
