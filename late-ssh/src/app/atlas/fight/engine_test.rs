use super::arena_test::{Kit, first_ship, ship};
use super::engine::{aftermath, beat, give, start};
use super::model::{
    Aim, Dial, Doing, Drive, Fed, Fight, FightEnd, FightSetup, GunSlot, GunState, Jam, Moment,
    Order, OrderRefusal, Person, PersonId, Shot, Side, Static, Trigger, Vessel, Who,
};
use super::sight::view;
use super::{gauge, numbers};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{GunAction, Tier};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::ship::model::{CrewId, Practice, Skills};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power, Spikes};

const US: Side = Side::Captain;

/// The first ship against the plainest foe.
fn setup() -> FightSetup {
    FightSetup {
        ship: first_ship(),
        foe: FoeId::Lurk,
        condition: None,
        luck: RollSeed(7),
    }
}

fn started() -> Fight {
    start(&setup())
}

fn room(fight: &Fight, side: Side, holds: RoomUse) -> RoomId {
    let rooms = fight.vessel(side).design.blueprint().rooms;
    let place = rooms.iter().position(|room| room.holds == holds);
    RoomId(place.expect("the vessel has one") as u8)
}

/// Everything is quiet: the foe's guns and drive do nothing.
fn quiet(fight: &mut Fight) {
    fight.foe.systems.guns = Level(0);
}

fn beats(fight: &mut Fight, count: u32) -> Vec<Moment> {
    (0..count).flat_map(|_| beat(fight)).collect()
}

fn noise() -> Option<Static> {
    Some(Static {
        strength: Percent(100),
        crawls_in: Beats(5),
    })
}

/// A shot of the foe's about to land.
fn incoming(gun: GunId, aim: Aim) -> Shot {
    Shot {
        from: Side::Foe,
        gun,
        aim,
        lands_in: Beats(1),
        has_waited: false,
    }
}

/// Orders by the beat they are given on.
const SCRIPT: [(u32, Order); 11] = [
    (
        0,
        Order::SetPower {
            dial: Dial::Engines,
            to: Power(1),
        },
    ),
    (
        0,
        Order::SetPower {
            dial: Dial::Scanner,
            to: Power(1),
        },
    ),
    (
        5,
        Order::Aim {
            gun: GunSlot(1),
            at: Aim::Room(RoomId(1)),
        },
    ),
    (
        0,
        Order::SetTrigger {
            gun: GunSlot(1),
            trigger: Trigger::Free,
        },
    ),
    (30, Order::Volley),
    (
        40,
        Order::SetPower {
            dial: Dial::Engines,
            to: Power(0),
        },
    ),
    (
        40,
        Order::SetPower {
            dial: Dial::Medbay,
            to: Power(1),
        },
    ),
    (
        55,
        Order::Send {
            person: PersonId(1),
            to: RoomId(0),
        },
    ),
    (
        90,
        Order::Send {
            person: PersonId(1),
            to: RoomId(2),
        },
    ),
    (
        90,
        Order::SetTrigger {
            gun: GunSlot(0),
            trigger: Trigger::Free,
        },
    ),
    (
        110,
        Order::SwitchGun {
            gun: GunSlot(1),
            on: false,
        },
    ),
];

fn play_script(fight: &mut Fight, until: u32) -> Vec<Moment> {
    let mut told = Vec::new();
    while fight.beat.0 < until {
        let now = fight.beat.0;
        for (_, order) in SCRIPT.iter().filter(|(on, _)| *on == now) {
            give(fight, US, *order).expect("the script gives orders that are taken");
        }
        told.extend(beat(fight));
    }
    told
}

/// One fight by fixed orders, every field of it. When a rule or a table
/// moves it, read what moved in `held_still.json` and why before taking the
/// new one: the failure prints it whole.
#[test]
fn a_fight_by_fixed_orders_holds_still() {
    let mut fight = started();
    play_script(&mut fight, 140);
    let now = serde_json::to_string_pretty(&fight).expect("a fight can be stored");
    assert!(
        now == include_str!("held_still.json").trim_end(),
        "the fight went another way:\n{now}"
    );
}

#[test]
fn a_fight_read_back_goes_on_as_if_never_stored() {
    let mut fight = started();
    play_script(&mut fight, 70);
    let stored = serde_json::to_string(&fight).expect("a fight can be stored");
    let mut read: Fight = serde_json::from_str(&stored).expect("and read back");
    let told = play_script(&mut fight, 200);
    assert_eq!(play_script(&mut read, 200), told);
    assert_eq!(read, fight);
}

#[test]
fn a_fight_starts_fed_held_and_manned() {
    let fight = started();
    let ours = &fight.captain;
    let asked = |dial: Power, level: Level| (dial.0, level.0);
    assert_eq!(
        asked(ours.systems.shields.asked, ours.systems.shields.level),
        (2, 2)
    );
    assert_eq!(
        asked(ours.systems.engines.asked, ours.systems.engines.level),
        (2, 2)
    );
    assert_eq!(ours.systems.scanner.asked, Power(0), "the reactor is spent");
    assert!(
        ours.guns
            .iter()
            .all(|gun| gun.on && gun.trigger == Trigger::Held && gun.aim == Aim::Body)
    );
    assert_eq!(ours.shields.up, Layers(1));
    let stands: Vec<RoomUse> = ours
        .people
        .iter()
        .map(|person| {
            let rooms = ours.design.blueprint().rooms;
            let room = rooms.iter().find(|room| room.floor.contains(person.at));
            room.expect("everybody stands in a room").holds
        })
        .collect();
    assert_eq!(stands, [RoomUse::Helm, RoomUse::System(System::Guns)]);
}

#[test]
fn an_order_refused_changes_nothing() {
    let mut fight = started();
    fight.captain.spikes = Spikes(0);
    fight.captain.guns[1].on = false;
    let guns = room(&fight, Side::Foe, RoomUse::System(System::Guns));
    let gun = GunSlot(0);
    let power = |dial, to| Order::SetPower {
        dial,
        to: Power(to),
    };
    let cases = [
        (
            power(Dial::Shields, 3),
            OrderRefusal::OverLevel { level: Level(2) },
        ),
        (
            Order::SwitchGun {
                gun: GunSlot(1),
                on: true,
            },
            OrderRefusal::NoSpikes,
        ),
        (
            Order::SwitchGun {
                gun: GunSlot(9),
                on: true,
            },
            OrderRefusal::NoSuchGun,
        ),
        (
            Order::Aim {
                gun,
                at: Aim::Room(guns),
            },
            OrderRefusal::PartNotSeen,
        ),
        (
            Order::Aim {
                gun,
                at: Aim::Room(RoomId(99)),
            },
            OrderRefusal::NoSuchRoom,
        ),
        (
            Order::Aim {
                gun,
                at: Aim::Line {
                    from: RoomId(0),
                    to: RoomId(1),
                },
            },
            OrderRefusal::WrongAim,
        ),
        (
            Order::Send {
                person: PersonId(0),
                to: RoomId(99),
            },
            OrderRefusal::NoSuchRoom,
        ),
        (
            Order::Send {
                person: PersonId(9),
                to: RoomId(0),
            },
            OrderRefusal::NoSuchPerson,
        ),
        (Order::Leave, OrderRefusal::DriveNotReady),
    ];
    let before = fight.clone();
    for (order, refusal) in cases {
        assert_eq!(give(&mut fight, US, order), Err(refusal), "{order:?}");
    }
    assert_eq!(fight, before);

    // The one power the needle gave back, and no more.
    give(&mut fight, US, power(Dial::Scanner, 1)).expect("one is free");
    let refusal = OrderRefusal::NotEnoughPower { free: Power(0) };
    assert_eq!(give(&mut fight, US, power(Dial::Medbay, 1)), Err(refusal));
    // And with the scanner on for a beat, the throat can be aimed at.
    let mut fight = fight;
    beat(&mut fight);
    give(
        &mut fight,
        US,
        Order::Aim {
            gun,
            at: Aim::Room(guns),
        },
    )
    .expect("it is seen now");

    let helm = room(&fight, US, RoomUse::Helm);
    fight.captain.drive.charge = Percent(100);
    fight.captain.rooms[usize::from(helm.0)].damage = Level(1);
    assert_eq!(
        give(&mut fight, US, Order::Leave),
        Err(OrderRefusal::NoHelm)
    );
    fight.end = Some(FightEnd::Left);
    assert_eq!(give(&mut fight, US, Order::Volley), Err(OrderRefusal::Over));
}

#[test]
fn a_gun_keeps_its_charge_under_a_pause_and_loses_it_over_a_beat() {
    let mut fight = started();
    quiet(&mut fight);
    beats(&mut fight, 10);
    let gun = GunSlot(0);
    let charged = fight.captain.guns[0].charge;
    assert!(charged >= Beats(10));
    for on in [false, true] {
        give(&mut fight, US, Order::SwitchGun { gun, on }).expect("it can be switched");
    }
    beat(&mut fight);
    assert!(fight.captain.guns[0].charge > charged);
    give(&mut fight, US, Order::SwitchGun { gun, on: false }).expect("it can be switched off");
    beat(&mut fight);
    assert_eq!(fight.captain.guns[0].charge, Beats(0));
}

#[test]
fn a_volley_fires_what_is_ready_and_holds_it_again() {
    let mut fight = started();
    quiet(&mut fight);
    beats(&mut fight, 80);
    assert!(fight.shots.is_empty(), "held guns wait");
    give(&mut fight, US, Order::Volley).expect("a volley can always be asked for");
    beat(&mut fight);
    let guns: Vec<GunId> = fight.shots.iter().map(|shot| shot.gun).collect();
    assert_eq!(
        guns,
        [GunId::LightPulse, GunId::Needle],
        "the spike lands second"
    );
    assert!(
        fight
            .captain
            .guns
            .iter()
            .all(|gun| gun.trigger == Trigger::Held)
    );
    assert_eq!(fight.captain.spikes, Spikes(first_ship().spikes.0 - 1));
}

#[test]
fn a_layer_stops_one_shot_and_a_spike_goes_through() {
    let mut fight = started();
    quiet(&mut fight);
    // Nobody at the helm: nothing is dodged.
    let bunks = room(&fight, US, RoomUse::Plain);
    fight.captain.people[0].going = Some(bunks);
    let hull = fight.captain.hull;
    fight.shots = vec![incoming(GunId::Spit, Aim::Room(bunks))];
    assert_eq!(beat(&mut fight), [Moment::Stopped { at: US }]);
    assert_eq!(
        (fight.captain.hull, fight.captain.shields.up),
        (hull, Layers(0))
    );

    fight.captain.shields.up = Layers(1);
    fight.shots = vec![incoming(GunId::ColdHand, Aim::Room(bunks))];
    beat(&mut fight);
    assert!(fight.captain.hull < hull);
    assert_eq!(fight.captain.shields.up, Layers(1));
    assert_eq!(fight.captain.rooms[usize::from(bunks.0)].damage, Level(1));
}

#[test]
fn a_jam_on_the_shields_drops_the_layers_and_wears_off() {
    let mut fight = started();
    quiet(&mut fight);
    let shields = room(&fight, US, RoomUse::System(System::Shields));
    fight.captain.rooms[usize::from(shields.0)].jam = Some(Jam {
        power: Power(2),
        left: Beats(3),
    });
    beat(&mut fight);
    assert_eq!(fight.captain.shields.up, Layers(0));
    beats(&mut fight, 2);
    assert_eq!(fight.captain.rooms[usize::from(shields.0)].jam, None);
    beats(&mut fight, 80);
    assert_eq!(fight.captain.shields.up, Layers(1));
}

#[test]
fn static_crawls_to_a_powered_room_and_starves_in_a_dark_one() {
    let mut fight = started();
    quiet(&mut fight);
    let engines = room(&fight, US, RoomUse::System(System::Engines));
    let shields = room(&fight, US, RoomUse::System(System::Shields));
    let medbay = room(&fight, US, RoomUse::System(System::Medbay));
    fight.captain.rooms[usize::from(engines.0)].noise = noise();
    let hull = fight.captain.hull;
    let told = beats(&mut fight, 5);
    // The medbay is next door too, and takes no power.
    assert!(told.contains(&Moment::StaticCrawled {
        on: US,
        from: engines,
        to: shields
    }));
    assert_eq!(fight.captain.rooms[usize::from(medbay.0)].noise, None);
    assert_eq!(
        fight.captain.hull,
        HullPoints(hull.0 - 1),
        "it eats as it crawls"
    );

    let dial = Dial::Engines;
    give(&mut fight, US, Order::SetPower { dial, to: Power(0) }).expect("less is allowed");
    let told = beats(&mut fight, 60);
    assert!(told.contains(&Moment::StaticGone {
        on: US,
        room: engines
    }));
    let left = &fight.captain.rooms[usize::from(shields.0)].noise;
    assert_eq!(
        left.map(|noise| noise.strength),
        Some(Percent(100)),
        "fed, it stays"
    );
}

#[test]
fn a_hand_walks_through_the_doors_clears_mends_and_learns() {
    let mut fight = started();
    quiet(&mut fight);
    let engines = room(&fight, US, RoomUse::System(System::Engines));
    let place = usize::from(engines.0);
    fight.captain.rooms[place].noise = noise();
    fight.captain.rooms[place].damage = Level(1);
    // Nowhere for the static to crawl to and come back from.
    fight.captain.systems.shields.asked = Power(0);
    let person = fight.captain.people[1].id;
    give(
        &mut fight,
        US,
        Order::Send {
            person,
            to: engines,
        },
    )
    .expect("they can go");
    beat(&mut fight);
    assert_eq!(fight.captain.people[1].doing, Doing::Walking);
    let mut did = Vec::new();
    for _ in 0..100 {
        beat(&mut fight);
        did.push(fight.captain.people[1].doing);
    }
    did.dedup();
    assert_eq!(
        did,
        [
            Doing::Walking,
            Doing::Clearing,
            Doing::Repairing,
            Doing::Working
        ]
    );
    let hand = &fight.captain.people[1];
    assert!(hand.health < Health::FULL, "static hurts whoever clears it");
    match &hand.who {
        Who::Crew { skills, .. } => assert!(skills.repair > Practice(0)),
        Who::Mote => panic!("one of the crew"),
    }
    assert_eq!(fight.captain.rooms[place].damage, Level(0));
}

#[test]
fn boarders_wreck_an_empty_room_and_fall_to_the_crew() {
    let mut fight = started();
    quiet(&mut fight);
    let scanner = room(&fight, US, RoomUse::System(System::Scanner));
    fight.captain.shields.up = Layers(0);
    fight.captain.people[0].going = Some(room(&fight, US, RoomUse::Plain));
    fight.shots = vec![incoming(GunId::Hatch, Aim::Room(scanner))];
    let told = beat(&mut fight);
    assert_eq!(
        told,
        [Moment::Boarded {
            on: US,
            room: scanner,
            motes: 2
        }]
    );
    beats(&mut fight, 80);
    assert_eq!(fight.captain.rooms[usize::from(scanner.0)].damage, Level(1));

    for mote in &mut fight.captain.people {
        if mote.side == Side::Foe {
            mote.health = Health(5);
            mote.at = fight.captain.design.blueprint().rooms[usize::from(scanner.0)]
                .floor
                .tiles()
                .next()
                .expect("a room has a floor");
            mote.going = None;
        }
    }
    let person = fight.captain.people[1].id;
    give(
        &mut fight,
        US,
        Order::Send {
            person,
            to: scanner,
        },
    )
    .expect("they can go");
    let told = beats(&mut fight, 60);
    assert!(told.contains(&Moment::BoardersGone { on: US }));
    assert!(fight.captain.people.iter().all(|one| one.side == US));
}

#[test]
fn a_full_drive_and_a_hand_at_the_helm_take_the_ship_away() {
    let mut fight = started();
    fight.captain.drive = Drive {
        charge: Percent(100),
        leaving: false,
    };
    give(&mut fight, US, Order::Leave).expect("it is ready");
    give(&mut fight, US, Order::Stay).expect("and can be taken back");
    beat(&mut fight);
    assert_eq!(fight.end, None);
    give(&mut fight, US, Order::Leave).expect("it is ready");
    assert_eq!(
        beat(&mut fight).last(),
        Some(&Moment::Ended(FightEnd::Left))
    );
    assert_eq!(beat(&mut fight), [], "an ended fight does not move");
}

#[test]
fn when_both_fall_on_one_beat_the_captain_has_lost() {
    let mut fight = started();
    fight.captain.hull = HullPoints(0);
    fight.foe.hull = HullPoints(0);
    beat(&mut fight);
    assert_eq!(fight.end, Some(FightEnd::HullLost));
}

#[test]
fn a_dead_ship_with_nobody_aboard_is_beaten() {
    let kit = Kit {
        hull: HullId::Skiff,
        guns: vec![GunId::LightPulse],
        part: None,
    };
    let mut fight = start(&FightSetup {
        ship: ship(Tier::Mid, &kit),
        foe: FoeId::Ferry,
        ..setup()
    });
    beat(&mut fight);
    assert_eq!(fight.end, None);
    fight.foe.people.clear();
    beat(&mut fight);
    assert_eq!(fight.end, Some(FightEnd::Won));
}

#[test]
fn the_ship_comes_out_as_the_fight_left_it() {
    let before = first_ship();
    let mut fight = started();
    fight.captain.hull = HullPoints(11);
    fight.captain.spikes = Spikes(1);
    let guns = room(&fight, US, RoomUse::System(System::Guns));
    // The gunner has seen better days, and a shot comes through.
    fight.captain.people[1].health = Health(1);
    fight.captain.people[0].going = Some(room(&fight, US, RoomUse::Plain));
    fight.captain.people[0].health = Health(60);
    fight.shots = vec![incoming(GunId::ColdHand, Aim::Room(guns))];
    let told = beat(&mut fight);
    assert!(
        told.iter()
            .any(|moment| matches!(moment, Moment::Died { .. }))
    );
    assert_eq!(fight.captain.lost, [CrewId(1)]);

    let after = aftermath(&fight, &before);
    let mut helmsman = before.crew[0].clone();
    helmsman.health = Health(60);
    assert_eq!(
        after,
        crate::app::atlas::ship::model::Ship {
            hull: fight.captain.hull,
            crew: vec![helmsman],
            spikes: Spikes(1),
            ..before
        }
    );
    assert!(after.hull < HullPoints(11));
}

/// A fight nobody means to win: the guns stay dark, the crew work their
/// posts, and the ship is as good as new on every beat.
fn stalled(count: u32) -> Fight {
    let mut fight = started();
    for gun in 0..fight.captain.guns.len() {
        let gun = GunSlot(gun as u8);
        give(&mut fight, US, Order::SwitchGun { gun, on: false }).expect("less is allowed");
    }
    for _ in 0..count {
        fight.captain.hull = fight.captain.hull_max;
        for person in &mut fight.captain.people {
            person.health = Health::FULL;
        }
        beat(&mut fight);
    }
    fight
}

/// What each of the crew has learned in it, over all of their skills.
fn learned(fight: &Fight) -> Vec<u16> {
    let before = first_ship();
    let after = aftermath(fight, &before);
    let whole = |skills: &Skills| {
        let all = [
            skills.helm,
            skills.engines,
            skills.shields,
            skills.guns,
            skills.repair,
            skills.fighting,
        ];
        all.iter().map(|practice| practice.0).sum::<u16>()
    };
    let crews = after.crew.iter().zip(&before.crew);
    crews
        .map(|(after, before)| whole(&after.skills) - whole(&before.skills))
        .collect()
}

#[test]
fn a_fight_teaches_one_hand_only_so_much() {
    let mut fight = stalled(6000);
    fight.end = Some(FightEnd::Won);
    let most = *learned(&fight).iter().max().expect("a crew");
    assert_eq!(most, numbers::PRACTICE_MOST);
}

#[test]
fn only_a_won_fight_teaches() {
    let mut fight = stalled(300);
    let mut taught = |end| {
        fight.end = Some(end);
        learned(&fight).iter().sum::<u16>()
    };
    assert!(taught(FightEnd::Won) > 0);
    for end in [
        FightEnd::FoeLeft,
        FightEnd::Left,
        FightEnd::HullLost,
        FightEnd::CrewLost,
    ] {
        assert_eq!(taught(end), 0, "{end:?}");
    }
}

/// Power is not free to move: an engine takes its time to come up, and none
/// to stop.
#[test]
fn engines_come_up_a_level_at_a_time_and_stop_at_once() {
    let mut fight = started();
    fight.captain.reactor = Power(16);
    let turning = |fight: &mut Fight, to: u8, count: u32| {
        let (dial, to) = (Dial::Engines, Power(to));
        give(fight, US, Order::SetPower { dial, to }).expect("there is power for it");
        beats(fight, count);
        fight.captain.turning.0
    };
    turning(&mut fight, 2, 20);
    assert_eq!(turning(&mut fight, 0, 1), 0);
    assert_eq!(turning(&mut fight, 2, numbers::TURNS_UP), 1);
    assert_eq!(turning(&mut fight, 2, numbers::TURNS_UP), 2);
}

/// The clock can be stopped on any beat, so no beat is a better one to feed
/// the engines on than another.
#[test]
fn engines_take_as_long_from_whatever_beat_they_are_fed() {
    let waits = |fed_on: u32| {
        let mut fight = started();
        fight.captain.reactor = Power(16);
        let feed = |fight: &mut Fight, to: u8| {
            let (dial, to) = (Dial::Engines, Power(to));
            give(fight, US, Order::SetPower { dial, to }).expect("there is power for it");
        };
        feed(&mut fight, 0);
        beats(&mut fight, 8 + fed_on);
        feed(&mut fight, 1);
        let mut waited = 0;
        while fight.captain.turning == Level(0) && waited < 20 {
            beats(&mut fight, 1);
            waited += 1;
        }
        waited
    };
    assert_eq!([0, 1, 2, 3].map(waits), [numbers::TURNS_UP; 4]);
}

/// A shot that comes down while they turn up finds the ship where it was.
#[test]
fn engines_dodge_nothing_on_the_beat_they_come_up_on() {
    let mut fight = started();
    fight.captain.turning = Level(0);
    let engines = |fight: &Fight| gauge::read(&fight.captain, None).works.engines;
    for _ in 0..numbers::TURNS_UP {
        assert_eq!(engines(&fight), 0);
        beats(&mut fight, 1);
    }
    assert_eq!(engines(&fight), 1);
}

/// The fight with every number of it that a stored one may hold too far out,
/// and with everything in it broken as well or nothing. The first gun borrows
/// layers, and the second is off on a ship whose guns charge all the same.
pub(super) fn out_of_joint(broken: bool) -> Fight {
    let mut fight = started();
    fight.beat = Beats(u32::MAX);
    fight.condition = Some(ConditionId::Surge);
    for vessel in [&mut fight.captain, &mut fight.foe] {
        vessel.reactor = Power(u8::MAX);
        vessel.turning = Level(u8::MAX);
        vessel.shields.up = Layers(u8::MAX);
        vessel.shields.spare = Layers(3);
        vessel.shields.charge = Beats(u32::MAX);
        vessel.systems.guns = Level(u8::MAX);
        for dial in [Dial::Shields, Dial::Engines, Dial::Scanner] {
            *gauge::dial_mut(vessel, dial) = Fed {
                level: Level(u8::MAX),
                asked: Power(60),
            };
        }
        let gun = GunState {
            on: true,
            charge: Beats(u32::MAX),
            ..vessel.guns[0]
        };
        vessel.guns = vec![gun; 40];
        vessel.guns[0].gun = GunId::Borrower;
        vessel.guns[1].on = false;
        vessel.parts = vec![PartId::SlowCoil];
        for room in vessel.rooms.iter_mut().filter(|_| broken) {
            room.damage = Level(u8::MAX);
            room.jam = Some(Jam {
                power: Power(u8::MAX),
                left: Beats(1),
            });
        }
        for person in &mut vessel.people {
            if let Who::Crew { learned, .. } = &mut person.who {
                *learned = Practice(u16::MAX);
            }
        }
    }
    let landed = Shot {
        lands_in: Beats(0),
        ..incoming(GunId::Needle, Aim::Body)
    };
    let borrows = Shot {
        from: US,
        gun: GunId::Borrower,
        ..landed
    };
    fight.shots = vec![landed, borrows];
    fight
}

#[test]
fn a_fight_out_of_joint_goes_on() {
    for broken in [false, true] {
        let mut fight = out_of_joint(broken);
        for _ in 0..3 {
            beat(&mut fight);
            view(&fight);
        }
        let stuck = fight.shots.iter().any(|shot| shot.gun == GunId::Needle);
        assert!(!stuck, "broken: {broken}");
    }
}

#[test]
fn power_nothing_asked_for_drives_the_guns() {
    let charged = |engines: u8| {
        let mut fight = started();
        fight.captain.reactor = Power(8);
        let (dial, to) = (Dial::Engines, Power(engines));
        give(&mut fight, US, Order::SetPower { dial, to }).expect("there is power for it");
        beats(&mut fight, 20);
        fight.captain.guns[1].charge.0
    };
    assert!(charged(0) > charged(2), "{} {}", charged(0), charged(2));
}

/// Nobody has the number of anybody else, wherever they are.
#[test]
fn boarders_are_told_apart_from_everybody() {
    let kit = Kit {
        hull: HullId::Skiff,
        guns: vec![GunId::LightPulse],
        part: None,
    };
    let mut fight = start(&FightSetup {
        ship: ship(Tier::Mid, &kit),
        foe: FoeId::Ferry,
        ..setup()
    });
    fight.captain.shields.up = Layers(0);
    fight.captain.people[0].going = Some(room(&fight, US, RoomUse::Plain));
    fight.shots = vec![incoming(GunId::Hatch, Aim::Body)];
    beat(&mut fight);
    let everybody = || fight.captain.people.iter().chain(&fight.foe.people);
    let mut numbers: Vec<PersonId> = everybody().map(|person: &Person| person.id).collect();
    let aboard = numbers.len();
    numbers.sort();
    numbers.dedup();
    assert_eq!(numbers.len(), aboard);
    assert!(
        everybody()
            .filter(|person| person.side == Side::Foe)
            .count()
            > fight.foe.people.len()
    );
}

#[test]
fn a_layer_with_no_power_behind_it_goes_down_once_the_spare_ones_are_shot_off() {
    let mut ship = first_ship();
    ship.parts = vec![PartId::SparePlates];
    let mut fight = start(&FightSetup { ship, ..setup() });
    quiet(&mut fight);
    let bunks = room(&fight, US, RoomUse::Plain);
    fight.captain.people[0].going = Some(bunks);
    assert_eq!(fight.captain.shields.up, Layers(3));
    let dark = Order::SetPower {
        dial: Dial::Shields,
        to: Power(0),
    };
    let lit = Order::SetPower {
        dial: Dial::Shields,
        to: Power(2),
    };
    give(&mut fight, US, dark).expect("less is allowed");
    beat(&mut fight);
    assert_eq!(fight.captain.shields.up, Layers(2), "the spare ones stay");
    give(&mut fight, US, lit).expect("it was free");
    fight.shots = vec![incoming(GunId::Spit, Aim::Room(bunks)); 2];
    beats(&mut fight, 90);
    assert_eq!(fight.captain.shields.up, Layers(1), "one has come back");
    give(&mut fight, US, dark).expect("less is allowed");
    beat(&mut fight);
    assert_eq!(fight.captain.shields.up, Layers(0));
}

#[test]
fn static_in_a_dark_room_goes_nowhere_while_it_starves() {
    let mut fight = started();
    quiet(&mut fight);
    let engines = room(&fight, US, RoomUse::System(System::Engines));
    fight.captain.systems.engines.asked = Power(0);
    fight.captain.rooms[usize::from(engines.0)].noise = noise();
    let told = beats(&mut fight, 60);
    assert_eq!(
        told,
        [
            Moment::StaticGone {
                on: US,
                room: engines
            },
            Moment::Up {
                on: US,
                system: System::Engines
            }
        ]
    );
}

#[test]
fn a_jam_on_the_shields_lets_a_shot_of_the_same_beat_through() {
    let mut fight = started();
    quiet(&mut fight);
    let bunks = room(&fight, US, RoomUse::Plain);
    let shields = room(&fight, US, RoomUse::System(System::Shields));
    fight.captain.people[0].going = Some(bunks);
    fight.shots = vec![
        incoming(GunId::SmallJammer, Aim::Room(shields)),
        incoming(GunId::HeavyPulse, Aim::Room(bunks)),
    ];
    let hull = fight.captain.hull;
    beat(&mut fight);
    assert_eq!(fight.captain.hull, HullPoints(hull.0 - 5));
    let GunAction::Jammer { lasts, .. } = GunId::SmallJammer.spec().action else {
        panic!("it jams");
    };
    let jam = fight.captain.rooms[usize::from(shields.0)].jam;
    assert_eq!(jam.map(|jam| jam.left), Some(lasts), "all of it is to come");
}

#[test]
fn only_whoever_felled_somebody_learns_from_it() {
    let mut fight = started();
    quiet(&mut fight);
    let guns = room(&fight, US, RoomUse::System(System::Guns));
    fight.captain.people[0].going = Some(guns);
    beats(&mut fight, 60);
    fight.captain.shields.up = Layers(0);
    fight.shots = vec![incoming(GunId::Hatch, Aim::Room(guns))];
    beat(&mut fight);
    fight.captain.people[1].health = Health(1);
    let told = beats(&mut fight, 3);
    assert!(
        told.iter()
            .any(|moment| matches!(moment, Moment::Died { .. }))
    );
    let fought = |fight: &Fight| match &fight.captain.people[0].who {
        Who::Crew { skills, .. } => skills.fighting,
        Who::Mote => panic!("one of the crew"),
    };
    assert_eq!(fought(&fight), Practice(0), "both boarders still stand");
    fight.captain.people[1].health = Health(1);
    beats(&mut fight, 5);
    assert!(fought(&fight) > Practice(0));
}

/// A quiet foe with one hit of the captain's on a part of it, and the hull it
/// took.
fn hit_on(fight: &mut Fight, part: RoomId, gun: GunId) -> u16 {
    fight.foe.shields.up = Layers(0);
    fight.foe.systems.engines.asked = Power(0);
    fight.shots = vec![Shot {
        from: US,
        ..incoming(gun, Aim::Room(part))
    }];
    // Between two looks, so the foe's settings stay as they are here.
    fight.beat = Beats(1);
    let before = fight.foe.hull.0;
    beat(fight);
    before - fight.foe.hull.0
}

#[test]
fn a_hit_goes_deeper_where_nothing_is_left_to_break() {
    let mut fight = started();
    quiet(&mut fight);
    let throat = room(&fight, Side::Foe, RoomUse::System(System::Guns));
    fight.foe.systems.guns = Level(1);
    fight.foe.guns[0].on = false;
    assert_eq!(hit_on(&mut fight, throat, GunId::Needle), 4);
    assert_eq!(hit_on(&mut fight, throat, GunId::Needle), 6, "half again");
}

/// A burr looks after its sac, and its feelers hardly mend at all.
#[test]
fn a_body_mends_the_part_it_looks_after_and_neglects_the_rest() {
    let mut fight = start(&FightSetup {
        foe: FoeId::Burr,
        ..setup()
    });
    let sac = room(&fight, Side::Foe, RoomUse::System(System::Guns));
    let spines = room(&fight, Side::Foe, RoomUse::System(System::Shields));
    for part in [sac, spines] {
        fight.foe.rooms[usize::from(part.0)].damage = Level(1);
    }
    beats(&mut fight, 26);
    let left = |part: RoomId| fight.foe.rooms[usize::from(part.0)].damage;
    assert_eq!((left(sac), left(spines)), (Level(0), Level(1)));
}

#[test]
fn a_hurt_heart_slows_the_guns_and_the_shell() {
    let charge = |hurt: Level| {
        let mut fight = started();
        let heart = room(&fight, Side::Foe, RoomUse::Heart);
        fight.foe.reactor = Power(12);
        fight.foe.shields.up = Layers(0);
        fight.foe.rooms[usize::from(heart.0)].damage = hurt;
        beats(&mut fight, 15);
        (fight.foe.guns[0].charge, fight.foe.shields.charge)
    };
    let (whole, hurt) = (charge(Level(0)), charge(Level(6)));
    assert!(hurt.0 < whole.0 && hurt.1 < whole.1, "{whole:?} {hurt:?}");
}

/// The same ship and foe with and without each condition: what it is there to
/// change is changed, for the captain as for the foe.
#[test]
fn a_flood_of_power_hurries_the_guns_of_both() {
    let charges = |condition| {
        let mut fight = start(&FightSetup {
            condition,
            ..setup()
        });
        beats(&mut fight, 15);
        (fight.captain.guns[0].charge.0, fight.foe.guns[0].charge.0)
    };
    let (ours, theirs) = charges(None);
    let (ours_hot, theirs_hot) = charges(Some(ConditionId::PowerFlood));
    assert!(ours_hot > ours && theirs_hot > theirs);
}

/// The water around home is kind to one side: what lives there is slower at
/// all it does, and the captain's ship is as it always is.
#[test]
fn sheltered_water_slows_the_foe_and_nobody_else() {
    let after = |condition| {
        let mut fight = start(&FightSetup {
            condition,
            ..setup()
        });
        for vessel in [&mut fight.captain, &mut fight.foe] {
            vessel.shields.up = Layers(0);
            vessel.guns.truncate(1);
        }
        beats(&mut fight, 16);
        let done = |vessel: &Vessel| (vessel.guns[0].charge.0, vessel.shields.charge.0);
        (done(&fight.captain), done(&fight.foe))
    };
    let (ours, theirs) = after(None);
    let (ours_there, theirs_there) = after(Some(ConditionId::ShelteredWater));
    assert_eq!(ours_there, ours);
    assert_eq!(theirs_there.0, theirs.0 / 2);
    assert!(theirs_there.1 <= theirs.1);
}

#[test]
fn a_long_cold_keeps_what_is_broken_broken() {
    let left = |condition| {
        let mut fight = start(&FightSetup {
            foe: FoeId::Burr,
            condition,
            ..setup()
        });
        quiet(&mut fight);
        let guns = room(&fight, US, RoomUse::System(System::Guns));
        let sac = room(&fight, Side::Foe, RoomUse::System(System::Guns));
        fight.foe.systems.guns = Level(3);
        for gun in &mut fight.foe.guns {
            gun.on = false;
        }
        fight.captain.rooms[usize::from(guns.0)].damage = Level(1);
        fight.foe.rooms[usize::from(sac.0)].damage = Level(1);
        beats(&mut fight, 26);
        (
            fight.captain.rooms[usize::from(guns.0)].damage,
            fight.foe.rooms[usize::from(sac.0)].damage,
        )
    };
    assert_eq!(left(None), (Level(0), Level(0)));
    assert_eq!(left(Some(ConditionId::LongCold)), (Level(1), Level(1)));
}

#[test]
fn snow_settles_in_a_room_of_each_side() {
    let mut fight = start(&FightSetup {
        condition: Some(ConditionId::Snowfall),
        ..setup()
    });
    quiet(&mut fight);
    let quiet_rooms = |fight: &Fight| {
        [&fight.captain, &fight.foe].map(|vessel| vessel.rooms.iter().all(|r| r.noise.is_none()))
    };
    beats(&mut fight, 129);
    assert_eq!(quiet_rooms(&fight), [true, true]);
    beat(&mut fight);
    assert_eq!(quiet_rooms(&fight), [false, false]);
}
