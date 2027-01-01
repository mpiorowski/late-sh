use super::arena_test::first_ship;
use super::engine;
use super::model::{
    Aim, Dial, Fight, FightSetup, GunSlot, Moment, Order, OrderRefusal, Shot, Side, Trigger,
};
use super::sight::view;
use super::view::{FoeSight, PhaseSight, RhythmSight};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{RollSeed, ShipPoints};
use crate::app::atlas::ship::blueprint::RoomId;
use crate::app::atlas::unit::{Beats, HullPoints, Layers, Level, Percent, Power};

/// A fight seen with this much scanner, a shot of the foe's on its way.
fn seen_with(scanner: u8, condition: Option<ConditionId>, parts: &[PartId]) -> Fight {
    let mut ship = first_ship();
    ship.parts = parts.to_vec();
    let mut fight = engine::start(&FightSetup {
        ship,
        foe: FoeId::Lurk,
        condition,
        luck: RollSeed(1),
    });
    fight.captain.reactor = Power(16);
    fight.captain.systems.scanner.level = Level(4);
    fight.captain.systems.scanner.asked = Power(scanner);
    fight.shots = vec![Shot {
        from: Side::Foe,
        gun: GunId::Spit,
        aim: Aim::Room(RoomId(2)),
        lands_in: Beats(9),
        has_waited: false,
    }];
    // One beat for the scanner to have looked.
    fight.foe.systems.guns = Level(0);
    engine::beat(&mut fight);
    fight
}

/// How many steps of the foe are shown, and whether the shot coming in shows
/// its gun and its aim.
fn shown(fight: &Fight) -> (u8, bool, bool) {
    let view = view(fight);
    let steps = match view.foe {
        FoeSight::Shape(_) => 0,
        FoeSight::Parts { .. } => 1,
        FoeSight::Guns { .. } => 2,
        FoeSight::Whole { .. } => 3,
    };
    (
        steps,
        view.shots[0].gun.is_some(),
        view.shots[0].aim.is_some(),
    )
}

#[test]
fn a_scanner_shows_what_its_power_buys() {
    let ears = [PartId::LongEar];
    let storm = Some(ConditionId::StaticStorm);
    let sail = [PartId::StormSail];
    for (scanner, condition, parts, expected) in [
        (0, None, &[][..], (0, false, false)),
        (1, None, &[], (1, false, false)),
        (2, None, &[], (2, true, false)),
        (3, None, &[], (3, true, true)),
        (4, None, &[], (3, true, true)),
        (0, None, &ears, (1, false, false)),
        (3, storm, &[], (1, false, false)),
        (3, storm, &sail, (3, true, true)),
    ] {
        let fight = seen_with(scanner, condition, parts);
        assert_eq!(
            shown(&fight),
            expected,
            "scanner {scanner}, {condition:?}, {parts:?}"
        );
    }
}

/// What a foe is at shows from outside. How long for, and what is next, comes
/// with its guns. A steady foe is at nothing.
#[test]
fn a_phase_is_seen_by_anybody_and_timed_by_a_scanner() {
    let seen = |foe: FoeId, scanner: u8| {
        let mut fight = engine::start(&FightSetup {
            ship: first_ship(),
            foe,
            condition: None,
            luck: RollSeed(1),
        });
        fight.beat = Beats(3);
        fight.sight = Level(scanner);
        view(&fight).phase
    };
    let [first, second] = FoeId::Howler.spec().rhythm else {
        panic!("the howler has two");
    };
    for scanner in [0, 1] {
        assert_eq!(seen(FoeId::Howler, scanner), Some(RhythmSight::Now(first)));
    }
    let timed = PhaseSight {
        now: first,
        left: Beats(first.lasts.0 - 3),
        next: second,
    };
    for scanner in [2, 3] {
        let sight = seen(FoeId::Howler, scanner);
        assert_eq!(sight, Some(RhythmSight::Timed(timed)));
    }
    assert_eq!(seen(FoeId::Lurk, 3), None);
}

#[test]
fn static_in_the_scanner_blinds_it() {
    let mut fight = seen_with(3, None, &[]);
    let scanner = fight
        .captain
        .design
        .blueprint()
        .rooms
        .iter()
        .position(|room| room.name == "scanner")
        .expect("the skiff has one");
    fight.captain.rooms[scanner].noise = Some(super::model::Static {
        strength: Percent(50),
        crawls_in: Beats(9),
    });
    engine::beat(&mut fight);
    assert_eq!(shown(&fight), (0, false, false));
}

/// Orders cost nothing between two beats, so what they would show is not
/// shown before a beat has run on them.
#[test]
fn power_moved_to_the_scanner_and_back_between_two_beats_shows_nothing() {
    let mut fight = seen_with(0, None, &[]);
    let listen = |fight: &mut Fight, power: u8| {
        let order = Order::SetPower {
            dial: Dial::Scanner,
            to: Power(power),
        };
        engine::give(fight, Side::Captain, order)
    };
    let aim = Order::Aim {
        gun: GunSlot(0),
        at: Aim::Room(RoomId(2)),
    };
    listen(&mut fight, 3).expect("there is power for it");
    assert_eq!(shown(&fight), (0, false, false));
    let refused = engine::give(&mut fight, Side::Captain, aim);
    assert_eq!(refused, Err(OrderRefusal::PartNotSeen));
    engine::beat(&mut fight);
    assert_eq!(shown(&fight), (3, true, true));
    engine::give(&mut fight, Side::Captain, aim).expect("it is seen now");
    listen(&mut fight, 0).expect("less is allowed");
    assert_eq!(shown(&fight), (3, true, true), "seen is seen");
    engine::beat(&mut fight);
    assert_eq!(shown(&fight), (0, false, false));
}

/// The clock is still stopped when a fight begins, so what the ship gave the
/// scanner by itself has shown nothing yet. What a part sees, it sees.
#[test]
fn a_fight_begins_as_blind_as_its_parts_leave_it() {
    let begun = |parts: &[PartId]| {
        let mut ship = first_ship();
        ship.reactor = ShipPoints::new(16).expect("the most there is");
        ship.parts = parts.to_vec();
        engine::start(&FightSetup {
            ship,
            foe: FoeId::Lurk,
            condition: None,
            luck: RollSeed(1),
        })
    };
    let mut fight = begun(&[]);
    assert!(fight.captain.systems.scanner.asked > Power(0));
    assert_eq!(fight.sight, Level(0));
    assert_eq!(begun(&[PartId::LongEar]).sight, Level(1));
    engine::beat(&mut fight);
    assert!(fight.sight > Level(0));
}

/// A shot goes where it was aimed if the scanner saw on the last beat played,
/// whatever has been done to its power since.
#[test]
fn a_shot_is_aimed_by_what_was_seen_and_not_by_the_power_of_now() {
    let fired = |seen: u8, scanner: u8| {
        let mut fight = seen_with(3, None, &[]);
        fight.shots.clear();
        fight.sight = Level(seen);
        fight.captain.systems.scanner.asked = Power(scanner);
        let gun = &mut fight.captain.guns[0];
        gun.aim = Aim::Room(RoomId(2));
        gun.trigger = Trigger::Once;
        gun.charge = gun.gun.spec().charge;
        engine::beat(&mut fight);
        fight.shots[0].aim
    };
    assert_eq!(fired(1, 0), Aim::Room(RoomId(2)));
    assert_eq!(fired(0, 3), Aim::Body);
}

#[test]
fn the_parts_do_not_tell_where_the_foe_has_its_power() {
    let mut fight = seen_with(1, None, &[]);
    let layers = |fight: &Fight| match view(fight).foe {
        FoeSight::Parts { parts, .. } => parts.layers_max,
        FoeSight::Shape(_) | FoeSight::Guns { .. } | FoeSight::Whole { .. } => {
            panic!("scanner 1 shows the parts")
        }
    };
    let before = layers(&fight);
    fight.foe.systems.shields.asked = Power(0);
    assert_eq!(layers(&fight), before);
}

#[test]
fn a_foes_full_drive_is_told_to_whoever_sees_its_tail() {
    for (scanner, tells) in [(0, false), (1, true)] {
        let mut fight = seen_with(scanner, None, &[]);
        fight.foe = engine::start(&FightSetup {
            ship: first_ship(),
            foe: FoeId::Flicker,
            condition: None,
            luck: RollSeed(1),
        })
        .foe;
        fight.foe.hull = HullPoints(1);
        fight.foe.drive.charge = Percent(98);
        let told: Vec<Moment> = (0..3).flat_map(|_| engine::beat(&mut fight)).collect();
        let ready = told.contains(&Moment::DriveReady { side: Side::Foe });
        assert_eq!(ready, tells, "{told:?}");
    }
}

/// What happens to a foe nobody can see is told without saying where, or
/// not at all.
#[test]
fn moments_say_no_more_than_the_scanner_shows() {
    for (scanner, tells) in [(0, false), (2, true)] {
        let mut fight = seen_with(scanner, None, &[]);
        fight.shots = vec![Shot {
            from: Side::Captain,
            gun: GunId::Needle,
            aim: Aim::Room(RoomId(2)),
            lands_in: Beats(1),
            has_waited: false,
        }];
        fight.foe.systems.engines.asked = Power(0);
        fight.foe.shields.up = Layers(0);
        fight.foe.systems.engines.level = Level(0);
        fight.foe.systems.guns = Level(1);
        fight.foe.guns[0].on = true;
        fight.foe.guns[0].charge = Beats(29);
        // Between two looks, so the foe's settings stay as they are here.
        fight.beat = Beats(1);
        fight.foe.guns[0].trigger = super::model::Trigger::Free;
        let told = engine::beat(&mut fight);
        let fired = told.iter().find_map(|moment| match moment {
            Moment::Fired {
                side: Side::Foe,
                gun,
            } => Some(gun.is_some()),
            _ => None,
        });
        let hit = told.iter().find_map(|moment| match moment {
            Moment::Hit {
                at: Side::Foe,
                room,
                ..
            } => Some(room.is_some()),
            _ => None,
        });
        let down = told
            .iter()
            .any(|moment| matches!(moment, Moment::Down { on: Side::Foe, .. }));
        assert_eq!(
            (fired, hit, down),
            (Some(tells), Some(tells), tells),
            "{told:?}"
        );
    }
}
