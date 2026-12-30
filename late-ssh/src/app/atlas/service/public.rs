//! The atlas as anybody outside may see it: the house's map worded and drawn
//! for the web, in the contract of `late_core::models::atlas_public`.
//!
//! [`snapshot`] is pure, from what the sessions here are shown, and is where
//! it is decided what leaves the house. A sector nobody lit says that much
//! and no more, and one the dark took says so. Ships are counted, never
//! placed, and the log keeps to what was done for the map or for somebody
//! else: where a ship is, what it carries and what became of its crew stay
//! inside. A station is a find like any other: what is on its counter is for
//! who has been there (`voyage::station::known`), and a rumour is one
//! captain's alone. No captain's own record is in a [`HouseSnapshot`], so
//! neither can get here.
//!
//! [`hang`] writes it. Every replica does after every change of the map, one
//! at a time and in the order it read them (`AtlasService`'s notify worker),
//! and Postgres keeps the row as it is when it says the same already. A
//! replica that is late may put an older map over a newer one for a moment:
//! the change it has not read yet is a notify on its way to it, and its next
//! write mends that.

use std::cmp::Reverse;
use std::collections::HashSet;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use late_core::models::atlas::AtlasWorld;
use late_core::models::atlas_public::{
    AtlasInk, AtlasPublic, AtlasPublicBearings, AtlasPublicCell, AtlasPublicFind, AtlasPublicFront,
    AtlasPublicLine, AtlasPublicMark, AtlasPublicOutpost, AtlasPublicOutpostState,
    AtlasPublicPhase, AtlasPublicPicture, AtlasPublicShips, AtlasPublicSiege, AtlasPublicSignal,
    AtlasPublicSite, AtlasPublicSnapshot, AtlasPublicStroke, AtlasPublicVoice,
    AtlasPublicVoiceState,
};
use ratatui::style::Color;
use tokio_postgres::GenericClient;

use super::rows::{HouseSnapshot, Trip};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Chart, Light, Survey};
use crate::app::atlas::house::bearing::{Bearing, Bearings};
use crate::app::atlas::house::model::{Deed, LogLine, OldSignal, Voice, WorldPhase};
use crate::app::atlas::picture::{self, Picture};
use crate::app::atlas::records::{FindRecord, public_place, public_site};
use crate::app::atlas::ui::{count, heat, player_name, sector_name};
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::world::{Coord, HEIGHT, HOME, Site, SiteSlot, WIDTH};

/// Lines of the log that go out, of the ones a session is shown.
const LINES: usize = 40;

/// Whether the web was told anything new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::atlas) enum Hung {
    New,
    Same,
}

/// Write the map as it is in `house` for the web, the pictures of the finds
/// that were named since first: a find that can be linked to has one.
pub(in crate::app::atlas) async fn hang(
    client: &impl GenericClient,
    house: &HouseSnapshot,
    now: DateTime<Utc>,
) -> Result<Hung> {
    let world = AtlasWorld::find_open(client).await?;
    let Some(world) = world.filter(|world| world.opened_at == house.opened_at) else {
        // Another world opened since this map was read, and its own notify
        // is on the way.
        return Ok(Hung::Same);
    };
    let drawn: HashSet<AtlasPublicSite> = AtlasPublicPicture::list_sites(client, world.id)
        .await?
        .into_iter()
        .collect();
    let missing: Vec<(AtlasPublicSite, Site)> = named(house)
        .map(|(at, find, _)| (public_site(at, find.slot), find.site))
        .filter(|(place, _)| !drawn.contains(place))
        .collect();
    if !missing.is_empty() {
        let pictures = tokio::task::spawn_blocking(move || {
            missing
                .into_iter()
                .map(|(place, site)| (place, strokes(&picture::draw(site.kind, site.seed))))
                .collect::<Vec<_>>()
        })
        .await
        .context("drawing the finds of the atlas")?;
        for (place, picture) in pictures {
            picture.store(client, world.id, place).await?;
        }
    }
    match AtlasPublic::store_if_changed(client, world.id, &snapshot(house), now).await? {
        true => Ok(Hung::New),
        false => Ok(Hung::Same),
    }
}

/// What goes out. The same for the same map whenever it is asked, so what is
/// still to come is a time and never a time left.
pub(in crate::app::atlas) fn snapshot(house: &HouseSnapshot) -> AtlasPublicSnapshot {
    let source = source(house);
    let mut finds: Vec<AtlasPublicFind> = named(house)
        .map(|(at, find, name)| AtlasPublicFind {
            site: public_site(at, find.slot),
            name: name.to_string(),
            kind: find.site.kind.label().to_string(),
            rarity: find.site.kind.rarity().label().to_string(),
            reading: find.site.signal.get(),
            finder: find.finder.as_ref().map(|finder| finder.username.clone()),
            found_at: find.found_at,
        })
        .collect();
    finds.sort_by_key(|find| (Reverse(find.found_at), find.site));
    let found = house.finds.values().map(Vec::len).sum::<usize>();
    AtlasPublicSnapshot {
        opened_at: house.opened_at,
        phase: match house.map.phase {
            WorldPhase::Open => AtlasPublicPhase::Open,
            WorldPhase::Closed { at, next_at } => AtlasPublicPhase::Finished { at, next_at },
        },
        rows: (0..HEIGHT)
            .map(|y| {
                (0..WIDTH)
                    .map(|x| {
                        let at = Coord::new(x.into(), y.into()).expect("a sector of the map");
                        cell(house, source, at)
                    })
                    .collect()
            })
            .collect(),
        front: front(&house.map.chart),
        bearings: Some(bearings(house.map.bearings)),
        unnamed: number(found - finds.len()),
        finds,
        outposts: outposts(house),
        sieges: house
            .map
            .sieges
            .iter()
            .map(|siege| AtlasPublicSiege {
                at: public_place(siege.at),
                won: number(siege.won_by.len()),
                needs: siege.needs.0.into(),
                closes_at: siege.closes_at,
            })
            .collect(),
        signal: match house.map.chart.survey(source) {
            Survey::Dark => AtlasPublicSignal::Unfound,
            Survey::Scouted | Survey::Lit { .. } | Survey::Taken { .. } => {
                signal(&house.map.signal)
            }
        },
        ships: ships(house),
        log: house
            .log
            .iter()
            .filter(|line| match place(&line.deed) {
                Some(at) => house.map.chart.is_lit(at),
                None => true,
            })
            .filter_map(|line| {
                Some(AtlasPublicLine {
                    at: line.at,
                    words: sentence(house, line)?,
                })
            })
            .take(LINES)
            .collect(),
    }
}

/// Every find with a name, in no order.
fn named(house: &HouseSnapshot) -> impl Iterator<Item = (Coord, &FindRecord, &str)> {
    house.finds.iter().flat_map(|(at, finds)| {
        finds
            .iter()
            .filter_map(|find| Some((*at, find, find.name.as_ref()?.as_str())))
    })
}

/// Where the source is, found or not. That it was found goes out at once, and
/// where it is only once its sector is lit.
fn source(house: &HouseSnapshot) -> Coord {
    Coord::all()
        .find(|at| house.map.world.is_source(*at))
        .expect("every world has its source")
}

fn cell(house: &HouseSnapshot, source: Coord, at: Coord) -> AtlasPublicCell {
    match house.map.chart.survey(at) {
        // One somebody has been to is as dark as the rest: a mark that turns
        // up as the signal is found would say where the source is.
        Survey::Dark | Survey::Scouted | Survey::Taken { .. } => match at.is_deep() {
            true => AtlasPublicCell::Deep,
            false => AtlasPublicCell::Dark,
        },
        Survey::Lit { .. } => {
            let finds = house.finds.get(&at).into_iter().flatten();
            AtlasPublicCell::Lit {
                glow: finds
                    .map(|find| find.site.signal)
                    .max()
                    .and_then(|loudest| ink(heat(loudest))),
                stands: mark(house, source, at),
            }
        }
    }
}

fn front(chart: &Chart) -> AtlasPublicFront {
    let mut front = AtlasPublicFront::default();
    for at in Coord::all() {
        match chart.survey(at) {
            Survey::Lit {
                light: Light::Dim, ..
            } => front.dim.push(public_place(at)),
            Survey::Taken { .. } => front.taken.push(public_place(at)),
            Survey::Dark
            | Survey::Scouted
            | Survey::Lit {
                light: Light::Steady,
                ..
            } => {}
        }
    }
    front
}

fn bearings(bearings: Bearings) -> AtlasPublicBearings {
    match bearings.is_fix() {
        true => AtlasPublicBearings::Fix,
        false => AtlasPublicBearings::Taking {
            taken: bearings.taken(),
            of: Bearing::FIX.get(),
        },
    }
}

fn mark(house: &HouseSnapshot, source: Coord, at: Coord) -> Option<AtlasPublicMark> {
    if at == HOME {
        return Some(AtlasPublicMark::Home);
    }
    if at == source {
        return Some(AtlasPublicMark::Source);
    }
    let outpost = house.map.outposts.iter().find(|outpost| outpost.at == at)?;
    Some(match outpost.state {
        OutpostState::Standing { .. } => {
            match house.map.sieges.iter().any(|siege| siege.at == at) {
                true => AtlasPublicMark::Besieged,
                false => AtlasPublicMark::Outpost,
            }
        }
        OutpostState::Rising { .. } => AtlasPublicMark::Rising,
        OutpostState::Fallen { .. } => AtlasPublicMark::Fallen,
    })
}

fn outposts(house: &HouseSnapshot) -> Vec<AtlasPublicOutpost> {
    let to_go = |at, state| {
        let cost = outpost::to_go(&house.map, at, state);
        cost.expect("an outpost that does not stand has a price").0
    };
    let outposts = house.map.outposts.iter();
    outposts
        .map(|outpost| {
            let (at, state) = (outpost.at, outpost.state);
            AtlasPublicOutpost {
                at: public_place(at),
                state: match state {
                    OutpostState::Standing { level, .. } => AtlasPublicOutpostState::Standing {
                        level: level_name(level).to_string(),
                    },
                    OutpostState::Rising { paid } => AtlasPublicOutpostState::Rising {
                        paid: paid.0,
                        to_go: to_go(at, state),
                    },
                    OutpostState::Fallen { paid } => AtlasPublicOutpostState::Fallen {
                        paid: paid.0,
                        to_go: to_go(at, state),
                    },
                },
                built_by: house
                    .plates
                    .get(&at)
                    .into_iter()
                    .flatten()
                    .map(|giver| giver.player.username.clone())
                    .collect(),
                held_by: house
                    .defenders
                    .get(&at)
                    .into_iter()
                    .flatten()
                    .filter_map(|captain| house.captains.get(captain).cloned())
                    .collect(),
            }
        })
        .collect()
}

fn signal(signal: &OldSignal) -> AtlasPublicSignal {
    match signal {
        OldSignal::Singing { voices } => AtlasPublicSignal::Singing {
            voices: VoiceId::ALL
                .into_iter()
                .zip(voices)
                .map(|(id, voice)| AtlasPublicVoice {
                    name: id.name().to_string(),
                    state: match voice {
                        Voice::Sings { needs, won_by, .. } => AtlasPublicVoiceState::Sings {
                            won: number(won_by.len()),
                            needs: needs.0.into(),
                        },
                        Voice::Silent { until } => AtlasPublicVoiceState::Silent { until: *until },
                    },
                })
                .collect(),
        },
        OldSignal::Open {
            until,
            needs,
            won_by,
        } => AtlasPublicSignal::Open {
            until: *until,
            won: number(won_by.len()),
            needs: needs.0.into(),
        },
        OldSignal::Fallen { at } => AtlasPublicSignal::Fallen { at: *at },
    }
}

fn ships(house: &HouseSnapshot) -> AtlasPublicShips {
    let mut ships = AtlasPublicShips::default();
    for ship in &house.out {
        match ship.trip {
            Trip::ByHand { .. } => ships.by_hand += 1,
            Trip::Expedition { .. } | Trip::Homeward { .. } => ships.alone += 1,
            Trip::Adrift { .. } => ships.adrift += 1,
        }
    }
    ships
}

// The log

/// The sector a line names: the one a deed is of, or the base it counts
/// sectors from. A line of one that is not lit stays in the house, whatever
/// the deed. `None` for a deed that says no place, whose sentence
/// has none either: the source's is the house's to know until it is lit, and
/// a bearing counts whatever became of the ground it was taken on.
fn place(deed: &Deed) -> Option<Coord> {
    match deed {
        Deed::Scouted { at }
        | Deed::Lit { at }
        | Deed::Found { at, .. }
        | Deed::Named { at, .. }
        | Deed::LockOpened { at, .. }
        | Deed::CrewLost { at, .. }
        | Deed::Wrecked { at, .. }
        | Deed::WreckRecovered { at, .. }
        | Deed::WentAdrift { at }
        | Deed::FuelPassed { at, .. }
        | Deed::OutpostStarted { at }
        | Deed::OutpostGiven { at, .. }
        | Deed::OutpostStood { at }
        | Deed::OutpostRaised { at, .. }
        | Deed::WaveBeaten { at, .. }
        | Deed::Held { at }
        | Deed::TakenBack { at }
        | Deed::SiegeOpened { at, .. }
        | Deed::SiegeHeld { at, .. }
        | Deed::SiegeLost { at, .. } => Some(*at),
        Deed::WentDim { past, .. } | Deed::Lost { past, .. } => Some(*past),
        Deed::BearingTaken { .. }
        | Deed::FixMade
        | Deed::VoiceBeaten { .. }
        | Deed::VoiceSilenced { .. }
        | Deed::VoiceReturned { .. }
        | Deed::HeartBeaten
        | Deed::HeartOpened { .. }
        | Deed::HeartShut
        | Deed::HeartFell
        | Deed::WorldOpened => None,
    }
}

/// A line of the news for whoever is not in the house. `None` for one that
/// stays in it wherever it happened: where a ship is or was lost, what it
/// carried, who of a crew died.
fn sentence(house: &HouseSnapshot, line: &LogLine) -> Option<String> {
    let name = |captain: Option<CaptainId>| {
        let name = captain.and_then(|captain| house.captains.get(&captain));
        name.map(String::as_str)
    };
    let who = name(line.captain).unwrap_or("Someone");
    let site = |at: Coord, slot: SiteSlot| {
        let site = house.map.world.sector(at).site(slot);
        site.map(|site| a(site.kind.label()))
    };
    let sector = |at: &Coord| sector_name(*at);
    Some(match &line.deed {
        Deed::Lit { at } => match site(*at, SiteSlot::Main) {
            Some(site) => format!("{} lit {} and found {site}.", who, sector(at)),
            None => format!("{} lit {}.", who, sector(at)),
        },
        Deed::Found {
            at,
            slot: slot @ SiteSlot::Hidden(_),
        } => format!(
            "{} found {} hidden at {}.",
            who,
            site(*at, *slot)?,
            sector(at)
        ),
        Deed::Named { at, slot } => {
            let finds = house.finds.get(at).into_iter().flatten();
            let find = finds.into_iter().find(|find| find.slot == *slot)?;
            format!(
                "{} named {}: {}.",
                who,
                sector(at),
                find.name.as_ref()?.as_str()
            )
        }
        Deed::LockOpened { at, lock } => {
            format!("{} opened the {} at {}.", who, lock.spec().name, sector(at))
        }
        Deed::WreckRecovered { at, owner, .. } => match owner {
            Some(owner) if line.captain == Some(*owner) => {
                format!("{} got back what was lost at {}.", who, sector(at))
            }
            Some(owner) => format!(
                "{} recovered {}'s wreck at {}.",
                who,
                player_name(name(Some(*owner))),
                sector(at)
            ),
            None => format!("{} recovered an old wreck at {}.", who, sector(at)),
        },
        Deed::OutpostStarted { at } => format!("{} started an outpost at {}.", who, sector(at)),
        Deed::OutpostStood { at } => {
            format!("Outpost {} stands. Ships leave from it now.", sector(at))
        }
        Deed::OutpostRaised { at, to } => {
            format!("Outpost {} is a {} now.", sector(at), level_name(*to))
        }
        Deed::WaveBeaten { at, .. } => format!("{} beat a wave at outpost {}.", who, sector(at)),
        Deed::Held { at } => format!("{} held {} against the dark.", who, sector(at)),
        Deed::TakenBack { at } => format!("{} took {} back from the dark.", who, sector(at)),
        // How many, and not which: what was lost is not lit.
        Deed::WentDim { past, sectors } => format!(
            "The dark is on {} past {}.",
            count(number(sectors.len()), "sector", "sectors"),
            base_name(*past)
        ),
        Deed::Lost { past, sectors } => format!(
            "The dark took {} past {}.",
            count(number(sectors.len()), "sector", "sectors"),
            base_name(*past)
        ),
        Deed::BearingTaken { nth, .. } => format!(
            "{} took a bearing, {} of {}.",
            who,
            nth.get(),
            Bearing::FIX.get()
        ),
        Deed::FixMade => "The house has a fix on the source.".to_string(),
        Deed::VoiceBeaten { voice } => format!("{} won against {}.", who, voice.name()),
        Deed::HeartBeaten => format!("{} won against the heart of the Old Signal.", who),
        Deed::WorldOpened => "A new map opened. All of it is dark.".to_string(),
        Deed::SiegeOpened { at, needs, .. } => format!(
            "The dark moved on outpost {}. Holding it takes {}.",
            sector(at),
            count(needs.0.into(), "win", "wins")
        ),
        Deed::SiegeHeld { at, .. } => format!("Outpost {} was held.", sector(at)),
        Deed::SiegeLost { at, .. } => {
            format!("Outpost {} fell. It has to be paid for again.", sector(at))
        }
        Deed::VoiceSilenced { voice } => format!("{} is silent.", opening(voice.name())),
        Deed::VoiceReturned { voice } => format!("{} is back.", opening(voice.name())),
        Deed::HeartOpened { .. } => {
            "Every voice is silent. The heart of the Old Signal is open.".to_string()
        }
        Deed::HeartShut => "The heart is shut again, and the voices are back.".to_string(),
        Deed::HeartFell => "The Old Signal fell. The atlas is finished.".to_string(),
        // The line of whoever lit it says what was found.
        Deed::Found {
            slot: SiteSlot::Main,
            ..
        }
        | Deed::Scouted { .. }
        | Deed::CrewLost { .. }
        | Deed::Wrecked { .. }
        | Deed::WentAdrift { .. }
        | Deed::FuelPassed { .. }
        | Deed::OutpostGiven { .. } => return None,
    })
}

// Words the pages have too, private to them (`pages/words.rs`).

fn level_name(level: OutpostLevel) -> &'static str {
    match level {
        OutpostLevel::Post => "post",
        OutpostLevel::Yard => "yard",
        OutpostLevel::Beacon => "beacon",
    }
}

fn base_name(at: Coord) -> String {
    match at == HOME {
        true => "home".to_string(),
        false => format!("outpost {}", sector_name(at)),
    }
}

/// `an ice world`, `twin worlds`.
fn a(kind: &str) -> String {
    if kind.ends_with('s') {
        kind.to_string()
    } else if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("an {kind}")
    } else {
        format!("a {kind}")
    }
}

/// The first letter as a sentence starts.
fn opening(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// Shapes

fn number(n: usize) -> u32 {
    u32::try_from(n).expect("fewer than the map has sites")
}

/// `None` for a colour of the terminal's own.
fn ink(color: Color) -> Option<AtlasInk> {
    match color {
        Color::Rgb(r, g, b) => Some(AtlasInk(r, g, b)),
        _ => None,
    }
}

/// The picture with neighbours of one colour in one stretch.
fn strokes(picture: &Picture) -> AtlasPublicPicture {
    let lines = picture.rows().iter().map(|cells| {
        let mut line: Vec<AtlasPublicStroke> = Vec::new();
        for cell in cells {
            let ink = AtlasInk(cell.ink.r, cell.ink.g, cell.ink.b);
            match line.last_mut() {
                Some(stroke) if stroke.ink == ink || cell.ch == ' ' => stroke.text.push(cell.ch),
                Some(_) | None => line.push(AtlasPublicStroke {
                    ink,
                    text: cell.ch.to_string(),
                }),
            }
        }
        line
    });
    AtlasPublicPicture {
        lines: lines.collect(),
    }
}
