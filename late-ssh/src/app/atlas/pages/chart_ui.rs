//! The chart: the map as far as the house knows it, with the ship on it,
//! and beside it the sector under the cursor and what there is to do.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

use super::chart::{self, Offer};
use super::house::{self, trip_at};
use super::lay;
use super::scene::{Place, Scene, jumps};
use super::state::{Pages, Tab, about};
use super::ui::Drawn;
use super::words::{Said, Tone};
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::expedition::Survey;
use crate::app::atlas::map_ui::{self, Cell, Mark, danger_mark, ink_on};
use crate::app::atlas::service::rows::Trip;
use crate::app::atlas::ui::heat;
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::model::{Encounter, Holds, Known};
use crate::app::atlas::voyage::rumour::Ring;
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
    let mut offers = offers(&chart::offers(scene, cursor), width);
    let card = lay::lines(&chart::card(scene, cursor), width);
    // What can be done is worth more than the last of what is known.
    let room = height.saturating_sub(offers.len() + 1);
    let first = pages.read_from(about(pages, scene, Tab::Chart));
    // The card needs two rows at the least: a line, and the key for the rest.
    // Without them all of it is read in one, what can be done first.
    if room < card.len().min(2) {
        offers.push(Line::default());
        offers.extend(card);
        drawn.reach = lay::read(frame, words, offers, first);
        return;
    }
    let above = Rect {
        height: card.len().min(room) as u16,
        ..words
    };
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
/// Lit, with the dark on it: half a light.
const DIM: char = '◐';
/// It was lit, and the dark has it: none.
const TAKEN: char = '∅';
/// Somebody keeps a counter there.
const STATION: char = '$';
/// The edge of a ring: somewhere in here is a station.
const RING: char = '°';
/// How far the fill of a dim sector is on its way to the dark.
const DIMMED: f32 = 0.6;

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
    /// The edges of the captain's rings.
    ringed: HashSet<Coord>,
    is_any_dim: bool,
    is_any_taken: bool,
    /// How far the house is with finding the source.
    bearings: Option<Said>,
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
        for station in scene.stations() {
            over.insert(station.at, (STATION, theme::AMBER_GLOW()));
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
                    Known::Dark { .. } | Known::Lit { .. } | Known::Taken(_) => None,
                })
                .collect(),
            ringed: scene.rings().into_iter().flat_map(edge).collect(),
            is_any_dim: Coord::all().any(|at| map.chart.is_dim(at)),
            is_any_taken: Coord::all().any(|at| match map.chart.survey(at) {
                Survey::Taken { .. } => true,
                Survey::Dark | Survey::Scouted | Survey::Lit { .. } => false,
            }),
            bearings: house::bearings(scene),
        }
    }

    fn cell(&self, scene: &Scene<'_>, at: Coord) -> Cell {
        let none: Mark = match self.ringed.contains(&at) {
            true => (RING, theme::AMBER_GLOW()),
            false => (' ', theme::TEXT()),
        };
        let map = scene.map();
        let beside = self.is_out && jumps(self.ship, at) == 1;
        let reach = beside.then(theme::BG_HIGHLIGHT);
        let mut right = self.over.get(&at).copied().unwrap_or(none);
        // It stops whoever flies there before anything else does.
        if self.hunts.contains(&at) {
            let fill = theme::ERROR();
            let right = match (right.0, map.chart.is_dim(at)) {
                (' ' | RING, true) => DIM,
                (over, _) => over,
            };
            return Cell {
                fill: Some(fill),
                left: (HUNT, ink_on(fill)),
                right: (right, ink_on(fill)),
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
            Known::Lit { lock, shade } => {
                let loudest = scene.finds(at).iter().map(|find| find.site.signal).max();
                let fill = match loudest {
                    Some(signal) => heat(signal),
                    None => theme::BORDER_DIM(),
                };
                let (fill, dim) = match shade {
                    Some(_) => (dimmed(fill), Some((DIM, theme::AMBER()))),
                    None => (fill, None),
                };
                let ink = ink_on(fill);
                let on_fill = |(mark, _): Mark| (mark, ink);
                let lock = lock.map(|_| ('#', ink));
                let left = source.or(built).map(on_fill).or(dim).or(lock);
                Cell {
                    fill: Some(fill),
                    left: left.unwrap_or((' ', ink)),
                    right: on_fill(right),
                }
            }
            Known::Scouted(holds) => Cell {
                fill: reach,
                left: source.unwrap_or_else(|| scouted(holds)),
                right,
            },
            Known::Taken(_) => Cell {
                fill: reach,
                left: (TAKEN, theme::ERROR()),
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

    /// What the marks on the map are, on as many rows as they take, and the
    /// bearings after them. Marks that are nowhere on it are left out.
    fn legend(&self, width: usize) -> Vec<Line<'static>> {
        let over = |mark: char| self.over.values().any(|(over, _)| *over == mark);
        let built = |mark: char| self.built.contains(&mark);
        let scouted = |mark: char| self.scouted.contains(&mark);
        let marks = [
            ('@', theme::AMBER_GLOW(), "you", true),
            (HUNT, theme::ERROR(), "hunt", !self.hunts.is_empty()),
            (DIM, theme::AMBER(), "dim", self.is_any_dim),
            (TAKEN, theme::ERROR(), "lost", self.is_any_taken),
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
            (STATION, theme::AMBER_GLOW(), "station", over(STATION)),
            (
                RING,
                theme::AMBER_GLOW(),
                "heard of",
                !self.ringed.is_empty(),
            ),
            ('+', theme::TEXT_MUTED(), "grave", over('+')),
        ];
        let marks = marks.into_iter().filter(|(.., is_on)| *is_on);
        let marks = marks.map(|(mark, ink, words, _)| {
            vec![
                Span::styled(
                    mark.to_string(),
                    Style::default().fg(ink).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!(" {words}"), Style::default().fg(theme::TEXT_DIM())),
            ]
        });
        let bearings = self.bearings.iter();
        let bearings =
            bearings.map(|said| vec![Span::styled(said.words.clone(), lay::style(said.tone))]);
        let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
        let mut used = 0;
        for item in marks.chain(bearings) {
            let wants: usize = item.iter().map(Span::width).sum();
            if used + wants > width {
                rows.push(Vec::new());
                used = 0;
            }
            used += wants + 2;
            let row = rows.last_mut().expect("there is a first row");
            row.extend(item);
            row.push(Span::raw("  "));
        }
        rows.into_iter().map(Line::from).collect()
    }
}

/// The outermost sectors of a ring, or the one there is.
fn edge(ring: Ring) -> Vec<Coord> {
    let is_in = |x: i32, y: i32| Coord::new(x, y).is_some_and(|at| ring.holds(at));
    Coord::all()
        .filter(|at| ring.holds(*at))
        .filter(|at| {
            let (x, y) = (i32::from(at.x()), i32::from(at.y()));
            let beside = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
            !beside.into_iter().all(|(x, y)| is_in(x, y))
        })
        .collect()
}

/// The fill of a sector with the dark on it. A terminal that keeps its own
/// background cannot say what that is, and black stands in for it.
fn dimmed(fill: Color) -> Color {
    let dark = match theme::BG_CANVAS() {
        Color::Reset => Color::Rgb(0, 0, 0),
        canvas => canvas,
    };
    theme::blend_toward(fill, dark, DIMMED)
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
