use super::chronicle::{Chronicle, Dark, Day, Dusk, Front, Moved, Played};
use super::dark::{cut_weeks, lost_since, slowed, smaller_weeks};
use super::house::House;
use super::roster::house;
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::bearing::Bearings;
use crate::app::atlas::house::model::OutpostOnMap;
use crate::app::atlas::house::signal;
use crate::app::atlas::world::{HOME, WorldSeed};

/// A day on which nothing happened, with `lit` sectors lit.
fn quiet(day: u32, lit: usize) -> Dusk {
    Dusk {
        day: Day(day),
        active: 1,
        there: 1,
        near_lit: lit,
        deep_lit: 0,
        at_wall: 0,
        outposts: Vec::new(),
        sieges: Vec::new(),
        signal: signal::untouched(1),
        bearings: Bearings::NONE,
        source_reached: false,
        front: Front::default(),
        moved: Moved::default(),
        cut: Vec::new(),
        held_open: 0,
        ever_open: 0,
        records: Vec::new(),
        ships: Vec::new(),
        offers: Vec::new(),
    }
}

/// A run of `seats` with these days, and a world for each opening and the day
/// its heart fell.
fn run(seats: &str, worlds: &[(u32, Option<u32>)], days: Vec<Dusk>) -> Chronicle {
    let seats = house(seats).expect("it is a house");
    let mut told = House::open(seats, WorldSeed(1), Dark::Falls).told;
    told.worlds = worlds
        .iter()
        .map(|(opened, fell)| Played {
            seed: WorldSeed(1),
            opened: Day(*opened),
            fell: fell.map(Day),
            sung: Default::default(),
        })
        .collect();
    told.days = days;
    told
}

/// Two were dim on the last morning they played. The night after that day took
/// one of them and marked four, and those four are all there is to lose.
#[test]
fn what_a_house_lost_is_held_against_its_last_night() {
    let mut days: Vec<Dusk> = (1..=4).map(|day| quiet(day, 50)).collect();
    days[0].front.dim = 2;
    for day in &mut days[1..] {
        day.there = 0;
    }
    days[1].front.dim = 4;
    days[1].moved.lost = 1;
    days[2].moved.lost = 4;
    assert_eq!(
        lost_since(&days),
        "4 sectors, with 4 dim on the morning of day 2"
    );
    assert_eq!(lost_since(&days[..1]), "they play still");
    assert_eq!(lost_since(&days[1..]), "nobody ever looked in");
}

/// Eighty sectors after a week and seventy after two is one week that lost
/// light. A new world that begins with none is not.
#[test]
fn a_new_world_is_not_a_smaller_week() {
    let lit = |day: u32| match day {
        ..=7 => 80,
        8..=17 => 70,
        _ => 5,
    };
    let days = (1..=27).map(|day| quiet(day, lit(day))).collect();
    let worlds = [(1, Some(17)), (21, None)];
    assert_eq!(smaller_weeks(&run("daily:aim", &worlds, days)), (1, 3));
}

/// One of two is half a house, and one of three is not.
#[test]
fn a_smaller_week_counts_with_half_the_house_there() {
    let days = || {
        (1..=14)
            .map(|day| quiet(day, 80 - day as usize))
            .collect::<Vec<_>>()
    };
    let weeks = |seats| smaller_weeks(&run(seats, &[(1, None)], days()));
    assert_eq!(weeks("daily:aim, daily:aim@1-5"), (1, 2));
    assert_eq!(weeks("daily:aim, 2x daily:aim@1-5"), (0, 0));
}

/// Without an outpost there is no road to cut.
#[test]
fn a_road_is_cut_in_weeks_that_have_one() {
    let mut days: Vec<Dusk> = (1..=21).map(|day| quiet(day, 50)).collect();
    for day in &mut days[7..] {
        day.outposts.push(OutpostOnMap {
            at: HOME,
            state: OutpostState::Standing {
                level: OutpostLevel::Post,
                toward_next: Salvage(0),
            },
        });
    }
    days[15].cut.push(HOME);
    assert_eq!(cut_weeks(&run("daily:aim", &[(1, None)], days)), (1, 2));
}

#[test]
fn a_quarter_later_is_not_more_than_a_quarter_later() {
    let wall_on = |wall: u32| -> Vec<Dusk> {
        let mut days: Vec<Dusk> = (1..=30).map(|day| quiet(day, 50)).collect();
        for day in days.iter_mut().filter(|dusk| dusk.day >= Day(wall)) {
            day.at_wall = 10;
        }
        days
    };
    assert_eq!(
        slowed(&wall_on(25), &wall_on(20)),
        "  the wall: day 25 with the dark and day 20 without, 125% of it, no more than a quarter \
         later\n  the source: never, with the dark or without\n"
    );
    assert!(slowed(&wall_on(26), &wall_on(20)).contains("130% of it, more than a quarter later"));
}
