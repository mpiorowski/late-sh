//! The card a find is shown on: its picture on dark paper, framed in its
//! rarity, and under it a nameplate. While the finder has not named it, the
//! plate is an input with the suggested name in it.

use chrono::NaiveDate;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph},
};
use ratatui_textarea::TextArea;

use super::picture::{self, Picture, Rgb};
use super::site::Rarity;
use super::ui::{Hint, draw_keys, heat_at, player_name, rarity_color, row, sector_name};
use super::world::{Coord, Signal, Site};
use crate::app::common::composer::placeholder_with_cursor;
use crate::app::common::primitives::draw_too_small;
use crate::app::common::{text_layout, theme};

/// What the card draws from.
pub struct CardView<'a> {
    /// Drawn once when the card opens (`picture::draw` with the site's kind
    /// and seed) and kept: drawing it is too slow for a frame.
    pub picture: &'a Picture,
    pub site: Site,
    pub at: Coord,
    pub plate: Plate<'a>,
    /// `None` once the account is gone.
    pub finder: Option<&'a str>,
    pub found_on: NaiveDate,
    pub place: Place,
    /// The keys and what they do (`input::hints`).
    pub keys: &'a [Hint],
}

/// Which of the cards that are up together this one is, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub number: usize,
    pub total: usize,
}

/// The card's name.
pub enum Plate<'a> {
    Named {
        name: &'a str,
        /// Of its page on the web, the site's included.
        address: String,
    },
    /// Its finder has yet to name it, and is somebody else.
    Unnamed,
    /// The finder is naming it: what they typed, and the name it takes if
    /// they type nothing.
    Naming {
        input: &'a TextArea<'static>,
        suggested: &'a str,
    },
    /// The name is on its way to the map.
    Sent(&'a str),
}

/// What the pictures' colours were chosen against, the same paper the
/// city's posters are on. A picture is drawn on it in every theme.
const PAPER: Color = Color::Rgb(17, 24, 39);
/// Paper either side of the picture.
const MARGIN: u16 = 2;
const CARD_WIDTH: u16 = picture::WIDTH as u16 + 2 * MARGIN + 2;
/// The name, the kind, the signal, and who found it.
const PLATE_ROWS: u16 = 4;
/// The frame, the picture, a row of air, and the plate.
const CARD_HEIGHT: u16 = picture::HEIGHT as u16 + 1 + PLATE_ROWS + 2;

/// The card in the middle of `area`, over whatever is there, with its keys
/// under it.
pub fn draw(frame: &mut Frame, area: Rect, view: &CardView<'_>) {
    let height = CARD_HEIGHT + 1;
    if area.width < CARD_WIDTH || area.height < height {
        draw_too_small(frame, area, "The card", CARD_WIDTH, height);
        return;
    }
    let whole = Rect {
        x: area.x + (area.width - CARD_WIDTH) / 2,
        y: area.y + (area.height - height) / 2,
        width: CARD_WIDTH,
        height,
    };
    frame.render_widget(Clear, whole);
    let card = Rect {
        height: CARD_HEIGHT,
        ..whole
    };
    let rarity = view.site.kind.rarity();
    let edge = Style::default().fg(rarity_color(rarity));
    let block = Block::bordered()
        .border_type(frame_of(rarity))
        .border_style(edge)
        .title(Line::from(" The atlas ").style(edge.add_modifier(Modifier::BOLD)))
        .title(
            Line::from(format!(" {} ", sector_name(view.at)))
                .style(edge)
                .right_aligned(),
        )
        .style(Style::default().bg(theme::BG_CANVAS()));
    let block = match view.place {
        Place { total: 1, .. } => block,
        Place { number, total } => block.title_bottom(
            Line::from(format!(" {number} of {total} "))
                .style(edge)
                .right_aligned(),
        ),
    };
    let inner = block.inner(card);
    frame.render_widget(block, card);

    let paper = Rect {
        height: picture::HEIGHT as u16,
        ..inner
    };
    frame.render_widget(
        Paragraph::new(picture_lines(view.picture)).style(Style::default().bg(PAPER)),
        paper,
    );
    // An address takes the row of air: the smallest page has none to spare.
    let air = match view.plate {
        Plate::Named { .. } => 0,
        Plate::Unnamed | Plate::Naming { .. } | Plate::Sent(_) => 1,
    };
    let plate = Rect {
        x: inner.x + 1,
        y: inner.y + paper.height + air,
        width: inner.width - 2,
        height: 1 + PLATE_ROWS - air,
    };
    draw_plate(frame, plate, view);
    draw_keys(frame, whole, CARD_HEIGHT, view.keys);
}

/// The rarer the find, the heavier the frame.
fn frame_of(rarity: Rarity) -> BorderType {
    match rarity {
        Rarity::Common => BorderType::Plain,
        Rarity::Uncommon => BorderType::Rounded,
        Rarity::Rare => BorderType::Double,
        Rarity::Singular => BorderType::Thick,
    }
}

fn picture_lines(picture: &Picture) -> Vec<Line<'static>> {
    picture
        .rows()
        .iter()
        .map(|cells| {
            let margin = Span::raw(" ".repeat(usize::from(MARGIN)));
            Line::from_iter(std::iter::once(margin).chain(cells.iter().map(|cell| {
                let Rgb { r, g, b } = cell.ink;
                Span::styled(
                    cell.ch.to_string(),
                    Style::default().fg(Color::Rgb(r, g, b)),
                )
            })))
        })
        .collect()
}

fn draw_plate(frame: &mut Frame, area: Rect, view: &CardView<'_>) {
    let width = usize::from(area.width);
    let name = Rect { height: 1, ..area };
    let bright = Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD);
    match &view.plate {
        Plate::Named { name: words, .. } => {
            let words = text_layout::ellipsize(words, width);
            frame.render_widget(Paragraph::new(Span::styled(words, bright)), name);
        }
        Plate::Unnamed => {
            let words = Span::styled("Not named yet", Style::default().fg(theme::TEXT_DIM()));
            frame.render_widget(Paragraph::new(words), name);
        }
        Plate::Sent(words) => {
            let words = Span::styled(words.to_string(), Style::default().fg(theme::TEXT_DIM()));
            frame.render_widget(Paragraph::new(words), name);
        }
        Plate::Naming { input, suggested } => {
            const PROMPT: &str = "Name: ";
            let cols = PROMPT.len() as u16;
            frame.render_widget(
                Paragraph::new(Span::styled(PROMPT, Style::default().fg(theme::AMBER()))),
                name,
            );
            let field = Rect {
                x: name.x + cols,
                width: name.width - cols,
                ..name
            };
            match input.is_empty() {
                true => {
                    frame.render_widget(Paragraph::new(placeholder_with_cursor(suggested)), field)
                }
                false => frame.render_widget(*input, field),
            }
        }
    }
    let dim = Style::default().fg(theme::TEXT_DIM());
    let kind = view.site.kind;
    let rarity = kind.rarity();
    let day = view.found_on.format("%-d %b %Y").to_string();
    let finder = format!("found by {}", player_name(view.finder));
    let finder = text_layout::ellipsize(&finder, width.saturating_sub(day.len() + 2));
    let mut facts = vec![
        row(
            styled(kind.label(), Style::default().fg(theme::TEXT())),
            styled(
                rarity.label(),
                Style::default()
                    .fg(rarity_color(rarity))
                    .add_modifier(Modifier::BOLD),
            ),
            width,
        ),
        signal_line(view.site.signal, width),
        row(styled(finder, dim), styled(day, dim), width),
    ];
    match &view.plate {
        Plate::Named { address, .. } => facts.push(styled(
            text_layout::ellipsize(address, width),
            Style::default().fg(theme::TEXT()),
        )),
        Plate::Unnamed | Plate::Naming { .. } | Plate::Sent(_) => {}
    }
    let below = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    frame.render_widget(Paragraph::new(facts), below);
}

/// Words in one style, for a side of a `row`, which keeps only the spans.
fn styled(words: impl Into<String>, style: Style) -> Line<'static> {
    Line::from(Span::styled(words.into(), style))
}

/// The reading as a bar in the map's own heat.
fn signal_line(signal: Signal, width: usize) -> Line<'static> {
    let (label, reading) = match signal.is_source() {
        true => ("signal ", " the source".to_string()),
        false => ("signal ", format!(" {}", signal.get())),
    };
    let cells = width - label.len() - reading.len();
    let full = usize::from(signal.get()) * cells / 100;
    let mut spans = vec![Span::styled(label, Style::default().fg(theme::TEXT()))];
    spans.extend((0..cells).map(|i| match i < full {
        true => Span::styled("█", Style::default().fg(heat_at((i * 100 / cells) as u8))),
        false => Span::styled("·", Style::default().fg(theme::TEXT_FAINT())),
    }));
    spans.push(Span::styled(
        reading,
        Style::default()
            .fg(theme::TEXT_BRIGHT())
            .add_modifier(Modifier::BOLD),
    ));
    Line::from(spans)
}
