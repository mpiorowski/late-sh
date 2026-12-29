//! The four benches of a base: the ship at the left, the rows in the
//! middle, and under them everything about the row that is picked.

use ratatui::{Frame, layout::Rect};

use super::dock::{self, Bench, Group, Thing};
use super::lay::{self, Item};
use super::rows::{Row, say};
use super::scene::{Place, Scene};
use super::ship_ui::{self, Shown};
use super::state::{Pages, Tab, about};
use super::ui::{Drawn, Spot};
use super::words::{self, Tone, said};
use crate::app::atlas::base::store;
use crate::app::atlas::voyage::hunt::Hunt;

/// As much of the ship's side as there is with room to spare.
const SHIP_ROOMY: u16 = 44;
/// A page this wide has it.
const ROOMY: u16 = 100;
/// What the picked row gets under the list, at most and at least.
const DETAIL_MOST: u16 = 14;
const DETAIL_LEAST: u16 = 6;
/// Rows of the list that stay in sight over a long one.
const LIST_LEAST: u16 = 6;

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    pages: &Pages,
    scene: &Scene<'_>,
    (tab, bench): (Tab, Bench),
    drawn: &mut Drawn,
) {
    let things = dock::things(scene, bench);
    let row = pages.row(tab, things.len());
    let picked = things.get(row);
    let shown = match picked.and_then(dock::hull_of) {
        Some(design) => Shown::Empty(design),
        None => Shown::Theirs(scene.ship()),
    };
    let side = ship_side(frame, area, scene, shown);

    let detail = picked.map(|thing| dock::detail(scene, thing));
    let width = usize::from(side.width);
    let told = match &detail {
        Some(detail) => {
            let mut rows = vec![Row::Head(words::opening(&detail.title))];
            rows.extend(detail.rows.iter().cloned());
            lay::lines(&rows, width)
        }
        None => lay::lines(&nothing(scene, bench), width),
    };
    let items = items(scene, &things);
    let most = (side.height.saturating_sub(LIST_LEAST + 1)).clamp(DETAIL_LEAST, DETAIL_MOST);
    let wanted = (told.len() as u16).clamp(DETAIL_LEAST, most);
    let list_rows = (items.len() as u16).min(side.height.saturating_sub(wanted + 1));
    let list = Rect {
        height: list_rows,
        ..side
    };
    drawn.spots.extend(
        lay::list(frame, list, &items, Some(row))
            .into_iter()
            .map(|(at, row)| (at, Spot::Row(row))),
    );
    let under = Rect {
        y: side.y + list_rows,
        height: side.height - list_rows,
        ..side
    };
    if list_rows > 0 {
        lay::rule_across(frame, under);
    }
    let words = Rect {
        y: under.y + 1,
        height: under.height.saturating_sub(1),
        ..under
    };
    let first = pages.read_from(about(pages, scene, tab));
    drawn.reach = lay::read(frame, words, told, first);
}

/// The ship at the left of `area`; gives back what is right of it.
pub(super) fn ship_side(
    frame: &mut Frame,
    area: Rect,
    scene: &Scene<'_>,
    shown: Shown<'_>,
) -> Rect {
    let width = match area.width >= ROOMY {
        true => SHIP_ROOMY,
        false => ship_ui::columns(shown.design()).max(ship_ui::columns(scene.ship().design)) + 1,
    };
    let left = Rect { width, ..area };
    let took = ship_ui::draw(frame, left, shown) + 1;
    let below = Rect {
        y: left.y + took,
        height: left.height.saturating_sub(took),
        ..left
    };
    lay::put(
        frame,
        below,
        ship_ui::about(scene, usize::from(width).saturating_sub(1)),
    );
    let right = Rect {
        x: area.x + width,
        width: area.width - width,
        ..area
    };
    lay::rule_down(frame, right);
    Rect {
        x: right.x + 2,
        width: right.width - 2,
        ..right
    }
}

/// The rows under the headings they belong to.
fn items(scene: &Scene<'_>, things: &[Thing]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut under: Option<Group> = None;
    for (row, thing) in things.iter().enumerate() {
        let group = thing.group();
        if under != Some(group) {
            items.push(Item::Head(group.title()));
            under = Some(group);
        }
        let tone = match thing {
            Thing::FreeGunSlot
            | Thing::FreePartSlot
            | Thing::FreeBerth
            | Thing::Stored(_)
            | Thing::Hunt(Hunt { done: true, .. }) => Tone::Faint,
            Thing::Launch { .. }
            | Thing::Repair
            | Thing::Refuel
            | Thing::Heal
            | Thing::Hunt(_)
            | Thing::Reactor
            | Thing::System(_)
            | Thing::Design(_)
            | Thing::Gun { .. }
            | Thing::Part { .. }
            | Thing::Spare { .. }
            | Thing::Loose { .. }
            | Thing::Ware { .. }
            | Thing::Hand(_) => Tone::Plain,
        };
        items.push(Item::Pick {
            row,
            left: said(tone, dock::label(scene, thing)),
            right: dock::tag(scene, thing),
        });
    }
    items
}

/// Why a bench is empty.
fn nothing(scene: &Scene<'_>, bench: Bench) -> Vec<Row> {
    match (bench, scene.place()) {
        (Bench::Store, Place::Dock { at }) => match store::stock(scene.map(), at, scene.today()) {
            Some(_) => vec![say(Tone::Faint, "The shelves are empty today.")],
            None => vec![
                say(Tone::Plain, "This post has no store."),
                say(
                    Tone::Faint,
                    "Give it salvage until it is a yard, or take the ship to a base that has one: t on the chart.",
                ),
            ],
        },
        (Bench::Store | Bench::Ship | Bench::Fitting | Bench::Crew, _) => Vec::new(),
    }
}
