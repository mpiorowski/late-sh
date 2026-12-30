use super::bearings::Lookout;
use super::chronicle::{Dark, Day, NoBearing, Trouble, Wrong};
use super::house::{BELTS, House};
use super::roster::house;
use super::trials::{Cap, Trials};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::expedition::{Salvage, ShipPoints, Survey};
use crate::app::atlas::house::model::{Deed, OutpostOnMap};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::ship::model::SystemLevels;
use crate::app::atlas::unit::{ExpeditionId, Level};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::model::{Encounter, ExpeditionEnd, HelmOrder, Stakes};
use crate::app::atlas::world::{Coord, Distance, World, WorldSeed};

const SEED: WorldSeed = WorldSeed(1);

/// Noon of `day` for two captains whose house has taken `bearings`, one on each
/// day before it. All of the map is lit but for the source and `dark`, with an
/// outpost beside each, and for [`out_of_reach`].
fn at_noon(day: u32, bearings: u32, dark: Option<Coord>) -> House {
    let seats = house("2x daily:aim").expect("it is a house");
    let mut house = House::open(seats, SEED, Dark::Falls);
    // What they fight in is not what is looked at.
    house.trials = Trials::new(Cap::NOTHING);
    house.day = Day(day);
    house.now = Day(day).noon();
    house.join();
    for before in day - bearings..day {
        let date = Day(before).midnight().date_naive();
        house.map.bearings.take(date).expect("one a day");
    }
    let dark: Vec<Coord> = dark.into_iter().chain([house.source()]).collect();
    let left = out_of_reach(&dark);
    for at in Coord::all().filter(|at| !dark.contains(at) && *at != left) {
        house.map.chart.light(at);
    }
    for at in dark {
        house.map.outposts.push(OutpostOnMap {
            at: beside(at),
            state: OutpostState::Standing {
                level: OutpostLevel::Post,
                toward_next: Salvage(0),
            },
        });
    }
    house
}

/// Ground past the wall that no ship gets to from home or from beside `dark`: so
/// there is always a bearing left to take.
fn out_of_reach(dark: &[Coord]) -> Coord {
    let is_far = |at: &Coord| dark.iter().all(|near| near.distance(*at) > Distance(12));
    Coord::all()
        .filter(|at| at.is_deep())
        .find(is_far)
        .expect("the map is wide")
}

fn beside(at: Coord) -> Coord {
    at.neighbours().next().expect("a sector has neighbours")
}

/// Ground past the wall with nothing in it to fight, and too far from the source
/// for one trip to both.
fn still_ground() -> Coord {
    let world = World::new(SEED);
    let source = Coord::all().find(|at| world.is_source(*at));
    let source = source.expect("a world has a source");
    Coord::all()
        .filter(|at| at.is_deep() && at.distance(source) > Distance(12))
        .find(|at| encounter::holds(&world, *at).encounter == Encounter::Still)
        .expect("a world has some")
}

/// As good a ship as there is.
fn build_up(house: &mut House, player: usize) {
    let ship = &mut house.players[player].captain.ship;
    ship.reactor = ShipPoints::CAP;
    ship.systems = SystemLevels {
        guns: Level(8),
        shields: Level(8),
        engines: Level(6),
        scanner: Level(4),
        medbay: Level(3),
    };
}

/// Who heard static so far, in order.
fn heard_static(house: &House) -> Vec<Option<usize>> {
    let wrongs = house.told.wrongs.iter();
    let heard = wrongs.filter(|trouble| trouble.what == Wrong::OnlyStatic);
    heard.map(|trouble| trouble.by).collect()
}

fn to_light(house: &House, player: usize) -> Vec<Coord> {
    let ways = house.to_light(player).into_iter();
    ways.map(|way| way.to).collect()
}

/// The source is the only dark sector in reach, with a base beside it. Nobody
/// knows it for the source: the first captain goes for it as for any other new
/// ground and hears static, and from then on the whole house keeps away. With
/// the fix the next trip is there.
#[test]
fn a_house_learns_where_the_static_is_from_the_first_ship() {
    let mut house = at_noon(51, 49, None);
    let source = house.source();
    build_up(&mut house, 0);
    build_up(&mut house, 1);
    assert_eq!(house.goal(0), None);
    assert_eq!(to_light(&house, 0), [source]);
    assert_eq!(to_light(&house, 1), [source]);
    house.trip(0);
    assert_eq!(heard_static(&house), [Some(0)]);
    assert!(!house.source_reached);

    assert_eq!(to_light(&house, 1), []);
    house.trip(1);
    assert_eq!(house.players[1].flown_today, 0);
    house.send_out(1);
    match &house.players[1].captain.whereabouts {
        Whereabouts::Expedition(flown) => assert_ne!(flown.target, source),
        other => panic!("the ship goes out to a lit sector, and is not {other:?}"),
    }
    assert_eq!(heard_static(&house), [Some(0)]);

    let mut house = at_noon(51, 50, None);
    house.static_at = Some(source);
    build_up(&mut house, 0);
    house.trip(0);
    assert!(house.source_reached);
    assert_eq!(heard_static(&house), []);
}

/// One new sector is all a bearing takes. The captain with a ship for it lights
/// the calmest there is, and then there is nothing left of it for the other.
#[test]
fn one_captain_takes_the_bearing_of_the_day() {
    let still = still_ground();
    let mut house = at_noon(2, 0, Some(still));
    build_up(&mut house, 0);
    assert_eq!(to_light(&house, 0), [], "nobody has been past the wall");

    let mut house = at_noon(2, 1, Some(still));
    build_up(&mut house, 0);
    assert_eq!(to_light(&house, 0), [still]);
    assert_eq!(to_light(&house, 1), [], "not in the first ship");
    house.trip(0);
    assert!(house.map.chart.is_lit(still));
    assert_eq!(house.map.bearings.taken(), 2);
    assert_eq!(house.lookout.tried_by, 1);
    build_up(&mut house, 1);
    assert_eq!(to_light(&house, 1), [], "the day has had its own");

    // The next day the source is all the new ground they know of. What the
    // dark took back is none.
    house.map.chart.take(still);
    house.day = Day(3);
    house.now = Day(3).noon();
    assert_eq!(to_light(&house, 1), [house.source()]);
}

/// With no ground left past the wall but the source, the house has its fix
/// after however many bearings it took.
#[test]
fn the_last_ground_makes_the_fix_too() {
    let still = still_ground();
    let mut house = at_noon(2, 1, Some(still));
    let left = out_of_reach(&[still, house.source()]);
    house.map.chart.light(left);
    build_up(&mut house, 0);
    house.trip(0);
    assert_eq!(house.map.bearings.taken(), 2);
    assert!(house.knows_source());
    assert_eq!(house.guess, house.source());
}

/// Beaten in every belt, they put it behind them on a day they would dare
/// nothing, and what they dare then is what counts.
#[test]
fn whoever_puts_a_loss_behind_them_has_dared() {
    let still = still_ground();
    let mut house = at_noon(2, 1, Some(still));
    build_up(&mut house, 0);
    for belt in BELTS {
        let at = Coord::all().find(|at| encounter::belt(*at) == belt && *at != still);
        let at = at.expect("there is every belt on the map");
        house.take_to_heart(0, at, Stakes::Nest);
        house.take_to_heart(0, at, Stakes::Hunt);
    }
    assert_eq!(to_light(&house, 0), []);
    house.look_in(0);
    assert_eq!((house.lookout.looked, house.lookout.dared_by), (1, 1));
}

/// The fiftieth puts the source on the chart, and everybody with a ship for it
/// has somewhere to go.
#[test]
fn the_last_bearing_makes_the_fix() {
    let still = still_ground();
    let mut house = at_noon(50, 49, Some(still));
    let source = house.source();
    build_up(&mut house, 0);
    build_up(&mut house, 1);
    assert_eq!(house.goal(1), None);
    house.trip(0);
    assert!(house.knows_source());
    assert_eq!(house.guess, source);
    assert_eq!(house.map.chart.survey(source), Survey::Scouted);
    assert!(house.goal(1).is_some());
    let log = house.told.log.iter();
    let fixes = log.filter(|(_, line)| line.deed == Deed::FixMade);
    assert_eq!(fixes.count(), 1);
}

/// It costs the fuel and is told in the report, and nobody asks for a fight
/// there.
#[test]
fn a_ship_that_hears_static_is_told_of() {
    let mut house = at_noon(2, 1, None);
    let source = house.source();
    let from = beside(source);
    house.helm(0, HelmOrder::Launch { from });
    house.helm(0, HelmOrder::Jump { to: source });
    house.face_source(0);
    assert_eq!(house.free_at(0), Some(source));
    assert!(!house.source_reached);
    let heard = Trouble {
        day: Day(2),
        by: Some(0),
        what: Wrong::OnlyStatic,
    };
    assert_eq!(house.told.wrongs, [heard]);
    assert_eq!(house.static_at, Some(source));
}

/// An expedition tells them as well as a captain does.
#[test]
fn an_expedition_that_hears_static_tells_the_house() {
    let mut house = at_noon(2, 1, None);
    let source = house.source();
    let from = beside(source);
    house.players[1].captain.whereabouts = Whereabouts::Docked { at: from };
    let (id, target) = (ExpeditionId(house.id()), source);
    house.helm(1, HelmOrder::SendOut { id, target });
    assert_eq!(house.static_at, None);
    house.play_a_day();
    assert_eq!(house.told.flights[0].end, ExpeditionEnd::Static);
    assert_eq!(house.static_at, Some(source));
    assert_eq!(heard_static(&house), [Some(1)]);
}

/// A day is judged when it is over, and only one past the wall.
#[test]
fn a_day_with_no_bearing_says_why() {
    let seats = house("2x daily:aim").expect("it is a house");
    let mut house = House::open(seats, SEED, Dark::Falls);
    house.play_a_day();
    house.map.bearings.take(house.now.date_naive());
    house.play_a_day();
    house.play_a_day();
    let said: Vec<Trouble> = house
        .told
        .wrongs
        .into_iter()
        .filter(|trouble| matches!(trouble.what, Wrong::NoBearing(_)))
        .collect();
    let expected = Trouble {
        day: Day(2),
        by: None,
        what: Wrong::NoBearing(NoBearing::NoGround),
    };
    assert_eq!(said, [expected]);
}

#[test]
fn what_stood_in_the_way_is_the_first_thing_nobody_had() {
    let why = |looked, reached_by, dared_by, tried_by| {
        let lookout = Lookout {
            looked,
            reached_by,
            dared_by,
            tried_by,
        };
        lookout.why()
    };
    assert_eq!(why(0, 0, 0, 0), NoBearing::NobodyLooked);
    assert_eq!(why(4, 0, 0, 0), NoBearing::NoGround);
    assert_eq!(why(4, 3, 0, 0), NoBearing::NobodyDared { reached_by: 3 });
    assert_eq!(why(4, 3, 2, 0), NoBearing::NobodyWent { dared_by: 2 });
    assert_eq!(why(4, 3, 2, 1), NoBearing::NotLit { tried_by: 1 });
}
