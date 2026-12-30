use std::time::Duration;

use chrono::{DateTime, Days, TimeDelta, Utc};
use uuid::Uuid;

use super::encounter::{self, holds, scan_needs, shade, tier};
use super::flight::{act, base_fell, come_home, fight_over, pass_fuel};
use super::hunt::{self, Hunt};
use super::model::{
    Cargo, ChoiceId, Clock, Encounter, Facing, HelmDone, HelmOrder, HelmRefusal, Situation, Stakes,
    Told, Voyage, VoyageEnd, Wreck,
};
use crate::app::atlas::base::model::{
    DockOrder, DockRefusal, Good, OutpostLevel, OutpostState, WareSlot,
};
use crate::app::atlas::base::{dock, store, stowage};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::model::{PartEffect, Requirement};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage};
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{
    Deed, HouseMap, OldSignal, OutpostOnMap, OwnedWreck, Siege, WorldPhase,
};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{Item, Practice, Skill};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, HullPoints, Level, SiegeId, Wins, WreckId};
use crate::app::atlas::world::{Coord, Danger, Distance, HOME, SiteSlot, World, WorldSeed};

const WORLD: WorldSeed = WorldSeed(1);
const LUCK: RollSeed = RollSeed(4);
const HOUR: Duration = Duration::from_secs(3600);

fn me() -> CaptainId {
    CaptainId(Uuid::from_u128(1))
}

fn other() -> CaptainId {
    CaptainId(Uuid::from_u128(2))
}

fn now() -> DateTime<Utc> {
    DateTime::<Utc>::UNIX_EPOCH
}

fn clock() -> Clock {
    Clock {
        now: now(),
        hour: HOUR,
    }
}

fn house() -> HouseMap {
    ending::open(World::new(WORLD), 1)
}

/// A house that has taken all its bearings.
fn with_a_fix() -> HouseMap {
    let mut map = house();
    for n in 0..50 {
        map.bearings.take(now().date_naive() + Days::new(n));
    }
    map
}

fn captain() -> Captain {
    dock::new_captain(&World::new(WORLD), me(), now().date_naive())
}

fn ask(captain: &mut Captain, map: &HouseMap, order: HelmOrder) -> Result<HelmDone, HelmRefusal> {
    act(captain, me(), map, order, clock(), LUCK)
}

/// Do it, and hold the refusal to having changed nothing.
fn refused(captain: &Captain, map: &HouseMap, order: HelmOrder) -> HelmRefusal {
    let mut after = captain.clone();
    let refusal = ask(&mut after, map, order).expect_err("it should be refused");
    assert_eq!(&after, captain, "{order:?} changed something");
    refusal
}

fn voyage(captain: &mut Captain) -> &mut Voyage {
    match &mut captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage,
        elsewhere => panic!("not at the helm: {elsewhere:?}"),
    }
}

/// A captain out by hand and in the middle of nothing, in `at`.
fn out_at(at: Coord) -> Captain {
    let mut captain = captain();
    ask(&mut captain, &house(), HelmOrder::Launch { from: HOME }).expect("a new ship flies");
    let trip = voyage(&mut captain);
    trip.at = at;
    trip.came_from = at;
    captain
}

/// The nearest sector to home that is `wanted`, and one beside it, toward
/// home, to come from.
fn nearest(wanted: impl Fn(&World, Coord) -> bool) -> (Coord, Coord) {
    let world = World::new(WORLD);
    let at = Coord::all()
        .filter(|at| *at != HOME && wanted(&world, *at))
        .min_by_key(|at| at.distance(HOME))
        .expect("the map has one");
    let beside = at
        .neighbours()
        .min_by_key(|near| near.distance(HOME))
        .expect("every sector has neighbours");
    (at, beside)
}

fn is_nest(world: &World, at: Coord) -> bool {
    matches!(holds(world, at).encounter, Encounter::Nest(_))
}

fn is_event(world: &World, at: Coord) -> bool {
    matches!(holds(world, at).encounter, Encounter::Event(_))
}

/// Jump into the nearest nest: the captain in its fight, the map, where.
fn in_a_fight() -> (Captain, HouseMap, Coord, Coord) {
    let (at, beside) = nearest(is_nest);
    let map = house();
    let mut captain = out_at(beside);
    ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    (captain, map, at, beside)
}

fn ended(captain: &mut Captain, end: FightEnd) -> Fight {
    match &voyage(captain).now {
        Situation::Fight { fight, .. } => Fight {
            end: Some(end),
            ..(**fight).clone()
        },
        now => panic!("no fight: {now:?}"),
    }
}

fn over(captain: &mut Captain, map: &HouseMap, end: FightEnd) -> HelmDone {
    let fight = ended(captain, end);
    fight_over(captain, me(), map, &fight, clock()).expect("the fight has ended")
}

fn standing(at: Coord, level: OutpostLevel) -> OutpostOnMap {
    OutpostOnMap {
        at,
        state: OutpostState::Standing {
            level,
            toward_next: Salvage(0),
        },
    }
}

fn on(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

#[test]
fn a_ship_that_cannot_leave_does_not() {
    let mut map = house();
    let sound = captain();
    let home = HelmOrder::Launch { from: HOME };
    let elsewhere = on(40, 16);
    let from = HelmOrder::Launch { from: elsewhere };
    assert_eq!(
        refused(&sound, &map, from),
        HelmRefusal::NotABase { at: elsewhere }
    );
    map.outposts.push(standing(elsewhere, OutpostLevel::Post));
    assert_eq!(
        refused(&sound, &map, from),
        HelmRefusal::NoLitWay { to: elsewhere }
    );

    let mut wrecked = sound.clone();
    wrecked.ship.hull = HullPoints(0);
    assert_eq!(refused(&wrecked, &map, home), HelmRefusal::NeedsRepair);
    let mut empty = sound.clone();
    empty.ship.crew.clear();
    assert_eq!(refused(&empty, &map, home), HelmRefusal::NoCrew);
    let mut dry = sound.clone();
    dry.ship.tank = Fuel(0);
    assert_eq!(refused(&dry, &map, home), HelmRefusal::NoFuel);
    assert_eq!(refused(&sound, &map, HelmOrder::Dock), HelmRefusal::NotOut);
    assert_eq!(
        refused(&sound, &map, HelmOrder::AbandonCargo),
        HelmRefusal::NotAdrift
    );
    assert_eq!(refused(&out_at(HOME), &map, home), HelmRefusal::NotDocked);
}

/// The whole of a short trip: out of home, one still sector lit, and back.
#[test]
fn a_trip_out_and_back_banks_what_it_found() {
    let map = house();
    let to = HOME.neighbours().next().expect("home has neighbours");
    let mut captain = captain();
    let before = captain.clone();
    let launched = ask(&mut captain, &map, HelmOrder::Launch { from: HOME });
    assert_eq!(
        launched,
        Ok(HelmDone {
            deeds: vec![],
            told: Told::Launched,
            heard: vec![],
        })
    );
    assert_eq!(
        refused(&captain, &map, HelmOrder::Jump { to: on(35, 16) }),
        HelmRefusal::NotBeside { to: on(35, 16) }
    );
    let arrived = ask(&mut captain, &map, HelmOrder::Jump { to }).expect("one jump");
    assert_eq!(
        arrived,
        HelmDone {
            deeds: vec![
                Deed::Lit { at: to },
                Deed::Found {
                    at: to,
                    slot: SiteSlot::Main
                }
            ],
            told: Told::Arrived {
                met: Some(Encounter::Still)
            },
            heard: vec![],
        }
    );
    let trip = voyage(&mut captain).clone();
    assert_eq!((trip.at, trip.came_from), (to, HOME));
    assert_eq!(trip.lit, [to]);
    assert!(trip.cargo.salvage > Salvage(0));
    assert_eq!(
        refused(&captain, &map, HelmOrder::Dock),
        HelmRefusal::NotABase { at: to }
    );

    let mut lit = map.clone();
    lit.chart.light(to);
    let back = ask(&mut captain, &lit, HelmOrder::Jump { to: HOME }).expect("one jump");
    assert_eq!(
        back,
        HelmDone {
            deeds: vec![],
            told: Told::Arrived { met: None },
            heard: vec![],
        }
    );
    let docked = ask(&mut captain, &lit, HelmOrder::Dock).expect("home is a base");
    assert_eq!(
        docked.told,
        Told::Ended(VoyageEnd::Docked {
            at: HOME,
            banked: trip.cargo.clone()
        })
    );
    let mut expected = before;
    expected.bank = Salvage(expected.bank.0 + trip.cargo.salvage.0);
    // Two jumps, and one of them back for the sector lit.
    expected.ship.tank = Fuel(expected.ship.tank.0 - 1);
    assert_eq!(captain, expected);
}

#[test]
fn a_nest_beaten_is_lit_and_leaves_its_loot() {
    let (mut captain, map, at, _) = in_a_fight();
    for order in [
        HelmOrder::Jump { to: HOME },
        HelmOrder::Dock,
        HelmOrder::HandOver,
    ] {
        assert_eq!(refused(&captain, &map, order), HelmRefusal::Busy);
    }
    let running = match &voyage(&mut captain).now {
        Situation::Fight { fight, .. } => (**fight).clone(),
        now => panic!("no fight: {now:?}"),
    };
    assert_eq!(
        fight_over(&mut captain, me(), &map, &running, clock()),
        None,
        "it has not ended"
    );
    let done = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(done.deeds[0], Deed::Lit { at });
    let trip = voyage(&mut captain);
    assert_eq!((trip.at, &trip.now), (at, &Situation::Clear));
    assert_eq!(trip.lit, [at]);
    assert_eq!(
        done.told,
        Told::Fought {
            end: FightEnd::Won,
            gained: trip.cargo.clone(),
            ended: None
        }
    );
    assert!(trip.cargo.salvage > Salvage(0));
}

#[test]
fn leaving_a_fight_goes_back_and_scouts_what_was_there() {
    for end in [FightEnd::Left, FightEnd::FoeLeft] {
        let (mut captain, mut map, at, beside) = in_a_fight();
        let fuel = captain.ship.tank;
        let done = over(&mut captain, &map, end);
        assert_eq!(
            done,
            HelmDone {
                deeds: vec![Deed::Scouted { at }],
                told: Told::Fought {
                    end,
                    gained: Cargo::EMPTY,
                    ended: None
                },
                heard: vec![],
            }
        );
        assert_eq!(voyage(&mut captain).at, beside);
        assert_eq!(captain.ship.tank, fuel, "the jump away takes no fuel");

        map.chart.scout(at);
        ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("back in");
        assert_eq!(over(&mut captain, &map, end).deeds, [], "known already");
    }
}

#[test]
fn a_fight_lost_is_a_wreck_and_a_tow() {
    for end in [FightEnd::HullLost, FightEnd::CrewLost] {
        let (mut captain, map, at, _) = in_a_fight();
        let cargo = Cargo {
            salvage: Salvage(31),
            items: vec![Item::Part(PartId::LongEar)],
        };
        voyage(&mut captain).cargo = cargo.clone();
        let mut fight = ended(&mut captain, end);
        let dead = captain.ship.crew[1].clone();
        fight.captain.lost = vec![dead.id];
        fight.captain.people.retain(|person| match &person.who {
            crate::app::atlas::fight::model::Who::Crew { id, .. } => *id != dead.id,
            crate::app::atlas::fight::model::Who::Mote => true,
        });
        let Encounter::Nest(by) = holds(&map.world, at).encounter else {
            panic!("it was a nest");
        };
        let before = captain.clone();
        let done = fight_over(&mut captain, me(), &map, &fight, clock()).expect("it ended");
        assert_eq!(
            done,
            HelmDone {
                deeds: vec![
                    Deed::CrewLost {
                        at,
                        name: dead.name
                    },
                    Deed::Scouted { at },
                    Deed::Wrecked { at, by, cargo },
                ],
                told: Told::Fought {
                    end,
                    gained: Cargo::EMPTY,
                    ended: Some(VoyageEnd::Wrecked { at, by }),
                },
                heard: vec![],
            }
        );
        let mut expected = before;
        expected.whereabouts = Whereabouts::Docked { at: HOME };
        expected.ship.hull = HullPoints(10);
        expected.ship.crew.remove(1);
        assert_eq!(captain, expected, "what is fitted stays fitted");
    }
}

#[test]
fn somebody_else_may_light_it_while_the_fight_is_on() {
    let (mut captain, mut map, at, _) = in_a_fight();
    map.chart.light(at);
    let done = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(done.deeds, []);
    let trip = voyage(&mut captain);
    assert_eq!(trip.lit, []);
    assert!(trip.cargo.salvage > Salvage(0), "the loot is still theirs");
}

/// A house with light around home, a captain at the dock in it, and the
/// first of the day's hunts.
fn hunting() -> (Captain, HouseMap, Hunt) {
    let mut map = house();
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(5)) {
        map.chart.light(at);
    }
    let captain = captain();
    let hunt = hunt::today(&map, me(), now().date_naive(), &captain)[0];
    (captain, map, hunt)
}

/// Fly there from home: the last jump is the fight.
fn into_the_hunt(captain: &mut Captain, map: &HouseMap, hunt: Hunt) -> HelmDone {
    ask(captain, map, HelmOrder::Launch { from: HOME }).expect("a new ship flies");
    let beside = hunt
        .at
        .neighbours()
        .min_by_key(|near| near.distance(HOME))
        .expect("every sector has neighbours");
    voyage(captain).at = beside;
    ask(captain, map, HelmOrder::Jump { to: hunt.at }).expect("one jump")
}

#[test]
fn a_hunt_won_is_paid_once_and_lights_nothing() {
    let (mut captain, map, hunt) = hunting();
    let done = into_the_hunt(&mut captain, &map, hunt);
    assert_eq!(done.told, Told::Faced { foe: hunt.foe });
    assert_eq!(done.deeds, []);
    let Situation::Fight { stakes, fight } = &voyage(&mut captain).now else {
        panic!("the fight should be on");
    };
    assert_eq!(*stakes, Stakes::Hunt);
    assert_eq!(fight.condition, Some(ConditionId::ShelteredWater));

    let won = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(won.deeds, []);
    assert_eq!(voyage(&mut captain).cargo.salvage, hunt.pays);
    assert_eq!(voyage(&mut captain).lit, []);
    assert_eq!(captain.today.hunted, [hunt.at]);
    let list = hunt::today(&map, me(), now().date_naive(), &captain);
    assert_eq!(list[0], Hunt { done: true, ..hunt });

    // Nothing waits there any more.
    let trip = voyage(&mut captain);
    trip.at = trip.came_from;
    ask(&mut captain, &map, HelmOrder::Jump { to: hunt.at }).expect("one jump");
    assert_eq!(voyage(&mut captain).now, Situation::Clear);
}

#[test]
fn a_hunt_that_was_not_won_is_still_there() {
    for end in [FightEnd::Left, FightEnd::FoeLeft, FightEnd::HullLost] {
        let (mut captain, map, hunt) = hunting();
        into_the_hunt(&mut captain, &map, hunt);
        let deeds = over(&mut captain, &map, end).deeds;
        assert!(
            deeds
                .iter()
                .all(|deed| matches!(deed, Deed::Wrecked { .. } | Deed::CrewLost { .. })),
            "nothing about the sector: {deeds:?}"
        );
        assert_eq!(captain.today.hunted, []);
        assert_eq!(
            hunt::today(&map, me(), now().date_naive(), &captain)[0],
            hunt
        );
    }
}

/// A trip that goes on past midnight keeps the hunts it left with.
#[test]
fn midnight_does_not_take_a_hunt_away() {
    let (mut captain, map, hunt) = hunting();
    ask(&mut captain, &map, HelmOrder::Launch { from: HOME }).expect("a new ship flies");
    let tomorrow = now().date_naive() + Days::new(1);
    assert_eq!(hunt::today(&map, me(), tomorrow, &captain)[0], hunt);
    ask(&mut captain, &map, HelmOrder::Dock).expect("it never left");
    let fresh = hunt::today(&map, me(), tomorrow, &captain);
    assert_ne!(fresh[0], hunt, "back at the dock it is another day");
}

#[test]
fn an_event_waits_for_a_choice_and_lights_its_sector() {
    let (at, beside) = nearest(is_event);
    let map = house();
    let mut captain = out_at(beside);
    ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    assert_eq!(
        refused(&captain, &map, HelmOrder::HandOver),
        HelmRefusal::Busy
    );
    let none = HelmOrder::Choose(ChoiceId::Bold(200));
    assert_eq!(refused(&captain, &map, none), HelmRefusal::NoSuchChoice);
    let safe = HelmOrder::Choose(ChoiceId::Safe);
    let done = ask(&mut captain, &map, safe).expect("always open");
    assert!(done.deeds.contains(&Deed::Lit { at }));
    let trip = voyage(&mut captain);
    assert_eq!(trip.now, Situation::Clear);
    let gained = trip.cargo.clone();
    assert!(matches!(done.told, Told::Chosen { gained: told, .. } if told == gained));
    assert_eq!(refused(&captain, &map, safe), HelmRefusal::NoSuchChoice);
}

#[test]
fn a_scan_scouts_for_everyone_and_takes_a_jump_of_fuel() {
    let (at, beside) =
        nearest(|world, at| is_nest(world, at) && tier(world, at) > tier(world, HOME));
    let mut map = house();
    let needs = scan_needs(tier(&map.world, at));
    let mut captain = out_at(beside);
    captain.ship.systems.scanner = Level(needs.0 - 1);
    let order = HelmOrder::Scan { at };
    assert_eq!(
        refused(&captain, &map, order),
        HelmRefusal::WeakScanner { needs }
    );
    captain.ship.systems.scanner = needs;
    let fuel = captain.ship.tank;
    let scanned = HelmDone {
        deeds: vec![Deed::Scouted { at }],
        told: Told::Scanned(holds(&map.world, at)),
        heard: vec![],
    };
    let mut free = captain.clone();
    assert_eq!(ask(&mut captain, &map, order), Ok(scanned.clone()));
    assert_eq!(captain.ship.tank, Fuel(fuel.0 - 1));

    map.outposts.push(standing(beside, OutpostLevel::Beacon));
    assert_eq!(ask(&mut free, &map, order), Ok(scanned));
    assert_eq!(free.ship.tank, fuel, "a beacon looks for nothing");

    map.chart.scout(at);
    assert_eq!(refused(&free, &map, order), HelmRefusal::NothingToScan);
}

/// Searching turns up every hidden site there is, one after the other, and
/// a sector with none is never said to have none.
#[test]
fn a_lit_sector_is_searched_for_its_hidden_sites() {
    let two = SiteSlot::from_number(2).expect("the second hidden one");
    let one = SiteSlot::from_number(1).expect("the first hidden one");
    let (full, _) = nearest(|world, at| world.sector(at).site(two).is_some());
    let (bare, _) = nearest(|world, at| world.sector(at).site(one).is_none());
    for (at, expected) in [(full, vec![one, two]), (bare, vec![])] {
        let mut map = house();
        map.chart.light(at);
        let mut captain = out_at(at);
        let mut found = Vec::new();
        for _ in 0..40 {
            captain.ship.tank = Fuel(5);
            match ask(&mut captain, &map, HelmOrder::Scan { at }) {
                Ok(HelmDone {
                    deeds,
                    told: Told::Searched { site: Some(slot) },
                    ..
                }) => {
                    assert_eq!(deeds, [Deed::Found { at, slot }]);
                    map.chart.find(at, slot);
                    found.push(slot);
                }
                Ok(HelmDone {
                    deeds,
                    told: Told::Searched { site: None },
                    ..
                }) => assert_eq!(deeds, []),
                Ok(done) => panic!("{done:?}"),
                Err(refusal) => {
                    assert_eq!(refusal, HelmRefusal::NothingToScan);
                    assert_eq!(found.len(), 2, "only once both are on the map");
                    break;
                }
            }
        }
        assert_eq!(found, expected, "{at:?}");
    }
}

#[test]
fn a_lock_opens_to_whoever_has_the_key_and_once() {
    let (at, _) = nearest(|world, at| holds(world, at).lock.is_some());
    let mut map = house();
    let lock = holds(&map.world, at).lock.expect("it has one");
    let mut captain = out_at(at);
    let open = HelmOrder::OpenLock;
    assert_eq!(refused(&captain, &map, open), HelmRefusal::NoLock, "dark");
    map.chart.light(at);
    captain.ship.parts.clear();
    captain.ship.systems.scanner = Level(0);
    captain.ship.systems.engines = Level(0);
    captain.ship.systems.guns = Level(0);
    captain.ship.systems.shields = Level(0);
    captain.ship.systems.medbay = Level(0);
    for hand in &mut captain.ship.crew {
        for skill in [
            Skill::Helm,
            Skill::Engines,
            Skill::Shields,
            Skill::Guns,
            Skill::Repair,
            Skill::Fighting,
        ] {
            *stowage::practised(&mut hand.skills, skill) = Practice(0);
        }
    }
    assert_eq!(refused(&captain, &map, open), HelmRefusal::LockWants(lock));
    match lock.spec().needs {
        Requirement::Part(part) => captain.ship.parts.push(part),
        Requirement::System { .. } => {
            captain.ship.systems = crate::app::atlas::ship::model::SystemLevels {
                guns: Level(9),
                shields: Level(9),
                engines: Level(9),
                scanner: Level(9),
                medbay: Level(9),
            }
        }
        Requirement::Crew { skill, .. } => {
            *stowage::practised(&mut captain.ship.crew[0].skills, skill) = Practice::VETERAN;
        }
    }
    let done = ask(&mut captain, &map, open).expect("the key fits");
    assert_eq!(done.deeds[0], Deed::LockOpened { at, lock });
    map.opened.push(at);
    assert_eq!(refused(&captain, &map, open), HelmRefusal::NoLock);
}

/// A captain with one jump left who uses it: adrift, with 30 salvage and
/// three parts aboard.
fn adrift() -> (Captain, HouseMap, Coord) {
    let mut map = house();
    let (at, beside) = (on(35, 16), on(34, 16));
    map.chart.light(at);
    let mut captain = out_at(beside);
    captain.ship.tank = Fuel(1);
    voyage(&mut captain).cargo = Cargo {
        salvage: Salvage(31),
        items: vec![Item::Part(PartId::LongEar); 3],
    };
    let done = ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("the last jump");
    assert_eq!(
        done,
        HelmDone {
            deeds: vec![Deed::WentAdrift { at }],
            told: Told::Ended(VoyageEnd::Adrift { at }),
            heard: vec![],
        }
    );
    (captain, map, at)
}

#[test]
fn an_empty_tank_is_adrift_until_the_tow_comes_for_half_the_cargo() {
    let (mut captain, map, _) = adrift();
    let jump = HelmOrder::Jump { to: on(34, 16) };
    assert_eq!(refused(&captain, &map, jump), HelmRefusal::NoFuel);
    let early = now() + TimeDelta::hours(12) - TimeDelta::seconds(1);
    assert_eq!(come_home(&mut captain, early), None);
    let mut expected = captain.clone();
    let banked = Cargo {
        salvage: Salvage(16),
        items: vec![Item::Part(PartId::LongEar); 2],
    };
    assert_eq!(
        come_home(&mut captain, now() + TimeDelta::hours(12)),
        Some(VoyageEnd::Docked {
            at: HOME,
            banked: banked.clone()
        })
    );
    expected.bank = Salvage(expected.bank.0 + 16);
    expected.locker = banked.items;
    expected.ship.tank = Fuel(4);
    expected.whereabouts = Whereabouts::Docked { at: HOME };
    assert_eq!(captain, expected);
}

#[test]
fn a_captain_adrift_can_give_the_cargo_up_and_be_home() {
    let (mut captain, map, _) = adrift();
    let mut before = captain.clone();
    before.ship.tank = Fuel(4);
    let done = ask(&mut captain, &map, HelmOrder::AbandonCargo).expect("adrift");
    assert_eq!(
        done.told,
        Told::Ended(VoyageEnd::Docked {
            at: HOME,
            banked: Cargo::EMPTY
        })
    );
    assert_eq!(
        captain,
        Captain {
            whereabouts: Whereabouts::Docked { at: HOME },
            ..before
        }
    );
}

#[test]
fn another_captain_can_pass_fuel_but_not_their_last() {
    let (mut stranded, _, at) = adrift();
    let resumed = match &stranded.whereabouts {
        Whereabouts::Adrift(adrift) => adrift.voyage.clone(),
        elsewhere => panic!("{elsewhere:?}"),
    };
    let mut helper = out_at(on(34, 16));
    let pass = |helper: &mut Captain, stranded: &mut Captain, fuel| {
        pass_fuel(helper, stranded, WorldPhase::Open, other(), Fuel(fuel))
    };
    assert_eq!(
        pass(&mut helper, &mut stranded, 2),
        Err(HelmRefusal::NobodyAdrift),
        "a sector away"
    );
    voyage(&mut helper).at = at;
    let tank = helper.ship.tank.0;
    for fuel in [0, tank] {
        assert_eq!(
            pass(&mut helper, &mut stranded, fuel),
            Err(HelmRefusal::NoFuel)
        );
    }
    assert_eq!(
        pass(&mut helper, &mut stranded, 3),
        Ok(HelmDone {
            deeds: vec![Deed::FuelPassed {
                at,
                to: other(),
                fuel: Fuel(3)
            }],
            told: Told::FuelPassed { fuel: Fuel(3) },
            heard: vec![],
        })
    );
    assert_eq!(helper.ship.tank, Fuel(tank - 3));
    assert_eq!(stranded.ship.tank, Fuel(3));
    assert_eq!(stranded.whereabouts, Whereabouts::Voyage(Box::new(resumed)));
}

#[test]
fn the_autopilot_brings_a_ship_home_on_half_the_fuel_and_real_time() {
    let map = house();
    let at = on(37, 16);
    let mut captain = out_at(at);
    let cargo = Cargo {
        salvage: Salvage(9),
        items: vec![],
    };
    voyage(&mut captain).cargo = cargo.clone();
    captain.ship.tank = Fuel(2);
    assert_eq!(
        refused(&captain, &map, HelmOrder::HandOver),
        HelmRefusal::NoFuel,
        "five sectors take three"
    );
    captain.ship.tank = Fuel(4);
    let lands_at = now() + TimeDelta::hours(12);
    let done = ask(&mut captain, &map, HelmOrder::HandOver).expect("enough");
    assert_eq!(done.told, Told::HandedOver { lands_at });
    assert_eq!(captain.ship.tank, Fuel(1));
    assert_eq!(
        refused(&captain, &map, HelmOrder::Dock),
        HelmRefusal::NotOut
    );
    assert_eq!(
        come_home(&mut captain, lands_at - TimeDelta::hours(1)),
        None
    );
    assert_eq!(
        come_home(&mut captain, lands_at),
        Some(VoyageEnd::Docked {
            at: HOME,
            banked: cargo
        })
    );
    let mut at_base = out_at(HOME);
    let done = ask(&mut at_base, &map, HelmOrder::HandOver).expect("nowhere to go");
    assert!(matches!(done.told, Told::Ended(VoyageEnd::Docked { .. })));
}

/// An outpost six sectors out with a lit road home, and a captain docked at
/// it.
fn at_an_outpost() -> (Captain, HouseMap) {
    let mut map = house();
    let post = on(38, 16);
    map.outposts.push(standing(post, OutpostLevel::Post));
    for x in 33..38 {
        map.chart.light(on(x, 16));
    }
    let mut captain = captain();
    captain.whereabouts = Whereabouts::Docked { at: post };
    (captain, map)
}

/// Nobody is stranded: a sound ship can fly the gap or be fetched, for
/// nothing and in as long as an expedition from there takes.
#[test]
fn a_ship_that_is_cut_off_is_towed_home_for_nothing() {
    let (mut captain, mut map) = at_an_outpost();
    let order = HelmOrder::TowHome;
    assert_eq!(refused(&captain, &map, order), HelmRefusal::RoadHome);
    let at_home = self::captain();
    assert_eq!(refused(&at_home, &map, order), HelmRefusal::RoadHome);
    map.chart.take(on(35, 16));
    let docked = captain.clone();
    let done = ask(&mut captain, &map, order).expect("the road is cut");
    let lands_at = now() + TimeDelta::hours(24);
    assert_eq!((done.deeds, done.told), (vec![], Told::Towed { lands_at }));
    assert_eq!(refused(&captain, &map, order), HelmRefusal::NotDocked);
    let early = lands_at - TimeDelta::seconds(1);
    assert_eq!(come_home(&mut captain, early), None);
    let (at, banked) = (HOME, Cargo::EMPTY);
    let landed = come_home(&mut captain, lands_at);
    assert_eq!(landed, Some(VoyageEnd::Docked { at, banked }));
    let whereabouts = Whereabouts::Docked { at: HOME };
    assert_eq!(
        captain,
        Captain {
            whereabouts,
            ..docked
        }
    );
}

/// The same tow for every ship, whatever is wrong with it and also when the
/// world is finished: none is home at once from a base that stands.
#[test]
fn a_ship_that_cannot_fly_waits_for_the_same_tow() {
    let (sound, mut map) = at_an_outpost();
    map.chart.take(on(35, 16));
    let [mut empty, mut broken, mut dry] = [sound.clone(), sound.clone(), sound.clone()];
    empty.ship.crew.clear();
    broken.ship.hull = HullPoints(0);
    dry.ship.tank = Fuel(0);
    let lands_at = now() + TimeDelta::hours(24);
    for phase in [WorldPhase::Open, ending::close(now())] {
        map.phase = phase;
        for mut captain in [&sound, &empty, &broken, &dry].map(Captain::clone) {
            let home = DockOrder::MoveTo { base: HOME };
            let at_once = dock::act(&mut captain, &map, home, now().date_naive());
            assert_eq!(at_once, Err(DockRefusal::NoLitWay));
            let done = ask(&mut captain, &map, HelmOrder::TowHome).expect("the road is cut");
            assert_eq!((done.deeds, done.told), (vec![], Told::Towed { lands_at }));
            come_home(&mut captain, lands_at).expect("it is due");
            assert_eq!(captain.whereabouts, Whereabouts::Docked { at: HOME });
        }
    }
}

/// Half to whoever gets there and half to whose it was, or all of it for
/// one's own, or one with no owner left.
#[test]
fn a_wreck_is_recovered_for_half_the_salvage() {
    let at = on(34, 16);
    let cargo = Cargo {
        salvage: Salvage(21),
        items: vec![Item::Part(PartId::LongEar), Item::Part(PartId::CuttingArm)],
    };
    let wreck = WreckId(Uuid::from_u128(7));
    let share = |owner, mine: Cargo, owed: Cargo| {
        let mut map = house();
        map.chart.light(at);
        map.wrecks.push(OwnedWreck {
            wreck: Wreck {
                id: wreck,
                at,
                cargo: cargo.clone(),
                fell_at: now(),
            },
            owner,
        });
        let mut captain = out_at(on(33, 16));
        let done = ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
        assert_eq!(
            done.deeds,
            [Deed::WreckRecovered {
                wreck,
                at,
                owner,
                owed
            }]
        );
        assert_eq!(voyage(&mut captain).cargo, mine);
    };
    // Things are nobody's fee: they all go back.
    let half = |salvage, items: &[Item]| Cargo {
        salvage: Salvage(salvage),
        items: items.to_vec(),
    };
    share(Some(other()), half(11, &[]), half(10, &cargo.items));
    share(Some(me()), cargo.clone(), Cargo::EMPTY);
    share(None, cargo.clone(), Cargo::EMPTY);
}

#[test]
fn a_siege_is_fought_in_the_shelter_of_its_ground() {
    let fought_at = |out| {
        let at = Coord::all()
            .find(|at| at.distance(HOME) == Distance(out))
            .expect("a sector that far out");
        let mut map = house();
        map.chart.light(at);
        map.outposts.push(standing(at, OutpostLevel::Post));
        let id = SiegeId(Uuid::from_u128(3));
        map.sieges.push(Siege {
            id,
            at,
            foe: crate::app::atlas::content::foes::FoeId::ALL[0],
            needs: Wins(2),
            won_by: vec![],
            opened_at: now(),
            closes_at: now() + TimeDelta::hours(1),
        });
        let mut captain = captain();
        captain.whereabouts = Whereabouts::Docked { at };
        ask(&mut captain, &map, HelmOrder::Defend { siege: id }).expect("docked right there");
        match &voyage(&mut captain).now {
            Situation::Fight { fight, .. } => fight.condition,
            other => panic!("the fight should be on: {other:?}"),
        }
    };
    assert_eq!(fought_at(2), Some(ConditionId::ShelteredWater));
    assert_eq!(fought_at(4), Some(ConditionId::Shallows));
    assert_eq!(fought_at(5), None);
}

#[test]
fn a_wave_counts_once_and_only_while_the_siege_goes_on() {
    let at = on(38, 16);
    let mut map = house();
    map.chart.light(at);
    map.outposts.push(standing(at, OutpostLevel::Post));
    let id = SiegeId(Uuid::from_u128(3));
    map.sieges.push(Siege {
        id,
        at,
        foe: crate::app::atlas::content::foes::FoeId::ALL[0],
        needs: Wins(2),
        won_by: vec![],
        opened_at: now(),
        closes_at: now() + TimeDelta::hours(1),
    });
    let defend = HelmOrder::Defend { siege: id };
    assert_eq!(refused(&captain(), &map, defend), HelmRefusal::NoSiege);
    let mut docked = captain();
    docked.whereabouts = Whereabouts::Docked { at };
    let mut captain = docked.clone();
    ask(&mut captain, &map, defend).expect("docked right there");
    let done = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(done.deeds, [Deed::WaveBeaten { siege: id, at }]);
    assert_eq!(voyage(&mut captain).at, at);

    let mut lost = docked.clone();
    ask(&mut lost, &map, defend).expect("docked right there");
    let done = over(&mut lost, &map, FightEnd::HullLost);
    assert!(matches!(done.deeds[..], [Deed::Wrecked { .. }]));
    assert_eq!(lost.whereabouts, docked.whereabouts);
    lost.ship.hull = HullPoints(9);
    assert_eq!(refused(&lost, &map, defend), HelmRefusal::TriedToday);

    map.sieges[0].won_by.push(me());
    assert_eq!(refused(&captain, &map, defend), HelmRefusal::AlreadyWon);
    map.sieges[0].won_by = vec![other(), CaptainId(Uuid::from_u128(4))];
    assert_eq!(refused(&captain, &map, defend), HelmRefusal::NoSiege);
    let mut late = docked;
    map.sieges[0].won_by.clear();
    ask(&mut late, &map, defend).expect("it goes on");
    map.sieges.clear();
    let done = over(&mut late, &map, FightEnd::Won);
    assert_eq!(done.deeds, [], "it was over before the fight was");
}

/// Looked at or flown into it costs what any sector does, tells nobody
/// anything and holds nobody.
#[test]
fn the_source_is_static_until_the_house_has_its_fix() {
    let (at, beside) = nearest(|world, at| world.is_source(at));
    let map = house();
    let nothing = HelmDone {
        deeds: vec![],
        told: Told::Static,
        heard: vec![],
    };
    let before = out_at(beside);
    let scan = HelmOrder::Scan { at };
    assert_eq!(
        refused(&before, &map, scan),
        HelmRefusal::WeakScanner { needs: Level(3) },
        "as anywhere in the deep"
    );
    let mut looking = before.clone();
    looking.ship.systems.scanner = Level(3);
    let mut expected = looking.clone();
    expected.ship.tank = Fuel(expected.ship.tank.0 - 1);
    assert_eq!(ask(&mut looking, &map, scan), Ok(nothing.clone()));
    assert_eq!(looking, expected);

    let mut there = before.clone();
    let mut expected = before;
    expected.ship.tank = Fuel(expected.ship.tank.0 - 1);
    voyage(&mut expected).at = at;
    let jump = HelmOrder::Jump { to: at };
    assert_eq!(ask(&mut there, &map, jump), Ok(nothing));
    assert_eq!(there, expected);
    for facing in [Facing::Voice(VoiceId::Hum), Facing::Heart] {
        let face = HelmOrder::Face(facing);
        assert_eq!(refused(&there, &map, face), HelmRefusal::NoFix);
    }
    ask(&mut there, &map, HelmOrder::Jump { to: beside }).expect("it can go on");

    let mut found = looking;
    let done = ask(&mut found, &with_a_fix(), scan).expect("it has the fuel");
    assert_eq!(done.deeds, [Deed::Scouted { at }]);
}

/// Whichever way the sector was cleared, and once a day.
#[test]
fn new_ground_past_the_wall_is_a_bearing_for_whoever_lit_it() {
    let still = |world: &World, at| holds(world, at).encounter == Encounter::Still;
    let mut map = house();
    let mut first = map.bearings;
    let nth = first.take(now().date_naive()).expect("the first");

    let (at, beside) = nearest(|world, at| at.is_deep() && still(world, at));
    let mut captain = out_at(beside);
    let jump = HelmOrder::Jump { to: at };
    let slot = SiteSlot::Main;
    let done = ask(&mut captain, &map, jump).expect("one jump");
    let lit = [Deed::Lit { at }, Deed::Found { at, slot }];
    let bearing = Deed::BearingTaken { at, nth };
    assert_eq!(done.deeds[..2], lit);
    assert_eq!(done.deeds[2..], [bearing]);

    let (at, beside) = nearest(|world, at| at.is_deep() && is_nest(world, at));
    let mut captain = out_at(beside);
    let jump = HelmOrder::Jump { to: at };
    ask(&mut captain, &map, jump).expect("one jump");
    let mut second = captain.clone();
    let done = over(&mut captain, &map, FightEnd::Won);
    assert!(done.deeds.contains(&Deed::BearingTaken { at, nth }));

    map.bearings.take(now().date_naive());
    let done = over(&mut second, &map, FightEnd::Won);
    assert!(done.deeds.contains(&Deed::Lit { at }));
    let is_bearing = |deed: &Deed| matches!(deed, Deed::BearingTaken { .. });
    assert!(!done.deeds.iter().any(is_bearing), "one a day");
}

#[test]
fn the_source_is_lit_when_the_heart_falls() {
    let (at, beside) = nearest(|world, at| world.is_source(at));
    let mut map = with_a_fix();
    // Two wins for the heart.
    map.active = 8;
    let mut captain = out_at(beside);
    let voice = HelmOrder::Face(Facing::Voice(VoiceId::Hum));
    let heart = HelmOrder::Face(Facing::Heart);
    assert_eq!(refused(&captain, &map, voice), HelmRefusal::NothingThere);
    let done = ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    assert_eq!(
        done,
        HelmDone {
            deeds: vec![Deed::Scouted { at }],
            told: Told::Arrived {
                met: Some(Encounter::OldSignal)
            },
            heard: vec![],
        }
    );
    map.chart.scout(at);
    assert_eq!(refused(&captain, &map, heart), HelmRefusal::NotSinging);
    ask(&mut captain, &map, voice).expect("it sings");
    let calm = ended(&mut captain, FightEnd::Won).condition;
    assert_eq!(calm, None, "in the eye of the storm");
    let done = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(
        done.deeds,
        [Deed::VoiceBeaten {
            voice: VoiceId::Hum
        }]
    );

    let open = |won_by| OldSignal::Open {
        until: now() + TimeDelta::hours(1),
        needs: Wins(2),
        won_by,
    };
    map.signal = open(vec![]);
    let mut second = captain.clone();
    ask(&mut captain, &map, heart).expect("it is open");
    let done = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(done.deeds, [Deed::HeartBeaten], "one more to go");
    map.signal = open(vec![me()]);
    assert_eq!(refused(&captain, &map, heart), HelmRefusal::AlreadyWon);
    map.signal = open(vec![other()]);
    ask(&mut second, &map, heart).expect("it is open");
    let done = over(&mut second, &map, FightEnd::Won);
    assert_eq!(
        done.deeds,
        [
            Deed::HeartBeaten,
            Deed::Lit { at },
            Deed::Found {
                at,
                slot: SiteSlot::Main
            }
        ]
    );
}

#[test]
fn a_finished_world_lets_ships_home_and_nothing_else() {
    let mut map = house();
    map.phase = ending::close(now());
    let at = on(38, 16);
    let docked = captain();
    let target = HelmOrder::SendOut {
        id: ExpeditionId(Uuid::from_u128(1)),
        target: at,
    };
    for order in [HelmOrder::Launch { from: HOME }, target] {
        assert_eq!(refused(&docked, &map, order), HelmRefusal::WorldClosed);
    }
    let mut out = out_at(at);
    out.ship.tank = Fuel(1);
    for order in [
        HelmOrder::Jump { to: on(39, 16) },
        HelmOrder::Scan { at },
        HelmOrder::OpenLock,
    ] {
        assert_eq!(refused(&out, &map, order), HelmRefusal::WorldClosed);
    }
    ask(&mut out, &map, HelmOrder::HandOver).expect("on the last of the tank");

    let (mut fighting, _, _, _) = in_a_fight();
    let done = over(&mut fighting, &map, FightEnd::Won);
    assert_eq!(done.deeds, []);
    assert_eq!(voyage(&mut fighting).lit, []);
}

#[test]
fn a_ship_is_sent_as_far_as_its_tank_reaches() {
    let map = house();
    let docked = captain();
    let tank = docked.ship.tank;
    let id = ExpeditionId(Uuid::from_u128(1));
    let send = |target| HelmOrder::SendOut { id, target };
    assert_eq!(
        refused(&docked, &map, send(HOME)),
        HelmRefusal::NothingThere
    );
    let far = on(32 + i32::from(tank.0) + 1, 16);
    assert_eq!(
        refused(&docked, &map, send(far)),
        HelmRefusal::OutOfRange {
            distance: HOME.distance(far),
            tank
        }
    );
    let mut captain = docked.clone();
    let done = ask(&mut captain, &map, send(on(35, 16))).expect("three sectors");
    let lands_at = now() + TimeDelta::hours(6);
    assert_eq!(done.told, Told::SentOut { lands_at });
    assert_eq!(captain.ship.tank, Fuel(tank.0 - 3));
}

/// With a part that slips past nests, some are passed: still dark, no
/// fight, and the ship in the middle of it.
#[test]
fn a_quiet_ship_slips_past_some_nests() {
    let slips = PartId::ALL
        .into_iter()
        .find(|part| matches!(part.spec().effect, PartEffect::SlipsPast(_)));
    let Some(part) = slips else {
        return;
    };
    let (at, beside) = nearest(is_nest);
    let map = house();
    let passed = (0..100)
        .filter(|luck| {
            let mut captain = captain();
            captain.ship.parts = vec![part];
            let launch = HelmOrder::Launch { from: HOME };
            act(&mut captain, me(), &map, launch, clock(), RollSeed(*luck)).expect("it flies");
            voyage(&mut captain).at = beside;
            let done = ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
            assert_eq!(done.deeds, []);
            let slipped = matches!(done.told, Told::SlippedPast { .. });
            assert_eq!(slipped, voyage(&mut captain).now == Situation::Clear);
            slipped
        })
        .count();
    assert!((5..=95).contains(&passed), "{passed} of 100");
}

/// A storm's condition is in the fight that happens in it.
#[test]
fn a_storm_bends_the_fight_in_it() {
    let (at, beside) =
        nearest(|world, at| is_nest(world, at) && world.sector(at).danger == Danger::Storm);
    let map = house();
    let mut captain = out_at(beside);
    ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    let condition = ended(&mut captain, FightEnd::Won).condition;
    assert!(condition.is_some());
    assert_eq!(condition, encounter::holds(&map.world, at).condition);
}

/// A wave, a voice and the heart alike, whichever way it was not won, for
/// the rest of that day.
#[test]
fn a_shared_fight_that_was_not_won_is_over_for_the_day() {
    let (at, _) = nearest(|world, at| world.is_source(at));
    let map = with_a_fix();
    let hum = HelmOrder::Face(Facing::Voice(VoiceId::Hum));
    let click = HelmOrder::Face(Facing::Voice(VoiceId::Click));
    for end in [FightEnd::Left, FightEnd::FoeLeft] {
        let mut captain = out_at(at);
        ask(&mut captain, &map, hum).expect("it sings");
        over(&mut captain, &map, end);
        assert_eq!(refused(&captain, &map, hum), HelmRefusal::TriedToday);
        // On the same trip, and on another one that day.
        let mut again = out_at(at);
        again.today = dock::had(&captain, now().date_naive());
        assert_eq!(refused(&again, &map, hum), HelmRefusal::TriedToday);
        ask(&mut captain.clone(), &map, click).expect("another one is another");
        let tomorrow = Clock {
            now: now() + TimeDelta::days(1),
            hour: HOUR,
        };
        act(&mut captain, me(), &map, hum, tomorrow, LUCK).expect("a new day");
    }
}

/// Leaving puts the ship where it came from, once: the dark it fled is not
/// behind it.
#[test]
fn nobody_flees_into_the_dark() {
    let (mut captain, map, _, beside) = in_a_fight();
    over(&mut captain, &map, FightEnd::Left);
    let trip = voyage(&mut captain);
    assert_eq!((trip.at, trip.came_from), (beside, beside));
}

#[test]
fn an_event_somebody_else_settled_gives_nothing() {
    let (at, beside) = nearest(is_event);
    let mut map = house();
    let mut captain = out_at(beside);
    ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    let waiting = captain.clone();
    let mut after = waiting.clone();
    voyage(&mut after).now = Situation::Clear;
    let gone = HelmDone {
        deeds: vec![],
        told: Told::EventGone,
        heard: vec![],
    };
    let safe = HelmOrder::Choose(ChoiceId::Safe);
    map.chart.light(at);
    assert_eq!(ask(&mut captain, &map, safe), Ok(gone.clone()));
    assert_eq!(captain, after);

    let mut finished = house();
    finished.phase = ending::close(now());
    let mut captain = waiting;
    assert_eq!(ask(&mut captain, &finished, safe), Ok(gone));
    assert_eq!(captain, after);
}

/// Defending with an empty tank, or come in on the last of it, and then the
/// outpost falls.
#[test]
fn a_ship_out_of_fuel_at_a_base_that_falls_is_adrift() {
    let at = on(38, 16);
    let map = house();
    let mut captain = out_at(at);
    captain.ship.tank = Fuel(0);
    let deed = base_fell(&mut captain, &map, at, clock());
    assert_eq!(deed, Some(Deed::WentAdrift { at }));
    ask(&mut captain, &map, HelmOrder::AbandonCargo).expect("there is a way out");

    let mut fuelled = out_at(at);
    let before = fuelled.clone();
    assert_eq!(base_fell(&mut fuelled, &map, at, clock()), None);
    assert_eq!(fuelled, before);
    let mut docked = Captain {
        whereabouts: Whereabouts::Docked { at },
        ..before
    };
    assert_eq!(base_fell(&mut docked, &map, at, clock()), None);
    assert_eq!(docked.whereabouts, Whereabouts::Docked { at: HOME });
}

#[test]
fn a_finished_world_pays_nothing() {
    let (mut fighting, mut map, _, _) = in_a_fight();
    map.phase = ending::close(now());
    let done = over(&mut fighting, &map, FightEnd::Won);
    assert_eq!(done.deeds, []);
    assert_eq!(voyage(&mut fighting).cargo, Cargo::EMPTY);

    let (mut stranded, _, at) = adrift();
    let mut helper = out_at(at);
    let before = (helper.clone(), stranded.clone());
    assert_eq!(
        pass_fuel(&mut helper, &mut stranded, map.phase, other(), Fuel(1)),
        Err(HelmRefusal::WorldClosed)
    );
    assert_eq!((helper, stranded), before);
}

/// The worst a trip can do to a captain with nothing in the bank and the
/// day's free repair and tank gone: whichever way the ship gets back, it can
/// leave again on the same day.
#[test]
fn a_beaten_captain_flies_again_the_same_day() {
    let broke = |captain: &mut Captain| {
        captain.bank = Salvage(0);
        captain.today.free_repair_used = true;
        captain.today.free_tank_used = true;
        captain.ship.tank = Fuel(0);
    };
    let wrecked = |end| {
        let (mut captain, map, ..) = in_a_fight();
        broke(&mut captain);
        over(&mut captain, &map, end);
        captain
    };
    let mut given_up = adrift().0;
    broke(&mut given_up);
    given_up.ship.hull = HullPoints(1);
    let mut towed = given_up.clone();
    let half_a_day = now() + TimeDelta::hours(12);
    come_home(&mut towed, half_a_day).expect("the tow is here");
    ask(&mut given_up, &house(), HelmOrder::AbandonCargo).expect("adrift");
    for captain in [
        wrecked(FightEnd::HullLost),
        wrecked(FightEnd::CrewLost),
        given_up,
        towed,
    ] {
        assert_eq!(captain.whereabouts, Whereabouts::Docked { at: HOME });
        assert_eq!(captain.ship.hull, HullPoints(10), "a third of 30");
        leaves_again(captain);
    }

    let mut by_hand = out_at(HOME);
    broke(&mut by_hand);
    ask(&mut by_hand, &house(), HelmOrder::Dock).expect("it is home");
    leaves_again(by_hand);
}

/// Hire for nothing until there are two, and go.
fn leaves_again(mut captain: Captain) {
    let (map, today) = (house(), now().date_naive());
    let wares = store::stock(&map, HOME, today).expect("home sells").wares;
    let (_, hand) = wares
        .iter()
        .zip(0..)
        .find(|(ware, _)| matches!(ware.good, Good::Crew(_)))
        .expect("home always has somebody");
    while captain.ship.crew.len() < 2 {
        let hire = DockOrder::Buy {
            ware: WareSlot(hand),
        };
        dock::act(&mut captain, &map, hire, today).expect("for nothing");
    }
    ask(&mut captain, &map, HelmOrder::Launch { from: HOME }).expect("it can leave");
    assert!(captain.ship.tank >= Fuel(2), "there and back");
}

/// A tow mends what is worse than that and takes nothing from a ship that is
/// not.
#[test]
fn a_tow_costs_a_sound_ship_nothing() {
    let (mut captain, map, _) = adrift();
    let hull = captain.ship.hull;
    assert!(hull > HullPoints(10));
    ask(&mut captain, &map, HelmOrder::AbandonCargo).expect("adrift");
    assert_eq!(captain.ship.hull, hull);
}

/// A sector the house has lit past the shallows, dim, with a captain in it
/// who came from beside it.
fn at_a_dim_sector() -> (Captain, HouseMap, Coord) {
    let mut map = house();
    let (at, _) = nearest(|world, at| at.distance(HOME) > Distance(4) && is_event(world, at));
    map.chart.light(at);
    map.chart.dim(at);
    let mut captain = out_at(at);
    voyage(&mut captain).came_from = at.neighbours().next().expect("it has neighbours");
    (captain, map, at)
}

#[test]
fn a_dim_sector_is_crossed_like_any_other_and_held_by_a_fight() {
    let (mut captain, mut map, at) = at_a_dim_sector();
    let trip = voyage(&mut captain);
    trip.at = trip.came_from;
    let crossed = ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    assert_eq!(crossed.told, Told::Arrived { met: None });
    let tank = captain.ship.tank;

    let foe = shade(&map, at).expect("the dark is on it").foe;
    let done = ask(&mut captain, &map, HelmOrder::Hold).expect("it is dim");
    assert_eq!((done.deeds, done.told), (vec![], Told::Faced { foe }));
    let won = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(won.deeds, [Deed::Held { at }]);
    let pays = hunt::pays(foe, &captain.ship);
    let trip = voyage(&mut captain);
    assert_eq!((trip.cargo.salvage, trip.at), (pays, at));
    assert_eq!(trip.lit, [], "it was lit all along");
    assert_eq!(captain.ship.tank, tank);

    map.chart.light(at);
    assert_eq!(
        refused(&captain, &map, HelmOrder::Hold),
        HelmRefusal::NotDim
    );
}

/// Whoever is second is paid, and holds nothing. Nor does whoever leaves.
#[test]
fn a_dim_sector_is_held_once() {
    let (mut captain, mut map, at) = at_a_dim_sector();
    let before = captain.clone();
    ask(&mut captain, &map, HelmOrder::Hold).expect("it is dim");
    let fighting = captain.clone();
    let left = over(&mut captain, &map, FightEnd::Left);
    assert_eq!(left.deeds, []);
    let from = voyage(&mut captain).came_from;
    assert_eq!(voyage(&mut captain).at, from);
    captain = before;
    ask(&mut captain, &map, HelmOrder::Hold).expect("and again, the same day");

    map.chart.light(at);
    let mut second = fighting;
    let won = over(&mut second, &map, FightEnd::Won);
    assert_eq!(won.deeds, []);
    assert!(voyage(&mut second).cargo.salvage > Salvage(0));
}

/// A shade is in it and not the event it held, and whoever beats it lights
/// it again, with nothing left to find.
#[test]
fn a_sector_the_dark_took_is_taken_back() {
    let (mut captain, mut map, at) = at_a_dim_sector();
    map.chart.take(at);
    assert_eq!(
        refused(&captain, &map, HelmOrder::Hold),
        HelmRefusal::NotDim
    );
    assert_eq!(
        refused(&captain, &map, HelmOrder::Scan { at }),
        HelmRefusal::NothingToScan
    );
    let trip = voyage(&mut captain);
    trip.at = trip.came_from;
    let tank = captain.ship.tank;
    let there = shade(&map, at).expect("the dark has it");
    let done = ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    assert_eq!(done.told, Told::Faced { foe: there.foe });
    let Situation::Fight { fight, stakes } = &voyage(&mut captain).now else {
        panic!("the fight should be on");
    };
    assert_eq!(
        (*stakes, fight.condition),
        (Stakes::TakeBack, there.condition)
    );

    let mut lost = captain.clone();
    let deeds = over(&mut lost, &map, FightEnd::Left).deeds;
    assert_eq!(deeds, [], "what is there was known");

    let won = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(won.deeds, [Deed::TakenBack { at }]);
    let bounty = hunt::pays(there.foe, &captain.ship);
    let trip = voyage(&mut captain);
    assert!(trip.cargo.salvage > bounty, "as a nest pays");
    assert_eq!(trip.lit, [at]);
    assert_eq!(captain.ship.tank, tank, "the jump is given back");
}

/// The one who comes second fought for it all the same: it pays as a nest
/// does, and only the jump is not given back.
#[test]
fn a_sector_is_taken_back_once() {
    let (mut captain, mut map, at) = at_a_dim_sector();
    map.chart.take(at);
    let trip = voyage(&mut captain);
    trip.at = trip.came_from;
    let foe = shade(&map, at).expect("the dark has it").foe;
    ask(&mut captain, &map, HelmOrder::Jump { to: at }).expect("one jump");
    let tank = captain.ship.tank;

    map.chart.light(at);
    let won = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(won.deeds, []);
    let bounty = hunt::pays(foe, &captain.ship);
    let trip = voyage(&mut captain);
    assert!(trip.cargo.salvage > bounty, "as a nest pays");
    assert_eq!(trip.lit, []);
    assert_eq!(captain.ship.tank, tank);
}

/// A fight and an event wait for their captain as long as it takes, and the
/// sector under them does not. A fight to hold one is paid as that, and gives
/// no fuel back: it took none.
#[test]
fn a_night_may_pass_in_the_middle_of_something() {
    let (mut captain, mut map, at) = at_a_dim_sector();
    captain.ship.tank = Fuel(4);
    let foe = shade(&map, at).expect("the dark is on it").foe;
    ask(&mut captain, &map, HelmOrder::Hold).expect("it is dim");
    map.chart.take(at);
    let won = over(&mut captain, &map, FightEnd::Won);
    assert_eq!(won.deeds, [Deed::TakenBack { at }], "too late to hold it");
    assert_eq!(captain.ship.tank, Fuel(4));
    let pays = hunt::pays(foe, &captain.ship);
    let trip = voyage(&mut captain);
    assert_eq!((trip.cargo.salvage, &trip.lit[..]), (pays, &[][..]));

    let mut captain = out_at(at.neighbours().next().expect("it has neighbours"));
    ask(&mut captain, &house(), HelmOrder::Jump { to: at }).expect("one jump");
    let gone = ask(&mut captain, &map, HelmOrder::Choose(ChoiceId::Safe)).expect("it is over");
    assert_eq!((gone.deeds, gone.told), (vec![], Told::EventGone));
    assert_eq!(voyage(&mut captain).now, Situation::Clear);
}
