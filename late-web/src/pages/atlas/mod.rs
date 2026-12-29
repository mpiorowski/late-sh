//! The atlas on the public web: the map a house of players lights up
//! together, as it stands, and a page for every place somebody named, which
//! is what gets pasted into a chat. The game is `late-ssh/src/app/atlas`; it
//! words and draws what is public and writes it down
//! (`late_core::models::atlas_public`), and this module lays that out and
//! knows no rule of the game. Nothing is written while the game is switched
//! off, and then both pages are a 404 that says so.

use std::collections::HashMap;

use anyhow::Context;
use askama::Template;
use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Utc};
use late_core::models::atlas_public::{
    AtlasInk, AtlasPublic, AtlasPublicCell, AtlasPublicFind, AtlasPublicMark,
    AtlasPublicOutpostState, AtlasPublicPhase, AtlasPublicPicture, AtlasPublicPlace,
    AtlasPublicShips, AtlasPublicSignal, AtlasPublicSite, AtlasPublicSnapshot,
    AtlasPublicVoiceState,
};

use crate::{AppState, error::AppError, metrics, pages::shared::meta};

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/atlas", get(map_handler))
        .route("/atlas/{number}/{site}", get(find_handler))
}

/// The preview card a pasted link unfurls into (`shared/meta.html`), with the
/// site's own picture.
struct Card {
    url: String,
    title: String,
    description: String,
    image: String,
    image_alt: String,
}

impl Card {
    fn new(base: &str, path: &str, title: String, description: String) -> Self {
        let (image, image_alt) = meta::site_image(base);
        Self {
            url: format!("{base}{path}"),
            title,
            description,
            image,
            image_alt,
        }
    }
}

#[derive(Template)]
#[template(path = "pages/atlas/page.html")]
struct MapPage {
    card: Card,
    number: i64,
    opened: String,
    /// What became of it, once it is finished.
    ending: Option<String>,
    written: String,
    tally: Vec<String>,
    rows: Vec<Vec<Sector>>,
    legend: Vec<LegendItem>,
    signal: SignalView,
    sieges: Vec<SiegeItem>,
    outposts: Vec<OutpostItem>,
    finds: Vec<FindItem>,
    /// Finds nobody named yet, in words; `None` for none.
    unnamed: Option<String>,
    log: Vec<LogItem>,
}

/// A sector as drawn: two characters on its ground.
struct Sector {
    ground: Ground,
    text: String,
    link: Option<SectorLink>,
}

struct SectorLink {
    href: String,
    /// The names there.
    title: String,
}

enum Ground {
    /// By the class of the page that colours it.
    Unlit(&'static str),
    /// By its own colours, as a style.
    Lit(String),
}

struct LegendItem {
    sample: Sector,
    words: &'static str,
}

struct SignalView {
    words: String,
    voices: Vec<VoiceItem>,
}

struct VoiceItem {
    name: String,
    state: String,
}

struct SiegeItem {
    at: String,
    bar: String,
    won: String,
    left: String,
}

struct OutpostItem {
    at: String,
    /// The colour of its state.
    class: &'static str,
    state: String,
    /// How far it is paid for, while it does not stand.
    bar: Option<String>,
    built_by: String,
    held_by: String,
}

struct FindItem {
    href: String,
    name: String,
    at: String,
    kind: String,
    finder: String,
}

struct LogItem {
    at: String,
    words: String,
}

#[derive(Template)]
#[template(path = "pages/atlas/find.html")]
struct FindPage {
    card: Card,
    name: String,
    kind: String,
    rarity: String,
    reading: u8,
    at: String,
    finder: String,
    found: String,
    picture: Vec<Vec<PictureCell>>,
}

struct PictureCell {
    ch: char,
    color: String,
}

/// Why there is nothing at an address of the atlas.
enum Missing {
    /// No map was ever written down.
    Atlas,
    /// There is a map, and no such find on it.
    Find,
}

#[derive(Template)]
#[template(path = "pages/atlas/not_found.html")]
struct NotFound {
    heading: &'static str,
    words: &'static str,
    back_href: &'static str,
    back_words: &'static str,
}

impl Missing {
    fn page(self) -> Result<Response, AppError> {
        let page = match self {
            Self::Atlas => NotFound {
                heading: "nothing to see yet",
                words: "the atlas is one dark map that players light up together. nobody has opened one yet.",
                back_href: "/",
                back_words: "back to late.sh",
            },
            Self::Find => NotFound {
                heading: "nothing by that name here",
                words: "nobody has named a place at this address, or it was on an earlier map.",
                back_href: "/atlas",
                back_words: "back to the map",
            },
        };
        Ok((StatusCode::NOT_FOUND, Html(page.render()?)).into_response())
    }
}

#[tracing::instrument(skip(state))]
async fn map_handler(State(state): State<AppState>) -> Result<Response, AppError> {
    metrics::record_page_view("atlas", false);

    let client = state
        .db
        .get()
        .await
        .context("failed to get db client for the atlas")?;
    let Some(atlas) = AtlasPublic::find_open(&**client)
        .await
        .context("failed to load the atlas")?
    else {
        return Missing::Atlas.page();
    };
    let page = map_page(&state.config.public_base_url, atlas, Utc::now());
    Ok(Html(page.render()?).into_response())
}

/// A named find of the open map; any other address is 404. The number is the
/// map's, so a link to a find of one that is over never shows another's.
#[tracing::instrument(skip(state))]
async fn find_handler(
    State(state): State<AppState>,
    Path((number, site)): Path<(String, String)>,
) -> Result<Response, AppError> {
    metrics::record_page_view("atlas_find", false);

    let client = state
        .db
        .get()
        .await
        .context("failed to get db client for an atlas find")?;
    let Some(atlas) = AtlasPublic::find_open(&**client)
        .await
        .context("failed to load the atlas")?
    else {
        return Missing::Atlas.page();
    };
    let Some(site) = parse_site(&site).filter(|_| number == atlas.number.to_string()) else {
        return Missing::Find.page();
    };
    let mut finds = atlas.snapshot.finds.into_iter();
    let Some(find) = finds.find(|find| find.site == site) else {
        return Missing::Find.page();
    };
    let picture = AtlasPublicPicture::find(&**client, atlas.world_id, site)
        .await
        .context("failed to load the picture of an atlas find")?
        .with_context(|| format!("the atlas find {} has no picture", site_path(site)))?;
    let page = find_page(&state.config.public_base_url, atlas.number, find, picture);
    Ok(Html(page.render()?).into_response())
}

// Addresses

fn find_path(number: i64, site: AtlasPublicSite) -> String {
    format!("/atlas/{number}/{}", site_path(site))
}

/// Column, row, and which of the sector's sites: `41-12-0`.
fn site_path(site: AtlasPublicSite) -> String {
    format!("{}-{}-{}", site.at.x, site.at.y, site.slot)
}

fn parse_site(path: &str) -> Option<AtlasPublicSite> {
    let mut parts = path.split('-').map(|part| part.parse::<u8>().ok());
    let site = AtlasPublicSite {
        at: AtlasPublicPlace {
            x: parts.next()??,
            y: parts.next()??,
        },
        slot: parts.next()??,
    };
    parts.next().is_none().then_some(site)
}

// The map's page

fn map_page(base: &str, atlas: AtlasPublic, now: DateTime<Utc>) -> MapPage {
    let AtlasPublic {
        world_id: _,
        number,
        snapshot,
        written_at,
    } = atlas;
    let is_lit = |cell: &&AtlasPublicCell| match cell {
        AtlasPublicCell::Lit { .. } => true,
        AtlasPublicCell::Dark | AtlasPublicCell::Deep | AtlasPublicCell::Scouted => false,
    };
    let lit = snapshot.rows.iter().flatten().filter(is_lit).count();
    let of = snapshot.rows.iter().map(Vec::len).sum::<usize>();
    let named = count(snapshot.finds.len(), "place", "places");
    let mut tally = vec![
        format!("{lit} of {of} sectors lit"),
        format!("{named} named"),
    ];
    tally.extend(ships(snapshot.ships));
    MapPage {
        card: Card::new(
            base,
            "/atlas",
            "The atlas on late.sh".to_string(),
            format!(
                "One dark map that players light up together, in the terminal. {lit} of {of} sectors lit, {named} named."
            ),
        ),
        number,
        opened: day(snapshot.opened_at),
        ending: match snapshot.phase {
            AtlasPublicPhase::Open => None,
            AtlasPublicPhase::Finished { at, next_at } => Some(format!(
                "The Old Signal fell on {} and this map is finished. The next one opens on {}, all of it dark.",
                day(at),
                day(next_at)
            )),
        },
        written: minute(written_at),
        tally,
        rows: sectors(number, &snapshot),
        legend: legend(),
        signal: signal(&snapshot.signal, now),
        sieges: snapshot
            .sieges
            .iter()
            .map(|siege| SiegeItem {
                at: place(siege.at),
                bar: bar(siege.won, siege.needs),
                won: format!("{} of {} wins", siege.won, siege.needs),
                left: left(now, siege.closes_at),
            })
            .collect(),
        outposts: snapshot
            .outposts
            .into_iter()
            .map(|outpost| {
                let (class, state, bar) = match outpost.state {
                    AtlasPublicOutpostState::Standing { level } => ("text-green-400", level, None),
                    AtlasPublicOutpostState::Rising { paid, to_go } => (
                        "text-yellow-500",
                        format!("being built, {paid} of {} salvage", paid + to_go),
                        Some(bar(paid, paid + to_go)),
                    ),
                    AtlasPublicOutpostState::Fallen { paid, to_go } => (
                        "text-red-400",
                        format!(
                            "fallen, {paid} of {} salvage to raise it again",
                            paid + to_go
                        ),
                        Some(bar(paid, paid + to_go)),
                    ),
                };
                OutpostItem {
                    at: place(outpost.at),
                    class,
                    state,
                    bar,
                    built_by: outpost.built_by.join(", "),
                    held_by: outpost.held_by.join(", "),
                }
            })
            .collect(),
        finds: snapshot
            .finds
            .into_iter()
            .map(|find| FindItem {
                href: find_path(number, find.site),
                name: find.name,
                at: place(find.site.at),
                kind: find.kind,
                finder: finder(find.finder),
            })
            .collect(),
        unnamed: match snapshot.unnamed {
            0 => None,
            1 => Some("One more was found and has no name yet.".to_string()),
            n => Some(format!("{n} more were found and have no name yet.")),
        },
        log: snapshot
            .log
            .into_iter()
            .map(|line| LogItem {
                at: minute(line.at),
                words: line.words,
            })
            .collect(),
    }
}

fn ships(ships: AtlasPublicShips) -> Vec<String> {
    let AtlasPublicShips {
        by_hand,
        alone,
        adrift,
    } = ships;
    [
        (by_hand, "out with a captain aboard"),
        (alone, "flying on their own"),
        (adrift, "out of fuel"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, doing)| format!("{} {doing}", count(n as usize, "ship", "ships")))
    .collect()
}

fn signal(signal: &AtlasPublicSignal, now: DateTime<Utc>) -> SignalView {
    let (words, voices) = match signal {
        AtlasPublicSignal::Unfound => (
            "Something is calling from out in the dark. Nobody has reached it yet.".to_string(),
            Vec::new(),
        ),
        AtlasPublicSignal::Singing { voices } => (
            "Found, and four voices guard it. All four have to be silent at once.".to_string(),
            voices
                .iter()
                .map(|voice| VoiceItem {
                    name: voice.name.clone(),
                    state: match voice.state {
                        AtlasPublicVoiceState::Sings { won, needs } => {
                            format!("{won} of {needs} wins")
                        }
                        AtlasPublicVoiceState::Silent { until } => {
                            format!("silent for {}", left(now, until))
                        }
                    },
                })
                .collect(),
        ),
        AtlasPublicSignal::Open { until, won, needs } => (
            format!(
                "Every voice is silent and its heart is open for {}. {won} of {needs} wins.",
                left(now, *until)
            ),
            Vec::new(),
        ),
        AtlasPublicSignal::Fallen { at } => (
            format!("It fell on {}. Nobody has heard it since.", day(*at)),
            Vec::new(),
        ),
    };
    SignalView { words, voices }
}

// The map

fn sectors(number: i64, snapshot: &AtlasPublicSnapshot) -> Vec<Vec<Sector>> {
    let mut names: HashMap<(usize, usize), Vec<&AtlasPublicFind>> = HashMap::new();
    for find in &snapshot.finds {
        let at = (find.site.at.x.into(), find.site.at.y.into());
        names.entry(at).or_default().push(find);
    }
    for finds in names.values_mut() {
        finds.sort_by_key(|find| find.site.slot);
    }
    let sector = |at: (usize, usize), cell: &AtlasPublicCell| {
        let finds = names.get(&at).map_or(&[][..], Vec::as_slice);
        Sector {
            link: finds.first().map(|first| SectorLink {
                href: find_path(number, first.site),
                title: finds
                    .iter()
                    .map(|find| find.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            }),
            ..draw(*cell, !finds.is_empty())
        }
    };
    snapshot
        .rows
        .iter()
        .enumerate()
        .map(|(y, row)| {
            row.iter()
                .enumerate()
                .map(|(x, cell)| sector((x, y), cell))
                .collect()
        })
        .collect()
}

/// A sector with no link on it: what the map and the legend share.
fn draw(cell: AtlasPublicCell, is_named: bool) -> Sector {
    let (ground, text) = match cell {
        AtlasPublicCell::Dark => (Ground::Unlit("dark"), "· ".to_string()),
        AtlasPublicCell::Deep => (Ground::Unlit("deep"), "░ ".to_string()),
        AtlasPublicCell::Scouted => (Ground::Unlit("scouted"), "○ ".to_string()),
        AtlasPublicCell::Lit { glow, stands } => {
            let (stands, over) = match stands {
                Some(AtlasPublicMark::Home) => ('⌂', None),
                Some(AtlasPublicMark::Outpost) => ('▲', None),
                Some(AtlasPublicMark::Besieged) => ('▲', Some('!')),
                Some(AtlasPublicMark::Rising) => ('△', None),
                Some(AtlasPublicMark::Fallen) => ('▽', None),
                Some(AtlasPublicMark::Source) => ('◉', None),
                None => (' ', None),
            };
            let named = is_named.then_some('*');
            let over = over.or(named).unwrap_or(' ');
            (
                Ground::Lit(lit_style(glow.unwrap_or(NO_READING))),
                format!("{stands}{over}"),
            )
        }
    };
    Sector {
        ground,
        text,
        link: None,
    }
}

/// The ground of a lit sector with nothing found in it (`gray-600`).
const NO_READING: AtlasInk = AtlasInk(75, 85, 99);

/// What the legend shows of a glow: one near home, and one near the source.
const FAINT: AtlasInk = AtlasInk(44, 66, 140);
const LOUD: AtlasInk = AtlasInk(246, 178, 62);

fn legend() -> Vec<LegendItem> {
    let lit = |glow, stands| AtlasPublicCell::Lit {
        glow: Some(glow),
        stands,
    };
    let stands = |mark| lit(FAINT, Some(mark));
    [
        (AtlasPublicCell::Dark, false, "dark"),
        (AtlasPublicCell::Deep, false, "dark, past the wall"),
        (AtlasPublicCell::Scouted, false, "visited, still dark"),
        (lit(FAINT, None), false, "lit, a faint signal"),
        (lit(LOUD, None), false, "lit, a loud one"),
        (lit(FAINT, None), true, "named"),
        (stands(AtlasPublicMark::Home), false, "home"),
        (stands(AtlasPublicMark::Outpost), false, "outpost"),
        (stands(AtlasPublicMark::Besieged), false, "under siege"),
        (stands(AtlasPublicMark::Rising), false, "being built"),
        (stands(AtlasPublicMark::Fallen), false, "fallen"),
        (stands(AtlasPublicMark::Source), false, "the source"),
    ]
    .into_iter()
    .map(|(cell, is_named, words)| LegendItem {
        sample: draw(cell, is_named),
        words,
    })
    .collect()
}

/// The ground in its colour, and black or white on it, whichever shows.
fn lit_style(glow: AtlasInk) -> String {
    let AtlasInk(r, g, b) = glow;
    let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
    let ink = match light > 128_000 {
        true => "#000",
        false => "#fff",
    };
    format!("background:{};color:{ink}", hex(glow))
}

fn hex(ink: AtlasInk) -> String {
    let AtlasInk(r, g, b) = ink;
    format!("#{r:02x}{g:02x}{b:02x}")
}

// A find's page

fn find_page(
    base: &str,
    number: i64,
    find: AtlasPublicFind,
    picture: AtlasPublicPicture,
) -> FindPage {
    let at = place(find.site.at);
    let finder = finder(find.finder);
    FindPage {
        card: Card::new(
            base,
            &find_path(number, find.site),
            format!("{}, found by {finder}", find.name),
            format!(
                "{} at {at} on the atlas, the dark map players of late.sh light up together. Found and named by {finder} on {}.",
                opening(&find.kind),
                day(find.found_at)
            ),
        ),
        name: find.name,
        kind: find.kind,
        rarity: find.rarity,
        reading: find.reading,
        at,
        finder,
        found: day(find.found_at),
        picture: picture
            .lines
            .into_iter()
            .map(|line| {
                line.into_iter()
                    .flat_map(|stroke| {
                        let color = hex(stroke.ink);
                        let chars: Vec<char> = stroke.text.chars().collect();
                        chars.into_iter().map(move |ch| PictureCell {
                            ch,
                            color: color.clone(),
                        })
                    })
                    .collect()
            })
            .collect(),
    }
}

// Words

/// As the game calls a player whose account is gone.
fn finder(username: Option<String>) -> String {
    username.unwrap_or_else(|| "someone".to_string())
}

fn place(at: AtlasPublicPlace) -> String {
    format!("{},{}", at.x, at.y)
}

fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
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

/// How far along something is, as the game draws it.
fn bar(done: u32, of: u32) -> String {
    const CELLS: u32 = 16;
    let full = (done.min(of) * CELLS).checked_div(of).unwrap_or(CELLS) as usize;
    format!("{}{}", "█".repeat(full), "░".repeat(CELLS as usize - full))
}

fn day(at: DateTime<Utc>) -> String {
    at.format("%-d %B %Y").to_string()
}

fn minute(at: DateTime<Utc>) -> String {
    at.format("%-d %b %H:%M").to_string()
}

/// How long until `until`, in its two largest units.
fn left(now: DateTime<Utc>, until: DateTime<Utc>) -> String {
    let minutes = (until - now).num_minutes();
    match (minutes / 1440, minutes / 60 % 24, minutes % 60) {
        _ if minutes < 1 => "a moment".to_string(),
        (0, 0, m) => format!("{m}m"),
        (0, h, m) => format!("{h}h {m}m"),
        (d, h, _) => format!("{d}d {h}h"),
    }
}

#[cfg(test)]
mod atlas_test;
