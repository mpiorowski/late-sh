//! A run as plain text, to be read from the top by somebody who was not
//! there: what came of it, what went wrong, then every number behind it.

use std::time::Duration;

use super::chronicle::{
    Chronicle, Crossing, Dark, Day, Dusk, Front, Idle, NoBearing, Offer, Place, Trouble, Wrong,
    first_on, place,
};
use super::house::Run;
use super::roster::name;
use super::trials::Tally;
use super::{dark, stations, tables};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::expedition::Survey;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::bearing::Bearing;
use crate::app::atlas::house::model::{Deed, OldSignal, OutpostOnMap, Siege, Voice};
use crate::app::atlas::voyage::model::Stakes;
use crate::app::atlas::world::{Coord, HOME, WorldSeed};

/// What the run was asked for, and how long it took.
pub(super) struct Title<'a> {
    pub house: &'a str,
    pub seed: WorldSeed,
    pub dark: Dark,
    pub took: Duration,
}

/// Sectors lit at the wall that mean the house is there, and not one ship that
/// got through.
const AT_THE_WALL: usize = 10;

/// The day the house of these days comes to the wall.
pub(super) fn wall_on(days: &[Dusk]) -> Option<Day> {
    let day = days.iter().find(|dusk| dusk.at_wall >= AT_THE_WALL)?;
    Some(day.day)
}

/// The day the house first has ground lit past the wall.
fn past_wall_on(days: &[Dusk]) -> Option<Day> {
    let day = days.iter().find(|dusk| dusk.deep_lit > 0)?;
    Some(day.day)
}

/// The day the house first has its fix on the source.
fn fix_on(days: &[Dusk]) -> Option<Day> {
    let day = days.iter().find(|dusk| dusk.bearings.is_fix())?;
    Some(day.day)
}

/// The day a captain first wins against a voice.
fn voice_on(told: &Chronicle) -> Option<Day> {
    told.log
        .iter()
        .find(|(_, line)| matches!(line.deed, Deed::VoiceBeaten { .. }))
        .map(|(day, _)| *day)
}

/// The day a ship first comes to the source.
pub(super) fn source_on(days: &[Dusk]) -> Option<Day> {
    let day = days.iter().find(|dusk| dusk.source_reached)?;
    Some(day.day)
}

pub(super) fn write(run: &Run, title: &Title) -> String {
    let told = &run.told;
    let sections = [
        ("In short", in_short(run)),
        ("What went wrong, by kind", wrong_by_kind(&told.wrongs)),
        ("What went wrong, line by line", wrong_by_line(&told.wrongs)),
        ("The dark", dark::section(told)),
        ("Stations and rumours", stations::section(told)),
        ("The house", house(told)),
        ("Captains", tables::captains(run)),
        ("Ships on the last day", tables::ships(run)),
        ("Fights by how far out", tables::fights(run)),
        ("Fights by what for", tables::stakes(run)),
        ("Expeditions", tables::expeditions(told)),
        ("Salvage of the whole house", tables::salvage(run)),
        ("Salvage by captain, the five largest", tables::purses(run)),
        ("First of everything", firsts(told)),
        ("The map, day by day", days(told)),
        ("The map on the last day", map(run)),
        ("Foes", tables::foes(run)),
        ("Events", tables::events(run)),
        ("Last pages", tables::last_pages(told)),
    ];
    let mut text = format!(
        "A house of {} on world {}, {} days{}, played in {:.1} s\nhouse: {}\n",
        told.seats.len(),
        title.seed.0,
        told.days.len(),
        match title.dark {
            Dark::Falls => "",
            Dark::Sleeps => " WITH NO DARK (nights are switched off)",
        },
        title.took.as_secs_f64(),
        title.house,
    );
    for (head, section) in sections {
        if !section.is_empty() {
            text += &format!("\n{}\n\n{section}", head.to_uppercase());
        }
    }
    text
}

fn on(day: Option<Day>) -> String {
    day.map_or("never".to_string(), |day| format!("on day {}", day.0))
}

fn in_short(run: &Run) -> String {
    let told = &run.told;
    let last = told.days.last().expect("a run has a day");
    let won = told.fights.iter().filter(|one| one.end == FightEnd::Won);
    let lost: usize = told.fights.iter().map(|one| one.crew_lost).sum();
    let offers = || told.days.iter().flat_map(|dusk| &dusk.offers);
    let least = offers().map(Offer::fights).min();
    let count = |what: &str| {
        let lines = told.log.iter().filter(|(_, line)| deed(&line.deed) == what);
        lines.count()
    };
    let worlds: Vec<String> = told
        .worlds
        .iter()
        .map(|world| match world.fell {
            Some(fell) => format!("opened day {}, finished day {}", world.opened.0, fell.0),
            None => format!("opened day {}, not finished", world.opened.0),
        })
        .collect();
    [
        format!("last day: {}", day_line(last, None)),
        format!("worlds: {}", worlds.join("; ")),
        format!(
            "the house at the wall ({AT_THE_WALL} lit there): {}",
            on(wall_on(&told.days))
        ),
        format!(
            "the way to the source: the first light past the wall {}, the fix {}, the first \
             ship on the source's sector {}, the first voice won {}",
            on(past_wall_on(&told.days)),
            on(fix_on(&told.days)),
            on(source_on(&told.days)),
            on(voice_on(told))
        ),
        format!("bearings by the calendar: {}", bearings(told)),
        format!("from the fix to the fall of the heart: {}", the_end(told)),
        finished(told, last.records.len()),
        format!(
            "fights at the helm: {}, won {}, crew lost {lost}",
            told.fights.len(),
            won.count()
        ),
        format!(
            "sieges: {}, held {}",
            count("a siege opened"),
            count("a siege was held")
        ),
        match least {
            Some(least) => {
                format!(
                    "the fewest fights a captain with the ship at a base had to choose from on \
                     any day: {least}"
                )
            }
            None => "nobody was ever at the helm".to_string(),
        },
        trials(told),
        format!("things that went wrong: {}", told.wrongs.len()),
    ]
    .map(|line| format!("  {line}\n"))
    .concat()
}

/// What it took to find out which ship does best at the source, what one proof for
/// all who fly the same ship has saved, and what the cap has left to something less
/// than a proof or a look.
fn trials(told: &Chronicle) -> String {
    let Tally {
        entries,
        fights,
        proven,
        proofs,
        took,
        known,
        unflown,
        unsure,
        unproven,
        by_looks,
        by_estimate,
    } = told.trials;
    format!(
        "ships tried for the source, outside the world: {entries} looked at in {fights} fights \
         and {proven} proven in {proofs}, {:.1} s; {known} times the same ship was proven before, \
         and {unproven} times there was no proof to be had; {unflown} more were asked about and \
         never flown, and {unsure} of the best of a list had no whole look; {by_looks} choices of a \
         hull were left to the looks, and {by_estimate} choices of any kind to the estimate",
        took.as_secs_f64()
    )
}

/// The first bearing, the fix, and the days that gave none after the first one,
/// in every world, all by the calendar: a bearing is of a day from midnight to
/// midnight, and the last day of the run is not over.
fn bearings(told: &Chronicle) -> String {
    let today = told.days.last().expect("a run has a day").day;
    told.pages()
        .map(|page| {
            let taken: Vec<Day> = page
                .iter()
                .filter(|(_, line)| matches!(line.deed, Deed::BearingTaken { .. }))
                .map(|(_, line)| Day::of(line.at))
                .collect();
            let Some(first) = taken.first() else {
                return "none taken".to_string();
            };
            let fix = first_on(page, |deed| *deed == Deed::FixMade);
            let fell = first_on(page, |deed| *deed == Deed::HeartFell);
            let until = fix.or(fell).unwrap_or(today);
            let before = taken.iter().filter(|day| **day < until).count();
            let lost = (until.0 - first.0) as usize - before;
            let count = taken.len();
            match fix {
                Some(fix) => format!(
                    "the first on day {}, the fix on day {} after {count} of them, {lost} days \
                     without one in between",
                    first.0, fix.0
                ),
                None => format!(
                    "the first on day {}, {count} of {} taken and no fix, {lost} days without one \
                     since",
                    first.0,
                    Bearing::FIX.get()
                ),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// How long the end of every world took.
fn the_end(told: &Chronicle) -> String {
    let today = told.days.last().expect("a run has a day").day;
    told.pages()
        .map(|page| {
            let fix = first_on(page, |deed| *deed == Deed::FixMade);
            let fell = first_on(page, |deed| *deed == Deed::HeartFell);
            match (fix, fell) {
                (None, _) => "no fix".to_string(),
                (Some(fix), Some(fell)) => format!("{} days", fell.0 - fix.0),
                (Some(fix), None) => format!("not fallen after {} days", today.0 - fix.0),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// When the ships of the house had all the power and every level there is: each
/// captain's first, whichever world it was in.
fn finished(told: &Chronicle, captains: usize) -> String {
    let mut days: Vec<Option<Day>> = (0..captains)
        .map(|by| tables::finished_on(told, by).first().copied())
        .collect();
    days.sort_by_key(|day| (day.is_none(), *day));
    let done = days.iter().flatten().count();
    let nth = |place: usize| on(days.get(place).copied().flatten());
    format!(
        "ships finished, all power and every system at the top: {done} of {captains}, the first \
         {}, the middle one {}",
        nth(0),
        nth(captains / 2)
    )
}

fn house(told: &Chronicle) -> String {
    (0..)
        .zip(&told.seats)
        .map(|(by, seat)| format!("  {:<8} {}\n", name(by), tables::habit(*seat)))
        .collect()
}

// The map.

fn days(told: &Chronicle) -> String {
    let mut before = None;
    let mut text = String::new();
    for dusk in &told.days {
        text += &format!("  {}", day_line(dusk, before));
        for (_, line) in told.log.iter().filter(|(day, _)| *day == dusk.day) {
            if let Some(news) = news(&line.deed) {
                text += &format!("  {news}");
            }
        }
        text.push('\n');
        before = Some(dusk);
    }
    text
}

/// One day of the house in one line.
fn day_line(dusk: &Dusk, before: Option<&Dusk>) -> String {
    let lit = dusk.near_lit + dusk.deep_lit;
    let new = match before {
        Some(before) => format!(
            " ({:+})",
            lit as i64 - (before.near_lit + before.deep_lit) as i64
        ),
        None => String::new(),
    };
    let mut line = format!(
        "{:>3} {}  there {}, active {}  lit {} near, {} deep{new}, {} at the wall",
        dusk.day.0,
        dusk.day.weekday(),
        dusk.there,
        dusk.active,
        dusk.near_lit,
        dusk.deep_lit,
        dusk.at_wall,
    );
    line += &dark::of_the_day(dusk);
    if !dusk.outposts.is_empty() {
        line += &format!("  bases: {}", bases(&dusk.outposts));
    }
    for siege in &dusk.sieges {
        line += &format!("  {}", siege_line(siege));
    }
    line += &match dusk.bearings.is_fix() {
        true => format!("  {}", signal(&dusk.signal)),
        false => format!(
            "  bearings {} of {}",
            dusk.bearings.taken(),
            Bearing::FIX.get()
        ),
    };
    line
}

pub(super) fn at(at: Coord) -> String {
    format!("{},{}", at.x(), at.y())
}

/// How many there are of each level, and what is being built.
fn bases(outposts: &[OutpostOnMap]) -> String {
    let mut counts = [
        (OutpostLevel::Post, "post", 0),
        (OutpostLevel::Yard, "yard", 0),
        (OutpostLevel::Beacon, "beacon", 0),
    ];
    let mut building = Vec::new();
    for outpost in outposts {
        match outpost.state {
            OutpostState::Standing { level, .. } => {
                for (_, _, count) in counts.iter_mut().filter(|(of, _, _)| *of == level) {
                    *count += 1;
                }
            }
            OutpostState::Rising { paid } => {
                building.push(format!("{} rising, {} paid", at(outpost.at), paid.0));
            }
            OutpostState::Fallen { paid } => {
                building.push(format!("{} fallen, {} paid", at(outpost.at), paid.0));
            }
        }
    }
    counts
        .into_iter()
        .filter(|(_, _, count)| *count > 0)
        .map(|(_, label, count)| format!("{count} {label}"))
        .chain(building)
        .collect::<Vec<_>>()
        .join(", ")
}

/// What belongs into the line of its day.
fn news(deed: &Deed) -> Option<String> {
    match deed {
        Deed::SiegeHeld { at: base, .. } => Some(format!("siege of {} held", at(*base))),
        Deed::SiegeLost { at: base, .. } => Some(format!("{} LOST to a siege", at(*base))),
        Deed::FixMade
        | Deed::VoiceSilenced { .. }
        | Deed::VoiceReturned { .. }
        | Deed::HeartOpened { .. }
        | Deed::HeartShut
        | Deed::HeartFell
        | Deed::WorldOpened => Some(self::deed(deed).to_string()),
        Deed::Scouted { .. }
        | Deed::Lit { .. }
        | Deed::Found { .. }
        | Deed::Named { .. }
        | Deed::LockOpened { .. }
        | Deed::CrewLost { .. }
        | Deed::Wrecked { .. }
        | Deed::WreckRecovered { .. }
        | Deed::WentAdrift { .. }
        | Deed::FuelPassed { .. }
        | Deed::OutpostStarted { .. }
        | Deed::OutpostGiven { .. }
        | Deed::OutpostStood { .. }
        | Deed::OutpostRaised { .. }
        | Deed::WaveBeaten { .. }
        | Deed::Held { .. }
        | Deed::TakenBack { .. }
        | Deed::WentDim { .. }
        | Deed::Lost { .. }
        | Deed::BearingTaken { .. }
        | Deed::VoiceBeaten { .. }
        | Deed::HeartBeaten
        | Deed::SiegeOpened { .. } => None,
    }
}

fn siege_line(siege: &Siege) -> String {
    format!(
        "siege of {} by {}, {} of {} wins",
        at(siege.at),
        siege.foe.spec().name,
        siege.won_by.len(),
        siege.needs.0
    )
}

fn signal(signal: &OldSignal) -> String {
    match signal {
        OldSignal::Singing { voices } => {
            let voices: Vec<String> = voices
                .iter()
                .map(|voice| match voice {
                    Voice::Sings { needs, won_by, .. } => format!("{}/{}", won_by.len(), needs.0),
                    Voice::Silent { .. } => "silent".to_string(),
                })
                .collect();
            format!("voices {}", voices.join(" "))
        }
        OldSignal::Open { needs, won_by, .. } => {
            format!("the heart is open, {}/{}", won_by.len(), needs.0)
        }
        OldSignal::Fallen { .. } => "finished".to_string(),
    }
}

/// A character a sector, as the map stands at the end.
fn map(run: &Run) -> String {
    let map = &run.map;
    let mut text = String::from(
        "  H home, B base, b not a base yet, S the source, x a wreck, + lit, - taken back, ? seen, . dark\n\n",
    );
    let mut row = None;
    for at in Coord::all() {
        if row != Some(at.y()) {
            text += if row.is_some() { "\n  " } else { "  " };
            row = Some(at.y());
        }
        let outpost = map.outposts.iter().find(|outpost| outpost.at == at);
        text.push(match outpost.map(|outpost| outpost.state) {
            _ if at == HOME => 'H',
            Some(OutpostState::Standing { .. }) => 'B',
            Some(OutpostState::Rising { .. } | OutpostState::Fallen { .. }) => 'b',
            None if map.world.is_source(at) => 'S',
            None if map.wrecks.iter().any(|lost| lost.wreck.at == at) => 'x',
            None => match map.chart.survey(at) {
                Survey::Lit { .. } => '+',
                Survey::Taken { .. } => '-',
                Survey::Scouted => '?',
                Survey::Dark => '.',
            },
        });
    }
    text.push('\n');
    text
}

// Firsts.

/// The first time each kind of thing happened, by day.
fn firsts(told: &Chronicle) -> String {
    let deeds = told
        .log
        .iter()
        .map(|(day, line)| (*day, line.captain.map(place), deed(&line.deed).to_string()));
    let fights = told.fights.iter().map(|one| {
        let what = match one.end {
            FightEnd::Won => format!("won a fight, {}", one.out.label()),
            FightEnd::Left => "jumped away from a fight".to_string(),
            FightEnd::FoeLeft => "let a foe get away".to_string(),
            FightEnd::HullLost => "lost the hull in a fight".to_string(),
            FightEnd::CrewLost => "lost the whole crew in a fight".to_string(),
        };
        (one.day, Some(one.by), what)
    });
    let hunts = told
        .fights
        .iter()
        .filter(|one| one.end == FightEnd::Won && one.stakes == Stakes::Hunt)
        .map(|one| (one.day, Some(one.by), "won a hunt".to_string()));
    let books = told.books.iter().map(|entry| {
        let what = format!("salvage: {}", entry.flow.label());
        (entry.day, Some(entry.by), what)
    });
    let mut firsts: Vec<(Day, Option<Place>, String)> = Vec::new();
    for (day, by, what) in deeds.chain(fights).chain(hunts).chain(books) {
        if !firsts.iter().any(|(_, _, known)| *known == what) {
            firsts.push((day, by, what));
        }
    }
    firsts.sort_by_key(|(day, _, _)| *day);
    let never: Vec<&str> = WORTH_SEEING
        .into_iter()
        .filter(|what| !firsts.iter().any(|(_, _, known)| known == what))
        .collect();
    let mut text: String = firsts
        .iter()
        .map(|(day, by, what)| format!("  day {:>3}  {:<9} {what}\n", day.0, who(*by)))
        .collect();
    text += &format!("  never happened: {}\n", never.join(", "));
    text
}

/// Deeds a run is not whole without, as [`deed`] calls them.
const WORTH_SEEING: [&str; 27] = [
    "found a hidden site",
    "named a site",
    "opened a lock",
    "was wrecked",
    "recovered a wreck",
    "went adrift",
    "passed fuel to a ship adrift",
    "an outpost stood",
    "raised an outpost to a yard",
    "raised an outpost to a beacon",
    "a siege opened",
    "a siege was held",
    "a siege was lost",
    "sectors went dim",
    "held a dim sector",
    "sectors were lost",
    "took a sector back",
    "took a bearing",
    "made the fix on the source",
    "beat a voice",
    "a voice was silenced",
    "a voice came back",
    "the heart opened",
    "the heart shut",
    "beat the heart",
    "the heart fell",
    "a new world opened",
];

fn who(by: Option<Place>) -> String {
    by.map_or("the house".to_string(), name)
}

fn deed(deed: &Deed) -> &'static str {
    match deed {
        Deed::Scouted { .. } => "scouted a sector",
        Deed::Lit { .. } => "lit a sector",
        Deed::Found { .. } => "found a hidden site",
        Deed::Named { .. } => "named a site",
        Deed::LockOpened { .. } => "opened a lock",
        Deed::CrewLost { .. } => "lost a crew member",
        Deed::Wrecked { .. } => "was wrecked",
        Deed::WreckRecovered { .. } => "recovered a wreck",
        Deed::WentAdrift { .. } => "went adrift",
        Deed::FuelPassed { .. } => "passed fuel to a ship adrift",
        Deed::OutpostStarted { .. } => "started an outpost",
        Deed::OutpostGiven { .. } => "gave to an outpost",
        Deed::OutpostStood { .. } => "an outpost stood",
        Deed::OutpostRaised { to, .. } => match to {
            OutpostLevel::Post => "raised an outpost to a post",
            OutpostLevel::Yard => "raised an outpost to a yard",
            OutpostLevel::Beacon => "raised an outpost to a beacon",
        },
        Deed::WaveBeaten { .. } => "beat a wave of a siege",
        Deed::Held { .. } => "held a dim sector",
        Deed::TakenBack { .. } => "took a sector back",
        Deed::WentDim { .. } => "sectors went dim",
        Deed::Lost { .. } => "sectors were lost",
        Deed::BearingTaken { .. } => "took a bearing",
        Deed::FixMade => "made the fix on the source",
        Deed::VoiceBeaten { .. } => "beat a voice",
        Deed::HeartBeaten => "beat the heart",
        Deed::WorldOpened => "a new world opened",
        Deed::SiegeOpened { .. } => "a siege opened",
        Deed::SiegeHeld { .. } => "a siege was held",
        Deed::SiegeLost { .. } => "a siege was lost",
        Deed::VoiceSilenced { .. } => "a voice was silenced",
        Deed::VoiceReturned { .. } => "a voice came back",
        Deed::HeartOpened { .. } => "the heart opened",
        Deed::HeartShut => "the heart shut",
        Deed::HeartFell => "the heart fell",
    }
}

// What went wrong.

/// The kinds of trouble, the most frequent first.
fn wrong_by_kind(wrongs: &[Trouble]) -> String {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for trouble in wrongs {
        let kind = kind(trouble.what);
        match kinds.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, count)) => *count += 1,
            None => kinds.push((kind, 1)),
        }
    }
    kinds.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    kinds
        .into_iter()
        .map(|(kind, count)| format!("  {count:>4}  {kind}\n"))
        .collect()
}

/// Days between two of a kind that still are one run of them: a captain is not
/// there every day.
const ONE_RUN: u32 = 3;

/// Every trouble by day, the house's first and then each captain's. One that
/// comes back day after day is one line, with what it was on the first of them.
fn wrong_by_line(wrongs: &[Trouble]) -> String {
    let mut runs: Vec<(Trouble, Day, usize)> = Vec::new();
    for trouble in wrongs {
        let same = runs.iter_mut().rev().find(|(first, last, _)| {
            first.by == trouble.by
                && kind(first.what) == kind(trouble.what)
                && trouble.day.0 <= last.0 + ONE_RUN
        });
        match same {
            Some((_, last, count)) => {
                *last = trouble.day;
                *count += 1;
            }
            None => runs.push((*trouble, trouble.day, 1)),
        }
    }
    runs.sort_by_key(|(first, _, _)| first.by);
    runs.into_iter()
        .map(|(first, last, count)| {
            let days = match count {
                1 => format!("day {}", first.day.0),
                _ => format!("days {} to {}, {count} times", first.day.0, last.0),
            };
            format!("  {}, {days}: {}\n", who(first.by), sentence(first.what))
        })
        .collect()
}

fn kind(what: Wrong) -> &'static str {
    match what {
        Wrong::NothingToDo(why) => match why {
            Idle::ShipIsOut => "a captain could do nothing: the ship was not at a base",
            Idle::NotFit => "a captain could do nothing: the ship was not fit to fly",
            Idle::NothingDared => "a captain flew nothing: all in reach had beaten a ship like it",
            Idle::NothingInReach => "a captain could do nothing: nothing dark or hunted in reach",
        },
        Wrong::CannotGetGoing { .. } => "a ship was not fit on a morning, and no salvage for it",
        Wrong::DayCutShort { .. } => "a day ended early on a mend or a hand they could not pay for",
        Wrong::LosingRun { .. } => "five more fights without a win",
        Wrong::ShipStandsStill { .. } => "two more weeks with nothing put into the ship",
        Wrong::NothingToBuy { .. } => "the ship was built up to the end, and salvage piled up",
        Wrong::NobodyDares => "a day with no fight anybody dared",
        Wrong::NoFront(Front { dim: 0, .. }) => "a day with no dim sector at all",
        Wrong::NoFront(_) => "a day with a dim sector nobody could reach and dared to hold",
        Wrong::NoBearing(why) => match why {
            NoBearing::NobodyLooked => "a day with no bearing: no ship at a base with its captain",
            NoBearing::NoGround => "a day with no bearing: no new ground past the wall in reach",
            NoBearing::NobodyDared { .. } => "a day with no bearing: nobody dared to go for it",
            NoBearing::NobodyWent { .. } => "a day with no bearing: nobody who dared was fit to go",
            NoBearing::NotLit { .. } => "a day with no bearing: whoever went for it lit nothing",
        },
        Wrong::OnlyStatic => "a ship went to the source, or looked at it, before the fix",
        Wrong::RoadStaysCut { .. } => "one more week an outpost had no road home",
        Wrong::CutOff { then, .. } => match then {
            Crossing::Home => "a captain was cut off, and flew home over the gap",
            Crossing::NotAtHelm => "a captain who only sends expeditions was cut off",
            Crossing::NotFit => "a captain was cut off, with a ship not fit for the gap",
            Crossing::TooFar { .. } => "a captain was cut off by more than a tank of gap",
            Crossing::Stopped { .. } => "a captain was cut off, tried the gap and was towed home",
        },
        Wrong::GoingBack { .. } => "a week the house lost ground in",
        Wrong::NoNewLight { .. } => "a week with no new light",
        Wrong::SiegeLost(_) => "an outpost was lost to a siege",
        Wrong::StationNeverFound { .. } => "a station nobody found by the end",
        Wrong::RingLeftAlone { .. } => "two more weeks with no ship in a ring",
        Wrong::VoiceHoldsOut { .. } => "thirty more fights against a voice, and none ever won",
        Wrong::HelmSaidNo { .. } => "the helm refused what should have worked",
        Wrong::DockSaidNo { .. } => "the dock refused what should have worked",
    }
}

fn sentence(what: Wrong) -> String {
    match what {
        Wrong::NothingToDo(_) | Wrong::NobodyDares | Wrong::OnlyStatic => kind(what).to_string(),
        Wrong::NoBearing(why) => match why {
            NoBearing::NobodyLooked | NoBearing::NoGround => kind(what).to_string(),
            NoBearing::NobodyDared { reached_by } => {
                format!("no bearing: {reached_by} captains could fly to new ground, none dared")
            }
            NoBearing::NobodyWent { dared_by } => {
                format!("no bearing: {dared_by} captains dared to go, none had a ship fit for it")
            }
            NoBearing::NotLit { tried_by } => {
                format!("no bearing: {tried_by} captains went for new ground, none lit any")
            }
        },
        Wrong::NoFront(front) => format!(
            "no front: {} sectors dim, {} captains could fly to one, none dared",
            front.dim, front.reached_by
        ),
        Wrong::RoadStaysCut { base, days } => {
            format!(
                "the outpost at {} has had no road home for {days} days",
                at(base)
            )
        }
        Wrong::CutOff { at: base, then } => {
            let then = match then {
                Crossing::Home => "and flew home over the gap".to_string(),
                Crossing::NotAtHelm => {
                    "and towed home, with nobody to fly the ship by hand".to_string()
                }
                Crossing::NotFit => {
                    "and towed home, the ship not fit to fly over the gap".to_string()
                }
                Crossing::TooFar { jumps } => {
                    format!("and towed home, {jumps} jumps from the nearest road")
                }
                Crossing::Stopped { lost } => {
                    format!("and towed home, {lost} fights not won in the gap")
                }
            };
            format!("cut off at {}, {then}", at(base))
        }
        Wrong::CannotGetGoing { hull, crew, bank } => format!(
            "cannot get going: hull {hull}%, {crew} aboard, {} in the bank",
            bank.0
        ),
        Wrong::DayCutShort { hull, crew, bank } => format!(
            "the day ended early: hull {hull}%, {crew} aboard, {} in the bank",
            bank.0
        ),
        Wrong::LosingRun { fights, last } => format!(
            "{fights} fights without a win, the last against {} ({}, fought for {})",
            last.foe.spec().name,
            last.out.label(),
            tables::stake(last.stakes)
        ),
        Wrong::ShipStandsStill { days, bank } => format!(
            "nothing was put into the ship for {days} days, {} in the bank",
            bank.0
        ),
        Wrong::NothingToBuy { bank } => format!("nothing left to build, {} in the bank", bank.0),
        Wrong::GoingBack { was, is } => format!("{was} sectors lit a week ago, {is} now"),
        Wrong::NoNewLight { lit } => format!("still {lit} sectors lit after a week"),
        Wrong::SiegeLost(raid) => format!(
            "the outpost at {} fell to {}, under siege since day {}: {} of {} wins, {} beaten, \
             {} did not dare, {} had no way there",
            at(raid.at),
            raid.foe.spec().name,
            raid.opened.0,
            raid.won,
            raid.needs.0,
            raid.beaten,
            raid.did_not_dare,
            raid.no_way_there
        ),
        Wrong::StationNeverFound {
            station,
            at: stands,
        } => format!(
            "the {} at {} was never found",
            station.spec().kind,
            at(stands)
        ),
        Wrong::RingLeftAlone { ring, days } => format!(
            "the ring around {}, {} across, had no ship in it for {days} days",
            at(ring.middle),
            ring.reach.across()
        ),
        Wrong::VoiceHoldsOut { voice, fights } => {
            format!(
                "{} was fought {fights} times and never beaten",
                voice.name()
            )
        }
        Wrong::HelmSaidNo { asked, said } => format!("asked for {asked:?}, was told {said:?}"),
        Wrong::DockSaidNo { asked, said } => format!("asked for {asked:?}, was told {said:?}"),
    }
}
