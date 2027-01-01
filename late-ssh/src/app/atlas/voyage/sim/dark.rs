//! What the report says about the dark: what it took and what was won back,
//! and GAMEPLAY.md's targets for it, each measured on this run.

use super::chronicle::{Chronicle, Day, Dusk, Moved, Played};
use super::report;
use super::roster::Seat;
use super::tables::{middle, share, table};
use crate::app::atlas::base::model::OutpostState;

/// The dark in the line of a day: nothing on a day without any.
pub(super) fn of_the_day(dusk: &Dusk) -> String {
    let Moved {
        dimmed,
        lost,
        held,
        taken_back,
    } = dusk.moved;
    let mut line = String::new();
    if dimmed + lost + held + taken_back > 0 {
        line += &format!("  dark: {dimmed} dim, {held} held, {lost} lost, {taken_back} back");
    }
    if !dusk.cut.is_empty() {
        let cut: Vec<String> = dusk.cut.iter().map(|base| report::at(*base)).collect();
        line += &format!("  NO ROAD to {}", cut.join(" and "));
    }
    line
}

pub(super) fn section(told: &Chronicle) -> String {
    let days = &told.days;
    let all = sum(days);
    if all.dimmed == 0 {
        return String::new();
    }
    format!("{}\n{}", targets(told, all), by_week(days))
}

fn sum(days: &[Dusk]) -> Moved {
    days.iter().fold(Moved::default(), |sum, day| Moved {
        dimmed: sum.dimmed + day.moved.dimmed,
        lost: sum.lost + day.moved.lost,
        held: sum.held + day.moved.held,
        taken_back: sum.taken_back + day.moved.taken_back,
    })
}

fn lit(day: &Dusk) -> usize {
    day.near_lit + day.deep_lit
}

/// The days each world was open on, the one its heart fell on the last.
pub(super) fn open_days<'a>(worlds: &[Played], days: &'a [Dusk]) -> Vec<&'a [Dusk]> {
    worlds
        .iter()
        .map(|world| {
            let from = days.partition_point(|dusk| dusk.day < world.opened);
            let to = world.fell.map_or(days.len(), |fell| {
                days.partition_point(|dusk| dusk.day <= fell)
            });
            &days[from..to]
        })
        .collect()
}

/// Whether half of those who have joined by `day`, or more, have a day to play
/// on in the week after it.
fn is_half_there(seats: &[Seat], day: Day) -> bool {
    let joined = (0..).zip(seats).filter(|(_, seat)| seat.joins <= day);
    let stays =
        |place: usize, seat: Seat| (1..=7).any(|ahead| seat.plays_on(place, Day(day.0 + ahead)));
    let stay = joined.clone().filter(|(place, seat)| stays(*place, **seat));
    stay.count() * 2 >= joined.count()
}

/// Of the weeks of a world, counted from its opening, at the end of which half
/// the house still played: how many ended with less light than they began
/// with, and how many there were. The first of a world begins with none.
pub(super) fn smaller_weeks(told: &Chronicle) -> (usize, usize) {
    let weeks: Vec<bool> = open_days(&told.worlds, &told.days)
        .into_iter()
        .flat_map(|days| {
            let ends: Vec<&Dusk> = days.chunks_exact(7).map(|week| &week[6]).collect();
            let began = std::iter::once(0).chain(ends.clone().into_iter().map(lit));
            began.zip(ends).collect::<Vec<_>>()
        })
        .filter(|(_, end)| is_half_there(&told.seats, end.day))
        .map(|(began, end)| lit(end) < began)
        .collect();
    let smaller = weeks.iter().filter(|is_smaller| **is_smaller);
    (smaller.count(), weeks.len())
}

/// Of the weeks of a world in which an outpost stood, so that there was a road
/// to cut: in how many one was, and how many there were.
pub(super) fn cut_weeks(told: &Chronicle) -> (usize, usize) {
    let is_cut = |day: &Dusk| !day.cut.is_empty();
    let has_road = |day: &Dusk| {
        is_cut(day)
            || day.outposts.iter().any(|outpost| match outpost.state {
                OutpostState::Standing { .. } => true,
                OutpostState::Rising { .. } | OutpostState::Fallen { .. } => false,
            })
    };
    let weeks: Vec<&[Dusk]> = open_days(&told.worlds, &told.days)
        .into_iter()
        .flat_map(|days| days.chunks_exact(7))
        .filter(|week| week.iter().any(has_road))
        .collect();
    let cut = weeks.iter().filter(|week| week.iter().any(is_cut));
    (cut.count(), weeks.len())
}

fn targets(told: &Chronicle, all: Moved) -> String {
    let last = told.days.last().expect("a run has a day");
    let worlds = open_days(&told.worlds, &told.days);
    // Days with somebody there to fly by hand, in each world from the first
    // the dark was out on.
    let fronts: Vec<&Dusk> = worlds
        .iter()
        .flat_map(|days| days.iter().skip_while(|day| day.front.dim == 0))
        .filter(|day| day.front.at_helm > 0)
        .collect();
    let dared = fronts.iter().filter(|day| day.front.dared_by > 0).count();
    let reached = fronts.iter().filter(|day| day.front.reached_by > 0).count();
    let kept: Vec<u32> = worlds
        .iter()
        .flat_map(|days| days.chunks_exact(7))
        .map(|week| &week[6])
        .filter(|day| day.ever_open > 0)
        .map(|day| (day.held_open * 100 / day.ever_open) as u32)
        .collect();
    let (smaller, whole) = smaller_weeks(told);
    let (cut, with_road) = cut_weeks(told);
    [
        format!(
            "in all: {} went dim, {} held, {} lost, {} taken back",
            all.dimmed, all.held, all.lost, all.taken_back
        ),
        format!(
            "kept outside every shelter: {} of {} ever lit there on the last day ({}), and in the \
             middle of all the weeks {} at the end of one",
            last.held_open,
            last.ever_open,
            share(last.held_open, last.ever_open),
            middle(kept).map_or("-".to_string(), |kept| format!("{kept}%"))
        ),
        format!(
            "days from the first dim sector of a world on, with somebody at the helm: {}; one \
             could reach a dim sector on {reached}, and dared to hold it on {dared} ({})",
            fronts.len(),
            share(dared, fronts.len())
        ),
        format!(
            "weeks that ended with less light than they began, of those with half the house \
             still playing: {smaller} of {whole}"
        ),
        format!(
            "weeks with a road cut, of those with an outpost standing: {cut} of {with_road} ({}), \
             the longest one cut {} days",
            share(cut, with_road),
            longest_cut(&told.days)
        ),
        format!("lost after the last night: {}", lost_since(&told.days)),
    ]
    .map(|line| format!("  {line}\n"))
    .concat()
}

/// The most mornings in a row one outpost had no road home.
fn longest_cut(days: &[Dusk]) -> usize {
    let mut longest = 0;
    for (from, day) in days.iter().enumerate() {
        for base in &day.cut {
            let mornings = days[from..].iter().take_while(|day| day.cut.contains(base));
            longest = longest.max(mornings.count());
        }
    }
    longest
}

/// What a house that stopped lost. Their last night is the one after the last
/// day anybody was there: what is dim on the morning after it is all that the
/// dark may take from then on.
pub(super) fn lost_since(days: &[Dusk]) -> String {
    let Some(last) = days.iter().rposition(|day| day.there > 0) else {
        return "nobody ever looked in".to_string();
    };
    match &days[last + 1..] {
        [] => "they play still".to_string(),
        [morning, after @ ..] => format!(
            "{} sectors, with {} dim on the morning of day {}",
            sum(after).lost,
            morning.front.dim,
            morning.day.0
        ),
    }
}

/// How much later a house was at the wall and at the source with the dark than
/// without it, held against the quarter GAMEPLAY.md allows. One world is one
/// throw of the dice: the target is for many.
pub(super) fn slowed(with: &[Dusk], without: &[Dusk]) -> String {
    let wall = later(report::wall_on(with), report::wall_on(without));
    let source = later(report::source_on(with), report::source_on(without));
    format!("  the wall: {wall}\n  the source: {source}\n")
}

fn later(with: Option<Day>, without: Option<Day>) -> String {
    match (with, without) {
        (Some(with), Some(without)) => format!(
            "day {} with the dark and day {} without, {}% of it, {} than a quarter later",
            with.0,
            without.0,
            with.0 * 100 / without.0,
            match with.0 * 4 > without.0 * 5 {
                true => "more",
                false => "no more",
            }
        ),
        (Some(with), None) => format!("day {} with the dark and never without", with.0),
        (None, Some(without)) => format!("never with the dark and day {} without", without.0),
        (None, None) => "never, with the dark or without".to_string(),
    }
}

fn by_week(days: &[Dusk]) -> String {
    let rows: Vec<Vec<String>> = days
        .chunks(7)
        .map(|week| {
            let last = &week[week.len() - 1];
            let moved = sum(week);
            vec![
                format!("{} to {}", week[0].day.0, last.day.0),
                last.active.to_string(),
                moved.dimmed.to_string(),
                moved.held.to_string(),
                moved.lost.to_string(),
                moved.taken_back.to_string(),
                lit(last).to_string(),
                format!("{} of {}", last.held_open, last.ever_open),
                week.iter()
                    .filter(|day| !day.cut.is_empty())
                    .count()
                    .to_string(),
            ]
        })
        .collect();
    table(
        &[
            "days",
            "active",
            "dim",
            "held",
            "lost",
            "back",
            "lit",
            "kept in the open",
            "cut",
        ],
        &rows,
    )
}
