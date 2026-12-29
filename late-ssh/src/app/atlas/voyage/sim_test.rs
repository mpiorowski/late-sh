//! GAMEPLAY.md, "Pace", as bands, with slack for a balance that still moves.
//! The autopilot flies every fight here, and a person does better than it,
//! so a real house is somewhat ahead of these.

use std::ops::RangeInclusive;
use std::thread;

use super::sim::{Dusk, Play, Record, play, source_on, wall_on};
use crate::app::atlas::world::WorldSeed;

/// The same house on the worlds of these seeds, each on a thread of its own.
fn on_worlds(plays: &'static [Play], seeds: RangeInclusive<u64>, days: usize) -> Vec<Vec<Dusk>> {
    let runs: Vec<_> = seeds
        .map(|seed| thread::spawn(move || play(plays, WorldSeed(seed), days)))
        .collect();
    runs.into_iter()
        .map(|run| run.join().expect("the run came to its end"))
        .collect()
}

/// The middle one of days in order, the ones on which it never happened last.
fn median(days: &[Option<usize>]) -> Option<usize> {
    days[days.len() / 2]
}

/// Three fights worth flying to for everybody at the helm, on every day.
fn always_something_to_fight(runs: &[Vec<Dusk>]) {
    for (world, run) in runs.iter().enumerate() {
        for (day, dusk) in run.iter().enumerate() {
            let on_offer = dusk.offers.iter().map(|offer| offer.hunts + offer.nests);
            let least = on_offer.min().expect("somebody is at the helm");
            assert!(least >= 3, "{least} on day {day} of world {world}");
        }
    }
}

#[test]
fn a_run_is_the_same_every_time() {
    let run = || play(&[Play::Helm, Play::Send], WorldSeed(3), 7);
    assert_eq!(run(), run());
}

/// Two of each on one map, over six worlds: how far the one is ahead of the
/// other, and how long a trip is.
#[test]
fn the_helm_is_far_ahead_and_the_autopilot_gets_there() {
    const HOUSE: [Play; 4] = [Play::Helm, Play::Helm, Play::Send, Play::Send];
    let runs = on_worlds(&HOUSE, 1..=6, 70);
    let sum = |day: usize, play: Play, of: fn(&Record) -> u32| -> u32 {
        runs.iter()
            .flat_map(|run| run[day - 1].records.iter().zip(HOUSE))
            .filter(|(_, played)| *played == play)
            .map(|(record, _)| of(record))
            .sum()
    };

    let trips = sum(28, Play::Helm, |record| record.trips);
    let met = sum(28, Play::Helm, |record| record.met - record.hunts);
    assert!(
        (5 * trips / 2..=6 * trips).contains(&met),
        "{met} dark sectors on {trips} trips"
    );

    let helm = sum(28, Play::Helm, |record| record.lit);
    let send = sum(28, Play::Send, |record| record.lit);
    assert!(
        (7 * send..=18 * send).contains(&helm),
        "{helm} lit at the helm, {send} by the autopilot"
    );

    // What the one has put into their ship in two weeks the other has a few
    // weeks after, and not at once.
    let ship = sum(14, Play::Helm, |record| record.built);
    let later = (1..=70).find(|day| sum(*day, Play::Send, |record| record.built) >= ship);
    assert!(
        later.is_some_and(|day| day >= 21),
        "{ship} by day 14 at the helm, on autopilot by day {later:?}"
    );
    always_something_to_fight(&runs);
}

/// The day it happened in each world, in order.
fn days(runs: &[Vec<Dusk>], on: fn(&[Dusk]) -> Option<usize>) -> Vec<Option<usize>> {
    let mut days: Vec<_> = runs.iter().map(|run| on(run)).collect();
    days.sort_by_key(|day| day.unwrap_or(usize::MAX));
    days
}

/// When a house of thirty has the source, in the middle of 24 worlds.
const SOURCE_OF_THIRTY: usize = 76;

/// The wall in about three weeks and the source in ten to twelve. Eight worlds
/// are what there is time for, and their median is off by up to three.
#[test]
#[ignore = "minutes of autopilot fights: run it when fights, prices or yields change"]
fn a_house_of_thirty_reaches_the_source() {
    let runs = on_worlds(&[Play::Helm; 30], 1..=8, 105);
    let (walls, sources) = (days(&runs, wall_on), days(&runs, source_on));
    println!("thirty: wall on {walls:?}, source on {sources:?}");
    assert!(
        median(&walls).is_some_and(|day| (12..=30).contains(&day)),
        "the wall on {walls:?}"
    );
    assert!(
        median(&sources).is_some_and(|day| day.abs_diff(SOURCE_OF_THIRTY) <= 28),
        "the source on {sources:?}"
    );
    always_something_to_fight(&runs);
}

/// A house of eight is about two weeks behind one of thirty, and a week of
/// slack.
#[test]
#[ignore = "minutes of autopilot fights: run it when fights, prices or yields change"]
fn a_house_of_eight_is_not_far_behind() {
    let runs = on_worlds(&[Play::Helm; 8], 1..=12, 112);
    let sources = days(&runs, source_on);
    println!("eight: source on {sources:?}");
    assert!(
        median(&sources).is_some_and(|day| day <= SOURCE_OF_THIRTY + 21),
        "the source on {sources:?}"
    );
    always_something_to_fight(&runs);
}
