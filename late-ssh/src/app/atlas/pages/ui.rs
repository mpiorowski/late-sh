//! The pages on screen: which there are and where the ship is, the ship's
//! gauges, the page that is on, and what is up over it.

use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
};

use super::chart::way_words;
use super::input::hints;
use super::scene::{Place, Scene};
use super::state::{Pages, Tab, tabs};
use super::words::{self, Tone};
use super::{box_ui, chart_ui, dock_ui, event_ui, house_ui, lay};
use crate::app::atlas::base::stowage;
use crate::app::atlas::ui::{MapGrid, draw_keys, sector_name, time_left};
use crate::app::atlas::unit::Health;
use crate::app::common::primitives::draw_too_small;
use crate::app::common::{text_layout, theme};

/// The least the pages are drawn in. An 80 by 24 terminal leaves 78 by 22.
const MIN_WIDTH: u16 = 76;
const MIN_HEIGHT: u16 = 20;
/// A page this wide has bars for its gauges.
const ROOMY: u16 = 100;
/// The pages, the gauges and a rule over the page; what was said and the
/// keys under it.
const HEAD_ROWS: u16 = 3;
const FOOT_ROWS: u16 = 2;

/// Where everything landed, for the mouse.
#[derive(Default)]
pub struct Drawn {
    pub(super) map: Option<MapGrid>,
    pub(super) spots: Vec<(Rect, Spot)>,
    /// How far the words of the page, or of what is up over it, go on.
    pub(super) reach: lay::Reach,
}

/// Something a click can pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Tab(Tab),
    Row(usize),
}

impl Drawn {
    pub(super) fn spot_at(&self, x: u16, y: u16) -> Option<Spot> {
        self.spots
            .iter()
            .find(|(area, _)| area.contains((x, y).into()))
            .map(|(_, spot)| *spot)
    }
}

/// The page that is on. In a fight only what is still being read is drawn,
/// and nothing where nothing is. `web_url` is the site's own address, for the
/// card of a find.
pub fn draw(
    frame: &mut Frame,
    area: Rect,
    pages: &Pages,
    scene: &Scene<'_>,
    web_url: &str,
) -> Drawn {
    let mut drawn = Drawn::default();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        draw_too_small(frame, area, "The atlas", MIN_WIDTH, MIN_HEIGHT);
        return drawn;
    }
    let keys = hints(pages, scene);
    if let Some(tab) = pages.tab(scene) {
        header(frame, area, tab, scene, &mut drawn);
        gauges(
            frame,
            Rect {
                y: area.y + 1,
                height: 1,
                ..area
            },
            scene,
        );
        lay::rule_across(
            frame,
            Rect {
                y: area.y + 2,
                ..area
            },
        );
        let body = Rect {
            y: area.y + HEAD_ROWS,
            height: area.height - HEAD_ROWS - FOOT_ROWS,
            ..area
        };
        page(frame, body, tab, pages, scene, &mut drawn);
        let notice = Rect {
            y: area.y + area.height - FOOT_ROWS,
            height: 1,
            ..area
        };
        if let Some(said) = &pages.notice {
            let words = text_layout::ellipsize(&said.words, usize::from(area.width));
            lay::put(
                frame,
                notice,
                vec![Line::styled(words, lay::style(said.tone))],
            );
        }
        if pages.over.is_none() {
            draw_keys(frame, area, area.height - 1, &keys);
        }
    }
    if let Some(over) = &pages.over {
        box_ui::draw(
            frame,
            area,
            (pages, over),
            scene,
            web_url,
            &keys,
            &mut drawn,
        );
    }
    drawn
}

fn page(
    frame: &mut Frame,
    area: Rect,
    tab: Tab,
    pages: &Pages,
    scene: &Scene<'_>,
    drawn: &mut Drawn,
) {
    match (tab, tab.bench()) {
        (Tab::Ship | Tab::Fitting | Tab::Store | Tab::Crew, bench) => {
            if let Some(bench) = bench {
                dock_ui::draw(frame, area, pages, scene, (tab, bench), drawn);
            }
        }
        (Tab::Event, _) => event_ui::draw(frame, area, pages, scene, drawn),
        (Tab::Chart, _) => chart_ui::draw(frame, area, pages, scene, drawn),
        (Tab::House, _) => house_ui::draw(frame, area, pages, scene, drawn),
        (Tab::Log, _) => house_ui::log(frame, area, pages, scene),
        (Tab::End, _) => house_ui::end(frame, area, pages, scene),
    }
}

/// The pages at the left, where the ship is and the bank at the right.
fn header(frame: &mut Frame, area: Rect, on: Tab, scene: &Scene<'_>, drawn: &mut Drawn) {
    let mut x = area.x;
    let mut spans = Vec::new();
    for tab in tabs(scene) {
        let words = format!(" {} ", tab.title());
        let width = words.len() as u16;
        let at = Rect {
            x,
            width,
            height: 1,
            ..area
        };
        drawn.spots.push((at, Spot::Tab(*tab)));
        x += width;
        spans.push(match *tab == on {
            true => Span::styled(words, theme::punch_through(theme::AMBER())),
            false => Span::styled(words, lay::style(Tone::Faint)),
        });
    }
    let row = Rect { height: 1, ..area };
    lay::put(frame, row, vec![Line::from(spans)]);
    let bank = format!("bank {}", scene.captain.bank.0);
    let room = usize::from(area.x + area.width - x).saturating_sub(bank.len() + 4);
    let place = text_layout::ellipsize(&place_words(scene), room);
    let right = Line::from(vec![
        Span::styled(place, lay::style(Tone::Plain)),
        Span::raw("  "),
        Span::styled(bank, lay::heading()),
    ])
    .right_aligned();
    lay::put(
        frame,
        Rect {
            x,
            width: area.x + area.width - x,
            ..row
        },
        vec![right],
    );
}

/// Where the ship is, in a few words.
fn place_words(scene: &Scene<'_>) -> String {
    let left = |at| time_left(scene.clock.now, at);
    match scene.place() {
        Place::Dock { at } => format!("docked at {}", words::base_name(at)),
        Place::Event { voyage, .. } | Place::Fight { voyage } | Place::Out(voyage) => {
            format!("out at {}", sector_name(voyage.at))
        }
        Place::Expedition(flown) => format!("back in {}", left(flown.lands_at)),
        Place::Homeward(homeward) => format!("home in {}", left(homeward.lands_at)),
        Place::Adrift(adrift) => format!("adrift, tow in {}", left(adrift.tow_at)),
    }
}

/// What a trip runs out of, on one row; the last of them go first where
/// there is no room.
fn gauges(frame: &mut Frame, area: Rect, scene: &Scene<'_>) {
    let ship = scene.ship();
    let spec = ship.design.spec();
    let plain = lay::style(Tone::Plain);
    let label = |words: &str| Span::styled(format!("{words} "), lay::style(Tone::Faint));
    let mut parts: Vec<Vec<Span<'static>>> = Vec::new();

    let gauge = |name: &str, now: u32, whole: u32, cells: usize| {
        let [full, empty] = lay::bar(now, whole, cells);
        let mut spans = vec![label(name)];
        match area.width >= ROOMY {
            true => spans.extend([full, empty, Span::styled(format!(" {now}/{whole}"), plain)]),
            // The colour of the bar has to do.
            false => spans.push(Span::styled(format!("{now}/{whole}"), full.style)),
        }
        spans
    };
    parts.push(gauge("hull", ship.hull.0.into(), spec.hull.0.into(), 10));

    let tank = stowage::tank_size(ship);
    parts.push(gauge("fuel", ship.tank.0.into(), tank.0.into(), 8));

    if let Some(cargo) = scene.cargo() {
        let things = match cargo.items.len() {
            0 => String::new(),
            n => format!(" +{n}"),
        };
        parts.push(vec![
            label("at risk"),
            Span::styled(
                format!("{}/{}{things}", cargo.salvage.0, spec.hold.salvage.0),
                match cargo.is_empty() {
                    true => plain,
                    false => lay::heading(),
                },
            ),
        ]);
    }
    if let Some(way) = way_words(scene) {
        parts.push(vec![Span::styled(way.words, lay::style(way.tone))]);
    }
    let hurt: Vec<String> = ship
        .crew
        .iter()
        .filter(|hand| hand.health < Health::FULL)
        .map(|hand| format!("{} {}", hand.name.0, hand.health.0))
        .collect();
    parts.push(match hurt.is_empty() {
        true => vec![
            label("crew"),
            Span::styled(format!("{} well", ship.crew.len()), plain),
        ],
        false => vec![
            label("hurt"),
            Span::styled(hurt.join(", "), lay::style(Tone::Bad)),
        ],
    });

    let mut line = vec![Span::raw(" ")];
    for part in parts {
        let used: usize = line.iter().map(Span::width).sum();
        let wants: usize = part.iter().map(Span::width).sum();
        if used + wants > usize::from(area.width) {
            continue;
        }
        line.extend(part);
        line.push(Span::raw("   "));
    }
    lay::put(frame, area, vec![Line::from(line)]);
}
