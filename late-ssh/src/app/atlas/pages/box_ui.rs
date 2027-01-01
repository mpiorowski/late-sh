//! What is up over a page: a sheet to read, something to be sure of, how
//! much to give, which voice to fight, what to buy of a station, and the
//! cards.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Clear},
};

use super::chart;
use super::dock;
use super::lay::{self, Item};
use super::rows::{Row, pair, say};
use super::scene::Scene;
use super::state::{About, Amount, Over, Pages, What};
use super::ui::{Drawn, Spot};
use super::words::{self, Tone, said};
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ui::{Hint, draw_keys};
use crate::app::atlas::voyage::model::HelmOrder;
use crate::app::atlas::{card_ui, ui};
use crate::app::common::theme;

const BOX_COLS: u16 = 64;

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    (pages, over): (&Pages, &Over),
    scene: &Scene<'_>,
    web_url: &str,
    keys: &[Hint],
    drawn: &mut Drawn,
) {
    let width = usize::from(BOX_COLS.min(area.width).saturating_sub(4));
    match over {
        Over::Sheet(sheet) => {
            let lines = lay::lines(&sheet.rows, width);
            let inner = boxed(frame, area, &sheet.title, lines.len(), keys);
            let first = pages.read_from(About::Sheet);
            drawn.reach = lay::read(frame, inner, lines, first);
        }
        Over::Sure(sure, _) => {
            let lines = lay::lines(&sure.words, width);
            let inner = boxed(frame, area, "Sure?", lines.len(), keys);
            lay::put(frame, inner, lines);
        }
        Over::Amount(amount, _) => {
            let (title, rows) = self::amount(scene, *amount);
            let mut lines = vec![meter(*amount, width), Line::default()];
            lines.extend(lay::lines(&rows, width));
            let inner = boxed(frame, area, title, lines.len(), keys);
            lay::put(frame, inner, lines);
        }
        Over::Faces { row } => {
            let faces = chart::faces(scene);
            let foe = faces.get(*row).map(|face| chart::foe_rows(face.foe));
            let items: Vec<Item> = (0..)
                .zip(&faces)
                .map(|(row, face)| Item::Pick {
                    row,
                    left: said(
                        match face.refused {
                            None => Tone::Plain,
                            Some(_) => Tone::Faint,
                        },
                        words::opening(&face.name),
                    ),
                    right: said(
                        Tone::Faint,
                        match face.refused.as_deref() {
                            Some("silent") | None => face.standing.clone(),
                            Some(refused) => refused.to_string(),
                        },
                    ),
                })
                .collect();
            let below = lay::lines(&foe.unwrap_or_default(), width);
            let below = (below, pages.read_from(About::Picked(*row)));
            let title = "Whom do you face?";
            picker(frame, area, title, (&items, *row), below, keys, drawn);
        }
        Over::Counter { row } => {
            // Until the next key puts it away.
            let Some(counter) = scene.counter() else {
                let words = [say(Tone::Plain, "Nothing can be bought here now.")];
                let lines = lay::lines(&words, width);
                let inner = boxed(frame, area, "The counter is shut", lines.len(), keys);
                lay::put(frame, inner, lines);
                return;
            };
            let items: Vec<Item> = (0..)
                .zip(counter.keeps)
                .map(|(row, kept)| Item::Pick {
                    row,
                    left: said(Tone::Plain, words::item_name(kept.item)),
                    right: said(Tone::Good, format!("{} salvage", kept.price.0)),
                })
                .collect();
            let below = counter.keeps.get(*row).map(|kept| on_sale(scene, kept));
            let below = lay::lines(&below.unwrap_or_default(), width);
            let below = (below, pages.read_from(About::Picked(*row)));
            let title = words::opening(counter.kind);
            picker(frame, area, &title, (&items, *row), below, keys, drawn);
        }
        Over::Cards(deck) => card_ui::draw(frame, area, &deck.view(web_url, keys)),
    }
}

/// A list to pick from, and under it what the picked row is, from the line
/// the reader is at.
fn picker(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    (items, row): (&[Item], usize),
    (below, first): (Vec<Line<'static>>, usize),
    keys: &[Hint],
    drawn: &mut Drawn,
) {
    let inner = boxed(frame, area, title, items.len() + 1 + below.len(), keys);
    let list = Rect {
        height: (items.len() as u16).min(inner.height),
        ..inner
    };
    let under = Rect {
        y: list.y + list.height + 1,
        height: inner.height.saturating_sub(list.height + 1),
        ..inner
    };
    drawn.reach = lay::read(frame, under, below, first);
    drawn.spots = lay::list(frame, list, items, Some(row))
        .into_iter()
        .map(|(at, row)| (at, Spot::Row(row)))
        .collect();
}

/// Something on a station's counter: whether it can be bought now, where it
/// goes, and what it does for this ship.
fn on_sale(scene: &Scene<'_>, kept: &Kept) -> Vec<Row> {
    let mut rows = vec![match scene.try_helm(HelmOrder::Buy { item: kept.item }) {
        Ok(()) => pair(
            "from the bank",
            format!("you have {}", scene.captain.bank.0),
        ),
        Err(refusal) => say(Tone::Bad, words::helm_refused(refusal)),
    }];
    rows.push(say(
        Tone::Plain,
        "It goes in the hold. Until you dock or fit it, it is lost with the ship.",
    ));
    rows.push(Row::Gap);
    let (_, does) = dock::item_lines(kept.item, scene.ship(), Vec::new());
    rows.extend(does);
    rows
}

/// A frame in the middle of the page for so many lines, with its keys on its
/// last row. Gives back where the words go.
fn boxed(frame: &mut Frame, area: Rect, title: &str, lines: usize, keys: &[Hint]) -> Rect {
    let width = BOX_COLS.min(area.width);
    let height = (lines as u16 + 4).min(area.height);
    let whole = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, whole);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .title(Line::styled(format!(" {title} "), lay::heading()))
        .style(Style::default().bg(theme::BG_CANVAS()));
    let inner = block.inner(whole);
    frame.render_widget(block, whole);
    let words = Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        height: inner.height.saturating_sub(2),
        ..inner
    };
    draw_keys(
        frame,
        Rect {
            height: inner.height,
            ..Rect {
                y: inner.y,
                ..words
            }
        },
        inner.height.saturating_sub(1),
        keys,
    );
    words
}

/// `━━━━━━────  24 of 60`.
fn meter(amount: Amount, width: usize) -> Line<'static> {
    let words = format!("  {} of {}", amount.now, amount.most);
    let cells = width.saturating_sub(words.len()).min(30);
    let whole = amount.most.max(1) as usize;
    let full = (amount.now as usize * cells).div_ceil(whole).min(cells);
    Line::from(vec![
        Span::styled("━".repeat(full), Style::default().fg(theme::AMBER_GLOW())),
        Span::styled(
            "─".repeat(cells - full),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
        Span::styled(words, lay::bright()),
    ])
}

/// What paying this much would do.
fn amount(scene: &Scene<'_>, amount: Amount) -> (&'static str, Vec<Row>) {
    let after = |at, state| {
        let left = outpost::to_go(scene.map(), at, state).map_or(0, |left| left.0);
        match left.saturating_sub(amount.now) {
            0 => say(Tone::Good, "That is all it needs for the next level."),
            left => say(Tone::Plain, format!("It needs {left} more after that.")),
        }
    };
    let bank = || {
        pair(
            "in the bank after",
            format!(
                "{} salvage",
                scene.captain.bank.0.saturating_sub(amount.now)
            ),
        )
    };
    match amount.what {
        What::Fuel { to } => (
            "Pass fuel",
            vec![
                say(
                    Tone::Plain,
                    format!(
                        "{} for {}, {} left for you.",
                        ui::count(amount.now, "jump", "jumps"),
                        scene.whom(Some(to)),
                        u32::from(scene.ship().tank.0).saturating_sub(amount.now)
                    ),
                ),
                say(Tone::Faint, "Both of your names go in the log."),
            ],
        ),
        What::Start { at } => (
            "Start an outpost",
            vec![
                say(
                    Tone::Plain,
                    format!(
                        "{} salvage to start one at {}.",
                        amount.now,
                        ui::sector_name(at)
                    ),
                ),
                after(at, OutpostState::Rising { paid: Salvage(0) }),
                bank(),
            ],
        ),
        What::Give { at } => {
            let mut rows = vec![say(
                Tone::Plain,
                format!("{} salvage for {}.", amount.now, words::base_name(at)),
            )];
            rows.extend(scene.outpost(at).map(|state| after(at, state)));
            rows.push(bank());
            ("Give salvage", rows)
        }
    }
}
