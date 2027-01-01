//! Something that happens in a sector: what is seen, and what a captain can
//! do about it.

use ratatui::{Frame, layout::Rect, text::Line};

use super::dock_ui::ship_side;
use super::lay::{self, Item};
use super::scene::{Place, Scene};
use super::ship_ui::Shown;
use super::state::{Pages, Tab, about, choices};
use super::ui::{Drawn, Spot};
use super::words::{self, Tone, said};
use crate::app::atlas::ui::sector_name;

/// Words are read best no wider than this.
const COLUMN: u16 = 66;
/// A page this wide has room for the ship beside them.
const ROOMY: u16 = 100;

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    pages: &Pages,
    scene: &Scene<'_>,
    drawn: &mut Drawn,
) {
    let Place::Event { voyage, event } = scene.place() else {
        return;
    };
    let side = match area.width >= ROOMY {
        true => ship_side(frame, area, scene, Shown::Theirs(scene.ship())),
        false => Rect {
            x: area.x + 2,
            width: area.width - 4,
            ..area
        },
    };
    let side = Rect {
        width: side.width.min(COLUMN),
        ..side
    };
    let width = usize::from(side.width);
    let spec = event.spec();
    let mut lines = vec![
        Line::default(),
        Line::styled(spec.title, lay::heading()),
        Line::styled(
            format!("at {}", sector_name(voyage.at)),
            lay::style(Tone::Faint),
        ),
        Line::default(),
    ];
    for words in spec.text {
        lines.extend(
            lay::wrap(words, width)
                .into_iter()
                .map(|words| Line::styled(words, lay::style(Tone::Plain))),
        );
    }
    let choices = choices(scene);
    let list_rows = choices.len() as u16;
    let told = (lines.len() as u16).min(side.height.saturating_sub(list_rows + 1));
    let words = Rect {
        height: told,
        ..side
    };
    let first = pages.read_from(about(pages, scene, Tab::Event));
    drawn.reach = lay::read(frame, words, lines, first);
    let items: Vec<Item> = (0..)
        .zip(&choices)
        .map(|(row, choice)| {
            let (tone, wants) = match (choice.lack, choice.needs) {
                (None, None) => (Tone::Plain, said(Tone::Faint, "")),
                // The ship has what it takes, and that is worth knowing.
                (None, Some(needs)) => (
                    Tone::Plain,
                    said(
                        Tone::Good,
                        words::needs(needs).replacen("needs", "you have", 1),
                    ),
                ),
                (Some(lack), _) => (Tone::Faint, said(Tone::Bad, words::lacks(lack))),
            };
            Item::Pick {
                row,
                left: said(tone, choice.label),
                right: wants,
            }
        })
        .collect();
    let list = Rect {
        y: side.y + told + 1,
        height: side.height.saturating_sub(told + 1).min(list_rows),
        ..side
    };
    drawn.spots.extend(
        lay::list(frame, list, &items, pages.choice(scene))
            .into_iter()
            .map(|(at, row)| (at, Spot::Row(row))),
    );
}
