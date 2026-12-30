//! What the report says about the stations, the rings and the voices of the
//! Old Signal, and GAMEPLAY.md's targets for them, each measured on this run.
//! A run plays one house: which thing is the best answer to which enemy is
//! measured by `fight/shelf_test.rs`, and it says so.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::chronicle::{
    Chronicle, Day, Fought, Place, Played, RingEnd, Sung, Waits, first_on, place,
};
use super::kit;
use super::report;
use super::roster::{Habit, name};
use super::source::NEXT_TO_NOTHING;
use super::tables::{flies, middle, percent, share, table};
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::model::Deed;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::voyage::model::Stakes;
use crate::app::atlas::world::{Coord, World};

/// A station of one of the run's worlds, and what became of it.
struct Stood {
    /// The place of its world in the run, from 0.
    world: usize,
    station: StationId,
    at: Coord,
    /// The day its sector was first lit, and who did it.
    found: Option<(Day, Option<Place>)>,
}

pub(super) fn section(told: &Chronicle) -> String {
    let stood = stood(told);
    [
        targets(told, &stood),
        counters(told, &stood),
        rings(told),
        voices(told),
        kept(told),
        given_up(told),
        hulls(told),
        hands(told),
        fought_by(told),
        flown(told),
        things(told),
    ]
    .join("\n")
}

/// Whether a day belongs to the world at `at`: a world opens in the night
/// that begins its first day.
fn is_in(worlds: &[Played], at: usize, day: Day) -> bool {
    let next = worlds.get(at + 1);
    day >= worlds[at].opened && next.is_none_or(|next| day < next.opened)
}

fn stood(told: &Chronicle) -> Vec<Stood> {
    let mut all = Vec::new();
    for (world, played) in told.worlds.iter().enumerate() {
        for station in World::new(played.seed).stations() {
            let at = station.at;
            let found = told
                .log
                .iter()
                .find(|(day, line)| {
                    is_in(&told.worlds, world, *day) && line.deed == Deed::Lit { at }
                })
                .map(|(day, line)| (*day, line.captain.map(place)));
            all.push(Stood {
                world,
                station: station.kind,
                at,
                found,
            });
        }
    }
    all
}

fn targets(told: &Chronicle, stood: &[Stood]) -> String {
    let mut lines = vec![
        "target: a house of eight finds its first station in the first week, and most worlds \
         have all seven found before the heart falls"
            .to_string(),
    ];
    for (at, world) in told.worlds.iter().enumerate() {
        let here: Vec<&Stood> = stood.iter().filter(|one| one.world == at).collect();
        let mut days: Vec<Day> = here
            .iter()
            .filter_map(|one| one.found)
            .map(|(day, _)| day)
            .collect();
        days.sort_unstable();
        // Counted from 1, as the days of the run are.
        let of_world = |day: &Day| day.0 - world.opened.0 + 1;
        let first = days.first().map_or("none found".to_string(), |day| {
            format!("the first on its day {}", of_world(day))
        });
        let last = match days.last() {
            Some(day) if days.len() == here.len() => {
                format!(", the last on its day {}", of_world(day))
            }
            Some(_) | None => String::new(),
        };
        let heart = world.fell.map_or("has not fallen".to_string(), |day| {
            format!("fell on its day {}", of_world(&day))
        });
        lines.push(format!(
            "  world {} (a house of {}): {first}{last}, {} of {} found, the heart {heart}",
            at + 1,
            told.seats.len(),
            days.len(),
            here.len()
        ));
    }
    lines.push(
        "target: a voice is won about one time in five by a captain who keeps time and has no \
         answer to it, and about one in two with it"
            .to_string(),
    );
    let timing = |one: &Fought| match told.seats[one.by].habit {
        Habit::Helm { hand, .. } => hand == Hand::Timing,
        Habit::Sends => false,
    };
    lines.push(format!(
        "  without: {}, with: {}",
        won_of(&faced(told, None, Some(false), timing)),
        won_of(&faced(told, None, Some(true), timing))
    ));
    lines.push(
        "target: no signature thing wins more than two fights in three on the autopilot against \
         the enemies of its tier, and each is the best answer to at least one enemy and of no \
         use against another"
            .to_string(),
    );
    lines.push(
        "  not measured here, `shelf_test.rs` does: the last table is what this house won with \
         each aboard, by any hand and against whatever it met"
            .to_string(),
    );
    lines.iter().map(|line| format!("  {line}\n")).collect()
}

fn won(fights: &[&Fought]) -> usize {
    let won = fights.iter().filter(|one| one.end == FightEnd::Won);
    won.count()
}

fn won_of(fights: &[&Fought]) -> String {
    match fights.len() {
        0 => "never fought".to_string(),
        all => format!("{} of {all} won ({})", won(fights), share(won(fights), all)),
    }
}

/// The fights against `voice`, or any of them, with its answer aboard in the
/// fight or without it, or either. One left in the locker is not aboard.
fn faced(
    told: &Chronicle,
    voice: Option<VoiceId>,
    answered: Option<bool>,
    by: impl Fn(&Fought) -> bool,
) -> Vec<&Fought> {
    told.fights
        .iter()
        .enumerate()
        .filter_map(|(at, one)| {
            let Stakes::Voice { voice: against } = one.stakes else {
                return None;
            };
            let has_it = told.carried.contains(&(at, kit::answer(against)));
            let is_asked = voice.is_none_or(|voice| voice == against)
                && answered.is_none_or(|answered| answered == has_it)
                && by(one);
            is_asked.then_some(one)
        })
        .collect()
}

fn item_name(item: Item) -> &'static str {
    match item {
        Item::Gun(gun) => gun.spec().name,
        Item::Part(part) => part.spec().name,
    }
}

/// One row a station: who found it and when, who has been, and what they
/// bought there.
fn counters(told: &Chronicle, stood: &[Stood]) -> String {
    let rows: Vec<Vec<String>> = stood
        .iter()
        .map(|one| {
            let is_here = |day: Day| is_in(&told.worlds, one.world, day);
            let been = told
                .called
                .iter()
                .filter(|call| call.station == one.station && is_here(call.day));
            let bought: Vec<String> = one
                .station
                .spec()
                .keeps
                .iter()
                .map(|kept| {
                    let sold = told
                        .bought
                        .iter()
                        .filter(|bought| bought.item == kept.item && is_here(bought.day));
                    format!("{} {}", sold.count(), item_name(kept.item))
                })
                .collect();
            let (day, by) = match one.found {
                Some((day, by)) => (day.0.to_string(), by.map_or("the house".to_string(), name)),
                None => ("never".to_string(), "-".to_string()),
            };
            vec![
                one.station.spec().kind.to_string(),
                (one.world + 1).to_string(),
                report::at(one.at),
                day,
                by,
                been.count().to_string(),
                bought.join(", "),
            ]
        })
        .collect();
    table(
        &["station", "world", "at", "found", "by", "been", "bought"],
        &rows,
    )
}

fn rings(told: &Chronicle) -> String {
    let count = |is: fn(&RingEnd) -> bool| {
        let ended = told.heard.iter().filter_map(|one| one.end);
        ended.filter(is).count()
    };
    let mut days: Vec<u32> = told
        .heard
        .iter()
        .filter_map(|one| match one.end? {
            RingEnd::Found(day) => Some(day.0 - one.day.0),
            RingEnd::Narrowed | RingEnd::WorldOver => None,
        })
        .collect();
    days.sort_unstable();
    let took = match (days.get(days.len() / 2), days.last()) {
        (Some(middle), Some(most)) => {
            format!(", {middle} days after they were heard in the middle and {most} at most")
        }
        (None, _) | (_, None) => String::new(),
    };
    let open = told.heard.iter().filter(|one| one.end.is_none()).count();
    format!(
        "  rings heard: {}\n  made smaller by another: {}\n  the station found: {}{took}\n  \
         left over from a finished world: {}\n  still on a chart: {open}\n",
        told.heard.len(),
        count(|end| matches!(end, RingEnd::Narrowed)),
        days.len(),
        count(|end| matches!(end, RingEnd::WorldOver)),
    )
}

/// How many days of the calendar each world took from its fix to the first time
/// `voice` was silent.
fn silenced(told: &Chronicle, voice: VoiceId) -> String {
    told.pages()
        .map(|page| {
            let fix = first_on(page, |deed| *deed == Deed::FixMade);
            let silent = first_on(page, |deed| *deed == Deed::VoiceSilenced { voice });
            match (fix, silent) {
                (None, _) => "no fix".to_string(),
                (Some(_), None) => "never".to_string(),
                (Some(fix), Some(silent)) => (silent.0 - fix.0).to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn voices(told: &Chronicle) -> String {
    let rows: Vec<Vec<String>> = VoiceId::ALL
        .into_iter()
        .map(|voice| {
            let cells = [None, Some(false), Some(true)].map(|answered| {
                let fights = faced(told, Some(voice), answered, |_| true);
                [
                    fights.len().to_string(),
                    won(&fights).to_string(),
                    share(won(&fights), fights.len()),
                ]
            });
            let answer = item_name(kit::answer(voice)).to_string();
            [voice.name().to_string(), answer]
                .into_iter()
                .chain(cells.into_iter().flatten())
                .chain([silenced(told, voice)])
                .collect()
        })
        .collect();
    let head = [
        "voice",
        "answer",
        "fights",
        "won",
        "",
        "not aboard",
        "won",
        "",
        "aboard",
        "won",
        "",
        "days from the fix to its first silence",
    ];
    table(&head, &rows)
}

/// What became of the wins against each voice, in every world: whether the days
/// it keeps them for, or stays silent for, are what a house runs out of.
fn kept(told: &Chronicle) -> String {
    let rows: Vec<Vec<String>> = VoiceId::ALL
        .into_iter()
        .map(|voice| {
            let of = |count: fn(&Sung) -> usize| {
                let sung = told.worlds.iter().map(|world| &world.sung[voice as usize]);
                let counts: Vec<String> = sung.map(|sung| count(sung).to_string()).collect();
                counts.join(", ")
            };
            vec![
                voice.name().to_string(),
                of(|sung| sung.most),
                of(|sung| sung.forgotten),
                of(|sung| sung.hurried),
                of(|sung| sung.returned),
            ]
        })
        .collect();
    let head = [
        "wins against it",
        "most held while it sang",
        "times forgotten",
        "finished early, so as not to be",
        "times back whole after a silence",
    ];
    let Waits {
        begun,
        days,
        in_vain,
    } = told.waits;
    format!(
        "  the plan: no voice is given its last win before all are one short or silent, or its \
         wins are\n  about to go, so the most held leaves out the win that silenced it, and a heart \
         that shut brings\n  all four back\n{}  waits for the answer to a voice, while it was for \
         sale: {begun}, {days} days in all, and {in_vain} for nothing\n",
        table(&head, &rows)
    )
}

/// What each hull won against the voices, with the answer aboard and without:
/// whether the house brings its best ship. A hull nobody flew there has no row.
fn hulls(told: &Chronicle) -> String {
    let rows: Vec<Vec<String>> = HullId::ALL
        .into_iter()
        .filter_map(|design| {
            let tries = [None, Some(false), Some(true)]
                .map(|answered| faced(told, None, answered, |one| one.design == design));
            let is_flown = !tries[0].is_empty();
            let cells = tries.iter().flat_map(|fights| {
                [
                    fights.len().to_string(),
                    won(fights).to_string(),
                    share(won(fights), fights.len()),
                ]
            });
            let row = [design.spec().name.to_string()].into_iter().chain(cells);
            is_flown.then(|| row.collect())
        })
        .collect();
    let head = [
        "hull at a voice",
        "tries",
        "won",
        "",
        "answer not aboard",
        "won",
        "",
        "aboard",
        "won",
        "",
    ];
    table(&head, &rows)
}

/// How often somebody left a voice alone because they win next to nothing
/// against it. Nobody is lost to it: they were out in the dark instead. And how
/// often the house stopped waiting for a voice before it began on the easiest.
fn given_up(told: &Chronicle) -> String {
    let each: Vec<String> = VoiceId::ALL
        .into_iter()
        .map(|voice| {
            let days = told.given_up.iter().filter(|(_, _, left)| *left == voice);
            let captains: BTreeSet<Place> = days.clone().map(|(_, by, _)| *by).collect();
            let (days, captains) = (days.count(), captains.len());
            format!("{} {days} days by {captains} captains", voice.name())
        })
        .collect();
    let moved_on = VoiceId::ALL.map(|voice| {
        let times = told.moved_on.iter().filter(|(_, of)| *of == voice).count();
        format!("{} {times} times", voice.name())
    });
    format!(
        "  left alone by whoever wins under {NEXT_TO_NOTHING} in a hundred there by the \
         trials:\n  {}\n  the plan stopped waiting for a voice that nobody fought or won \
         against for days:\n  {}\n",
        each.join(", "),
        moved_on.join(", ")
    )
}

/// What each hand won against the voices, in a finished ship and in one that is
/// still being built, and of the fights in a ship that was proven before how many
/// the proof said would be won, and the same for one that was only looked at.
fn hands(told: &Chronicle) -> String {
    let mut kinds: Vec<(Hand, bool, Vec<&Fought>)> = Vec::new();
    for one in faced(told, None, None, |_| true) {
        let kind = kinds
            .iter_mut()
            .find(|(hand, is_built_up, _)| *hand == one.hand && *is_built_up == one.is_built_up);
        match kind {
            Some((_, _, fights)) => fights.push(one),
            None => kinds.push((one.hand, one.is_built_up, vec![one])),
        }
    }
    kinds.sort_by_key(|(hand, is_built_up, _)| (*hand as usize, !is_built_up));
    let rows: Vec<Vec<String>> = kinds
        .iter()
        .map(|(hand, is_built_up, fights)| {
            let said = |by: fn(&Fought) -> Option<u32>| {
                let known: Vec<&Fought> = fights
                    .iter()
                    .copied()
                    .filter(|one| by(one).is_some())
                    .collect();
                let said: u32 = known.iter().filter_map(|one| by(one)).sum();
                [
                    known.len().to_string(),
                    won(&known).to_string(),
                    ((said + 50) / 100).to_string(),
                ]
            };
            let ship = match is_built_up {
                true => "finished",
                false => "still building",
            };
            vec![
                flies(*hand).to_string(),
                ship.to_string(),
                fights.len().to_string(),
                won(fights).to_string(),
                share(won(fights), fights.len()),
            ]
            .into_iter()
            .chain(said(|one| one.expected))
            .chain(said(|one| one.looked))
            .collect()
        })
        .collect();
    let head = [
        "hand at a voice",
        "ship",
        "fights",
        "won",
        "",
        "proven before",
        "won",
        "expected",
        "looked at before",
        "won",
        "expected",
    ];
    table(&head, &rows)
}

/// Who went at the voices, whoever won the most first: whether a few carry the
/// house.
fn fought_by(told: &Chronicle) -> String {
    let mut captains: Vec<(Place, Vec<&Fought>)> = Vec::new();
    for one in faced(told, None, None, |_| true) {
        match captains.iter_mut().find(|(by, _)| *by == one.by) {
            Some((_, fights)) => fights.push(one),
            None => captains.push((one.by, vec![one])),
        }
    }
    captains.sort_by_key(|(by, fights)| (Reverse((won(fights), fights.len())), *by));
    let rows: Vec<Vec<String>> = captains
        .iter()
        .map(|(by, fights)| {
            vec![
                name(*by),
                fights.len().to_string(),
                won(fights).to_string(),
                share(won(fights), fights.len()),
            ]
        })
        .collect();
    table(&["captain at a voice", "fights", "won", ""], &rows)
}

/// The hull and the guns that went at each voice, what the trials had said they
/// would win, how whole the ship was and how full its rack when it began, and how
/// whole the voice when it was not beaten.
fn flown(told: &Chronicle) -> String {
    let mut sets: Vec<(VoiceId, HullId, String, Vec<&Fought>)> = Vec::new();
    for (at, one) in told.fights.iter().enumerate() {
        let Stakes::Voice { voice } = one.stakes else {
            continue;
        };
        let guns = guns_aboard(told, at);
        let set = sets.iter_mut().find(|(against, hull, set, _)| {
            *against == voice && *hull == one.design && *set == guns
        });
        match set {
            Some((_, _, _, fights)) => fights.push(one),
            None => sets.push((voice, one.design, guns, vec![one])),
        }
    }
    sets.sort_by_key(|(voice, _, _, fights)| (*voice as usize, Reverse(fights.len())));
    let rows: Vec<Vec<String>> = sets
        .iter()
        .map(|(voice, hull, guns, fights)| {
            let left = fights.iter().filter(|one| one.end == FightEnd::Left);
            let unbeaten = fights.iter().filter(|one| one.end != FightEnd::Won);
            vec![
                voice.name().to_string(),
                hull.spec().name.to_string(),
                guns.clone(),
                fights.len().to_string(),
                won(fights).to_string(),
                share(won(fights), fights.len()),
                said(fights, |one| one.expected),
                said(fights, |one| one.looked),
                left.count().to_string(),
                percent(middle(fights.iter().map(|one| one.hull).collect())),
                racks(fights),
                percent(middle(unbeaten.map(|one| one.foe_hull).collect())),
            ]
        })
        .collect();
    table(
        &[
            "voice",
            "hull",
            "guns aboard",
            "fights",
            "won",
            "",
            "proven to win",
            "looked to win",
            "left",
            "hull at the start",
            "rack at the start",
            "its hull unbeaten",
        ],
        &rows,
    )
}

/// What the trials had said, in the middle, and of how many of these fights if
/// not of all: the parts may differ from one to the next, and so may what was
/// known.
fn said(fights: &[&Fought], by: fn(&Fought) -> Option<u32>) -> String {
    let said: Vec<u32> = fights.iter().filter_map(|one| by(one)).collect();
    let known = said.len();
    match known == fights.len() || known == 0 {
        true => percent(middle(said)),
        false => format!("{} of {known}", percent(middle(said))),
    }
}

/// How full their racks were, in the middle, and the emptiest if it was emptier:
/// a dry one shows however seldom it is.
fn racks(fights: &[&Fought]) -> String {
    let racks: Vec<u32> = fights.iter().filter_map(|one| one.rack).collect();
    let least = racks.iter().min().copied();
    let middle = middle(racks);
    match least == middle {
        true => percent(middle),
        false => format!("{}, least {}", percent(middle), percent(least)),
    }
}

/// By name, so that the same guns in other slots are the same set.
fn guns_aboard(told: &Chronicle, fight: usize) -> String {
    let mut guns: Vec<&str> = told
        .carried
        .iter()
        .filter(|(at, item)| *at == fight && matches!(item, Item::Gun(_)))
        .map(|(_, item)| item_name(*item))
        .collect();
    guns.sort_unstable();
    guns.join(", ")
}

/// Whether more than two fights in three were won.
pub(super) fn is_over(won: usize, fights: usize) -> bool {
    won * 3 > fights * 2
}

/// What the house won with each signature thing aboard, by any hand and
/// against whatever it met. It is not the target, which `shelf_test.rs` holds.
fn things(told: &Chronicle) -> String {
    let rows: Vec<Vec<String>> = StationId::ALL
        .into_iter()
        .flat_map(|station| station.spec().keeps)
        .map(|kept| {
            let fights: Vec<&Fought> = told
                .carried
                .iter()
                .filter(|(_, item)| *item == kept.item)
                .map(|(at, _)| &told.fights[*at])
                .collect();
            let share_won = share(won(&fights), fights.len());
            vec![
                item_name(kept.item).to_string(),
                fights.len().to_string(),
                won(&fights).to_string(),
                share_won,
                match is_over(won(&fights), fights.len()) {
                    true => "over".to_string(),
                    false => String::new(),
                },
            ]
        })
        .collect();
    table(
        &["aboard in a fight", "fights", "won", "", "of two in three"],
        &rows,
    )
}
