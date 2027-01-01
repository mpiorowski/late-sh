use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::encounter::holds;
use super::expedition::land;
use super::flight::{act, fight_over};
use super::model::{
    Cargo, ChoiceId, Clock, Encounter, HelmOrder, HelmRefusal, Situation, Told, Voyage, Wreck,
};
use super::rumour::rings;
use super::station::{Counter, known};
use crate::app::atlas::base::dock;
use crate::app::atlas::base::model::DockOrder;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::stations::{Ground, StationId};
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage};
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, HouseMap, OwnedWreck};
use crate::app::atlas::records::FindRecord;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{CaptainId, ExpeditionId, WreckId};
use crate::app::atlas::world::{Coord, HOME, SiteSlot, Station, World, WorldSeed};

fn me() -> CaptainId {
    CaptainId(Uuid::from_u128(1))
}

fn clock() -> Clock {
    Clock {
        now: DateTime::<Utc>::UNIX_EPOCH,
        hour: Duration::from_secs(3600),
    }
}

/// A house that has found the station in the shallows, where it is, and a
/// captain beside it who has never been there.
fn beside_the_nearest() -> (Captain, HouseMap, Station) {
    let world = World::new(WorldSeed(1));
    let station = *world
        .stations()
        .iter()
        .min_by_key(|station| station.at.distance(HOME))
        .expect("a world has stations");
    let mut map = ending::open(world, 1);
    map.chart.light(station.at);
    let mut captain = beside(&map, station.at);
    // No hunt of the day is in the way.
    captain.today.hunted.push(station.at);
    (captain, map, station)
}

fn beside(map: &HouseMap, at: Coord) -> Captain {
    let mut captain = dock::new_captain(&map.world, me(), clock().now.date_naive());
    ask(&mut captain, map, HelmOrder::Launch { from: HOME }).expect("a new ship flies");
    voyage(&mut captain).at = at.neighbours().next().expect("it has neighbours");
    captain
}

/// A house in the dark, in the first world with a station where there is what
/// is `wanted`.
fn dark_station(wanted: impl Fn(Encounter) -> bool) -> (HouseMap, Station) {
    let worlds = (0..200).map(|seed| World::new(WorldSeed(seed)));
    let mut found = worlds.filter_map(|world| {
        let mut stations = world.stations().iter().copied();
        let station = stations.find(|station| wanted(holds(&world, station.at).encounter))?;
        Some((ending::open(world, 1), station))
    });
    found.next().expect("one world in so many has it")
}

fn ask(captain: &mut Captain, map: &HouseMap, order: HelmOrder) -> Result<Told, HelmRefusal> {
    act(captain, me(), map, order, clock(), RollSeed(4)).map(|done| done.told)
}

fn voyage(captain: &mut Captain) -> &mut Voyage {
    match &mut captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage,
        elsewhere => panic!("not at the helm: {elsewhere:?}"),
    }
}

fn find_at(map: &HouseMap, at: Coord) -> HashMap<Coord, Vec<FindRecord>> {
    let slot = SiteSlot::Main;
    let find = FindRecord {
        slot,
        site: map.world.sector(at).site(slot).expect("the station"),
        name: None,
        finder: None,
        found_at: clock().now,
        web_path: String::new(),
    };
    HashMap::from([(at, vec![find])])
}

/// Everybody sees that it is found and by whom, and what it keeps only those
/// who have stood there. One nobody has found is not spoken of.
#[test]
fn a_counter_is_shown_to_those_who_have_been_there() {
    let (mut captain, map, station) = beside_the_nearest();
    let finds = find_at(&map, station.at);
    let counters = |captain: Option<&Captain>| {
        let shown = known(&map, &finds, captain);
        assert_eq!(shown.len(), 1, "one of the seven is found");
        assert_eq!(shown[0].at, station.at);
        assert_eq!(shown[0].find, finds[&station.at].first());
        shown[0].counter
    };
    assert_eq!(counters(None), None);
    assert_eq!(counters(Some(&captain)), None);

    let there = HelmOrder::Jump { to: station.at };
    ask(&mut captain, &map, there).expect("one jump");
    let spec = station.kind.spec();
    let counter = Counter {
        kind: spec.kind,
        keeper: spec.keeper,
        keeps: spec.keeps,
    };
    assert_eq!(counters(Some(&captain)), Some(counter));
    assert_eq!(counters(None), None);
    let dark = ending::open(map.world, 1);
    assert_eq!(known(&dark, &HashMap::new(), Some(&captain)), []);
}

#[test]
fn a_keeper_has_one_rumour_for_a_captain() {
    let (mut captain, map, station) = beside_the_nearest();
    let beside = voyage(&mut captain).at;
    assert_eq!(rings(&map, &captain), []);
    for to in [station.at, beside, station.at] {
        // Whatever waits beside it is not what this is about.
        voyage(&mut captain).now = Situation::Clear;
        ask(&mut captain, &map, HelmOrder::Jump { to }).expect("one jump");
        assert_eq!(rings(&map, &captain).len(), 1);
    }
    assert_eq!(captain.been, [station.kind]);
}

/// Whoever lights a station stands at it as much as whoever comes later, once
/// what was in its sector is dealt with.
#[test]
fn whoever_clears_a_dark_station_has_been_there() {
    let been =
        |map: &HouseMap, captain: &Captain| (captain.been.clone(), rings(map, captain).len());

    let (map, station) = dark_station(|there| there == Encounter::Still);
    let mut captain = beside(&map, station.at);
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    assert_eq!(been(&map, &captain), (vec![station.kind], 1));

    let (map, station) = dark_station(|there| matches!(there, Encounter::Event(_)));
    let mut captain = beside(&map, station.at);
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    assert_eq!(been(&map, &captain), (vec![], 0), "not in the middle of it");
    ask(&mut captain, &map, HelmOrder::Choose(ChoiceId::Safe)).expect("always open");
    assert_eq!(been(&map, &captain), (vec![station.kind], 1));

    let (map, station) = dark_station(|there| matches!(there, Encounter::Nest(_)));
    let mut captain = beside(&map, station.at);
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    assert_eq!(been(&map, &captain), (vec![], 0), "not in the middle of it");
    let Situation::Fight { fight, .. } = &voyage(&mut captain).now else {
        panic!("the fight should be on");
    };
    let over = |end| Fight {
        end: Some(end),
        ..(**fight).clone()
    };
    let (won, left) = (over(FightEnd::Won), over(FightEnd::Left));
    let mut gone = captain.clone();
    fight_over(&mut gone, me(), &map, &left, clock()).expect("it has ended");
    assert_eq!(been(&map, &gone), (vec![], 0));
    fight_over(&mut captain, me(), &map, &won, clock()).expect("it has ended");
    assert_eq!(been(&map, &captain), (vec![station.kind], 1));
}

/// The ship was there and the captain was not.
#[test]
fn an_expedition_lights_a_station_and_shops_at_none() {
    let (map, station) = dark_station(|there| there == Encounter::Still);
    let mut captain = dock::new_captain(&map.world, me(), clock().now.date_naive());
    captain.ship.tank = Fuel(u8::MAX);
    let order = HelmOrder::SendOut {
        id: ExpeditionId(Uuid::from_u128(1)),
        target: station.at,
    };
    let told = ask(&mut captain, &map, order).expect("fuel enough");
    let Told::SentOut { lands_at } = told else {
        panic!("not sent out: {told:?}");
    };
    let (_, deeds) = land(&mut captain, me(), &map, lands_at).expect("it is due");
    assert!(deeds.contains(&Deed::Lit { at: station.at }));
    assert_eq!(captain.been, []);
}

/// A dim sector is lit, for a keeper too.
#[test]
fn a_counter_is_open_while_the_dark_is_only_on_it() {
    let (mut captain, mut map, station) = beside_the_nearest();
    map.chart.dim(station.at);
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    let kept = station.kind.spec().keeps[0];
    captain.bank = kept.price;
    let order = HelmOrder::Buy { item: kept.item };
    assert!(ask(&mut captain, &map, order).is_ok());
    assert_eq!(voyage(&mut captain).cargo.items, [kept.item]);
}

/// Paid at once, and in the hold until it is fitted.
#[test]
fn what_a_station_keeps_is_bought_into_the_hold() {
    let (mut captain, mut map, station) = beside_the_nearest();
    let kept = station.kind.spec().keeps[0];
    let order = HelmOrder::Buy { item: kept.item };
    captain.bank = Salvage(kept.price.0 - 1);
    assert_eq!(
        ask(&mut captain, &map, order),
        Err(HelmRefusal::NoStation),
        "from beside it"
    );
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    let common = HelmOrder::Buy {
        item: Item::Gun(GunId::LightPulse),
    };
    assert_eq!(ask(&mut captain, &map, common), Err(HelmRefusal::NotKept));

    let (cost, have) = (kept.price, captain.bank);
    let broke = Err(HelmRefusal::NotEnoughSalvage { cost, have });
    assert_eq!(ask(&mut captain, &map, order), broke);
    captain.bank = Salvage(9_000);
    let room = captain.ship.design.spec().hold.items;
    let other = Item::Gun(GunId::LightPulse);
    voyage(&mut captain).cargo.items = vec![other; usize::from(room)];
    let before = captain.clone();
    assert_eq!(ask(&mut captain, &map, order), Err(HelmRefusal::HoldFull));
    assert_eq!(captain, before);
    voyage(&mut captain).cargo.items.clear();

    let bought = Told::Bought {
        item: kept.item,
        price: kept.price,
    };
    assert_eq!(ask(&mut captain, &map, order), Ok(bought));
    assert_eq!(voyage(&mut captain).cargo.items, [kept.item]);
    assert_eq!(captain.bank, Salvage(9_000 - kept.price.0));

    captain.ship.guns.clear();
    captain.ship.parts.clear();
    let fit = DockOrder::Fit { locker: 0 };
    dock::act(&mut captain, &map, fit, clock().now.date_naive()).expect("there is a slot");
    assert_eq!(captain.ship.guns.len() + captain.ship.parts.len(), 1);

    map.chart.take(station.at);
    assert_eq!(
        ask(&mut captain, &map, order),
        Err(HelmRefusal::NoStation),
        "the dark has it"
    );
}

/// In the hold, fitted or in the locker, whatever the bank says.
#[test]
fn a_station_sells_a_captain_one_of_each_thing() {
    let (mut captain, map, station) = beside_the_nearest();
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    captain.bank = Salvage(9_000);
    for kept in station.kind.spec().keeps {
        let order = HelmOrder::Buy { item: kept.item };
        let without = captain.clone();
        let refused = |mut having: Captain| {
            let before = having.clone();
            assert_eq!(ask(&mut having, &map, order), Err(HelmRefusal::HaveOne));
            assert_eq!(having, before);
        };
        let mut in_the_hold = without.clone();
        ask(&mut in_the_hold, &map, order).expect("the first one");
        refused(in_the_hold);
        let mut in_the_locker = without.clone();
        in_the_locker.locker.push(kept.item);
        in_the_locker.bank = Salvage(0);
        refused(in_the_locker);
        let mut fitted = without;
        match kept.item {
            Item::Gun(gun) => fitted.ship.guns = vec![gun],
            Item::Part(part) => fitted.ship.parts = vec![part],
        }
        refused(fitted);
    }
}

/// What went down with the ship is theirs until it is gone for good.
#[test]
fn a_thing_in_a_wreck_of_theirs_is_one_they_have() {
    let (mut captain, mut map, station) = beside_the_nearest();
    ask(&mut captain, &map, HelmOrder::Jump { to: station.at }).expect("one jump");
    let kept = station.kind.spec().keeps[0];
    captain.bank = kept.price;
    let order = HelmOrder::Buy { item: kept.item };
    let wreck = |owner, items| OwnedWreck {
        wreck: Wreck {
            id: WreckId(Uuid::from_u128(7)),
            at: HOME,
            cargo: Cargo {
                salvage: Salvage(0),
                items,
            },
            fell_at: clock().now,
        },
        owner,
    };
    map.wrecks = vec![wreck(Some(me()), vec![kept.item])];
    let before = captain.clone();
    let refused = ask(&mut captain, &map, order);
    assert_eq!(refused, Err(HelmRefusal::HaveOne));
    assert_eq!(captain, before);

    // Somebody else's, nobody's, and one of theirs with something else in it.
    let other = CaptainId(Uuid::from_u128(2));
    map.wrecks = vec![
        wreck(Some(other), vec![kept.item]),
        wreck(None, vec![kept.item]),
        wreck(Some(me()), vec![Item::Gun(GunId::LightPulse)]),
    ];
    ask(&mut captain, &map, order).expect("theirs is gone");
    assert_eq!(voyage(&mut captain).cargo.items, [kept.item]);
}

/// The shallows are where every captain gets to, so what stands there has to
/// be in reach of a small bank.
#[test]
fn the_first_station_is_for_a_first_ship() {
    for kind in StationId::ALL {
        let spec = kind.spec();
        if spec.stands.contains(&Ground::Shallows) {
            let cheapest = spec.keeps.iter().map(|kept| kept.price).min();
            assert!(cheapest <= Some(Salvage(80)), "{kind:?}: {cheapest:?}");
        }
    }
}
