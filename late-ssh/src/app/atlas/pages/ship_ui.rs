//! The ship from above, at rest: every room with its level, the crew where
//! they stand when a fight starts, and under it what all of it is worth.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
};

use super::dock::{self, Readout, Sees};
use super::lay;
use super::scene::Scene;
use super::words::{self, Tone};
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::fight::model::Who;
use crate::app::atlas::ship::blueprint::RoomUse;
use crate::app::atlas::ship::model::Ship;
use crate::app::atlas::ui::count;
use crate::app::atlas::unit::Health;
use crate::app::common::{text_layout, theme};

/// How wide a hull's drawing is.
pub(super) fn columns(design: HullId) -> u16 {
    let art = design.spec().blueprint.art;
    let widest = art.iter().map(|row| text_layout::width(row)).max();
    widest.unwrap_or(0) as u16
}

/// The ship they fly, or a hull they look at with nobody in it.
#[derive(Clone, Copy)]
pub(super) enum Shown<'a> {
    Theirs(&'a Ship),
    Empty(HullId),
}

impl Shown<'_> {
    pub(super) fn design(self) -> HullId {
        match self {
            Shown::Theirs(ship) => ship.design,
            Shown::Empty(design) => design,
        }
    }
}

/// The drawing. Returns how many rows it took.
pub(super) fn draw(frame: &mut Frame, area: Rect, shown: Shown<'_>) -> u16 {
    let blueprint = &shown.design().spec().blueprint;
    let hull = Style::default().fg(theme::TEXT_MUTED());
    let art = blueprint
        .art
        .iter()
        .map(|row| Line::styled(row.to_string(), hull))
        .collect();
    lay::put(frame, area, art);
    for room in blueprint.rooms {
        let floor = usize::from(room.floor.columns);
        let level = match (room.holds, shown) {
            (RoomUse::System(system), Shown::Theirs(ship)) => {
                Some(dock::level(&ship.systems, system).0)
            }
            (RoomUse::System(_), Shown::Empty(_))
            | (RoomUse::Helm | RoomUse::Heart | RoomUse::Plain, _) => None,
        };
        // A name that does not fit is cut to the three letters it has in
        // a fight.
        let named = |columns| match text_layout::width(room.name) <= columns {
            true => room.name.to_string(),
            false => text_layout::clip(room.name, columns.min(3)),
        };
        let name = match level {
            Some(level) => format!("{} {level}", named(floor.saturating_sub(2))),
            None => named(floor),
        };
        let style = match level {
            Some(0) => lay::style(Tone::Faint),
            Some(_) => Style::default().fg(theme::TEXT_BRIGHT()),
            None => lay::style(Tone::Faint),
        };
        cell(frame, area, room.floor.x, room.floor.y, &name, style);
    }
    if let Shown::Theirs(ship) = shown {
        for (room, stood) in posts(ship).into_iter().enumerate() {
            let Some(plan) = blueprint.rooms.get(room) else {
                continue;
            };
            let floor = plan.floor;
            for (column, digit) in (floor.x + 1..floor.x + floor.columns).step_by(2).zip(stood) {
                let style = Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD);
                let row = floor.y + floor.rows - 1;
                cell(frame, area, column, row, &digit.to_string(), style);
            }
        }
    }
    blueprint.art.len() as u16
}

fn cell(frame: &mut Frame, area: Rect, x: u8, y: u8, words: &str, style: Style) {
    let at = Rect {
        x: area.x + u16::from(x),
        y: area.y + u16::from(y),
        width: text_layout::width(words) as u16,
        height: 1,
    };
    lay::put(
        frame,
        at.intersection(area),
        vec![Line::styled(words.to_string(), style)],
    );
}

/// By room, the numbers the crew there answer to in a fight.
fn posts(ship: &Ship) -> Vec<Vec<usize>> {
    let fight = dock::at_stations(ship);
    let rooms = ship.design.spec().blueprint.rooms;
    rooms
        .iter()
        .map(|room| {
            (fight.captain.people.iter())
                .filter(|person| room.floor.contains(person.at))
                .filter_map(|person| match &person.who {
                    Who::Crew { id, .. } => ship.crew.iter().position(|hand| hand.id == *id),
                    Who::Mote => None,
                })
                .map(|number| number + 1)
                .collect()
        })
        .collect()
}

/// Under the drawing: who the numbers are, then what the ship can do.
pub(super) fn about(scene: &Scene<'_>, width: usize) -> Vec<Line<'static>> {
    let ship = scene.ship();
    let mut lines = Vec::new();
    for (number, hand) in (1..).zip(&ship.crew) {
        let mut spans = vec![
            Span::styled(format!("{number} "), lay::heading()),
            Span::styled(text_layout::fit(&hand.name.0, 9), lay::style(Tone::Plain)),
            Span::raw(" "),
        ];
        spans.extend(lay::bar(hand.health.0.into(), Health::FULL.0.into(), 6));
        spans.push(Span::styled(
            format!(" {}", words::known_for(&hand.skills)),
            lay::style(Tone::Faint),
        ));
        lines.push(Line::from(text_layout::clip_spans(spans, width)));
    }
    let Readout {
        power,
        wants,
        layers,
        dodge,
        sees,
        guns,
        guns_fed,
        tank: _,
        hold,
    } = dock::readout(ship);
    let fact = |label: &str, words: String, tone| {
        Line::from(vec![
            Span::styled(format!("{label:<8}"), lay::style(Tone::Faint)),
            Span::styled(
                text_layout::ellipsize(&words, width.saturating_sub(8)),
                lay::style(tone),
            ),
        ])
    };
    lines.push(Line::default());
    lines.push(Line::styled("As a fight starts", lay::heading()));
    lines.push(match wants > power {
        true => fact(
            "power",
            format!("{power}, and {wants} would be used"),
            Tone::Plain,
        ),
        false => fact("power", format!("{power}, enough for all"), Tone::Good),
    });
    lines.push(fact(
        "shields",
        match layers {
            0 => "none".to_string(),
            n => count(n.into(), "layer", "layers"),
        },
        Tone::Plain,
    ));
    lines.push(fact("dodge", format!("{}%", dodge.0), Tone::Plain));
    lines.push(fact(
        "scanner",
        match sees {
            Sees::Shape => "no power yet".to_string(),
            Sees::Parts | Sees::Guns | Sees::All => format!("shows {}", sees.words()),
        },
        Tone::Plain,
    ));
    lines.push(fact(
        "guns",
        format!(
            "{guns_fed} of {guns} fed, {}",
            count(ship.spikes.0.into(), "spike", "spikes")
        ),
        match guns_fed < guns {
            true => Tone::Bad,
            false => Tone::Plain,
        },
    ));
    lines.push(fact(
        "hold",
        format!(
            "{} salvage, {}",
            hold.salvage.0,
            count(hold.items.into(), "thing", "things")
        ),
        Tone::Plain,
    ));
    lines
}
