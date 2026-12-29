//! What is up over a page: a sheet to read, something to be sure of, how
//! much to give, which voice to fight, and the cards.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Clear},
};

use super::chart;
use super::lay::{self, Item};
use super::rows::{Row, pair, say};
use super::scene::Scene;
use super::state::{About, Amount, Over, Pages, What};
use super::ui::{Drawn, Spot};
use super::words::{self, Tone, said};
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::base::outpost;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ui::{Hint, draw_keys};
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
            let mut lines = vec![Line::default(); faces.len() + 1];
            if let Some(face) = faces.get(*row) {
                lines.extend(lay::lines(&chart::foe_rows(face.foe), width));
            }
            let inner = boxed(frame, area, "Whom do you face?", lines.len(), keys);
            lay::put(frame, inner, lines);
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
            let list = Rect {
                height: (faces.len() as u16).min(inner.height),
                ..inner
            };
            drawn.spots = lay::list(frame, list, &items, Some(*row))
                .into_iter()
                .map(|(at, row)| (at, Spot::Row(row)))
                .collect();
        }
        Over::Cards(deck) => card_ui::draw(frame, area, &deck.view(web_url, keys)),
    }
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
