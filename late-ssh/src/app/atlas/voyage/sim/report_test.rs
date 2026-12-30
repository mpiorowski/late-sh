use std::time::Duration;

use chrono::TimeDelta;

use super::chronicle::{Dark, Day, Dusk};
use super::house::{House, Run};
use super::report::{Title, write};
use super::roster::house;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::ShipPoints;
use crate::app::atlas::house::bearing::{Bearing, Bearings};
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::ship::model::SystemLevels;
use crate::app::atlas::unit::Level;
use crate::app::atlas::world::{HOME, WorldSeed};

const TWO: &str = "2x daily:aim";

/// The first day of two captains, played.
fn a_day() -> House {
    let seats = house(TWO).expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.play_a_day();
    house
}

#[test]
fn a_ship_is_finished_once_with_every_level_and_all_the_power() {
    let mut house = a_day();
    let ship = &mut house.players[1].captain.ship;
    ship.systems = SystemLevels {
        guns: Level(8),
        shields: Level(8),
        engines: Level(6),
        scanner: Level(4),
        medbay: Level(3),
    };
    house.list_finished();
    assert!(house.told.finished.is_empty(), "it is short of power");
    house.players[1].captain.ship.reactor = ShipPoints::CAP;
    house.list_finished();
    house.day = Day(2);
    house.list_finished();
    assert_eq!(house.told.finished, [(Day(1), 1)]);
}

/// The house's bearings after one on each of the first `days` days.
fn bearings(days: u32) -> Bearings {
    let mut bearings = Bearings::NONE;
    for day in 1..=days {
        bearings.take(Day(day).midnight().date_naive());
    }
    bearings
}

/// `deed` in the log of `day`, by the first captain at noon.
fn wrote(run: &Run, day: u32, deed: Deed) -> (Day, LogLine) {
    let line = LogLine {
        at: Day(day).noon(),
        captain: run.told.log.iter().find_map(|(_, line)| line.captain),
        deed,
    };
    (Day(day), line)
}

/// Each step by its own first day, and the middle ship of a house by all of
/// its captains, not by those who got there.
#[test]
fn in_short_has_the_way_to_the_source_and_the_ships_that_are_finished() {
    let mut run = a_day().close();
    let first = run.told.days[0].clone();
    run.told.days = (1..=5)
        .map(|day| Dusk {
            day: Day(day),
            deep_lit: usize::from(day >= 2),
            source_reached: day >= 5,
            bearings: bearings(match day {
                1 => 0,
                2 | 3 => 1,
                _ => 50,
            }),
            ..first.clone()
        })
        .collect();
    run.told.finished = vec![(Day(3), 1)];
    let voice = VoiceId::Hum;
    let log = [
        wrote(&run, 2, bearing(1)),
        wrote(&run, 4, bearing(50)),
        wrote(&run, 4, Deed::FixMade),
        wrote(&run, 5, Deed::VoiceBeaten { voice }),
    ];
    run.told.log.extend(log);
    let title = Title {
        house: TWO,
        seed: WorldSeed(1),
        dark: Dark::Falls,
        took: Duration::ZERO,
    };
    let text = write(&run, &title);
    let has = |line: &str| assert!(text.lines().any(|one| one.trim() == line), "{text}");
    has(
        "the way to the source: the first light past the wall on day 2, the fix on day 4, the \
         first ship on the source's sector on day 5, the first voice won on day 5",
    );
    has(
        "bearings by the calendar: the first on day 2, the fix on day 4 after 2 of them, 1 days \
         without one in between",
    );
    has("from the fix to the fall of the heart: not fallen after 1 days");
    assert_eq!(text.matches("bearings 1 of 50").count(), 2, "{text}");
    has(
        "ships finished, all power and every system at the top: 1 of 2, the first on day 3, the \
         middle one never",
    );
}

/// `deed` done on the evening of `day`, which a run logs under the next.
fn wrote_at_night(run: &Run, day: u32, deed: Deed) -> (Day, LogLine) {
    let (Day(day), mut line) = wrote(run, day, deed);
    line.at += TimeDelta::hours(8);
    (Day(day + 1), line)
}

/// The report of a run of `days` days in which `log` happened.
fn told_of(days: u32, log: impl Fn(&Run) -> Vec<(Day, LogLine)>) -> String {
    let mut run = a_day().close();
    let first = run.told.days[0].clone();
    run.told.days = (1..=days)
        .map(|day| Dusk {
            day: Day(day),
            ..first.clone()
        })
        .collect();
    let log = log(&run);
    run.told.log.extend(log);
    let title = Title {
        house: TWO,
        seed: WorldSeed(1),
        dark: Dark::Falls,
        took: Duration::ZERO,
    };
    write(&run, &title)
}

fn bearing(nth: u8) -> Deed {
    let nth = Bearing::try_from(nth).expect("there is one with that number");
    Deed::BearingTaken { at: HOME, nth }
}

/// One a day at the most, and each on the day of the calendar it is of, whether
/// a captain took it at noon or an expedition in the evening. The last day is
/// not over.
#[test]
fn in_short_counts_bearings_by_the_calendar() {
    let says = |text: String, line: &str| {
        let line = format!("bearings by the calendar: {line}\n");
        assert!(text.contains(&line), "{text}");
    };
    says(told_of(9, |_| Vec::new()), "none taken");
    let noons = |run: &Run| {
        [(3, 1), (4, 2), (7, 3)]
            .map(|(day, nth)| wrote(run, day, bearing(nth)))
            .to_vec()
    };
    says(
        told_of(9, noons),
        "the first on day 3, 3 of 50 taken and no fix, 3 days without one since",
    );
    let first_at_night = |run: &Run| {
        vec![
            wrote_at_night(run, 3, bearing(1)),
            wrote(run, 4, bearing(2)),
            wrote(run, 5, bearing(3)),
            wrote(run, 5, Deed::FixMade),
        ]
    };
    says(
        told_of(6, first_at_night),
        "the first on day 3, the fix on day 5 after 3 of them, 0 days without one in between",
    );
    let fix_at_night = |run: &Run| {
        vec![
            wrote(run, 3, bearing(1)),
            wrote(run, 4, bearing(2)),
            wrote_at_night(run, 5, bearing(3)),
            wrote_at_night(run, 5, Deed::FixMade),
        ]
    };
    says(
        told_of(6, fix_at_night),
        "the first on day 3, the fix on day 5 after 3 of them, 0 days without one in between",
    );
    says(
        told_of(6, |run| vec![wrote_at_night(run, 3, bearing(1))]),
        "the first on day 3, 1 of 50 taken and no fix, 2 days without one since",
    );
}

#[test]
fn in_short_has_how_long_the_end_took() {
    let says = |text: String, took: &str| {
        let line = format!("from the fix to the fall of the heart: {took}\n");
        assert!(text.contains(&line), "{text}");
    };
    says(told_of(3, |_| Vec::new()), "no fix");
    let ends = |run: &Run| {
        vec![
            wrote(run, 2, Deed::FixMade),
            wrote_at_night(run, 6, Deed::HeartFell),
        ]
    };
    says(told_of(9, ends), "4 days");
}
