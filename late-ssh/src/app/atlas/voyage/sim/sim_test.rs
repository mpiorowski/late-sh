//! The world simulation, run. The bands are around what GAMEPLAY.md, "Pace",
//! says was measured, and wider than its targets: each says by how much. They
//! are played by the autopilot: a person does better than it, so a real house
//! is somewhat ahead of them. The report (`make atlas-world`) plays whichever
//! house it is asked for.

use std::ops::{Range, RangeInclusive};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use super::chronicle::{Dark, Day, Dusk, Moved, Place, Record, Wrong};
use super::dark;
use super::house::{House, Run, play, wealth};
use super::report::{self, Title, source_on, wall_on};
use super::roster::house;
use crate::app::atlas::expedition::Survey;
use crate::app::atlas::house::model::{Deed, OldSignal};
use crate::app::atlas::unit::Wins;
use crate::app::atlas::world::{Coord, Distance, HOME, WorldSeed};

fn run(seats: &str, seed: u64, days: u32) -> Run {
    let seats = house(seats).expect("it is a house");
    play(seats, WorldSeed(seed), days, Dark::Falls)
}

/// The same house on the worlds of these seeds, each on a thread of its own.
fn on_worlds(seats: &'static str, seeds: RangeInclusive<u64>, days: u32) -> Vec<Vec<Dusk>> {
    let runs: Vec<_> = seeds
        .map(|seed| thread::spawn(move || run(seats, seed, days).told.days))
        .collect();
    runs.into_iter()
        .map(|run| run.join().expect("the run came to its end"))
        .collect()
}

/// The middle one of days in order, the ones on which it never happened last.
fn median(days: &[Option<Day>]) -> Option<Day> {
    days[days.len() / 2]
}

/// Three fights worth flying to for everybody at the helm, on every day they
/// have the ship at a base: the hunts of the day, and the plain fights in the
/// dark that one trip gets to and the ship is a match for. Whether the
/// simulated captain dares them is not asked, and what the count leans on is
/// printed.
fn always_something_to_fight(runs: &[Vec<Dusk>]) {
    let mut short = Vec::new();
    let mut looks = 0;
    let (mut on_harder, mut on_dark, mut dared_none) = (0, 0, 0);
    for (world, run) in runs.iter().enumerate() {
        for dusk in run {
            for offer in &dusk.offers {
                looks += 1;
                if offer.fights() < 3 {
                    short.push((world, dusk.day, *offer));
                }
                on_harder += usize::from(offer.fights() - offer.harder < 3);
                on_dark += usize::from(offer.fights() - offer.past_dark < 3);
                dared_none += usize::from(offer.dared == 0);
            }
        }
    }
    println!(
        "{looks} looks: {} with fewer than three fights, {on_harder} without the harder hunt, \
         {on_dark} without what lies behind other dark; on {dared_none} the captain dared none",
        short.len()
    );
    assert!(
        short.is_empty(),
        "{} of {looks} looks had fewer than three: {:?}",
        short.len(),
        short
    );
}

#[test]
fn a_run_is_the_same_every_time() {
    let told = || {
        let run = run("daily:timing, few:careless, sends, daily:aim@3", 3, 7);
        (
            run.told.days,
            run.told.fights,
            run.told.books,
            run.told.wrongs,
        )
    };
    assert_eq!(told(), told());
}

/// What the books say a captain has.
fn booked(run: &Run, by: Place) -> i64 {
    let mine = run.told.books.iter().filter(|entry| entry.by == by);
    mine.map(|entry| entry.change).sum()
}

/// Nothing comes from nowhere and nothing is lost on the way: what the books
/// of the run add up to is what its captains have.
#[test]
fn the_books_add_up() {
    let run = run("daily:aim, daily:careless, weekends:careless, sends", 5, 28);
    for (by, captain) in run.captains.iter().enumerate() {
        assert_eq!(booked(&run, by), wealth(captain), "captain {by}");
    }
}

/// Three captains, nine days and two worlds: the heart of the first falls on
/// day 3.
fn two_worlds() -> Run {
    let captains = house("2x daily:aim, sends").expect("it is a house");
    let mut house = House::open(captains, WorldSeed(2), Dark::Falls);
    for _ in 0..3 {
        house.play_a_day();
    }
    house.map.signal = OldSignal::Open {
        until: Day(30).noon(),
        needs: Wins(1),
        won_by: Vec::new(),
    };
    house.write(Some(0), vec![Deed::HeartBeaten]);
    for _ in 0..6 {
        house.play_a_day();
    }
    house.close()
}

/// The heart falls, the world hangs there for three days, and everybody starts
/// the next one from the beginning, with their mark.
#[test]
fn a_finished_world_makes_room_for_the_next() {
    let run = two_worlds();
    let worlds: Vec<_> = run.told.worlds.iter().map(|w| (w.opened, w.fell)).collect();
    assert_eq!(worlds, [(Day(1), Some(Day(3))), (Day(6), None)]);
    let lit = |day: usize| run.told.days[day - 1].near_lit;
    assert!(lit(5) >= lit(3) && lit(6) < lit(5) && lit(9) > 0);
    for (by, captain) in run.captains.iter().enumerate() {
        assert_eq!(captain.marks, 1, "captain {by}");
        assert_eq!(booked(&run, by), wealth(captain), "captain {by}");
    }
}

/// Somebody sends their ship out and never comes back. It lands, and that is
/// not them playing.
#[test]
fn a_ship_that_lands_by_itself_is_nobody_playing() {
    let captains = house("sends@1-1").expect("it is a house");
    let mut house = House::open(captains, WorldSeed(2), Dark::Falls);
    for _ in 0..3 {
        house.play_a_day();
    }
    assert_eq!(house.players[0].played, Some(Day(1).noon()));
    assert_eq!(house.close().told.flights.len(), 1);
}

/// With the nights switched off nothing is ever taken, and with them on the
/// chart is what the days say it is: every sector lost and not taken back is
/// dark, and nothing else that was ever lit.
#[test]
fn the_dark_takes_what_the_days_say() {
    let seats = "4x daily:aim, 2x week:careless, sends";
    let captains = house(seats).expect("it is a house");
    let still = play(captains, WorldSeed(4), 28, Dark::Sleeps);
    assert!(
        still
            .told
            .days
            .iter()
            .all(|day| day.moved == Moved::default())
    );

    let run = run(seats, 4, 28);
    let of = |count: fn(&Moved) -> usize| -> usize {
        run.told.days.iter().map(|day| count(&day.moved)).sum()
    };
    let gone = Coord::all().filter(|at| match run.map.chart.survey(*at) {
        Survey::Taken { .. } => true,
        Survey::Dark | Survey::Scouted | Survey::Lit { .. } => false,
    });
    assert!(of(|moved| moved.lost) > 0 && of(|moved| moved.held) > 0);
    assert_eq!(
        gone.count(),
        of(|moved| moved.lost) - of(|moved| moved.taken_back)
    );
}

/// The rules never say no to what these captains think will work.
fn nothing_was_refused(run: &Run) {
    let refused = |what: &Wrong| match what {
        Wrong::HelmSaidNo { .. } | Wrong::DockSaidNo { .. } => true,
        Wrong::NothingToDo(_)
        | Wrong::CannotGetGoing { .. }
        | Wrong::DayCutShort { .. }
        | Wrong::LosingRun { .. }
        | Wrong::ShipStandsStill { .. }
        | Wrong::NothingToBuy { .. }
        | Wrong::NobodyDares
        | Wrong::GoingBack { .. }
        | Wrong::NoNewLight { .. }
        | Wrong::NoFront(_)
        | Wrong::NoBearing(_)
        | Wrong::OnlyStatic
        | Wrong::RoadStaysCut { .. }
        | Wrong::CutOff { .. }
        | Wrong::SiegeLost(_)
        | Wrong::StationNeverFound { .. }
        | Wrong::RingLeftAlone { .. }
        | Wrong::VoiceHoldsOut { .. } => false,
    };
    let wrongs = run.told.wrongs.iter().map(|trouble| trouble.what);
    let refused: Vec<Wrong> = wrongs.filter(refused).collect();
    assert!(refused.is_empty(), "{refused:?}");
}

fn written(run: &Run, house: &str) -> String {
    let title = Title {
        house,
        seed: WorldSeed(2),
        dark: Dark::Falls,
        took: Duration::ZERO,
    };
    report::write(run, &title)
}

/// Every section of the report, over a world that was finished and the one
/// after it.
#[test]
fn a_report_is_written_over_two_worlds() {
    let run = two_worlds();
    nothing_was_refused(&run);
    let text = written(&run, "2x daily:aim, sends");
    assert!(text.contains("worlds: opened day 1, finished day 3; opened day 6, not finished"));
    assert!(text.contains("was finished on day 3"));
}

/// Four captains play one day and never come back, with the light out past
/// every shelter: the night after it marks its last sectors, and no more than
/// those are ever lost.
#[test]
fn a_house_that_stops_loses_what_was_dim_after_its_last_night() {
    let seats = "4x daily:aim@1-1";
    let captains = house(seats).expect("it is a house");
    let mut house = House::open(captains, WorldSeed(2), Dark::Falls);
    house.play_a_day();
    for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(7)) {
        house.write(None, vec![Deed::Lit { at }]);
    }
    for _ in 0..5 {
        house.play_a_day();
    }
    let run = house.close();

    let days = &run.told.days;
    let dim = days[1].front.dim;
    assert!(dim > 0);
    let lost: usize = days[2..].iter().map(|day| day.moved.lost).sum();
    assert!(lost <= dim, "{lost} lost, with {dim} dim");
    assert!(days[2..].iter().all(|day| day.moved.dimmed == 0));

    nothing_was_refused(&run);
    let says = format!(
        "lost after the last night: {lost} sectors, with {dim} dim on the morning of day 2"
    );
    assert!(written(&run, seats).contains(&says));
}

/// Two of each on one map, over six worlds: how far the one is ahead of the
/// other, and how long a trip is.
#[test]
fn the_helm_is_far_ahead_and_the_autopilot_gets_there() {
    const HELM: Range<usize> = 0..2;
    const SENDS: Range<usize> = 2..4;
    let runs = on_worlds("2x daily:autopilot, 2x sends", 1..=6, 84);
    let sum = |day: usize, captains: Range<usize>, of: fn(&Record) -> u32| -> u32 {
        runs.iter()
            .flat_map(|run| &run[day - 1].records[captains.clone()])
            .map(of)
            .sum()
    };

    // Two and a half to six dark sectors a trip. The target for a trip
    // flown by hand is three to six.
    let trips = sum(28, HELM, |record| record.trips);
    let met = sum(28, HELM, |record| record.met);
    assert!(
        (5 * trips / 2..=6 * trips).contains(&met),
        "{met} dark sectors on {trips} trips"
    );

    // Ground won: new light, and what was held or taken back from the dark.
    // Seven to eighteen times as much at the helm, where 8 to 12 percent were
    // measured: eight to twelve and a half times.
    let helm = sum(28, HELM, |record| record.lit + record.held);
    let send = sum(28, SENDS, |record| record.lit + record.held);
    assert!(
        (7 * send..=18 * send).contains(&helm),
        "{helm} won at the helm, {send} by the autopilot"
    );

    // The target is the same ship a few weeks later. Measured: after twelve
    // weeks the ship is worth about nine tenths of it, which misses the
    // target. The band holds the measure: not within a week of the helm, and
    // three quarters of that ship or more by day 84.
    let worth = |day: usize, captains: Range<usize>| -> u32 {
        runs.iter()
            .flat_map(|run| &run[day - 1].ships[captains.clone()])
            .map(|ship| ship.0)
            .sum()
    };
    let ship = worth(14, HELM);
    let later = (1..=84).find(|day| worth(*day, SENDS) >= ship);
    assert!(
        later.is_none_or(|day| day >= 21) && worth(84, SENDS) * 4 >= ship * 3,
        "a ship worth {ship} by day 14 at the helm, on autopilot by day {later:?}, \
         which has {} on day 28, {} on day 56 and {} on day 84",
        worth(28, SENDS),
        worth(56, SENDS),
        worth(84, SENDS)
    );
    always_something_to_fight(&runs);
}

/// The day it happened in each world, in order.
fn days(runs: &[Vec<Dusk>], on: fn(&[Dusk]) -> Option<Day>) -> Vec<Option<Day>> {
    let mut days: Vec<_> = runs.iter().map(|run| on(run)).collect();
    days.sort_by_key(|day| day.unwrap_or(Day(u32::MAX)));
    days
}

/// How many of these worlds are at the source by the day the run ends.
fn arrived(sources: &[Option<Day>]) -> usize {
    sources.iter().flatten().count()
}

/// GAMEPLAY.md has the wall on day 22 and the source on day 69 in the middle of
/// 48 worlds. Held here, over eight: the middle one is at the wall from day 14
/// to day 32, five or more are at the source by day 105, and the middle one is
/// there later than day 35. A middle day of so few is off by weeks.
#[test]
#[ignore = "minutes of autopilot fights: run it when fights, prices or yields change"]
fn a_house_of_thirty_reaches_the_source() {
    let runs = on_worlds("30x daily:autopilot", 1..=8, 105);
    let (walls, sources) = (days(&runs, wall_on), days(&runs, source_on));
    println!("thirty: wall on {walls:?}, source on {sources:?}");
    assert!(
        median(&walls).is_some_and(|day| (14..=32).contains(&day.0)),
        "the wall on {walls:?}"
    );
    assert!(arrived(&sources) >= 5, "the source on {sources:?}");
    assert!(
        median(&sources) > Some(Day(35)),
        "the source on {sources:?}"
    );
    always_something_to_fight(&runs);
}

/// GAMEPLAY.md has the wall on day 27 and the source on day 90 in the middle of
/// 48 worlds. Held here, over twelve: the middle one is at the wall from day 17
/// to day 42, five or more are at the source by day 112, and the middle one is
/// there later than day 35 or not at all: a house can follow bent readings
/// into the wrong corner of the sky.
#[test]
#[ignore = "minutes of autopilot fights: run it when fights, prices or yields change"]
fn a_house_of_eight_gets_there_too() {
    let runs = on_worlds("8x daily:autopilot", 1..=12, 112);
    let (walls, sources) = (days(&runs, wall_on), days(&runs, source_on));
    println!("eight: wall on {walls:?}, source on {sources:?}");
    assert!(
        median(&walls).is_some_and(|day| (17..=42).contains(&day.0)),
        "the wall on {walls:?}"
    );
    assert!(arrived(&sources) >= 5, "the source on {sources:?}");
    assert!(
        median(&sources).is_none_or(|day| day > Day(35)),
        "the source on {sources:?}"
    );
    always_something_to_fight(&runs);
}

fn required_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set: use `make atlas-world`"))
}

/// One house on one world for so many days, as text: with the dark, without
/// it, or both one after the other and then the one against the other.
#[test]
#[ignore = "a report, and not a check: `make atlas-world`"]
fn world_report() {
    match required_env("ATLAS_WORLD_DARK").as_str() {
        "on" => {
            report_on(Dark::Falls);
        }
        "off" => {
            report_on(Dark::Sleeps);
        }
        "both" => {
            let with = report_on(Dark::Falls);
            let without = report_on(Dark::Sleeps);
            let slowed = dark::slowed(&with.told.days, &without.told.days);
            println!("WITH THE DARK AGAINST WITHOUT\n\n{slowed}");
        }
        other => panic!("ATLAS_WORLD_DARK is {other:?}, and not on, off or both"),
    }
}

fn report_on(dark: Dark) -> Run {
    let seats = required_env("ATLAS_WORLD_HOUSE");
    let number = |name: &str| required_env(name).parse().expect("it is a number");
    let (seed, days) = (
        WorldSeed(number("ATLAS_WORLD_SEED")),
        number("ATLAS_WORLD_DAYS"),
    );
    let tag = match dark {
        Dark::Falls => "",
        Dark::Sleeps => "-no-dark",
    };
    let since = Instant::now();
    let captains = house(&seats).expect("the house can be read");
    let run = play(captains, seed, days as u32, dark);
    let title = Title {
        house: &seats,
        seed,
        dark,
        took: since.elapsed(),
    };
    let text = report::write(&run, &title);
    println!("{text}");

    let file: String = format!("atlas-world-{seats}-{}-{days}{tag}.txt", seed.0)
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || ".-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&folder).expect("the target folder");
    let path = folder.join(file);
    std::fs::write(&path, text).expect("the report");
    eprintln!("written to {}", path.display());
    run
}
