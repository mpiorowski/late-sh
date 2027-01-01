//! The chart: the map as far as the house knows it, with the ship on it,
//! and beside it the sector under the cursor and what there is to do.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
};

use super::chart::{self, Offer};
use super::house::trip_at;
use super::lay;
use super::scene::{Place, Scene, jumps};
use super::state::{Pages, Tab, about};
use super::ui::Drawn;
use super::words::Tone;
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::expedition::Survey;
use crate::app::atlas::map_ui::{self, Cell, Mark, danger_mark, ink_on};
use crate::app::atlas::service::rows::Trip;
use crate::app::atlas::ui::heat;
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::model::{Encounter, Holds, Known};
use crate::app::atlas::world::{Coord, Danger, HOME};
use crate::app::common::{text_layout, theme};

const PANEL_COLS: u16 = 34;
const PANEL_COLS_ROOMY: u16 = 44;
const ROOMY: u16 = 110;

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    pages: &Pages,
    scene: &Scene<'_>,
    drawn: &mut Drawn,
) {
    let cursor = pages.cursor(scene);
    let panel = match area.width >= ROOMY {
        true => PANEL_COLS_ROOMY,
        false => PANEL_COLS,
    };
    let map = Rect {
        width: area.width - panel,
        ..area
    };
    let side = Rect {
        x: map.x + map.width,
        width: panel,
        ..area
    };
    let known = Marks::of(scene);
    drawn.map = Some(map_ui::paint(
        frame,
        map,
        cursor,
        known.legend(usize::from(map.width)),
        |at| known.cell(scene, at),
    ));
    lay::rule_down(frame, side);
    let words = Rect {
        x: side.x + 2,
        width: side.width - 2,
        ..side
    };
    let width = usize::from(words.width);
    let height = usize::from(words.height);
    let offers = offers(&chart::offers(scene, cursor), width);
    let card = lay::lines(&chart::card(scene, cursor), width);
    // What can be done is worth more than the last of what is known.
    let room = height.saturating_sub(offers.len() + 1);
    let above = Rect {
        height: card.len().min(room) as u16,
        ..words
    };
    let first = pages.read_from(about(pages, scene, Tab::Chart));
    drawn.reach = lay::read(frame, above, card, first);
    let below = Rect {
        y: words.y + above.height + 1,
        height: words.height.saturating_sub(above.height + 1),
        ..words
    };
    lay::put(frame, below, offers);
}

/// The keys of the place, each with what it does and takes. One that would
/// be refused says why.
fn offers(offers: &[Offer], width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for offer in offers {
        let key = match offer.refused {
            None => lay::heading(),
            Some(_) => lay::style(Tone::Faint),
        };
        let tone = match offer.refused {
            None => Tone::Plain,
            Some(_) => Tone::Faint,
        };
        let under = match &offer.refused {
            Some(refused) => refused.clone(),
            None => offer.cost.clone(),
        };
        let room = width.saturating_sub(2);
        let fits = text_layout::width(&offer.words) + text_layout::width(&under) + 2 <= room;
        let mut words = lay::wrap(&offer.words, room).into_iter();
        let first = words.next().unwrap_or_default();
        let mut line = vec![
            Span::styled(format!("{} ", offer.act.key()), key),
            Span::styled(first.clone(), lay::style(tone)),
        ];
        let price = match offer.refused {
            None => Tone::Plain,
            Some(_) => Tone::Bad,
        };
        if fits && !under.is_empty() {
            let air = room - text_layout::width(&first) - text_layout::width(&under);
            line.push(Span::raw(" ".repeat(air)));
            line.push(Span::styled(under.clone(), lay::style(price)));
        }
        lines.push(Line::from(line));
        let more = |words: String, tone| Line::styled(format!("  {words}"), lay::style(tone));
        lines.extend(words.map(|words| more(words, tone)));
        if !fits && !under.is_empty() {
            lines.extend(
                lay::wrap(&under, room)
                    .into_iter()
                    .map(|words| more(words, price)),
            );
        }
    }
    lines
}

/// A hunt, in a sector that is lit.
const HUNT: char = '◆';

/// What is looked up for every sector, gathered once a frame.
struct Marks {
    source: Option<Coord>,
    ship: Coord,
    /// Whether the eight around the ship are a jump away.
    is_out: bool,
    /// What moves over a sector, or lies in it.
    over: HashMap<Coord, Mark>,
    sieges: HashSet<Coord>,
    /// Their own that are still to be won.
    hunts: HashSet<Coord>,
    /// The marks of what is built, and of what is scouted.
    built: HashSet<char>,
    scouted: HashSet<char>,
}

impl Marks {
    fn of(scene: &Scene<'_>) -> Marks {
        let map = scene.map();
        let mut over = HashMap::new();
        for at in scene.house.memorials.keys() {
            over.insert(*at, ('+', theme::TEXT_MUTED()));
        }
        for (at, finds) in &scene.house.finds {
            if finds.iter().any(|find| find.name.is_some()) {
                over.insert(*at, ('*', theme::TEXT()));
            }
        }
        for owned in &map.wrecks {
            over.insert(owned.wreck.at, ('%', theme::AMBER()));
        }
        for ship in scene.house.out.iter().filter(|out| out.captain != scene.me) {
            let mark = match &ship.trip {
                Trip::Adrift { .. } => ('o', theme::ERROR()),
                Trip::ByHand { .. } => ('›', theme::CHAT_AUTHOR()),
                Trip::Expedition { .. } | Trip::Homeward { .. } => ('›', theme::TEXT_DIM()),
            };
            over.insert(flown(&ship.trip, scene.clock.now), mark);
        }
        let ship = match scene.place() {
            Place::Expedition(flown) => {
                over.insert(flown.target, ('x', theme::AMBER_GLOW()));
                part_way(
                    flown.from,
                    flown.target,
                    flown.left_at,
                    flown.lands_at,
                    scene.clock.now,
                )
            }
            Place::Homeward(home) => part_way(
                home.from,
                home.to,
                home.left_at,
                home.lands_at,
                scene.clock.now,
            ),
            Place::Dock { at } => at,
            Place::Event { voyage, .. } | Place::Fight { voyage } | Place::Out(voyage) => voyage.at,
            Place::Adrift(adrift) => adrift.voyage.at,
        };
        over.insert(ship, ('@', theme::AMBER_GLOW()));
        Marks {
            source: scene.source(),
            ship,
            is_out: matches!(scene.place(), Place::Out(_)),
            over,
            sieges: map
                .sieges
                .iter()
                .filter(|siege| scene.siege(siege.at).is_some())
                .map(|siege| siege.at)
                .collect(),
            hunts: scene
                .hunts()
                .into_iter()
                .filter(|hunt| !hunt.done)
                .map(|hunt| hunt.at)
                .collect(),
            built: map
                .outposts
                .iter()
                .map(|outpost| built(outpost.state).0)
                .collect(),
            scouted: Coord::all()
                .filter(|at| map.chart.survey(*at) == Survey::Scouted)
                .filter_map(|at| match encounter::known(map, at) {
                    Known::Scouted(holds) => Some(scouted(holds).0),
                    Known::Dark { .. } | Known::Lit { .. } => None,
                })
                .collect(),
        }
    }

    fn cell(&self, scene: &Scene<'_>, at: Coord) -> Cell {
        let none: Mark = (' ', theme::TEXT());
        let map = scene.map();
        let beside = self.is_out && jumps(self.ship, at) == 1;
        let reach = beside.then(theme::BG_HIGHLIGHT);
        let mut right = self.over.get(&at).copied().unwrap_or(none);
        // It stops whoever flies there before anything else does.
        if self.hunts.contains(&at) {
            let fill = theme::ERROR();
            return Cell {
                fill: Some(fill),
                left: (HUNT, ink_on(fill)),
                right: (right.0, ink_on(fill)),
            };
        }
        if self.sieges.contains(&at) {
            right = ('!', theme::ERROR());
        }
        if at == HOME {
            return Cell {
                fill: reach,
                left: ('⌂', theme::AMBER()),
                right,
            };
        }
        let built = scene.outpost(at).map(built);
        let source = (self.source == Some(at)).then_some(('◉', theme::ERROR()));
        match encounter::known(map, at) {
            Known::Lit { lock } => {
                let loudest = scene.finds(at).iter().map(|find| find.site.signal).max();
                let fill = match loudest {
                    Some(signal) => heat(signal),
                    None => theme::BORDER_DIM(),
                };
                let lock = lock.map(|_| ('#', theme::TEXT()));
                let left = source.or(built).or(lock).unwrap_or(none);
                let ink = ink_on(fill);
                Cell {
                    fill: Some(fill),
                    left: (left.0, ink),
                    right: (right.0, ink),
                }
            }
            Known::Scouted(holds) => Cell {
                fill: reach,
                left: source.unwrap_or_else(|| scouted(holds)),
                right,
            },
            Known::Dark { forecast, .. } => {
                let near_light = beside || at.neighbours().any(|near| map.chart.is_lit(near));
                if at.is_deep() && !near_light {
                    let [left, snow] = map_ui::snow(at).map(|ch| (ch, theme::TEXT_FAINT()));
                    let right = match right.0 {
                        ' ' => snow,
                        _ => right,
                    };
                    return Cell {
                        fill: None,
                        left,
                        right,
                    };
                }
                let ink = match (near_light, forecast) {
                    (true, Danger::Quiet) => theme::TEXT(),
                    (true, Danger::Rough) => theme::AMBER(),
                    (true, Danger::Storm) => theme::ERROR(),
                    (false, _) => theme::TEXT_FAINT(),
                };
                Cell {
                    fill: reach,
                    left: (danger_mark(forecast), ink),
                    right,
                }
            }
        }
    }

    /// What the marks on the map are, on as many rows as they take. Those
    /// that are nowhere on it are left out.
    fn legend(&self, width: usize) -> Vec<Line<'static>> {
        let over = |mark: char| self.over.values().any(|(over, _)| *over == mark);
        let built = |mark: char| self.built.contains(&mark);
        let scouted = |mark: char| self.scouted.contains(&mark);
        let marks = [
            ('@', theme::AMBER_GLOW(), "you", true),
            (HUNT, theme::ERROR(), "hunt", !self.hunts.is_empty()),
            ('·', theme::TEXT(), "quiet", true),
            ('~', theme::AMBER(), "rough", true),
            ('!', theme::ERROR(), "storm", true),
            ('!', theme::ERROR(), "siege", !self.sieges.is_empty()),
            ('&', theme::ERROR(), "nest", scouted('&')),
            ('?', theme::AMBER_GLOW(), "event", scouted('?')),
            ('-', theme::SUCCESS(), "still", scouted('-')),
            ('◉', theme::ERROR(), "source", self.source.is_some()),
            ('#', theme::TEXT(), "lock", true),
            ('⌂', theme::AMBER(), "home", true),
            ('▲', theme::SUCCESS(), "base", built('▲')),
            ('△', theme::SUCCESS(), "rising", built('△')),
            ('▽', theme::ERROR(), "fallen", built('▽')),
            ('%', theme::AMBER(), "wreck", over('%')),
            ('o', theme::ERROR(), "adrift", over('o')),
            ('›', theme::CHAT_AUTHOR(), "ship", over('›')),
            ('x', theme::AMBER_GLOW(), "sent to", over('x')),
            ('*', theme::TEXT(), "named", over('*')),
            ('+', theme::TEXT_MUTED(), "grave", over('+')),
        ];
        let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
        let mut used = 0;
        for (mark, ink, words, _) in marks.into_iter().filter(|(.., is_on)| *is_on) {
            let wants = words.len() + 2;
            if used + wants > width {
                rows.push(Vec::new());
                used = 0;
            }
            used += wants + 2;
            let mark = Span::styled(
                mark.to_string(),
                Style::default().fg(ink).add_modifier(Modifier::BOLD),
            );
            let words = Span::styled(
                format!(" {words}  "),
                Style::default().fg(theme::TEXT_DIM()),
            );
            rows.last_mut()
                .expect("there is a first row")
                .extend([mark, words]);
        }
        rows.into_iter().map(Line::from).collect()
    }
}

fn built(state: OutpostState) -> Mark {
    match state {
        OutpostState::Standing { .. } => ('▲', theme::SUCCESS()),
        OutpostState::Rising { .. } => ('△', theme::SUCCESS()),
        OutpostState::Fallen { .. } => ('▽', theme::ERROR()),
    }
}

fn scouted(holds: Holds) -> Mark {
    match holds.encounter {
        Encounter::Nest(_) => ('&', theme::ERROR()),
        Encounter::Event(_) => ('?', theme::AMBER_GLOW()),
        Encounter::Still => ('-', theme::SUCCESS()),
        Encounter::OldSignal => ('◉', theme::ERROR()),
    }
}

/// Where a ship is now.
fn flown(trip: &Trip, now: DateTime<Utc>) -> Coord {
    match trip {
        Trip::ByHand { .. } | Trip::Adrift { .. } => trip_at(trip),
        Trip::Expedition {
            from,
            target: to,
            left_at,
            lands_at,
        }
        | Trip::Homeward {
            from,
            to,
            left_at,
            lands_at,
        } => part_way(*from, *to, *left_at, *lands_at, now),
    }
}

fn part_way(
    from: Coord,
    to: Coord,
    left_at: DateTime<Utc>,
    lands_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Coord {
    let whole = (lands_at - left_at).num_seconds().max(1) as f64;
    let gone = (now - left_at).num_seconds() as f64;
    map_ui::between(from, to, (gone / whole).clamp(0.0, 1.0))
}
