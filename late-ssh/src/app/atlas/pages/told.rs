//! What came of an order, in words: a line under the page for what is soon
//! read, a sheet over it for what a captain should stop at. Pure.

use super::chart::{self, Act};
use super::front;
use super::rows::{Row, head, say};
use super::scene::{Place, Scene};
use super::words::{self, Said, Tone, said};
use crate::app::atlas::base::model::DockOrder;
use crate::app::atlas::expedition::{Light, Salvage, Survey};
use crate::app::atlas::fight::model::{Design, FightEnd};
use crate::app::atlas::house::bearing::Bearing;
use crate::app::atlas::records::Kept;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::ui::{count, sector_name, time_left};
use crate::app::atlas::unit::Health;
use crate::app::atlas::voyage::model::{
    Cargo, Encounter, ExpeditionEnd, ExpeditionReport, HelmOrder, Situation, Stakes, Told,
    VoyageEnd,
};
use crate::app::atlas::voyage::rumour::Ring;
use crate::app::atlas::world::{Coord, SiteSlot};

/// A page of words over the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sheet {
    pub title: String,
    pub rows: Vec<Row>,
    /// Where finds of the captain's wait for a name.
    pub to_name: Option<Coord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum News {
    Line(Said),
    Sheet(Sheet),
    /// Another screen says it.
    Nothing,
}

fn line(tone: Tone, words: impl Into<String>) -> News {
    News::Line(said(tone, words))
}

/// What came of an order, the keeper of a station they had never been to, and
/// what was `heard`. `before` is the captain as they were when the order went
/// out.
pub(super) fn helm(told: &Told, heard: &[Ring], before: &Captain, scene: &Scene<'_>) -> News {
    let (place, mut more) = match first_visit(before, scene) {
        Some((place, rows)) => (place, rows),
        None => ("Word of a station".to_string(), Vec::new()),
    };
    let heard = heard.iter().map(|ring| words::heard(scene, "You", *ring));
    more.extend(heard.map(Row::Say));
    let news = came_of(told, before, scene);
    if more.is_empty() {
        return news;
    }
    News::Sheet(match news {
        News::Nothing => Sheet {
            title: place,
            rows: more,
            to_name: None,
        },
        News::Line(said) => {
            let mut rows = vec![Row::Say(said), Row::Gap];
            rows.extend(more);
            Sheet {
                title: place,
                rows,
                to_name: None,
            }
        }
        News::Sheet(mut sheet) => {
            sheet.rows.push(Row::Gap);
            sheet.rows.extend(more);
            sheet
        }
    })
}

/// The keeper of the station the ship has come to for the first time: what
/// the place is called, and what they say.
fn first_visit(before: &Captain, scene: &Scene<'_>) -> Option<(String, Vec<Row>)> {
    if scene.captain.been.len() == before.been.len() {
        return None;
    }
    let station = scene.station(scene.at())?;
    let counter = station.counter?;
    let kind = words::opening(&words::a(counter.kind));
    let name = station.find.and_then(|find| find.name.as_ref());
    let mut rows = vec![say(
        Tone::Good,
        format!("{kind}. Somebody looks up from the counter."),
    )];
    rows.extend(chart::keeper_says(counter.keeper));
    let keeps: Vec<String> = counter
        .keeps
        .iter()
        .map(|kept| {
            let name = words::a(words::item_name(kept.item));
            format!("{name} for {} salvage", kept.price.0)
        })
        .collect();
    let on_it = format!("On the counter: {}.", words::listed(&keeps));
    rows.push(say(
        Tone::Plain,
        // A ship that came in on its last fuel is adrift, and nobody trades.
        match scene.counter() {
            Some(_) => format!("{on_it} Press k to look."),
            None => on_it,
        },
    ));
    let title = name.map_or(kind, |name| name.as_str().to_string());
    Some((title, rows))
}

fn came_of(told: &Told, before: &Captain, scene: &Scene<'_>) -> News {
    match told {
        Told::Launched => match picked_up(before, scene) {
            Some(cargo) => line(Tone::Good, format!("Away, with {cargo} from a wreck.")),
            None => line(Tone::Good, "Away. Jump to any sector beside the ship."),
        },
        Told::Arrived { met } => match met {
            Some(Encounter::Nest(_) | Encounter::Event(_)) => News::Nothing,
            Some(Encounter::Still) => News::Sheet(still(before, scene)),
            // A ship that came in on its last fuel is adrift, and faces nothing.
            Some(Encounter::OldSignal) => line(
                Tone::Bad,
                match is_offered(scene, Act::Face) {
                    true => "This is the source. Press w to pick what you face.",
                    false => "This is the source.",
                },
            ),
            None => match picked_up(before, scene) {
                Some(cargo) => line(Tone::Good, format!("From the wreck here you take {cargo}.")),
                None if is_offered(scene, Act::Hold) => {
                    line(Tone::Bad, "The dark is on this sector. Press w to hold it.")
                }
                None => News::Nothing,
            },
        },
        Told::Scanned(holds) => line(
            Tone::Good,
            match holds.encounter {
                Encounter::Nest(foe) => {
                    format!("Scouted: {} nests there.", words::a(foe.spec().name))
                }
                Encounter::Event(_) => "Scouted: something waits there, no nest.".to_string(),
                Encounter::Still => "Scouted: nothing but the site.".to_string(),
                Encounter::OldSignal => "Scouted: it is the source.".to_string(),
            },
        ),
        Told::Static => {
            let mut rows = vec![say(Tone::Bad, "Nothing but static, on every band.")];
            rows.extend(until_the_fix(scene));
            if let Some(cargo) = picked_up(before, scene) {
                rows.push(say(
                    Tone::Good,
                    format!("From the wreck here you take {cargo}."),
                ));
            }
            News::Sheet(Sheet {
                title: "Only static".to_string(),
                rows,
                to_name: None,
            })
        }
        Told::Searched { site: None } => line(Tone::Plain, "Nothing turned up this time."),
        Told::Searched { site: Some(slot) } => {
            let at = scene.at();
            News::Sheet(Sheet {
                title: format!("Hidden at {}", sector_name(at)),
                rows: vec![found(scene, at, *slot)],
                to_name: name_at(scene, at),
            })
        }
        Told::EventGone => line(
            Tone::Plain,
            "Somebody was here before you. There is nothing left of it.",
        ),
        Told::Chosen { text, gained } => {
            let at = scene.at();
            let mut rows = vec![say(Tone::Plain, *text)];
            rows.extend(gains(gained));
            rows.extend(harm(before, scene.ship()));
            match scene.place() {
                Place::Fight { .. } => {
                    rows.push(Row::Gap);
                    rows.push(say(Tone::Bad, "It is a fight."));
                }
                Place::Dock { .. }
                | Place::Event { .. }
                | Place::Out(_)
                | Place::Expedition(_)
                | Place::Homeward(_)
                | Place::Adrift(_) => rows.extend(lit_rows(before, scene, at)),
            }
            News::Sheet(Sheet {
                title: "What came of it".to_string(),
                rows,
                to_name: name_at(scene, at),
            })
        }
        Told::Unlocked { lock, gained } => {
            let mut rows = vec![say(Tone::Plain, lock.spec().opened)];
            rows.extend(gains(gained));
            News::Sheet(Sheet {
                title: words::opening(&format!("the {} is open", lock.spec().name)),
                rows,
                to_name: None,
            })
        }
        Told::Fought { end, gained, ended } => {
            News::Sheet(fought(*end, gained, ended.as_ref(), before, scene))
        }
        Told::Ended(end) => News::Sheet(ended_sheet(end, before, scene)),
        Told::SlippedPast { foe } => line(
            Tone::Good,
            format!(
                "Past {} without waking it. This sector stays dark.",
                words::the(foe.spec().name)
            ),
        ),
        Told::FuelPassed { fuel } => line(
            Tone::Good,
            format!("{} fuel passed over. They can fly again.", fuel.0),
        ),
        Told::Faced { .. } => News::Nothing,
        Told::HandedOver { lands_at } => line(
            Tone::Good,
            format!(
                "The ship flies itself home, in {}.",
                time_left(scene.clock.now, *lands_at)
            ),
        ),
        Told::Bought { item, price } => News::Sheet(bought(*item, *price, scene)),
        Told::Towed { lands_at } => line(
            Tone::Good,
            format!(
                "The tow has the ship. It is home in {}, for nothing.",
                time_left(scene.clock.now, *lands_at)
            ),
        ),
        Told::SentOut { lands_at } => line(
            Tone::Good,
            format!(
                "The expedition is away. Back in {}.",
                time_left(scene.clock.now, *lands_at)
            ),
        ),
    }
}

fn is_offered(scene: &Scene<'_>, act: Act) -> bool {
    chart::offers(scene, scene.at())
        .iter()
        .any(|offer| offer.act == act)
}

fn bought(item: Item, price: Salvage, scene: &Scene<'_>) -> Sheet {
    Sheet {
        title: "Bought".to_string(),
        rows: vec![
            say(
                Tone::Good,
                format!(
                    "In the hold: {}, for {} salvage from the bank.",
                    words::a(words::item_name(item)),
                    price.0
                ),
            ),
            say(
                Tone::Plain,
                "Until you dock or fit it, it is lost with the ship.",
            ),
            say(
                Tone::Faint,
                format!("{} salvage left in the bank.", scene.captain.bank.0),
            ),
        ],
        to_name: None,
    }
}

/// The hold of a trip, or nothing.
fn hold(captain: &Captain) -> Cargo {
    match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => voyage.cargo.clone(),
        Whereabouts::Homeward(homeward) => homeward.cargo.clone(),
        Whereabouts::Adrift(adrift) => adrift.voyage.cargo.clone(),
        Whereabouts::Docked { .. } | Whereabouts::Expedition(_) => Cargo::EMPTY,
    }
}

/// What came into the hold on the way, which only a wreck does unasked.
fn picked_up(before: &Captain, scene: &Scene<'_>) -> Option<String> {
    let (was, is) = (hold(before), hold(scene.captain));
    words::cargo(&Cargo {
        salvage: Salvage(is.salvage.0.saturating_sub(was.salvage.0)),
        items: is.items.get(was.items.len()..).unwrap_or(&[]).to_vec(),
    })
}

fn gains(gained: &Cargo) -> Option<Row> {
    words::cargo(gained).map(|cargo| say(Tone::Good, format!("In the hold: {cargo}.")))
}

/// Why there is only static in a sector, and what the house can do about it.
/// An expedition may be read of long after it was there.
fn until_the_fix(scene: &Scene<'_>) -> Vec<Row> {
    let bearings = scene.map().bearings;
    if bearings.is_fix() {
        return vec![say(
            Tone::Good,
            "The house has its fix since then: a ship finds what is there now.",
        )];
    }
    vec![
        say(
            Tone::Plain,
            format!(
                "Something is there, and the house cannot make it out yet. That takes {} bearings, and it has {}.",
                Bearing::FIX.get(),
                match bearings.taken() {
                    0 => "none".to_string(),
                    taken => taken.to_string(),
                }
            ),
        ),
        say(
            Tone::Plain,
            "To take one, light new ground past the wall. The first of each day counts.",
        ),
        say(
            Tone::Faint,
            "The sector stays dark on the chart until then.",
        ),
    ]
}

/// What a sector that was dark before is now.
fn lit_rows(before: &Captain, scene: &Scene<'_>, at: Coord) -> Vec<Row> {
    let was_out = match &before.whereabouts {
        Whereabouts::Voyage(_) => true,
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => false,
    };
    match scene.map().chart.survey(at) {
        Survey::Lit { .. } if was_out => vec![
            say(
                Tone::Good,
                format!("{} is lit, for everyone.", sector_name(at)),
            ),
            found(scene, at, SiteSlot::Main),
        ],
        Survey::Lit { .. } | Survey::Dark | Survey::Scouted | Survey::Taken { .. } => Vec::new(),
    }
}

fn found(scene: &Scene<'_>, at: Coord, slot: SiteSlot) -> Row {
    let find = scene.finds(at).iter().find(|find| find.slot == slot);
    match find {
        Some(find) if scene.is_mine(find) => say(
            Tone::Good,
            format!(
                "You are the first to see {}.",
                words::a(find.site.kind.label())
            ),
        ),
        Some(find) => say(
            Tone::Plain,
            format!(
                "{} is here.",
                words::opening(&words::a(find.site.kind.label()))
            ),
        ),
        None => Row::Gap,
    }
}

fn name_at(scene: &Scene<'_>, at: Coord) -> Option<Coord> {
    match scene.to_name(at).is_empty() {
        true => None,
        false => Some(at),
    }
}

fn still(before: &Captain, scene: &Scene<'_>) -> Sheet {
    let at = scene.at();
    let mut rows = vec![say(Tone::Plain, "Nobody is here. The lamp goes on.")];
    rows.extend(lit_rows(before, scene, at));
    if let Some(cargo) = picked_up(before, scene) {
        rows.push(say(Tone::Good, format!("In the hold: {cargo}.")));
    }
    Sheet {
        title: format!("{} is still", sector_name(at)),
        rows,
        to_name: name_at(scene, at),
    }
}

/// What it did to the ship and whom it cost.
fn harm(before: &Captain, ship: &Ship) -> Vec<Row> {
    let mut rows = Vec::new();
    let lost = before.ship.hull.0.saturating_sub(ship.hull.0);
    if lost > 0 {
        rows.push(say(
            Tone::Bad,
            format!(
                "{lost} off the hull: {} of {} left.",
                ship.hull.0,
                ship.design.spec().hull.0
            ),
        ));
    }
    rows.extend(hurt(before, ship));
    rows
}

/// Whom it cost.
fn hurt(before: &Captain, ship: &Ship) -> Vec<Row> {
    let mut rows = Vec::new();
    for hand in &before.ship.crew {
        match ship.crew.iter().find(|now| now.id == hand.id) {
            None => rows.push(say(Tone::Bad, format!("{} died.", hand.name.0))),
            Some(now) if now.health < hand.health => rows.push(say(
                Tone::Bad,
                format!(
                    "{} is {}, {} of {}.",
                    now.name.0,
                    words::health_word(now.health),
                    now.health.0,
                    Health::FULL.0
                ),
            )),
            Some(_) => {}
        }
    }
    rows
}

fn fought(
    end: FightEnd,
    gained: &Cargo,
    ended: Option<&VoyageEnd>,
    before: &Captain,
    scene: &Scene<'_>,
) -> Sheet {
    let at = scene.at();
    // Whoever does not win is back where they came from.
    let (foe, stakes, fought_at) = match &before.whereabouts {
        Whereabouts::Voyage(voyage) => match &voyage.now {
            Situation::Fight { fight, stakes } => (
                match fight.foe.design {
                    Design::Foe(foe) => foe.spec().name,
                    Design::Hull(hull) => hull.spec().name,
                },
                Some(*stakes),
                voyage.at,
            ),
            Situation::Clear | Situation::Event { .. } => ("it", None, at),
        },
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => ("it", None, at),
    };
    let title = match end {
        FightEnd::Won => "Won",
        FightEnd::Left => "Away",
        FightEnd::FoeLeft => "It got away",
        FightEnd::HullLost | FightEnd::CrewLost => "Lost",
    };
    let mut rows = vec![say(
        match end {
            FightEnd::Won => Tone::Good,
            FightEnd::Left | FightEnd::FoeLeft => Tone::Plain,
            FightEnd::HullLost | FightEnd::CrewLost => Tone::Bad,
        },
        words::ending(end, foe),
    )];
    rows.extend(gains(gained));
    rows.extend(match end {
        FightEnd::Won | FightEnd::Left | FightEnd::FoeLeft => harm(before, scene.ship()),
        // All of the hull went, and what there is now was patched since.
        FightEnd::HullLost | FightEnd::CrewLost => hurt(before, scene.ship()),
    });
    match (end, stakes) {
        // Whoever fells the heart ends the atlas by it, so theirs did count.
        (
            FightEnd::Won,
            Some(
                Stakes::Nest
                | Stakes::Event { .. }
                | Stakes::Hunt
                | Stakes::Hold
                | Stakes::TakeBack
                | Stakes::Siege { .. }
                | Stakes::Voice { .. },
            ),
        ) if scene.is_closed() && gained.is_empty() => rows.push(say(
            Tone::Plain,
            "The atlas was finished before this fight was. It pays nothing and changes nothing.",
        )),
        (FightEnd::Won, Some(Stakes::Nest | Stakes::Event { .. })) => {
            rows.extend(lit_rows(before, scene, at));
        }
        (FightEnd::Won, Some(Stakes::Siege { siege })) => rows.push(say(
            Tone::Good,
            match scene.map().sieges.iter().find(|open| open.id == siege) {
                Some(siege) => format!(
                    "Your wave is beaten: {} of {}.",
                    siege.won_by.len(),
                    siege.needs.0
                ),
                None => "Your wave was the last of them. The outpost holds.".to_string(),
            },
        )),
        (FightEnd::Won, Some(Stakes::Hunt)) => {
            rows.push(say(
                Tone::Good,
                format!(
                    "That is what the hunt paid. It lit nothing: {} was lit already.",
                    sector_name(at)
                ),
            ));
            rows.push(say(
                Tone::Faint,
                match scene.hunts().iter().filter(|hunt| !hunt.done).count() {
                    0 => "It was the last of the day.".to_string(),
                    n => format!("{n} more to hunt today."),
                },
            ));
        }
        (FightEnd::Won, Some(Stakes::Hold | Stakes::TakeBack)) => {
            rows.push(won_from_the_dark(scene, fought_at));
        }
        (FightEnd::Left | FightEnd::FoeLeft, Some(Stakes::Hold | Stakes::TakeBack)) => {
            rows.push(not_won(scene, fought_at));
        }
        (FightEnd::Won, Some(Stakes::Voice { voice })) => rows.push(say(
            Tone::Good,
            format!(
                "You have won against {}. It counts for the house.",
                voice.name()
            ),
        )),
        (FightEnd::Won, Some(Stakes::Heart)) => rows.push(say(
            Tone::Good,
            "You have won against the heart. It counts for the house.",
        )),
        (FightEnd::Won, None)
        | (FightEnd::Left | FightEnd::FoeLeft | FightEnd::HullLost | FightEnd::CrewLost, _) => {}
    }
    if let Some(ended) = ended {
        rows.push(Row::Gap);
        rows.extend(end_rows(ended, before, scene));
    }
    Sheet {
        title: title.to_string(),
        rows,
        to_name: name_at(scene, at),
    }
}

/// How a sector stands whose shade the captain did not beat: a night may have
/// passed, or somebody won there, while they fought.
fn not_won(scene: &Scene<'_>, at: Coord) -> Row {
    let place = sector_name(at);
    match scene.map().chart.survey(at) {
        Survey::Lit {
            light: Light::Dim, ..
        } => say(Tone::Bad, format!("The dark is still on {place}.")),
        Survey::Lit {
            light: Light::Steady,
            ..
        } => won_since(&place),
        Survey::Taken { .. } | Survey::Dark | Survey::Scouted => {
            say(Tone::Bad, format!("The dark has {place}."))
        }
    }
}

fn won_since(place: &str) -> Row {
    say(
        Tone::Good,
        format!("Somebody has won there since, and {place} is lit."),
    )
}

/// The shade is beaten. The map is read after the fight, so whoever was first
/// is on it.
fn won_from_the_dark(scene: &Scene<'_>, at: Coord) -> Row {
    let place = sector_name(at);
    let first = front::last_keeper(scene, at);
    say(
        Tone::Good,
        match first.map(|keeper| (keeper.captain == Some(scene.me), keeper.how)) {
            Some((true, Kept::Held)) => {
                format!("You held {place}. The dark is off it, and it stays lit.")
            }
            Some((true, Kept::TookBack)) => {
                format!("You took {place} back. It is lit again, for everyone.")
            }
            Some((false, Kept::Held | Kept::TookBack)) | None => {
                format!("Somebody was faster, and {place} is lit. You are paid all the same.")
            }
        },
    )
}

fn ended_sheet(end: &VoyageEnd, before: &Captain, scene: &Scene<'_>) -> Sheet {
    Sheet {
        title: match end {
            VoyageEnd::Docked { .. } => "Docked",
            VoyageEnd::Adrift { .. } => "Adrift",
            VoyageEnd::Wrecked { .. } => "Wrecked",
        }
        .to_string(),
        rows: end_rows(end, before, scene),
        to_name: None,
    }
}

fn end_rows(end: &VoyageEnd, before: &Captain, scene: &Scene<'_>) -> Vec<Row> {
    match end {
        VoyageEnd::Docked { at, banked } => {
            let mut rows = vec![say(
                Tone::Good,
                format!("The ship is safe at {}.", words::base_name(*at)),
            )];
            rows.push(match words::cargo(banked) {
                Some(cargo) => say(Tone::Good, format!("Yours now: {cargo}.")),
                None => say(Tone::Plain, "The hold was empty."),
            });
            rows.push(say(
                Tone::Faint,
                format!("{} salvage in the bank.", scene.captain.bank.0),
            ));
            if let Whereabouts::Voyage(voyage) = &before.whereabouts {
                let lit = count(
                    u32::try_from(voyage.lit.len()).unwrap_or(u32::MAX),
                    "sector",
                    "sectors",
                );
                if !voyage.lit.is_empty() {
                    rows.push(say(Tone::Plain, format!("This trip lit {lit}.")));
                }
            }
            rows
        }
        VoyageEnd::Adrift { at } => vec![
            say(
                Tone::Bad,
                format!(
                    "The tank is empty, and there is no base at {}.",
                    sector_name(*at)
                ),
            ),
            say(
                Tone::Plain,
                "Anybody who flies here can pass you fuel. If nobody does, a tow comes, for half the cargo.",
            ),
            say(Tone::Plain, "Or give up the cargo and be home at once: x."),
        ],
        VoyageEnd::Wrecked { at, by } => {
            let left = scene
                .map()
                .wrecks
                .iter()
                .find(|owned| owned.wreck.at == *at && owned.owner == Some(scene.me));
            let mut rows = vec![say(
                Tone::Bad,
                format!(
                    "{} won. The ship was towed in.",
                    words::opening(&words::the(by.spec().name))
                ),
            )];
            rows.push(match left.and_then(|owned| words::cargo(&owned.wreck.cargo)) {
                Some(cargo) => say(
                    Tone::Bad,
                    format!(
                        "{} stayed at {}. Go back for it, or somebody else will: half is theirs then.",
                        words::opening(&cargo),
                        sector_name(*at)
                    ),
                ),
                None => say(Tone::Plain, "The hold was empty, so nothing is left there."),
            });
            rows.extend(towed_in(scene));
            rows
        }
    }
}

/// What a beaten captain has now, and what they can do with it.
fn towed_in(scene: &Scene<'_>) -> Vec<Row> {
    let ship = scene.ship();
    let patched = format!(
        "The hull is patched to {} of {}",
        ship.hull.0,
        ship.design.spec().hull.0
    );
    let from = scene.at();
    let mut rows = vec![match scene.try_helm(HelmOrder::Launch { from }) {
        Ok(()) => say(Tone::Good, format!("{patched}, and it can fly as it is.")),
        Err(refusal) => say(
            Tone::Plain,
            format!("{patched}. {}", words::helm_refused(refusal)),
        ),
    }];
    if scene.hires_for_nothing() {
        rows.push(say(
            Tone::Good,
            "At home somebody signs on for nothing until there are two aboard.",
        ));
    }
    if let Some(price) = scene.price(DockOrder::Repair) {
        rows.push(say(Tone::Plain, words::full_repair(price)));
    }
    rows.push(say(Tone::Faint, "Everything fitted is still yours."));
    rows
}

/// What an expedition did while nobody looked.
pub(super) fn expedition(report: &ExpeditionReport, scene: &Scene<'_>) -> Sheet {
    let at = report.flown.target;
    let place = sector_name(at);
    let mut rows = match report.end {
        ExpeditionEnd::Won { foe } => vec![
            say(
                Tone::Good,
                format!(
                    "They met {} at {place}, and won.",
                    words::a(foe.spec().name)
                ),
            ),
            say(Tone::Good, format!("{place} is lit, for everyone.")),
        ],
        ExpeditionEnd::Held { foe } => vec![
            say(
                Tone::Good,
                format!(
                    "The dark was on {place}. They fought {} there, and won.",
                    words::a(foe.spec().name)
                ),
            ),
            say(Tone::Good, format!("{place} is held, and stays lit.")),
        ],
        ExpeditionEnd::TookBack { foe } => vec![
            say(
                Tone::Good,
                format!(
                    "The dark had {place}. They fought {} there, and won.",
                    words::a(foe.spec().name)
                ),
            ),
            say(Tone::Good, format!("{place} is lit again, for everyone.")),
        ],
        ExpeditionEnd::Event { event } => vec![
            say(
                Tone::Plain,
                format!("Something waits at {place}: {}.", lower(event.spec().title)),
            ),
            say(
                Tone::Plain,
                "They kept their distance and wrote it down. It takes a captain to settle it.",
            ),
        ],
        ExpeditionEnd::Still => vec![
            say(Tone::Plain, format!("Nobody was at {place}.")),
            say(Tone::Good, format!("{place} is lit, for everyone.")),
        ],
        ExpeditionEnd::TurnedBack { foe } => vec![
            say(
                Tone::Bad,
                format!(
                    "They met {} at {place} and had to turn back.",
                    words::a(foe.spec().name)
                ),
            ),
            turned_back(scene, at),
        ],
        ExpeditionEnd::Static => {
            let mut rows = vec![say(
                Tone::Bad,
                format!("They heard nothing but static at {place}, and turned round."),
            )];
            rows.extend(until_the_fix(scene));
            rows
        }
        ExpeditionEnd::AlreadyLit => vec![say(
            Tone::Plain,
            format!("{place} was lit when they came. There was nobody to fight."),
        )],
    };
    rows.extend(
        report
            .finds
            .iter()
            .map(|slot| found(scene, at, *slot))
            .filter(|row| *row != Row::Gap),
    );
    let heard = report.heard.iter();
    rows.extend(heard.map(|ring| Row::Say(words::heard(scene, "They", *ring))));
    rows.push(match words::cargo(&report.brought) {
        Some(cargo) => say(
            Tone::Good,
            format!("They brought {cargo}. It is in the bank."),
        ),
        None => say(Tone::Plain, "They brought nothing back."),
    });
    let ship = scene.ship();
    let hurt = ship.crew.iter().any(|hand| hand.health < Health::FULL);
    if hurt || ship.hull < ship.design.spec().hull {
        rows.push(Row::Gap);
        rows.push(head("The ship now"));
        rows.push(say(
            Tone::Plain,
            format!("Hull {} of {}.", ship.hull.0, ship.design.spec().hull.0),
        ));
        for hand in ship.crew.iter().filter(|hand| hand.health < Health::FULL) {
            rows.push(say(
                Tone::Bad,
                format!("{} is {}.", hand.name.0, words::health_word(hand.health)),
            ));
        }
    }
    Sheet {
        title: format!("Expedition to {place}"),
        rows,
        to_name: name_at(scene, at),
    }
}

/// How a sector stands that an expedition could not win: the dark may have
/// moved, or somebody won there, since the ship turned round.
fn turned_back(scene: &Scene<'_>, at: Coord) -> Row {
    let place = sector_name(at);
    match scene.map().chart.survey(at) {
        Survey::Dark | Survey::Scouted => say(
            Tone::Plain,
            "The sector is scouted now: you know what waits there.",
        ),
        Survey::Taken { .. } => say(Tone::Bad, format!("The dark still has {place}.")),
        Survey::Lit {
            light: Light::Dim, ..
        } => say(
            Tone::Bad,
            format!("The dark is still on {place}. It needs somebody at the helm."),
        ),
        Survey::Lit {
            light: Light::Steady,
            ..
        } => won_since(&place),
    }
}

/// A title in the middle of a sentence.
fn lower(title: &str) -> String {
    let mut chars = title.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What the clock or somebody else did to the ship while the page was up,
/// which nobody announces.
pub(super) fn meanwhile(before: &Captain, scene: &Scene<'_>) -> Option<Said> {
    let now = &scene.captain.whereabouts;
    match (&before.whereabouts, now) {
        (Whereabouts::Homeward(homeward), Whereabouts::Docked { at }) => {
            let base = words::base_name(*at);
            Some(said(
                Tone::Good,
                match homeward.cargo.is_empty() {
                    true => format!("The ship is at {base}."),
                    false => format!("The ship is at {base}, and its cargo is yours."),
                },
            ))
        }
        (Whereabouts::Adrift(_), Whereabouts::Docked { at }) => Some(said(
            Tone::Plain,
            format!(
                "The tow brought the ship to {}, for half the cargo.",
                words::base_name(*at)
            ),
        )),
        (Whereabouts::Adrift(_), Whereabouts::Voyage(_)) => Some(said(
            Tone::Good,
            "Somebody brought you fuel. You can fly again.",
        )),
        (Whereabouts::Expedition(_), Whereabouts::Docked { .. }) => Some(said(
            Tone::Good,
            "The expedition is back. Press o for its report.",
        )),
        (
            Whereabouts::Docked { .. }
            | Whereabouts::Voyage(_)
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_),
            Whereabouts::Docked { .. }
            | Whereabouts::Voyage(_)
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_),
        ) => None,
    }
}
