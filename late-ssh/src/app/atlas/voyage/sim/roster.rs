//! Who plays: how often each captain looks in, how they fly a fight, and from
//! which day on. A house is a list of these, by a name of its own or written
//! out: `4x daily:timing, few:aim, weekends:careless, week:careless, sends,
//! daily:aim@21, daily:aim@1-30`. After the `@` are the day they join and, if
//! they ever stop, the last one they play.

use chrono::Weekday;

use super::chronicle::Day;
use crate::app::atlas::fight::pilots::Hand;

/// How a captain plays the days they are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Habit {
    /// Trips by hand, and an expedition over every night after one.
    Helm { days: Days, hand: Hand },
    /// Two minutes every day: an expedition and nothing else.
    Sends,
}

/// On which days a captain sits at the helm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Days {
    Every,
    /// Three a week, not the same three for everybody.
    Few,
    Weekends,
    /// Every day for a week, and never again.
    FirstWeek,
}

/// One captain of a house.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Seat {
    pub habit: Habit,
    /// The first day they open the atlas.
    pub joins: Day,
    /// The last day they play, for somebody who stops.
    pub leaves: Option<Day>,
}

/// The mix to start from: eight who are not alike, one of whom is gone after a
/// week and one of whom comes three weeks late.
const MIXED: &str = "daily:timing, daily:aim, daily:careless, few:aim, weekends:careless, \
                     sends, week:careless, daily:aim@21";
/// A big house as one is: a core who play every day, and all the others.
const THIRTY: &str = "4x daily:timing, 6x daily:aim, 4x daily:careless, 5x few:aim, \
                      3x few:careless, 3x weekends:aim, 3x sends, week:careless, daily:aim@21";

/// The house called `name`, or the one written out in it.
pub(super) fn house(name: &str) -> Result<Vec<Seat>, String> {
    match name {
        "mixed" => written(MIXED),
        "thirty" => written(THIRTY),
        "keen" => written("8x daily:timing"),
        "careless" => written("8x daily:careless"),
        "alone" => written("daily:aim"),
        list => written(list),
    }
}

fn written(list: &str) -> Result<Vec<Seat>, String> {
    let mut seats = Vec::new();
    for one in list.split(',') {
        let (count, one) = match one.trim().split_once("x ") {
            Some((count, one)) => (number(count)?, one.trim()),
            None => (1, one.trim()),
        };
        let (plays, joins, leaves) = match one.split_once('@') {
            Some((plays, days)) => match days.split_once('-') {
                Some((first, last)) => (plays, number(first)?, Some(Day(number(last)?))),
                None => (plays, number(days)?, None),
            },
            None => (one, 1, None),
        };
        if leaves.is_some_and(|last| last < Day(joins)) {
            return Err(format!("{one:?} stops before the day they join"));
        }
        let seat = Seat {
            habit: habit(plays)?,
            joins: Day(joins),
            leaves,
        };
        seats.extend((0..count).map(|_| seat));
    }
    // By the day they join: a captain's place in the house is their place in
    // this list.
    seats.sort_by_key(|seat| seat.joins);
    match seats.first() {
        Some(Seat { joins: Day(1), .. }) => Ok(seats),
        Some(_) | None => Err("somebody has to be there on day 1".to_string()),
    }
}

fn habit(plays: &str) -> Result<Habit, String> {
    if plays == "sends" {
        return Ok(Habit::Sends);
    }
    let Some((days, hand)) = plays.split_once(':') else {
        return Err(format!(
            "{plays:?} is no captain: write days:hand, or sends"
        ));
    };
    let days = match days {
        "daily" => Days::Every,
        "few" => Days::Few,
        "weekends" => Days::Weekends,
        "week" => Days::FirstWeek,
        _ => return Err(format!("{days:?} is not daily, few, weekends or week")),
    };
    let hand = match hand {
        "careless" => Hand::Careless,
        "autopilot" => Hand::Autopilot,
        "aim" => Hand::Aim,
        "timing" => Hand::Timing,
        _ => {
            return Err(format!(
                "{hand:?} is not careless, autopilot, aim or timing"
            ));
        }
    };
    Ok(Habit::Helm { days, hand })
}

fn number(written: &str) -> Result<u32, String> {
    match written.trim().parse() {
        Ok(number) if number > 0 => Ok(number),
        Ok(_) | Err(_) => Err(format!("{written:?} is not a number from 1 up")),
    }
}

impl Seat {
    /// Whether the captain at `place` in the house plays on `day`.
    pub(super) fn plays_on(self, place: usize, day: Day) -> bool {
        if day < self.joins || self.leaves.is_some_and(|last| last < day) {
            return false;
        }
        match self.habit {
            Habit::Sends => true,
            Habit::Helm { days, .. } => match days {
                Days::Every => true,
                Days::Few => {
                    let of_week = (day.weekday().num_days_from_monday() as usize + place) % 7;
                    [0, 2, 5].contains(&of_week)
                }
                Days::Weekends => match day.weekday() {
                    Weekday::Sat | Weekday::Sun => true,
                    Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu | Weekday::Fri => {
                        false
                    }
                },
                Days::FirstWeek => day.0 < self.joins.0 + 7,
            },
        }
    }
}

/// What the report calls the captain at `place`.
pub(super) fn name(place: usize) -> String {
    match NAMES.get(place) {
        Some(name) => (*name).to_string(),
        None => format!("Captain {}", place + 1),
    }
}

const NAMES: [&str; 30] = [
    "Ada", "Bo", "Cleo", "Dov", "Edda", "Finn", "Gita", "Hal", "Ines", "Jun", "Kit", "Lena",
    "Milo", "Nell", "Otto", "Pia", "Quill", "Rosa", "Sten", "Tove", "Ugo", "Vera", "Wim", "Xenia",
    "Yann", "Zora", "Arlo", "Bea", "Cato", "Dina",
];
