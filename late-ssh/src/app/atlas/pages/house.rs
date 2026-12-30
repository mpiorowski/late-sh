//! What the house does together: the Old Signal and the bearings that find
//! it, a siege, the front, the outposts, and who is out there. A row each,
//! and everything about the one that is picked. Pure.

use super::chart;
use super::front;
use super::rows::{Row, head, pair, say};
use super::scene::{Scene, jumps};
use super::words::{self, Said, Tone, said};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::base::outpost;
use crate::app::atlas::expedition::Survey;
use crate::app::atlas::house::bearing::Bearing;
use crate::app::atlas::house::model::{OldSignal, OwnedWreck, Siege};
use crate::app::atlas::records::{Keeper, Kept};
use crate::app::atlas::service::rows::{ShipOut, Trip};
use crate::app::atlas::ui::{count, sector_name, time_left};
use crate::app::atlas::unit::{CaptainId, WreckId};
use crate::app::atlas::world::Coord;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Affair {
    Signal {
        at: Coord,
    },
    Siege {
        at: Coord,
    },
    /// Lit, with the dark on it.
    Dim {
        at: Coord,
    },
    /// The dark took it last night.
    Lost {
        at: Coord,
    },
    /// Won from the dark in the last day.
    Won {
        at: Coord,
        keeper: Keeper,
    },
    /// The source is still to be found; `at` is new ground past the wall.
    Bearings {
        at: Coord,
    },
    Outpost {
        at: Coord,
    },
    Wreck {
        id: WreckId,
        at: Coord,
    },
    Ship {
        captain: CaptainId,
        at: Coord,
    },
}

impl Affair {
    /// Where it is on the chart.
    pub(super) fn at(self) -> Coord {
        match self {
            Affair::Signal { at }
            | Affair::Siege { at }
            | Affair::Dim { at }
            | Affair::Lost { at }
            | Affair::Won { at, .. }
            | Affair::Bearings { at }
            | Affair::Outpost { at }
            | Affair::Wreck { at, .. }
            | Affair::Ship { at, .. } => at,
        }
    }
}

/// Where a ship is, or is going.
pub(super) fn trip_at(trip: &Trip) -> Coord {
    match trip {
        Trip::ByHand { at, .. } | Trip::Adrift { at, .. } => *at,
        Trip::Expedition { target, .. } => *target,
        Trip::Homeward { to, .. } => *to,
    }
}

/// How far the house is with finding the source. Nothing before its first
/// bearing: a count of something nobody has met says nothing.
pub(super) fn bearings(scene: &Scene<'_>) -> Option<Said> {
    let bearings = scene.map().bearings;
    if scene.is_closed() {
        return None;
    }
    // First: a fix can come of fewer than it takes.
    if bearings.is_fix() {
        return Some(said(Tone::Good, "the house has its fix"));
    }
    match bearings.taken() {
        0 => None,
        taken => Some(said(
            Tone::Plain,
            format!("{taken} of {} bearings", Bearing::FIX.get()),
        )),
    }
}

/// Where the next bearing can be taken: past the wall and never lit, beside
/// the light if there is such a place, and the nearest to the ship of those.
fn new_ground(scene: &Scene<'_>) -> Option<Coord> {
    let chart = &scene.map().chart;
    let is_new = |at: &Coord| match chart.survey(*at) {
        Survey::Dark | Survey::Scouted => at.is_deep(),
        Survey::Lit { .. } | Survey::Taken { .. } => false,
    };
    let is_far_from_light = |at: Coord| !at.neighbours().any(|near| chart.is_lit(near));
    Coord::all()
        .filter(is_new)
        .min_by_key(|at| (is_far_from_light(*at), jumps(scene.at(), *at)))
}

/// What burns first.
pub(super) fn affairs(scene: &Scene<'_>) -> Vec<Affair> {
    let map = scene.map();
    let signal = scene.source().map(|at| Affair::Signal { at });
    let sieges = map
        .outposts
        .iter()
        .filter(|outpost| scene.siege(outpost.at).is_some())
        .map(|outpost| Affair::Siege { at: outpost.at });
    let dim = front::at_stake(scene)
        .into_iter()
        .chain(front::can_wait(scene))
        .map(|at| Affair::Dim { at });
    let lost = front::lost(scene).into_iter().map(|at| Affair::Lost { at });
    let won = front::won(scene)
        .into_iter()
        .map(|(at, keeper)| Affair::Won { at, keeper });
    let is_sought = scene.source().is_none() && bearings(scene).is_some();
    let sought = is_sought.then(|| new_ground(scene)).flatten();
    let outposts = map
        .outposts
        .iter()
        .map(|outpost| Affair::Outpost { at: outpost.at });
    let wrecks = map.wrecks.iter().map(|owned| Affair::Wreck {
        id: owned.wreck.id,
        at: owned.wreck.at,
    });
    let ships = scene
        .house
        .out
        .iter()
        .filter(|ship| ship.captain != scene.me)
        .map(|ship| Affair::Ship {
            captain: ship.captain,
            at: trip_at(&ship.trip),
        });
    signal
        .into_iter()
        .chain(sieges)
        .chain(dim)
        .chain(lost)
        .chain(won)
        .chain(sought.map(|at| Affair::Bearings { at }))
        .chain(outposts)
        .chain(wrecks)
        .chain(ships)
        .collect()
}

/// An affair in a line.
pub(super) fn affair_line(scene: &Scene<'_>, affair: Affair) -> (Said, Said) {
    let now = scene.clock.now;
    match affair {
        Affair::Signal { .. } => (
            said(Tone::Bad, "The Old Signal"),
            match &scene.map().signal {
                OldSignal::Singing { .. } => {
                    let silent = chart::faces(scene)
                        .iter()
                        .filter(|face| face.standing.starts_with("silent"))
                        .count();
                    said(Tone::Plain, format!("{silent} of 4 silent"))
                }
                OldSignal::Open { until, .. } => {
                    said(Tone::Good, format!("open for {}", time_left(now, *until)))
                }
                OldSignal::Fallen { .. } => said(Tone::Good, "fallen"),
            },
        ),
        Affair::Siege { at } => (
            said(Tone::Bad, format!("Siege of {}", sector_name(at))),
            match scene.siege(at) {
                Some(siege) => said(
                    Tone::Bad,
                    format!(
                        "{} of {}, {}",
                        siege.won_by.len(),
                        siege.needs.0,
                        time_left(now, siege.closes_at)
                    ),
                ),
                None => said(Tone::Faint, "over"),
            },
        ),
        Affair::Dim { at } => (
            said(Tone::Bad, format!("{} is dim", sector_name(at))),
            match front::is_at_stake(scene, at) {
                true => said(
                    Tone::Bad,
                    format!("gone in {}", time_left(now, scene.next_night())),
                ),
                false => said(Tone::Faint, "sheltered"),
            },
        ),
        Affair::Lost { at } => (
            said(Tone::Plain, format!("{} went dark", sector_name(at))),
            said(Tone::Faint, "last night"),
        ),
        Affair::Won { at, keeper } => (
            said(
                Tone::Good,
                match keeper.how {
                    Kept::Held => format!("{} was held", sector_name(at)),
                    Kept::TookBack => format!("{} was taken back", sector_name(at)),
                },
            ),
            said(Tone::Plain, format!("by {}", scene.whom(keeper.captain))),
        ),
        Affair::Bearings { .. } => (
            said(Tone::Plain, "The source"),
            bearings(scene).unwrap_or_else(|| said(Tone::Faint, "over")),
        ),
        Affair::Outpost { at } => (
            said(Tone::Plain, words::opening(&words::base_name(at))),
            match scene.outpost(at) {
                Some(OutpostState::Standing { level, .. }) => {
                    said(Tone::Good, words::level_name(level))
                }
                Some(state @ OutpostState::Rising { .. }) => {
                    said(Tone::Plain, format!("{} to go", left(scene, at, state)))
                }
                Some(OutpostState::Fallen { .. }) => said(Tone::Bad, "fallen"),
                None => said(Tone::Faint, "gone"),
            },
        ),
        Affair::Wreck { id, at } => {
            let owner = wreck(scene, id).and_then(|wreck| wreck.owner);
            (
                said(
                    Tone::Plain,
                    match owner {
                        Some(owner) if owner == scene.me => {
                            format!("Your wreck at {}", sector_name(at))
                        }
                        Some(_) => {
                            format!("{}'s wreck at {}", scene.who(owner), sector_name(at))
                        }
                        None => format!("An old wreck at {}", sector_name(at)),
                    },
                ),
                said(
                    Tone::Faint,
                    wreck(scene, id)
                        .and_then(|wreck| words::cargo(&wreck.wreck.cargo))
                        .unwrap_or_default(),
                ),
            )
        }
        Affair::Ship { captain, at } => (
            said(Tone::Plain, scene.who(Some(captain))),
            match trip(scene, captain) {
                Some(Trip::ByHand { .. }) => {
                    said(Tone::Faint, format!("out at {}", sector_name(at)))
                }
                Some(Trip::Expedition { .. }) => {
                    said(Tone::Faint, format!("sent to {}", sector_name(at)))
                }
                Some(Trip::Homeward { .. }) => said(Tone::Faint, "on the way home"),
                Some(Trip::Adrift { .. }) => {
                    said(Tone::Bad, format!("adrift at {}", sector_name(at)))
                }
                None => said(Tone::Faint, "docked"),
            },
        ),
    }
}

fn left(scene: &Scene<'_>, at: Coord, state: OutpostState) -> String {
    match outpost::to_go(scene.map(), at, state) {
        Some(cost) => format!("{} salvage", cost.0),
        None => "nothing".to_string(),
    }
}

fn trip(scene: &Scene<'_>, captain: CaptainId) -> Option<Trip> {
    let out = scene.house.out.iter();
    out.filter(|ship: &&ShipOut| ship.captain == captain)
        .map(|ship| ship.trip)
        .next()
}

fn wreck<'a>(scene: &Scene<'a>, id: WreckId) -> Option<&'a OwnedWreck> {
    scene.map().wrecks.iter().find(|owned| owned.wreck.id == id)
}

pub(super) fn affair(scene: &Scene<'_>, affair: Affair) -> Vec<Row> {
    match affair {
        Affair::Signal { at } => signal(scene, at),
        Affair::Siege { at } => match scene.siege(at) {
            Some(siege) => siege_rows(scene, siege),
            None => vec![say(Tone::Faint, "This one is over.")],
        },
        Affair::Dim { at } | Affair::Lost { at } => {
            let mut rows = front_rows(scene);
            if !rows.is_empty() {
                rows.push(Row::Gap);
            }
            rows.extend(chart::card(scene, at));
            rows
        }
        Affair::Won { at, .. } => chart::card(scene, at),
        Affair::Bearings { at } => bearing_rows(scene, at),
        Affair::Outpost { at } => outpost_rows(scene, at),
        Affair::Wreck { at, .. } | Affair::Ship { at, .. } => {
            let mut rows = chart::card(scene, at);
            if let Affair::Ship { captain, .. } = affair
                && let Some(Trip::Adrift { tow_at, .. }) = trip(scene, captain)
            {
                rows.push(Row::Gap);
                rows.push(say(
                    Tone::Plain,
                    format!(
                        "Fly there and pass them fuel. A tow takes half their cargo in {}.",
                        time_left(scene.clock.now, tow_at)
                    ),
                ));
            }
            rows
        }
    }
}

/// `########....` for how far a shared fight has come.
fn waves(won: usize, needs: u8) -> String {
    const CELLS: usize = 24;
    let needs = usize::from(needs.max(1));
    let full = (won.min(needs) * CELLS).div_ceil(needs);
    format!("{}{}", "█".repeat(full), "░".repeat(CELLS - full))
}

fn names(scene: &Scene<'_>, captains: &[CaptainId]) -> String {
    let names: Vec<String> = captains
        .iter()
        .map(|captain| scene.whom(Some(*captain)).to_string())
        .collect();
    match names.is_empty() {
        true => "nobody yet".to_string(),
        false => words::listed(&names),
    }
}

fn siege_rows(scene: &Scene<'_>, siege: &Siege) -> Vec<Row> {
    let won = siege.won_by.len();
    let mine = siege.won_by.contains(&scene.me);
    let mut rows = vec![
        head(format!("The dark is at {}", words::base_name(siege.at))),
        pair(
            waves(won, siege.needs.0),
            format!("{won} of {}", siege.needs.0),
        ),
        say(
            Tone::Bad,
            format!(
                "{} left. If it is not held, the outpost falls and has to be paid for again.",
                time_left(scene.clock.now, siege.closes_at)
            ),
        ),
        say(
            Tone::Plain,
            "Each captain's win counts once. Dock there or fly there, then press w on the chart. You have one try a day.",
        ),
        say(
            Tone::Plain,
            format!("Waves beaten by {}.", names(scene, &siege.won_by)),
        ),
    ];
    if mine {
        rows.push(say(Tone::Good, "You did your part."));
    }
    rows.push(Row::Gap);
    rows.push(head("Every wave is"));
    rows.extend(chart::foe_rows(siege.foe));
    rows
}

/// How the house and the dark stand, over the card of one sector of it.
/// Nothing while a base shelters all that is dim.
fn front_rows(scene: &Scene<'_>) -> Vec<Row> {
    let mut rows: Vec<Row> = front::in_a_line(scene)
        .map(|words| say(Tone::Bad, words))
        .into_iter()
        .collect();
    let lost = front::lost(scene);
    if !lost.is_empty() {
        rows.push(say(
            Tone::Plain,
            format!("Last night the dark took {}.", front::by_base(scene, &lost)),
        ));
    }
    if !rows.is_empty() {
        rows.insert(0, head("The front"));
    }
    rows
}

/// What the bearings are for, how one is taken, and where.
fn bearing_rows(scene: &Scene<'_>, at: Coord) -> Vec<Row> {
    let mut rows = vec![head("The source")];
    rows.extend(so_far(scene));
    rows.push(say(
        Tone::Plain,
        format!(
            "A reading says which way the source is, never where. {} bearings say where.",
            Bearing::FIX.get()
        ),
    ));
    rows.push(say(
        Tone::Plain,
        "To take one, light new ground past the wall. The first of each day counts, and none is ever lost.",
    ));
    rows.push(say(
        Tone::Faint,
        format!(
            "The nearest new ground is {}, {} from you.",
            sector_name(at),
            count(jumps(scene.at(), at).into(), "jump", "jumps")
        ),
    ));
    rows
}

/// [`bearings`] as a sentence.
fn so_far(scene: &Scene<'_>) -> Option<Row> {
    let Said { tone, words } = bearings(scene)?;
    Some(say(tone, format!("{}.", words::opening(&words))))
}

fn signal(scene: &Scene<'_>, at: Coord) -> Vec<Row> {
    let mut rows = vec![head(format!("The Old Signal, at {}", sector_name(at)))];
    rows.extend(so_far(scene));
    rows.push(match &scene.map().signal {
        OldSignal::Singing { .. } => say(
            Tone::Plain,
            "Four voices guard it. Each keeps the wins against it, and falls silent for a week once it has enough. All four silent at once open the heart, so leave the easy ones for last.",
        ),
        OldSignal::Open { until, .. } => say(
            Tone::Good,
            format!(
                "Every voice is silent and the heart is open, for {}. When it falls, the atlas is finished.",
                time_left(scene.clock.now, *until)
            ),
        ),
        OldSignal::Fallen { .. } => say(Tone::Good, "It fell. Nobody has heard it since."),
    });
    for face in chart::faces(scene) {
        rows.push(Row::Gap);
        rows.push(Row::Pair(
            said(Tone::Bad, words::opening(&face.name)),
            said(Tone::Plain, face.standing.clone()),
        ));
        rows.push(say(
            Tone::Faint,
            format!("{}.", words::opening(face.foe.spec().blurb)),
        ));
        if !face.won_by.is_empty() {
            rows.push(say(
                Tone::Plain,
                format!("Won by {}.", names(scene, &face.won_by)),
            ));
        }
    }
    rows
}

fn outpost_rows(scene: &Scene<'_>, at: Coord) -> Vec<Row> {
    let Some(state) = scene.outpost(at) else {
        return Vec::new();
    };
    let mut rows = vec![head(words::opening(&words::base_name(at)))];
    let next = match state {
        OutpostState::Rising { paid } => {
            rows.push(say(
                Tone::Plain,
                format!("Being built, {} salvage paid.", paid.0),
            ));
            Some(OutpostLevel::Post)
        }
        OutpostState::Fallen { paid } => {
            rows.push(say(
                Tone::Bad,
                format!(
                    "It fell to the dark. {} salvage paid to raise it again.",
                    paid.0
                ),
            ));
            Some(OutpostLevel::Post)
        }
        OutpostState::Standing { level, .. } => {
            rows.push(say(
                Tone::Good,
                format!(
                    "A {}: {}.",
                    words::level_name(level),
                    words::level_brings(level)
                ),
            ));
            match level {
                OutpostLevel::Post => Some(OutpostLevel::Yard),
                OutpostLevel::Yard => Some(OutpostLevel::Beacon),
                OutpostLevel::Beacon => None,
            }
        }
    };
    if let (Some(next), Some(cost)) = (next, outpost::to_go(scene.map(), at, state)) {
        rows.push(Row::Pair(
            said(Tone::Plain, format!("Next: a {}", words::level_name(next))),
            said(Tone::Plain, format!("{} salvage to go", cost.0)),
        ));
        rows.push(say(
            Tone::Faint,
            format!("It brings {}.", words::level_brings(next)),
        ));
    }
    let plate = scene.house.plates.get(&at).map_or(&[][..], Vec::as_slice);
    if !plate.is_empty() {
        rows.push(Row::Gap);
        rows.push(head("Built by"));
        rows.extend(plate.iter().map(|giver| {
            pair(
                scene.who(Some(CaptainId(giver.player.user_id))),
                format!("{} salvage", giver.salvage.0),
            )
        }));
    }
    if let Some(defenders) = scene.house.defenders.get(&at) {
        rows.push(Row::Gap);
        rows.push(say(
            Tone::Good,
            format!("Held by {}.", names(scene, defenders)),
        ));
    }
    rows
}

/// The last page of a finished atlas: every captain, most lit first, with
/// columns the drawing keeps.
pub(super) struct LastLine {
    pub name: String,
    pub mine: bool,
    pub lit: u32,
    pub named: u32,
    pub given: u32,
    pub defended: u32,
}

pub(super) fn last_page(scene: &Scene<'_>) -> Vec<LastLine> {
    scene
        .house
        .last_page
        .iter()
        .map(|tally| LastLine {
            name: scene.who(Some(tally.captain)).to_string(),
            mine: tally.captain == scene.me,
            lit: tally.lit,
            named: tally.named,
            given: tally.given.0,
            defended: tally.defended,
        })
        .collect()
}

/// The house as one, over the last page.
pub(super) fn last_words(scene: &Scene<'_>) -> String {
    let page = &scene.house.last_page;
    format!(
        "{} lit {} and named {}.",
        count(
            u32::try_from(page.len()).unwrap_or(u32::MAX),
            "captain",
            "captains"
        ),
        count(
            page.iter().map(|tally| tally.lit).sum(),
            "sector",
            "sectors"
        ),
        count(
            page.iter().map(|tally| tally.named).sum(),
            "place",
            "places"
        ),
    )
}
