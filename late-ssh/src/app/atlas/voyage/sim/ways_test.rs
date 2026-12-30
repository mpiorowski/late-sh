use std::cell::RefCell;

use super::ways::trip_ways;
use crate::app::atlas::expedition::{Bases, Chart, Fuel};
use crate::app::atlas::world::{Coord, Distance, HOME};

fn east(of_home: i32) -> Coord {
    Coord::new(i32::from(HOME.x()) + of_home, i32::from(HOME.y())).expect("it is on the map")
}

/// Light out to four from home: a trip goes three dark sectors on from there,
/// or as far as the tank brings it home from, and looks at none of them twice.
#[test]
fn a_trip_goes_on_through_the_dark_it_lights() {
    let mut chart = Chart::dark();
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(4)) {
        chart.light(at);
    }
    let asked = RefCell::new(Vec::new());
    let passes = |at: Coord| {
        asked.borrow_mut().push(at);
        true
    };
    let ways = trip_ways(
        &chart,
        &Bases::new(Vec::new()),
        &[HOME],
        Fuel(20),
        3,
        passes,
    );
    let before = |ways: &[(Coord, usize)], to: Coord| {
        let way = ways.iter().find(|(at, _)| *at == to);
        way.map(|(_, before)| *before)
    };
    let on_the_way = [4, 5, 6, 7, 8].map(|out| before(&ways, east(out)));
    assert_eq!(on_the_way, [None, Some(0), Some(1), Some(2), None]);

    let mut asked = asked.into_inner();
    let times = asked.len();
    asked.sort();
    asked.dedup();
    assert_eq!((times, ways.len()), (asked.len(), asked.len()));

    let short = trip_ways(
        &chart,
        &Bases::new(Vec::new()),
        &[HOME],
        Fuel(10),
        3,
        |_| true,
    );
    let on_the_way = [5, 6].map(|out| before(&short, east(out)));
    assert_eq!(on_the_way, [Some(0), None]);
}
