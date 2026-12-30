//! Something that happens in a sector: what is seen, and what a captain can
//! do about it.

use ratatui::{Frame, layout::Rect, text::Line};

use super::dock_ui::ship_side;
use super::lay::{self, Item};
use super::scene::{Place, Scene};
use super::ship_ui::Shown;
use super::state::{Choosable, Pages, Tab, about, choices};
use super::ui::{Drawn, Spot};
use super::words::{self, Said, Tone, said};
use crate::app::atlas::ui::sector_name;
use crate::app::atlas::voyage::event::Lack;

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
        .map(|(row, choice)| Item::Pick {
            row,
            left: said(
                match choice.lack {
                    None => Tone::Plain,
                    Some(_) => Tone::Faint,
                },
                choice.label,
            ),
            right: beside(choice),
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

/// What stands beside a choice: its price if that is sure, then what it wants
/// of the ship. The price is first, since a narrow page cuts the end.
fn beside(choice: &Choosable) -> Said {
    let price = words::sure_price(choice.outcomes);
    let (tone, price, wants) = match (choice.lack, choice.needs) {
        (None, None) => (Tone::Plain, price, None),
        // The ship has what it takes, and that is worth knowing.
        (None, Some(needs)) => (
            Tone::Good,
            price,
            Some(words::needs(needs).replacen("needs", "you have", 1)),
        ),
        (Some(Lack::Needs(needs)), _) => (Tone::Bad, price, Some(words::needs(needs))),
        // Short of it, the ship is told how much it has to have: the most the
        // choice may take, where the price is the least.
        (Some(Lack::Salvage(cost)), _) => (
            Tone::Bad,
            Some(format!("{} salvage", cost.0)),
            Some("not aboard".to_string()),
        ),
        (Some(Lack::Fuel(cost)), _) => (
            Tone::Bad,
            Some(format!("{} fuel", cost.0)),
            Some("not aboard".to_string()),
        ),
    };
    let words: Vec<String> = price.into_iter().chain(wants).collect();
    said(tone, words.join(", "))
}
