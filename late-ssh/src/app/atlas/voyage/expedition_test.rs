use chrono::{DateTime, Days, TimeDelta, Utc};
use uuid::Uuid;

use super::encounter::{holds, shade};
use super::expedition::land;
use super::model::{Cargo, Encounter, Expedition, ExpeditionEnd, ExpeditionReport};
use super::spoils::bounty;
use crate::app::atlas::base::dock;
use crate::app::atlas::expedition::{RollSeed, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, HouseMap};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, Health, HullPoints};
use crate::app::atlas::world::{Coord, HOME, SiteSlot, World, WorldSeed};

const WORLD: WorldSeed = WorldSeed(1);

fn me() -> CaptainId {
    CaptainId(Uuid::from_u128(1))
}

fn back() -> DateTime<Utc> {
    DateTime::<Utc>::UNIX_EPOCH + TimeDelta::hours(6)
}

fn house() -> HouseMap {
    ending::open(World::new(WORLD), 1)
}

fn sent_to(target: Coord, luck: u64) -> Captain {
    let left_at = DateTime::<Utc>::UNIX_EPOCH;
    Captain {
        whereabouts: Whereabouts::Expedition(Expedition {
            id: ExpeditionId(Uuid::from_u128(1)),
            from: HOME,
            target,
            luck: RollSeed(luck),
            left_at,
            lands_at: back(),
        }),
        ..dock::new_captain(&World::new(WORLD), me(), left_at.date_naive())
    }
}

/// The nearest sectors to home that hold what is `wanted`.
fn holding(wanted: impl Fn(Encounter) -> bool) -> Vec<Coord> {
    let world = World::new(WORLD);
    let mut at: Vec<Coord> = Coord::all()
        .filter(|at| *at != HOME && wanted(holds(&world, *at).encounter))
        .collect();
    at.sort_by_key(|at| at.distance(HOME));
    at
}

fn landed(captain: &mut Captain, map: &HouseMap) -> (ExpeditionReport, Vec<Deed>) {
    let bank = captain.bank;
    let landed = land(captain, me(), map, back()).expect("it is due");
    assert_eq!(captain.whereabouts, Whereabouts::Docked { at: HOME });
    assert_eq!(captain.bank, Salvage(bank.0 + landed.0.brought.salvage.0));
    landed
}

#[test]
fn a_ship_lands_when_it_is_due_and_not_before() {
    let mut captain = sent_to(Coord::new(33, 16).expect("on the map"), 1);
    let out = captain.clone();
    let early = back() - TimeDelta::seconds(1);
    assert_eq!(land(&mut captain, me(), &house(), early), None);
    assert_eq!(captain, out);
    landed(&mut captain, &house());
    assert_eq!(land(&mut captain, me(), &house(), back()), None);
}

#[test]
fn a_still_sector_is_lit_and_its_site_found() {
    let at = holding(|there| there == Encounter::Still)[0];
    let mut captain = sent_to(at, 1);
    let mut expected = captain.clone();
    let (report, deeds) = landed(&mut captain, &house());
    assert_eq!(report.end, ExpeditionEnd::Still);
    assert_eq!(report.finds, [SiteSlot::Main]);
    assert_eq!(
        deeds,
        [
            Deed::Lit { at },
            Deed::Found {
                at,
                slot: SiteSlot::Main
            }
        ]
    );
    expected.whereabouts = Whereabouts::Docked { at: HOME };
    expected.bank = captain.bank;
    assert_eq!(captain, expected);
}

/// Over many landings on many nests: a win lights it and pays, anything
/// else scouts it and brings nothing, and nobody ever dies of it.
#[test]
fn a_nest_is_fought_and_nobody_dies_of_it() {
    let map = house();
    let nests = holding(|there| matches!(there, Encounter::Nest(_)));
    let (mut won, mut turned) = (0, 0);
    for (at, luck) in nests.iter().take(30).zip(0..) {
        let mut captain = sent_to(*at, luck);
        let crew: Vec<_> = captain.ship.crew.iter().map(|hand| hand.id).collect();
        let (report, deeds) = landed(&mut captain, &map);
        match report.end {
            ExpeditionEnd::Won { .. } => {
                won += 1;
                assert_eq!(deeds[0], Deed::Lit { at: *at });
                assert!(report.brought.salvage > Salvage(0));
            }
            ExpeditionEnd::TurnedBack { .. } => {
                turned += 1;
                assert_eq!(deeds, [Deed::Scouted { at: *at }]);
                assert_eq!(report.brought, Cargo::EMPTY);
            }
            ExpeditionEnd::Held { .. }
            | ExpeditionEnd::TookBack { .. }
            | ExpeditionEnd::Event { .. }
            | ExpeditionEnd::Still
            | ExpeditionEnd::AlreadyLit
            | ExpeditionEnd::Static => panic!("{report:?}"),
        }
        let home: Vec<_> = captain.ship.crew.iter().map(|hand| hand.id).collect();
        assert_eq!(home, crew);
        assert!(captain.ship.crew.iter().all(|hand| hand.health > Health(0)));
        assert!(captain.ship.hull > HullPoints(0));
    }
    assert!(won > 0 && turned > 0, "{won} won, {turned} turned back");
}

/// The safe choice, once, and the sector is left for a captain.
#[test]
fn an_event_is_looked_at_and_left() {
    let map = house();
    for at in holding(|there| matches!(there, Encounter::Event(_)))
        .into_iter()
        .take(40)
    {
        let mut captain = sent_to(at, 1);
        let ship = captain.ship.clone();
        let (report, deeds) = landed(&mut captain, &map);
        assert!(matches!(report.end, ExpeditionEnd::Event { .. }));
        assert!(deeds.contains(&Deed::Scouted { at }));
        assert!(!deeds.contains(&Deed::Lit { at }));
        assert!(captain.ship.hull >= ship.hull);

        let mut known = map.clone();
        known.chart.scout(at);
        let (report, deeds) = landed(&mut sent_to(at, 1), &known);
        assert_eq!((report.brought, deeds), (Cargo::EMPTY, vec![]));
    }
}

/// The autopilot fights the shade: on a dim sector for the pay of a hunt, in
/// one the dark took as in a nest, with nothing to find in either.
#[test]
fn an_expedition_holds_a_dim_sector_and_takes_a_lost_one_back() {
    let grounds = Coord::all().filter(|at| (5..=6).contains(&at.distance(HOME).0));
    let (mut held, mut took, mut turned) = (0, 0, 0);
    for (at, luck) in grounds.take(40).zip(0..) {
        let mut map = house();
        map.chart.light(at);
        map.chart.dim(at);
        for is_dim in [true, false] {
            if !is_dim {
                map.chart.take(at);
            }
            let foe = shade(&map, at).expect("the dark is there").foe;
            let mut captain = sent_to(at, luck);
            let pays = bounty(foe, &captain.ship);
            let (report, deeds) = landed(&mut captain, &map);
            assert_eq!(report.finds, []);
            match report.end {
                ExpeditionEnd::Held { foe: beaten } => {
                    held += 1;
                    assert!(is_dim && beaten == foe);
                    assert_eq!(deeds, [Deed::Held { at }]);
                    assert_eq!(report.brought.salvage, pays);
                }
                ExpeditionEnd::TookBack { foe: beaten } => {
                    took += 1;
                    assert!(!is_dim && beaten == foe);
                    assert_eq!(deeds, [Deed::TakenBack { at }]);
                    assert!(report.brought.salvage > pays);
                }
                ExpeditionEnd::TurnedBack { foe: by } => {
                    turned += 1;
                    assert_eq!((by, deeds), (foe, vec![]));
                    assert_eq!(report.brought, Cargo::EMPTY);
                }
                ExpeditionEnd::Won { .. }
                | ExpeditionEnd::Event { .. }
                | ExpeditionEnd::Still
                | ExpeditionEnd::AlreadyLit
                | ExpeditionEnd::Static => panic!("{report:?}"),
            }
        }
    }
    assert!(held > 0 && took > 0 && turned > 0, "{held} {took} {turned}");
}

#[test]
fn a_lit_sector_is_searched() {
    let world = World::new(WORLD);
    let one = SiteSlot::from_number(1).expect("the first hidden one");
    let at = Coord::all()
        .find(|at| world.sector(*at).site(one).is_some())
        .expect("some sector hides something");
    let mut map = house();
    map.chart.light(at);
    let found = (0..60)
        .filter(|luck| {
            let (report, deeds) = landed(&mut sent_to(at, *luck), &map);
            assert_eq!(report.end, ExpeditionEnd::AlreadyLit);
            let expected: Vec<Deed> = report
                .finds
                .iter()
                .map(|slot| Deed::Found { at, slot: *slot })
                .collect();
            assert_eq!(deeds, expected);
            report.finds == [one]
        })
        .count();
    assert!((8..=40).contains(&found), "{found} of 60");
}

/// The autopilot can find the source and never beat it, and before the house
/// has its fix it finds static and comes home as it left.
#[test]
fn the_source_turns_every_expedition_back() {
    let source = holding(|there| there == Encounter::OldSignal)[0];
    let mut map = house();
    let mut captain = sent_to(source, 1);
    let ship = captain.ship.clone();
    let (report, deeds) = landed(&mut captain, &map);
    assert_eq!((report.end, deeds), (ExpeditionEnd::Static, vec![]));
    assert_eq!((report.brought, captain.ship), (Cargo::EMPTY, ship));

    for n in 0..50 {
        map.bearings.take(back().date_naive() + Days::new(n));
    }
    let (report, deeds) = landed(&mut sent_to(source, 1), &map);
    assert!(matches!(report.end, ExpeditionEnd::TurnedBack { .. }));
    assert_eq!(deeds, [Deed::Scouted { at: source }]);
}

/// Of the day the ship was there, also when it is brought in days later.
#[test]
fn an_expedition_takes_a_bearing_past_the_wall() {
    let still = holding(|there| there == Encounter::Still);
    let at = still.into_iter().find(|at| at.is_deep()).expect("a deep");
    let mut map = house();
    let mut first = map.bearings;
    let nth = first.take(back().date_naive()).expect("the first");
    let late = back() + TimeDelta::days(3);
    let deeds = |map: &HouseMap| {
        let (_, deeds) = land(&mut sent_to(at, 1), me(), map, late).expect("it is due");
        assert_eq!(deeds[0], Deed::Lit { at });
        deeds
    };
    assert_eq!(deeds(&map).last(), Some(&Deed::BearingTaken { at, nth }));
    map.bearings.take(back().date_naive());
    let slot = SiteSlot::Main;
    assert_eq!(deeds(&map), [Deed::Lit { at }, Deed::Found { at, slot }]);
}

#[test]
fn a_finished_world_and_a_fallen_base_still_let_it_home() {
    let at = Coord::new(34, 16).expect("on the map");
    let mut map = house();
    map.phase = ending::close(back());
    let mut captain = sent_to(at, 1);
    let Whereabouts::Expedition(flown) = &mut captain.whereabouts else {
        panic!("it is out");
    };
    flown.from = Coord::new(38, 16).expect("on the map");
    let (report, deeds) = landed(&mut captain, &map);
    assert_eq!((report.brought, deeds), (Cargo::EMPTY, vec![]));
}
