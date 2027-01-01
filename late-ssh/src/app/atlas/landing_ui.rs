//! The atlas' card on the Games hub: what is new for the captain, what the
//! game is, how a trip goes, and the keys. Laid out like the other landings (`door/landing.rs`).

use chrono::{DateTime, Duration, Utc};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use super::base::dock;
use super::base::model::DockOrder;
use super::expedition::Salvage;
use super::house::model::{Deed, WorldPhase};
use super::house::siege::goes_on;
use super::pages::front;
use super::pages::scene::Scene;
use super::ship::captain::Whereabouts;
use super::ui::{sector_name, time_left};
use super::unit::HullPoints;
use super::world::Coord;
use crate::app::common::theme;
use crate::app::door::landing;

const LABEL_PAD: usize = 9;

/// Something a captain should know before they open the atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// Expeditions that are back and not read.
    Reports(usize),
    Adrift {
        tow_at: DateTime<Utc>,
    },
    /// The ship is out by hand, where they left it.
    Out {
        at: Coord,
    },
    Siege {
        at: Coord,
        closes_at: DateTime<Utc>,
    },
    /// What the dark is on tonight, said as the log says it.
    Front(String),
    /// Somebody brought half of it home.
    WreckRecovered {
        by: String,
    },
    /// The house has its fix on the source.
    Fix,
    /// The ship lies at a base with a third of its hull or less: towed in,
    /// or as good as.
    Battered {
        hull: HullPoints,
        whole: HullPoints,
        /// What making it whole costs right now, nothing if today's free
        /// repair is left.
        repair: Salvage,
    },
    Finished {
        next_at: DateTime<Utc>,
    },
}

/// How long a recovered wreck is news, and the fix.
const FRESH: Duration = Duration::days(1);

/// One part in this many of the hull is little enough to be news. A ship that
/// was towed in has that much.
const BATTERED: u16 = 3;

/// What is new for a captain, what they should hurry for first.
pub fn news(scene: &Scene<'_>) -> Vec<News> {
    let now = scene.clock.now;
    let map = &scene.house.map;
    let mut news = Vec::new();
    if let WorldPhase::Closed { next_at, .. } = map.phase {
        news.push(News::Finished { next_at });
    }
    match &scene.captain.whereabouts {
        Whereabouts::Adrift(adrift) => news.push(News::Adrift {
            tow_at: adrift.tow_at,
        }),
        Whereabouts::Voyage(voyage) => news.push(News::Out { at: voyage.at }),
        Whereabouts::Docked { .. } | Whereabouts::Expedition(_) | Whereabouts::Homeward(_) => {}
    }
    if !scene.reports.is_empty() {
        news.push(News::Reports(scene.reports.len()));
    }
    let open = map.sieges.iter().filter(|siege| goes_on(siege, now));
    news.extend(
        open.filter(|siege| !siege.won_by.contains(&scene.me))
            .map(|siege| News::Siege {
                at: siege.at,
                closes_at: siege.closes_at,
            }),
    );
    news.extend(front::in_a_line(scene).map(News::Front));
    let fresh = scene.house.log.iter().filter(|line| now - line.at < FRESH);
    news.extend(fresh.filter_map(|line| match &line.deed {
        Deed::WreckRecovered { owner, .. }
            if *owner == Some(scene.me) && line.captain != Some(scene.me) =>
        {
            let by = line.captain.and_then(|by| scene.house.captains.get(&by));
            Some(News::WreckRecovered {
                by: by.map_or_else(|| "Somebody".to_string(), Clone::clone),
            })
        }
        Deed::FixMade => Some(News::Fix),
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
        | Deed::BearingTaken { .. }
        | Deed::VoiceBeaten { .. }
        | Deed::HeartBeaten
        | Deed::WorldOpened
        | Deed::WentDim { .. }
        | Deed::Lost { .. }
        | Deed::SiegeOpened { .. }
        | Deed::SiegeHeld { .. }
        | Deed::SiegeLost { .. }
        | Deed::VoiceSilenced { .. }
        | Deed::VoiceReturned { .. }
        | Deed::HeartOpened { .. }
        | Deed::HeartShut
        | Deed::HeartFell => None,
    }));
    let ship = &scene.captain.ship;
    let (hull, whole) = (ship.hull, ship.design.spec().hull);
    // No price where there is no repair to be had: with the ship out.
    let repair = dock::price(scene.captain, map, DockOrder::Repair, now.date_naive());
    if let Some(repair) = repair
        && hull.0 <= whole.0.div_ceil(BATTERED)
    {
        news.push(News::Battered {
            hull,
            whole,
            repair,
        });
    }
    news
}

fn news_line(news: &News, now: DateTime<Utc>) -> Line<'static> {
    let (words, color) = match news {
        News::Reports(n) => (
            match n {
                1 => "Your ship is back with a report.".to_string(),
                n => format!("{n} reports to read."),
            },
            theme::SUCCESS(),
        ),
        News::Adrift { tow_at } => (
            format!(
                "Your ship is adrift. A tow takes half the cargo in {}.",
                time_left(now, *tow_at)
            ),
            theme::ERROR(),
        ),
        News::Out { at } => (
            format!("Your ship waits for you at {}.", sector_name(*at)),
            theme::AMBER(),
        ),
        News::Siege { at, closes_at } => (
            format!(
                "Outpost {} is under siege, and you have not fought. {} left.",
                sector_name(*at),
                time_left(now, *closes_at)
            ),
            theme::ERROR(),
        ),
        News::Front(words) => (words.clone(), theme::AMBER()),
        News::WreckRecovered { by } => (
            format!("{by} recovered your wreck. Half of it is in your bank."),
            theme::SUCCESS(),
        ),
        News::Fix => (
            "The house has its fix. The source is on the chart.".to_string(),
            theme::SUCCESS(),
        ),
        News::Battered {
            hull,
            whole,
            repair,
        } => (
            format!(
                "Your hull is at {} of {}. A full repair {}.",
                hull.0,
                whole.0,
                match repair {
                    Salvage(0) => "is free today".to_string(),
                    Salvage(price) => format!("costs {price} salvage"),
                }
            ),
            theme::AMBER(),
        ),
        News::Finished { next_at } => (
            format!(
                "The Old Signal fell. A new map opens in {}.",
                time_left(now, *next_at)
            ),
            theme::SUCCESS(),
        ),
    };
    Line::from(Span::styled(
        format!("  {words}"),
        Style::default().fg(color),
    ))
}

/// Draw the card into `area`, scrolled `scroll` rows: the news over what the
/// game is. Returns how far it could scroll, which the hub clamps input to.
pub fn draw_card(
    frame: &mut Frame,
    area: Rect,
    scroll: u16,
    news: &[News],
    now: DateTime<Utc>,
) -> u16 {
    let [_, inner, _] = Layout::horizontal([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    landing::render_scrolled(
        frame,
        inner,
        Paragraph::new(card_lines(news, now)).wrap(Wrap { trim: false }),
        scroll,
    )
}

fn card_lines(news: &[News], now: DateTime<Utc>) -> Vec<Line<'static>> {
    let stat = |label, words: &str| landing::stat(label, words, LABEL_PAD);
    let hint = |key, words| landing::hint(key, words, LABEL_PAD);
    let mut lines = vec![Line::raw("")];
    lines.extend(logo());
    lines.push(Line::raw(""));
    if !news.is_empty() {
        lines.push(landing::heading("Right now"));
        lines.extend(news.iter().map(|news| news_line(news, now)));
        lines.push(Line::raw(""));
    }
    lines.extend([
        Line::from(Span::styled(
            "One dark map, and the whole house lights it up",
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Fly a small ship into the dark, fight what lives there, and name what you find.",
            Style::default().fg(theme::TEXT_DIM()),
        )),
        Line::raw(""),
        landing::heading("A trip"),
        stat("dock", "mend, refuel, fit guns and parts, hire crew"),
        stat("jump", "a sector at a time; the forecast can be a step out"),
        stat("fight", "a fight stops whenever you want to think"),
        stat("cargo", "nothing in the hold is yours before you dock"),
        stat("away", "or send the ship alone, and read the report later"),
        Line::raw(""),
        landing::heading("The house"),
        stat("shared", "a sector anybody lights is lit for everyone"),
        stat("outposts", "built with everybody's salvage, held together"),
        stat(
            "the dark",
            "it takes ground back at night, where nobody holds it",
        ),
        stat(
            "wrecks",
            "a lost ship leaves its cargo for whoever goes there",
        ),
        stat(
            "signal",
            "it rises toward the source, and something is there",
        ),
        Line::raw(""),
        landing::heading("Launch"),
        landing::action(">", "Enter", "open the atlas", theme::SUCCESS()),
        Line::raw(""),
        landing::heading("Once Inside"),
        hint("Tab", "from page to page"),
        hint("arrows", "pick a row, or a sector (a click works too)"),
        hint("Enter", "do it; the letters of the chart are beside it"),
        hint("o", "read the report of a ship that is back"),
        hint("Esc", "back, then to the hub; the ship stays where it is"),
    ]);
    lines
}

fn logo() -> Vec<Line<'static>> {
    [
        " █████╗ ████████╗██╗      █████╗ ███████╗",
        "██╔══██╗╚══██╔══╝██║     ██╔══██╗██╔════╝",
        "███████║   ██║   ██║     ███████║███████╗",
        "██╔══██║   ██║   ██║     ██╔══██║╚════██║",
        "██║  ██║   ██║   ███████╗██║  ██║███████║",
        "╚═╝  ╚═╝   ╚═╝   ╚══════╝╚═╝  ╚═╝╚══════╝",
    ]
    .into_iter()
    .map(|line| {
        Line::from(Span::styled(
            line,
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        ))
    })
    .collect()
}
