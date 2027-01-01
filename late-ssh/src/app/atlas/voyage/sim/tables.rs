//! The tables of the report: captains, fights, foes, events and salvage, each
//! counted up from the chronicle.

use super::chronicle::{Chose, Chronicle, Day, Flow, Flown, Fought, Out, Place, place};
use super::house::Run;
use super::roster::{Days, Habit, Seat, name};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::ending;
use crate::app::atlas::voyage::model::{ChoiceId, ExpeditionEnd, Stakes};

/// Rows under a head, the first column to the left and the rest to the right,
/// each as wide as its widest cell.
pub(super) fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let width = |column: usize| {
        rows.iter()
            .filter_map(|row| row.get(column))
            .map(|cell| cell.chars().count())
            .chain([head[column].chars().count()])
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..head.len()).map(width).collect();
    let line = |cells: Vec<&str>| {
        let cells: Vec<String> = (0..)
            .zip(cells.iter().zip(&widths))
            .map(|(column, (cell, width))| match column {
                0 => format!("{cell:<width$}"),
                _ => format!("{cell:>width$}"),
            })
            .collect();
        format!("  {}\n", cells.join("  ").trim_end())
    };
    let mut text = line(head.to_vec());
    for row in rows {
        text += &line(row.iter().map(String::as_str).collect());
    }
    text
}

pub(super) fn share(part: usize, whole: usize) -> String {
    match whole {
        0 => "-".to_string(),
        _ => format!("{}%", part * 100 / whole),
    }
}

/// The middle one, or nothing of nothing.
pub(super) fn middle(mut of: Vec<u32>) -> Option<u32> {
    of.sort_unstable();
    of.get(of.len() / 2).copied()
}

pub(super) fn percent(of: Option<u32>) -> String {
    of.map_or("-".to_string(), |of| format!("{of}%"))
}

pub(super) fn habit(seat: Seat) -> String {
    let habit = match seat.habit {
        Habit::Sends => "only sends expeditions".to_string(),
        Habit::Helm { days, hand } => {
            let days = match days {
                Days::Every => "every day",
                Days::Few => "three days a week",
                Days::Weekends => "weekends",
                Days::FirstWeek => "one week, then gone",
            };
            format!("{days}, {}", flies(hand))
        }
    };
    let joins = match seat.joins.0 {
        1 => String::new(),
        day => format!(", joins on day {day}"),
    };
    let leaves = seat
        .leaves
        .map_or(String::new(), |day| format!(", stops after day {}", day.0));
    format!("{habit}{joins}{leaves}")
}

pub(super) fn flies(hand: Hand) -> &'static str {
    match hand {
        Hand::Careless => "careless",
        Hand::Autopilot => "autopilot",
        Hand::Aim => "aims",
        Hand::Timing => "aims and times",
    }
}

fn is_won(fought: &&Fought) -> bool {
    fought.end == FightEnd::Won
}

fn is_wreck(end: FightEnd) -> bool {
    match end {
        FightEnd::HullLost | FightEnd::CrewLost => true,
        FightEnd::Won | FightEnd::Left | FightEnd::FoeLeft => false,
    }
}

/// The days this captain's ship was finished on, one a world at the most.
pub(super) fn finished_on(told: &Chronicle, by: Place) -> Vec<Day> {
    let mine = told.finished.iter().filter(|(_, who)| *who == by);
    mine.map(|(day, _)| *day).collect()
}

/// One row a captain: what they did, and the days on which their ship had all
/// there is to build.
pub(super) fn captains(run: &Run) -> String {
    let told = &run.told;
    let last = told.days.last().expect("a run has a day");
    let rows: Vec<Vec<String>> = (0..)
        .zip(last.records.iter().zip(&last.ships))
        .map(|(by, (record, ship))| {
            let mine: Vec<&Fought> = told.fights.iter().filter(|one| one.by == by).collect();
            let wrecks = mine.iter().filter(|one| is_wreck(one.end)).count();
            let lost: usize = mine.iter().map(|one| one.crew_lost).sum();
            [
                name(by),
                record.days.to_string(),
                record.lit.to_string(),
                record.held.to_string(),
                record.trips.to_string(),
                record.met.to_string(),
                mine.len().to_string(),
                share(
                    mine.iter().copied().filter(|one| is_won(one)).count(),
                    mine.len(),
                ),
                wrecks.to_string(),
                lost.to_string(),
                record.sent.to_string(),
                record.turned_back.to_string(),
                record.banked.to_string(),
                ship.0.to_string(),
                record.given.to_string(),
                match finished_on(told, by).as_slice() {
                    [] => "never".to_string(),
                    days => {
                        let days: Vec<String> = days.iter().map(|day| day.0.to_string()).collect();
                        days.join(", ")
                    }
                },
            ]
            .to_vec()
        })
        .collect();
    let head = [
        "captain",
        "days",
        "lit",
        "held",
        "trips",
        "met",
        "fights",
        "won",
        "wrecks",
        "crew lost",
        "sent",
        "back",
        "home",
        "ship worth",
        "outposts",
        "finished",
    ];
    table(&head, &rows)
}

/// One row a captain: the ship as it is now.
pub(super) fn ships(run: &Run) -> String {
    let rows: Vec<Vec<String>> = (0..)
        .zip(&run.captains)
        .map(|(by, captain)| {
            let ship = &captain.ship;
            let guns: Vec<&str> = ship.guns.iter().map(|gun| gun.spec().name).collect();
            let parts: Vec<&str> = ship.parts.iter().map(|part| part.spec().name).collect();
            let systems = &ship.systems;
            [
                name(by),
                format!("{}/{}", ship.hull.0, ship.design.spec().hull.0),
                ship.reactor.get().to_string(),
                [
                    systems.guns,
                    systems.shields,
                    systems.engines,
                    systems.scanner,
                    systems.medbay,
                ]
                .map(|level| level.0.to_string())
                .join(" "),
                ship.crew.len().to_string(),
                captain.bank.0.to_string(),
                format!(
                    "{}: {}; {}",
                    ship.design.spec().name,
                    listed(&guns),
                    listed(&parts)
                ),
            ]
            .to_vec()
        })
        .collect();
    let head = [
        "captain",
        "hull",
        "reactor",
        "gun shd eng scn med",
        "crew",
        "bank",
        "ship: guns; parts",
    ];
    table(&head, &rows)
}

fn listed(names: &[&str]) -> String {
    match names {
        [] => "none".to_string(),
        names => names.join(", "),
    }
}

/// Fights won of those fought by each captain, by how far out.
pub(super) fn fights(run: &Run) -> String {
    let told = &run.told;
    let cells = |label: String, mine: &dyn Fn(&&Fought) -> bool| {
        let by_out = Out::ALL.into_iter().map(|out| {
            let there: Vec<&Fought> = told
                .fights
                .iter()
                .filter(mine)
                .filter(|one| one.out == out)
                .collect();
            match there.len() {
                0 => "-".to_string(),
                all => format!("{}/{all}", there.into_iter().filter(is_won).count()),
            }
        });
        std::iter::once(label).chain(by_out).collect::<Vec<_>>()
    };
    let mut rows: Vec<Vec<String>> = (0..told.seats.len().min(run.captains.len()))
        .map(|by| cells(name(by), &move |one| one.by == by))
        .collect();
    rows.push(cells("everybody".to_string(), &|_| true));
    let head: Vec<&str> = std::iter::once("won/fought")
        .chain(Out::ALL.map(Out::label))
        .collect();
    table(&head, &rows)
}

/// What the fights were for.
pub(super) fn stakes(run: &Run) -> String {
    let rows: Vec<Vec<String>> = STAKES
        .into_iter()
        .map(|label| {
            let of: Vec<&Fought> = run
                .told
                .fights
                .iter()
                .filter(|one| stake(one.stakes) == label)
                .collect();
            fight_row(label.to_string(), &of)
        })
        .collect();
    table(&fight_head("fought for"), &rows)
}

const STAKES: [&str; 8] = [
    "nests",
    "dim sectors",
    "lost sectors",
    "events",
    "hunts",
    "sieges",
    "voices",
    "the heart",
];

pub(super) fn stake(stakes: Stakes) -> &'static str {
    match stakes {
        Stakes::Nest => "nests",
        Stakes::Hold => "dim sectors",
        Stakes::TakeBack => "lost sectors",
        Stakes::Event { .. } => "events",
        Stakes::Hunt => "hunts",
        Stakes::Siege { .. } => "sieges",
        Stakes::Voice { .. } => "voices",
        Stakes::Heart => "the heart",
    }
}

/// Every kind of foe met, the most met first.
pub(super) fn foes(run: &Run) -> String {
    let mut met: Vec<(FoeId, Vec<&Fought>)> = FoeId::ALL
        .into_iter()
        .map(|foe| {
            (
                foe,
                run.told
                    .fights
                    .iter()
                    .filter(|one| one.foe == foe)
                    .collect(),
            )
        })
        .collect();
    met.sort_by_key(|(_, fights): &(FoeId, Vec<&Fought>)| std::cmp::Reverse(fights.len()));
    let never: Vec<&str> = met
        .iter()
        .filter(|(_, fights)| fights.is_empty())
        .map(|(foe, _)| foe.spec().name)
        .collect();
    let rows: Vec<Vec<String>> = met
        .iter()
        .filter(|(_, fights)| !fights.is_empty())
        .map(|(foe, fights)| fight_row(foe.spec().name.to_string(), fights))
        .collect();
    let mut text = table(&fight_head("foe"), &rows);
    text += &format!("  never met: {}\n", listed(&never));
    text
}

fn fight_head(what: &str) -> [&str; 9] {
    [
        what,
        "fights",
        "won",
        "left",
        "it left",
        "wrecked",
        "hull a win",
        "hull a loss",
        "beats",
    ]
}

fn fight_row(label: String, fights: &[&Fought]) -> Vec<String> {
    let count = |end: fn(FightEnd) -> bool| fights.iter().filter(|one| end(one.end)).count();
    let hull = |won: bool| {
        let cost = fights
            .iter()
            .filter(|one| (one.end == FightEnd::Won) == won)
            .map(|one| one.hull_cost);
        percent(middle(cost.collect()))
    };
    let beats = middle(fights.iter().map(|one| one.beats).collect());
    vec![
        label,
        fights.len().to_string(),
        share(count(|end| end == FightEnd::Won), fights.len()),
        count(|end| end == FightEnd::Left).to_string(),
        count(|end| end == FightEnd::FoeLeft).to_string(),
        count(is_wreck).to_string(),
        hull(true),
        hull(false),
        beats.map_or("-".to_string(), |beats| beats.to_string()),
    ]
}

/// Every event met, with every choice it has: how often it was taken, and
/// what one of those came to on average.
pub(super) fn events(run: &Run) -> String {
    let mut rows = Vec::new();
    let mut never = Vec::new();
    for event in EventId::ALL {
        let spec = event.spec();
        let met: Vec<&Chose> = run
            .told
            .choices
            .iter()
            .filter(|one| one.event == event)
            .collect();
        if met.is_empty() {
            never.push(spec.title);
            continue;
        }
        rows.push(vec![format!("{} (met {})", spec.title, met.len())]);
        let bold = (0..).zip(spec.bold.iter().map(|choice| choice.label));
        let choices = bold
            .map(|(at, label)| (ChoiceId::Bold(at), label))
            .chain([(ChoiceId::Safe, spec.safe.label)]);
        for (choice, label) in choices {
            let took: Vec<&Chose> = met
                .iter()
                .copied()
                .filter(|one| one.choice == choice)
                .collect();
            rows.push(choice_row(label, &took));
        }
    }
    let head = [
        "event and choice",
        "taken",
        "salvage",
        "fuel",
        "hull",
        "crew",
        "items",
        "hurt",
        "scouted",
        "fights won",
    ];
    let mut text = String::from(
        "  what one came to by itself, on average: without what the light of the sector brought\n  \
         whatever was chosen, and without the hull and the loot of the fight it turned into\n\n",
    );
    text += &table(&head, &rows);
    text += &format!("  never met: {}\n", listed(&never));
    text
}

pub(super) fn choice_row(label: &str, took: &[&Chose]) -> Vec<String> {
    let label = format!("  {label}");
    if took.is_empty() {
        return vec![label, "0".to_string()];
    }
    let mean = |of: fn(&Chose) -> i64| -> String {
        match took.iter().map(|one| of(one)).sum::<i64>() {
            0 => ".".to_string(),
            sum => format!("{:+.1}", sum as f64 / took.len() as f64),
        }
    };
    let fights: Vec<FightEnd> = took.iter().filter_map(|one| one.fight).collect();
    vec![
        label,
        took.len().to_string(),
        mean(|one| one.salvage),
        mean(|one| one.fuel),
        mean(|one| one.hull),
        mean(|one| one.crew),
        mean(|one| one.items as i64),
        mean(|one| i64::from(one.hurt)),
        mean(|one| one.scouted as i64),
        match fights.len() {
            0 => ".".to_string(),
            all => {
                let won = fights.iter().filter(|end| **end == FightEnd::Won).count();
                format!("{won}/{all}")
            }
        },
    ]
}

/// The salvage of the whole house, by what it came from and what it went to.
pub(super) fn salvage(run: &Run) -> String {
    let books = &run.told.books;
    let days = run.told.days.len() as u32;
    let sum = |flow: Flow, days: std::ops::RangeInclusive<u32>| -> i64 {
        books
            .iter()
            .filter(|entry| entry.flow == flow && days.contains(&entry.day.0))
            .map(|entry| entry.change)
            .sum()
    };
    let thirds = [
        1..=days / 3,
        days / 3 + 1..=days * 2 / 3,
        days * 2 / 3 + 1..=days,
    ];
    let rows: Vec<Vec<String>> = Flow::ALL
        .into_iter()
        .map(|flow| {
            let count = books.iter().filter(|entry| entry.flow == flow).count();
            [
                flow.label().to_string(),
                count.to_string(),
                format!("{:+}", sum(flow, 1..=days)),
            ]
            .into_iter()
            .chain(
                thirds
                    .clone()
                    .map(|third| format!("{:+}", sum(flow, third))),
            )
            .collect()
        })
        .collect();
    let mut text = table(
        &["salvage", "times", "all", "first third", "second", "last"],
        &rows,
    );
    let into = |sign: i64| -> i64 {
        books
            .iter()
            .map(|entry| entry.change)
            .filter(|change| change.signum() == sign)
            .sum()
    };
    let left: i64 = books.iter().map(|entry| entry.change).sum();
    text += &format!(
        "  in {}, out {}, left in banks and holds {left}\n",
        into(1),
        -into(-1)
    );
    text
}

/// Where each captain's salvage came from and went to, the largest first.
pub(super) fn purses(run: &Run) -> String {
    let of = |by: Place, sign: i64| {
        let mut flows: Vec<(i64, Flow)> = Flow::ALL
            .into_iter()
            .map(|flow| {
                let mine = run
                    .told
                    .books
                    .iter()
                    .filter(|entry| entry.by == by && entry.flow == flow);
                (mine.map(|entry| entry.change).sum::<i64>() * sign, flow)
            })
            .filter(|(sum, _)| *sum > 0)
            .collect();
        flows.sort_by_key(|(sum, _)| std::cmp::Reverse(*sum));
        let flows: Vec<String> = flows
            .into_iter()
            .take(5)
            .map(|(sum, flow)| format!("{} {sum}", flow.label()))
            .collect();
        flows.join(", ")
    };
    (0..run.captains.len())
        .map(|by| {
            format!(
                "  {}\n    from {}\n    to   {}\n",
                name(by),
                of(by, 1),
                of(by, -1)
            )
        })
        .collect()
}

/// What the expeditions came to.
pub(super) fn expeditions(told: &Chronicle) -> String {
    let rows: Vec<Vec<String>> = LANDINGS
        .into_iter()
        .map(|label| {
            let of: Vec<&Flown> = told
                .flights
                .iter()
                .filter(|flown| landing(flown.end) == label)
                .collect();
            vec![
                label.to_string(),
                of.len().to_string(),
                share(of.len(), told.flights.len()),
                middle(of.iter().map(|flown| flown.brought.0).collect())
                    .map_or("-".to_string(), |brought| brought.to_string()),
                percent(middle(of.iter().map(|flown| flown.hull_cost).collect())),
            ]
        })
        .collect();
    table(
        &[
            "expeditions",
            "landed",
            "of all",
            "salvage each",
            "hull each",
        ],
        &rows,
    )
}

const LANDINGS: [&str; 8] = [
    "won a fight",
    "held a dim sector",
    "took a sector back",
    "found nothing there",
    "came on an event",
    "turned back hurt",
    "sector was lit already",
    "heard only static",
];

fn landing(end: ExpeditionEnd) -> &'static str {
    match end {
        ExpeditionEnd::Won { .. } => "won a fight",
        ExpeditionEnd::Held { .. } => "held a dim sector",
        ExpeditionEnd::TookBack { .. } => "took a sector back",
        ExpeditionEnd::Still => "found nothing there",
        ExpeditionEnd::Event { .. } => "came on an event",
        ExpeditionEnd::TurnedBack { .. } => "turned back hurt",
        ExpeditionEnd::AlreadyLit => "sector was lit already",
        ExpeditionEnd::Static => "heard only static",
    }
}

/// The last page of every world that was finished: all of its log, up to the
/// opening of the next. Finds are named and the source is lit after the heart
/// fell.
pub(super) fn last_pages(told: &Chronicle) -> String {
    let mut pages = String::new();
    for (world, page) in told.worlds.iter().zip(told.pages()) {
        let Some(fell) = world.fell else {
            continue;
        };
        let lines: Vec<_> = page.iter().map(|(_, line)| line.clone()).collect();
        pages += &format!("  world {} was finished on day {}\n", world.seed.0, fell.0);
        let rows: Vec<Vec<String>> = ending::tallies(&lines)
            .into_iter()
            .map(|tally| {
                vec![
                    name(place(tally.captain)),
                    tally.lit.to_string(),
                    tally.named.to_string(),
                    tally.given.0.to_string(),
                    tally.defended.to_string(),
                ]
            })
            .collect();
        pages += &table(&["captain", "lit", "named", "given", "waves"], &rows);
    }
    pages
}
