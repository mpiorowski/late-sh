//! The rule each signature thing bends, with it and without it.

use super::arena_test::first_ship;
use super::engine::{beat, order, start};
use super::gauge;
use super::model::{
    Aim, Dial, Doing, Fed, Fight, FightSetup, GunState, Jam, Moment, Order, Person, PersonId, Shot,
    Side, Static, Trigger, Who,
};
use super::numbers;
use super::rhythm;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::GunAction;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::unit::{Beats, HullPoints, Layers, Level, Power, Spikes};

const US: Side = Side::Captain;
const GUNS: RoomUse = RoomUse::System(System::Guns);
const ENGINES: RoomUse = RoomUse::System(System::Engines);
const SHIELDS: RoomUse = RoomUse::System(System::Shields);
const SCANNER: RoomUse = RoomUse::System(System::Scanner);

/// The first ship with one gun and these parts, against a foe that does
/// nothing: its guns and its tail are dead, its shell is down.
fn against(foe: FoeId, gun: GunId, parts: &[PartId]) -> Fight {
    let mut ship = first_ship();
    ship.guns = vec![gun];
    ship.parts = parts.to_vec();
    let mut fight = start(&FightSetup {
        ship,
        foe,
        condition: None,
        luck: RollSeed(7),
    });
    let foe = &mut fight.foe;
    foe.systems.guns = Level(0);
    let dead = Fed {
        level: Level(0),
        asked: Power(0),
    };
    foe.systems.engines = dead;
    foe.systems.shields = dead;
    foe.shields.up = Layers(0);
    foe.shields.spare = Layers(0);
    // Nothing is dodged.
    fight.captain.systems.engines.asked = Power(0);
    fight
}

fn plain(parts: &[PartId]) -> Fight {
    against(FoeId::Lurk, GunId::LightPulse, parts)
}

fn room(fight: &Fight, side: Side, holds: RoomUse) -> RoomId {
    gauge::room_of(fight.vessel(side), holds).expect("the vessel has one")
}

fn shot(from: Side, gun: GunId, aim: Aim) -> Shot {
    Shot {
        from,
        gun,
        aim,
        lands_in: Beats(1),
        has_waited: false,
    }
}

fn beats(fight: &mut Fight, count: u32) {
    for _ in 0..count {
        beat(fight);
    }
}

fn first_gun(fight: &mut Fight) -> &mut GunState {
    &mut fight.captain.guns[0]
}

/// Ready, and let go of on the next beat.
fn load(fight: &mut Fight, at: Aim) {
    let gun = first_gun(fight);
    gun.charge = gun.gun.spec().charge;
    gun.trigger = Trigger::Once;
    gun.aim = at;
}

fn settle(fight: &mut Fight, room: RoomId) {
    fight.captain.rooms[usize::from(room.0)].noise = Some(Static {
        strength: numbers::STATIC_WHOLE,
        crawls_in: Beats(5),
    });
}

#[test]
fn a_patient_knock_waits_for_the_shell_and_another_gun_glances_off() {
    let hull_after = |gun: GunId| {
        let mut fight = against(FoeId::Click, gun, &[]);
        let sight = rhythm::now(&fight.foe, Beats(0)).expect("it has a rhythm");
        assert!(rhythm::is_shut(&fight.foe, Beats(0)));
        let works = room(&fight, Side::Foe, RoomUse::Heart);
        fight.shots = vec![shot(US, gun, Aim::Room(works)); 2];
        let told: Vec<Moment> = (0..sight.left.0).flat_map(|_| beat(&mut fight)).collect();
        let waits = Moment::Waits { from: US };
        let told = told.iter().filter(|moment| **moment == waits).count();
        assert_eq!(told, fight.shots.len(), "each is told of once");
        assert_eq!(fight.foe.hull, fight.foe.hull_max, "it is still shut");
        beat(&mut fight);
        assert!(fight.shots.is_empty());
        fight.foe.hull_max.0 - fight.foe.hull.0
    };
    assert_eq!(hull_after(GunId::HeavyPulse), 0);
    // Two shots of three, for double: both came down on the open shell.
    assert_eq!(hull_after(GunId::PatientKnock), 12);
}

#[test]
fn a_knock_that_waited_is_through_before_the_layers_are_up() {
    // The hull it took and the layers left, of two.
    let took = |from: Beats| {
        let mut fight = against(FoeId::Click, GunId::PatientKnock, &[]);
        fight.beat = from;
        fight.foe.shields.up = Layers(2);
        fight.foe.shields.spare = Layers(2);
        let works = room(&fight, Side::Foe, RoomUse::Heart);
        fight.shots = vec![shot(US, GunId::PatientKnock, Aim::Room(works))];
        while !fight.shots.is_empty() {
            beat(&mut fight);
        }
        let hull = fight.foe.hull_max.0 - fight.foe.hull.0;
        (hull, fight.foe.shields.up)
    };
    let winding = FoeId::Click.spec().rhythm[0].lasts;
    assert_eq!(took(Beats(0)), (6, Layers(2)));
    assert_eq!(took(winding), (0, Layers(1)), "it had nothing to wait for");
}

/// Whatever a gun that waits outside throws one day, no layer is in its way.
/// The layer a lead curtain gives is not in the way but for the crew, and what
/// goes through a shield costs it that, waited or not: there is none here.
#[test]
fn a_shot_that_waited_meets_no_layer_whatever_it_is() {
    // The hull and the rooms it broke, who is aboard and the layers left.
    let after = |gun: GunId, has_waited: bool, layers: u8| {
        let mut fight = plain(&[]);
        let [guns, shields] = [GUNS, SHIELDS].map(|holds| room(&fight, US, holds));
        let aim = match gun.spec().action {
            GunAction::Cutter { .. } => Aim::Line {
                from: guns,
                to: shields,
            },
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Scatter { .. }
            | GunAction::Brood { .. } => Aim::Room(guns),
        };
        fight.captain.shields.up = Layers(layers);
        fight.shots = vec![Shot {
            has_waited,
            ..shot(Side::Foe, gun, aim)
        }];
        beat(&mut fight);
        let ours = &fight.captain;
        let broken: Vec<u8> = ours.rooms.iter().map(|room| room.damage.0).collect();
        let took = (ours.hull, broken, ours.people.len());
        (took, ours.shields.up.0)
    };
    for gun in [
        GunId::HeavyPulse,
        GunId::Scatter,
        GunId::Splinter,
        GunId::Broadcast,
        GunId::Hatch,
    ] {
        let (bare, _) = after(gun, false, 0);
        assert_eq!(after(gun, true, 1), (bare, 1), "{gun:?}");
    }
    // And one that did not wait does.
    for gun in [GunId::HeavyPulse, GunId::Scatter, GunId::Hatch] {
        let (bare, _) = after(gun, false, 0);
        let (took, left) = after(gun, false, 1);
        assert!(took != bare && left == 0, "{gun:?}");
    }
}

/// A stored fight may hold a shot on the beat it lands. That is not to have
/// waited.
#[test]
fn a_shot_about_to_land_is_stopped_unless_it_waited() {
    let left = |has_waited: bool| {
        let mut fight = against(FoeId::Lurk, GunId::Borrower, &[]);
        fight.foe.shields.up = Layers(2);
        fight.foe.shields.spare = Layers(2);
        fight.shots = vec![Shot {
            lands_in: Beats(0),
            has_waited,
            ..shot(US, GunId::Borrower, Aim::Body)
        }];
        let hull = fight.foe.hull;
        beat(&mut fight);
        (fight.foe.hull == hull, fight.foe.shields.up)
    };
    assert_eq!(left(false), (true, Layers(1)));
    assert_eq!(left(true), (false, Layers(2)));
}

#[test]
fn a_return_post_sends_back_the_heaviest_shot_in_the_air() {
    let mut fight = against(FoeId::Lurk, GunId::ReturnPost, &[]);
    let eyes = room(&fight, Side::Foe, RoomUse::System(System::Scanner));
    let coming = |gun| Shot {
        lands_in: Beats(5),
        ..shot(Side::Foe, gun, Aim::Body)
    };
    fight.shots = vec![
        coming(GunId::Spit),
        coming(GunId::FirstNote),
        coming(GunId::Hatch),
    ];
    // One beat first, for the scanner to have seen the eyes.
    fight.sight = Level(1);
    load(&mut fight, Aim::Room(eyes));
    let told = beat(&mut fight);
    // One look at the scanner is not enough to name the shot.
    let turned = Moment::Turned { by: US, shot: None };
    assert!(told.contains(&turned), "{told:?}");
    let in_the_air = |fight: &Fight| -> Vec<(Side, GunId)> {
        let shots = fight.shots.iter();
        shots.map(|shot| (shot.from, shot.gun)).collect()
    };
    assert_eq!(
        in_the_air(&fight),
        [
            (Side::Foe, GunId::Spit),
            (Side::Foe, GunId::Hatch),
            (US, GunId::FirstNote),
        ]
    );
    assert_eq!(fight.shots[2].aim, Aim::Room(eyes));

    // Motes do not turn, and with nothing else there it is a gun like any.
    fight.shots = vec![coming(GunId::Hatch)];
    load(&mut fight, Aim::Body);
    beat(&mut fight);
    assert_eq!(
        in_the_air(&fight),
        [(US, GunId::ReturnPost), (Side::Foe, GunId::Hatch)]
    );
}

/// A line goes back as a line that begins where the captain points, and what
/// scatters comes down where it likes.
#[test]
fn a_return_post_aims_what_it_turns_the_way_that_flies() {
    let turned = |gun: GunId| {
        let mut fight = against(FoeId::Lurk, GunId::ReturnPost, &[]);
        // Enough to tell one shot from another.
        fight.captain.systems.scanner = Fed {
            level: Level(2),
            asked: Power(2),
        };
        fight.sight = Level(2);
        fight.shots = vec![Shot {
            lands_in: Beats(5),
            ..shot(Side::Foe, gun, Aim::Body)
        }];
        let eyes = room(&fight, Side::Foe, SCANNER);
        load(&mut fight, Aim::Room(eyes));
        let told = beat(&mut fight);
        let named = Moment::Turned {
            by: US,
            shot: Some(gun),
        };
        assert!(told.contains(&named), "{told:?}");
        let [back] = fight.shots[..] else {
            panic!("one shot, turned: {:?}", fight.shots);
        };
        assert_eq!((back.from, back.gun), (US, gun));
        (back.aim, eyes)
    };
    let (aim, eyes) = turned(GunId::Broadcast);
    assert!(
        matches!(aim, Aim::Line { from, to } if from == eyes && to != eyes),
        "{aim:?}"
    );
    let (aim, _) = turned(GunId::Crackle);
    assert_eq!(aim, Aim::Body);
}

#[test]
fn a_borrower_puts_their_layer_on_our_shield_until_it_has_two() {
    let layers = |gun: GunId, shots: usize| {
        let mut fight = against(FoeId::Lurk, gun, &[]);
        let before = fight.captain.shields.up.0;
        fight.foe.shields.up = Layers(4);
        fight.foe.shields.spare = Layers(4);
        fight.shots = vec![shot(US, gun, Aim::Body); shots];
        beat(&mut fight);
        (
            fight.foe.shields.up.0,
            fight.captain.shields.up.0 - before,
            fight.captain.shields.spare.0,
        )
    };
    assert_eq!(layers(GunId::LightPulse, 1), (3, 0, 0));
    assert_eq!(layers(GunId::Borrower, 1), (3, 1, 1));
    assert_eq!(layers(GunId::Borrower, 3), (1, 2, 2));
}

#[test]
fn a_tally_saves_three_shots_and_loses_them_with_its_power() {
    let fired = |gun: GunId| {
        let mut fight = against(FoeId::Lurk, gun, &[]);
        beats(&mut fight, 200);
        order(&mut fight, Order::Volley).expect("a volley can be asked for");
        beat(&mut fight);
        assert_eq!(first_gun(&mut fight).charge, Beats(0));
        fight.shots.len()
    };
    assert_eq!(fired(GunId::LightPulse), 1);
    assert_eq!(fired(GunId::Tally), 3);

    let mut fight = against(FoeId::Lurk, GunId::Tally, &[]);
    beats(&mut fight, 200);
    first_gun(&mut fight).on = false;
    beat(&mut fight);
    assert_eq!(first_gun(&mut fight).charge, Beats(0));
}

#[test]
fn a_bone_gun_fires_out_of_a_broken_jammed_room_and_the_hull_pays() {
    let fired = |gun: GunId, hull: u16| {
        let mut fight = against(FoeId::Lurk, gun, &[]);
        let guns = room(&fight, US, GUNS);
        let level = fight.captain.systems.guns;
        let state = &mut fight.captain.rooms[usize::from(guns.0)];
        state.damage = level;
        state.jam = Some(Jam {
            power: Power(9),
            left: Beats(99),
        });
        fight.captain.hull = HullPoints(hull);
        load(&mut fight, Aim::Body);
        let told = beat(&mut fight);
        let burned = Moment::Burned {
            on: US,
            room: Some(guns),
            hull: HullPoints(1),
        };
        assert_eq!(told.contains(&burned), fight.captain.hull.0 < hull);
        (fight.shots.len(), fight.captain.hull.0)
    };
    assert_eq!(fired(GunId::LightPulse, 10), (0, 10));
    assert_eq!(fired(GunId::BoneGun, 10), (1, 9));
    assert_eq!(fired(GunId::BoneGun, 1), (0, 1), "never the last of it");
}

#[test]
fn a_skeleton_key_breaks_what_is_behind_the_doors_too() {
    let broken = |gun: GunId| {
        let mut fight = against(FoeId::Whisper, gun, &[]);
        // Past the shut half of its rhythm.
        fight.beat = FoeId::Whisper.spec().rhythm[0].lasts;
        let words = room(&fight, Side::Foe, RoomUse::Heart);
        fight.foe.systems.shields.level = Level(3);
        fight.foe.systems.engines.level = Level(2);
        fight.shots = vec![shot(US, gun, Aim::Room(words))];
        beat(&mut fight);
        let rooms = fight.foe.rooms.iter().map(|room| room.damage.0);
        (
            fight.foe.hull_max.0 - fight.foe.hull.0,
            rooms.collect::<Vec<u8>>(),
        )
    };
    // Upper lip, breath, words, corner, lower lip. The breath has nothing
    // left to lose here, and all the others open on the words.
    assert_eq!(broken(GunId::LightPulse), (4, vec![0, 0, 1, 0, 0]));
    assert_eq!(broken(GunId::SkeletonKey), (6, vec![1, 0, 1, 1, 1]));
}

#[test]
fn static_does_not_cross_a_salt_line() {
    let took = |parts: &[PartId]| {
        let mut fight = plain(parts);
        let guns = room(&fight, US, GUNS);
        // It always leaves static, and hurts nothing.
        fight.captain.shields.up = Layers(0);
        fight.shots = vec![shot(Side::Foe, GunId::Breath, Aim::Room(guns))];
        beat(&mut fight);
        fight.captain.rooms[usize::from(guns.0)].noise.is_some()
    };
    assert!(took(&[]));
    assert!(!took(&[PartId::SaltLine]));
}

#[test]
fn static_does_not_crawl_over_a_salt_line() {
    let crawled = |parts: &[PartId]| {
        let mut fight = plain(parts);
        let [shields, guns] = [SHIELDS, GUNS].map(|holds| room(&fight, US, holds));
        // The engines are dark, so the guns are the one place to go.
        fight.captain.rooms[usize::from(shields.0)].noise = Some(Static {
            strength: numbers::STATIC_WHOLE,
            crawls_in: Beats(1),
        });
        beat(&mut fight);
        fight.captain.rooms[usize::from(guns.0)].noise.is_some()
    };
    assert!(crawled(&[]));
    assert!(!crawled(&[PartId::SaltLine]));
}

#[test]
fn thick_air_does_not_settle_behind_a_salt_line() {
    let settled = |parts: &[PartId]| {
        let mut fight = against(FoeId::Snow, GunId::LightPulse, parts);
        let guns = room(&fight, US, GUNS);
        // Static finds nothing anywhere else.
        let systems = &mut fight.captain.systems;
        for fed in [
            &mut systems.shields,
            &mut systems.scanner,
            &mut systems.medbay,
        ] {
            fed.asked = Power(0);
        }
        let took = (0..2_000).any(|_| {
            beat(&mut fight);
            fight.captain.rooms[usize::from(guns.0)].noise.is_some()
        });
        assert_eq!(fight.end, None);
        took
    };
    assert!(settled(&[]));
    assert!(!settled(&[PartId::SaltLine]));
}

/// Nothing charges a gun that could not be fired from there: its charge stays
/// what it was, no less and no more.
#[test]
fn a_slow_coil_charges_nothing_where_the_gun_could_not_work() {
    type Happens = fn(&mut Fight, usize);
    let cases: [(&str, GunId, Happens); 5] = [
        ("broken", GunId::LightPulse, |fight, guns| {
            fight.captain.rooms[guns].damage = Level(9);
            first_gun(fight).on = false;
        }),
        ("jammed", GunId::LightPulse, |fight, guns| {
            fight.captain.rooms[guns].jam = Some(Jam {
                power: Power(9),
                left: Beats(99),
            });
            first_gun(fight).on = false;
        }),
        ("full of static", GunId::LightPulse, |fight, guns| {
            settle(fight, RoomId(guns as u8));
            first_gun(fight).on = false;
        }),
        ("no spikes", GunId::Needle, |fight, _| {
            fight.captain.spikes = Spikes(0);
            first_gun(fight).on = false;
        }),
        ("on and starved", GunId::LightPulse, |fight, _| {
            fight.captain.reactor = Power(0);
        }),
    ];
    for (what, gun, happens) in cases {
        let mut fight = against(FoeId::Lurk, gun, &[PartId::SlowCoil]);
        beats(&mut fight, 10);
        let before = first_gun(&mut fight).charge;
        assert!(before > Beats(0), "{what}");
        let guns = room(&fight, US, GUNS);
        happens(&mut fight, usize::from(guns.0));
        beats(&mut fight, 5);
        assert_eq!(first_gun(&mut fight).charge, before, "{what}");
    }
}

#[test]
fn a_slow_coil_charges_a_gun_that_is_off_half_as_fast() {
    let charge = |parts: &[PartId]| {
        let mut fight = plain(parts);
        beats(&mut fight, 10);
        let before = first_gun(&mut fight).charge;
        first_gun(&mut fight).on = false;
        beats(&mut fight, 5);
        (before, first_gun(&mut fight).charge)
    };
    let (before, after) = charge(&[]);
    assert!(before > Beats(0) && after == Beats(0));
    let (before, after) = charge(&[PartId::SlowCoil]);
    // Ten beats with its power, and five without.
    let (lit, dark) = (before.0, after.0 - before.0);
    assert!((lit / 5..=lit / 3).contains(&dark), "{lit} {dark}");

    // Ready and dark, it waits for its power to fire.
    let mut fight = plain(&[PartId::SlowCoil]);
    load(&mut fight, Aim::Body);
    first_gun(&mut fight).on = false;
    beat(&mut fight);
    assert!(fight.shots.is_empty());
    first_gun(&mut fight).on = true;
    beat(&mut fight);
    assert_eq!(fight.shots.len(), 1);
}

#[test]
fn a_loose_flywheel_has_every_engine_up_at_once() {
    let turning = |parts: &[PartId]| {
        let mut fight = plain(parts);
        beat(&mut fight);
        assert_eq!(fight.captain.turning, Level(0));
        fight.captain.systems.shields.asked = Power(0);
        let to = Power(fight.captain.systems.engines.level.0);
        let dial = Dial::Engines;
        order(&mut fight, Order::SetPower { dial, to }).expect("there is power");
        beat(&mut fight);
        (fight.captain.turning, Level(to.0))
    };
    let (up, _) = turning(&[]);
    assert_eq!(up, Level(0));
    let (up, all) = turning(&[PartId::LooseFlywheel]);
    assert_eq!(up, all);
}

#[test]
fn a_lead_curtain_gives_a_layer_for_a_life() {
    let hurt = |parts: &[PartId], layers: u8| {
        let mut fight = plain(parts);
        let guns = room(&fight, US, GUNS);
        fight.captain.shields.up = Layers(layers);
        fight.shots = vec![shot(Side::Foe, GunId::YourName, Aim::Room(guns))];
        let hull = fight.captain.hull.0;
        beat(&mut fight);
        let worst = fight.captain.people.iter().map(|one| one.health.0).min();
        (
            worst.expect("a crew"),
            fight.captain.shields.up.0,
            hull - fight.captain.hull.0,
        )
    };
    assert_eq!(hurt(&[], 1), (40, 1, 4));
    assert_eq!(hurt(&[PartId::LeadCurtain], 1), (100, 0, 4));
    assert_eq!(hurt(&[PartId::LeadCurtain], 0), (40, 0, 4), "a bare one");
}

/// It is one layer for a whole line, and none for a room with nobody in it.
#[test]
fn a_lead_curtain_gives_a_layer_only_where_somebody_would_be_hurt() {
    // The worst off of the crew, and the layers left of one.
    let left = |parts: &[PartId], gun: GunId, from: RoomUse| {
        let mut fight = plain(parts);
        let from = room(&fight, US, from);
        let aim = match gun.spec().action {
            GunAction::Cutter { .. } => Aim::Line {
                from,
                to: room(&fight, US, RoomUse::Helm),
            },
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Scatter { .. }
            | GunAction::Brood { .. } => Aim::Room(from),
        };
        fight.captain.shields.up = Layers(1);
        fight.shots = vec![shot(Side::Foe, gun, aim)];
        beat(&mut fight);
        let worst = fight.captain.people.iter().map(|one| one.health.0).min();
        (worst.expect("a crew"), fight.captain.shields.up.0)
    };
    // From the empty engines through the guns, where somebody is.
    let (worst, layers) = left(&[], GunId::Broadcast, ENGINES);
    assert!(worst < 100 && layers == 1, "{worst} {layers}");
    let curtain = [PartId::LeadCurtain];
    assert_eq!(left(&curtain, GunId::Broadcast, ENGINES), (100, 0));
    // The doors stop it in the engines, before it comes to anybody.
    let both = [PartId::LeadCurtain, PartId::FireDoors];
    assert_eq!(left(&both, GunId::Broadcast, ENGINES), (100, 1));
    assert_eq!(left(&both, GunId::Broadcast, GUNS), (100, 0));
    assert_eq!(left(&curtain, GunId::YourName, ENGINES), (100, 1));
}

#[test]
fn fire_doors_stop_a_line_in_the_first_room() {
    let cut = |parts: &[PartId]| {
        let mut fight = plain(parts);
        let line = Aim::Line {
            from: room(&fight, US, ENGINES),
            to: room(&fight, US, RoomUse::Helm),
        };
        fight.captain.shields.up = Layers(0);
        fight.shots = vec![shot(Side::Foe, GunId::Broadcast, line)];
        beat(&mut fight);
        let rooms = &fight.captain.rooms;
        let hit = rooms.iter().filter(|room| room.damage.0 > 0).count();
        let engines = room(&fight, US, ENGINES);
        (hit, rooms[usize::from(engines.0)].damage.0 > 0)
    };
    let (rooms, engines) = cut(&[]);
    assert!(rooms > 1 && engines);
    assert_eq!(cut(&[PartId::FireDoors]), (1, true));
}

#[test]
fn a_static_stove_gives_two_power_a_room_and_four_at_most() {
    let gives = |parts: &[PartId], noisy: usize| {
        let mut fight = plain(parts);
        for place in 0..noisy {
            settle(&mut fight, RoomId(place as u8));
        }
        gauge::read(&fight.captain, None).gives
    };
    let whole = gives(&[], 0);
    assert_eq!(gives(&[], 2), whole);
    let stoked = [0, 1, 2, 3, 4].map(|noisy| gives(&[PartId::StaticStove], noisy) - whole);
    assert_eq!(stoked, [0, 2, 4, 4, 4]);
}

#[test]
fn boarders_choke_in_a_dark_room_behind_a_bilge_valve() {
    let aboard = |parts: &[PartId], power: u8| {
        let mut fight = plain(parts);
        let shields = room(&fight, US, SHIELDS);
        let floor = fight.captain.design.blueprint().rooms[usize::from(shields.0)].floor;
        fight.captain.systems.shields.asked = Power(power);
        fight.captain.people.push(Person {
            id: PersonId(100),
            side: Side::Foe,
            who: Who::Mote,
            health: numbers::MOTE_HEALTH,
            at: floor.tiles().next().expect("a floor"),
            going: None,
            doing: Doing::Wrecking,
        });
        beats(&mut fight, 5);
        let mote = fight.captain.people.iter().find(|one| one.side != US);
        mote.map_or(0, |mote| mote.health.0)
    };
    let whole = numbers::MOTE_HEALTH.0;
    assert_eq!(aboard(&[], 0), whole);
    assert_eq!(aboard(&[PartId::BilgeValve], 0), whole - 30);
    assert_eq!(aboard(&[PartId::BilgeValve], 2), whole);
}

/// What holds a fight with a signature thing in it is what holds any: stored
/// in the middle, it reads back the same.
#[test]
fn a_fight_with_signature_things_is_stored_and_read_back() {
    let mut fight = against(FoeId::Click, GunId::PatientKnock, &[PartId::SlowCoil]);
    first_gun(&mut fight).trigger = Trigger::Free;
    beats(&mut fight, 60);
    let stored = serde_json::to_string(&fight).expect("a fight can be stored");
    let read: Fight = serde_json::from_str(&stored).expect("and read back");
    assert_eq!(read, fight);
}
