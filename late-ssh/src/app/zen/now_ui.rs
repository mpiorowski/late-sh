//! Drawing the `now` tile (`now.rs`): every section's rows in the rows
//! `plan` gives it, each with its key at the right edge (`` ` `` on a
//! stop, `s1`..`s9` counted from the top on every other row that opens
//! something, `^G` on the counts), the care row naming each chore's Home
//! key instead, and the record of which row is where.

use std::{cell::RefCell, ops::Range};

use chrono::{DateTime, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::{
    attention::Item,
    now::{Headline, NowHit, NowHits, NowTarget, NowWants, StopPicture, cut, plan},
    state::HouseKey,
};
use crate::app::{
    common::{text_layout, theme},
    live::{
        panel::{LAST_KEYED_ROW, LivePanelRow, panel_lines},
        state::LiveStripView,
        ui::{MIN_FULL_WIDTH, PictureForm, glows, headline_line, picture_lines},
    },
    lobby::daily::panel::{DailyFeedRow, DailyPanelProps, counts_line, feed_lines},
    workspace::cycle::{GameWorkspace, StopRow},
};

/// The key a stop's row wears: backtick walks the stops.
const HOP_KEY: &str = "`";
/// The row's key at the right edge and the space before it, as the live
/// rows lay theirs out.
const KEY_COLS: usize = 3;

/// What the tile reads, assembled once per frame in `render.rs`.
pub(crate) struct NowView<'a> {
    /// The backtick cycle's stops past Home, in its order
    /// (`workspace::cycle::stop_rows`).
    pub stops: Vec<StopRow>,
    /// The shared board's card (`field::ui::now_card`), while the board holds
    /// moves for the viewer: drawn in the place of its stop's row.
    pub shared_board: Option<crate::app::field::ui::NowCard>,
    /// What waits on you (`App::attention_items`).
    pub attention: Vec<Item>,
    /// What the live strip shows, while something is up.
    pub strip: Option<LiveStripView<'a>>,
    /// Whether it just went up (`LiveState::fresh`): its picture shows.
    pub fresh: bool,
    /// The live things to join (`live::panel::rows`), the headline's own
    /// stream or game left out.
    pub live_rows: Vec<LivePanelRow>,
    pub live_now: DateTime<Utc>,
    /// The house's tables, newest change first, and the counts under them.
    pub tables: Vec<DailyFeedRow>,
    pub counts: DailyPanelProps,
}

impl NowView<'_> {
    /// Whether the tile's rule glows: an open challenge unseen, or a
    /// headline asking to be lit.
    pub(crate) fn glows(&self) -> bool {
        self.counts.lobby_glow || self.strip.as_ref().is_some_and(glows)
    }
}

/// One row of the tile: what it draws and what it answers.
pub(crate) struct NowLine {
    pub line: Line<'static>,
    pub click: NowClick,
}

/// What a row of the tile answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NowClick {
    /// Nothing: the `+N more` under what waits on you, a headline that
    /// opens nothing (a result).
    Nothing,
    /// A click anywhere on the row, and the `s` digit it wears, if any.
    Row {
        number: Option<usize>,
        target: NowTarget,
    },
    /// The care row: a click on a chore's words opens its companion, as its
    /// Home key does; the columns are the tile's.
    Chores(Vec<(Range<u16>, NowTarget)>),
}

/// Draw the tile into `area` and record its rows in `hits`.
pub(crate) fn draw_now_tile(
    frame: &mut Frame,
    area: Rect,
    view: &NowView<'_>,
    hits: &RefCell<NowHits>,
) {
    let lines = now_lines(area.width, area.height, view);
    let mut hits = hits.borrow_mut();
    let mut drawn: Vec<Line<'static>> = Vec::with_capacity(lines.len());
    for (index, row) in lines.into_iter().enumerate() {
        let y = area.y + index as u16;
        match row.click {
            NowClick::Nothing => {}
            NowClick::Row { number, target } => hits.record(NowHit {
                area: Rect::new(area.x, y, area.width, 1),
                number,
                target,
            }),
            NowClick::Chores(chores) => {
                for (cols, target) in chores {
                    hits.record(NowHit {
                        area: Rect::new(area.x + cols.start, y, cols.end - cols.start, 1),
                        number: None,
                        target,
                    });
                }
            }
        }
        drawn.push(row.line);
    }
    frame.render_widget(Paragraph::new(drawn), area);
}

/// The tile's rows, top to bottom, in `width` by `height`.
pub(crate) fn now_lines(width: u16, height: u16, view: &NowView<'_>) -> Vec<NowLine> {
    let attention = attention_rows(&view.attention);
    // Fresh, the headline draws its picture over its row: with the words
    // beside it in a tile arranged wide.
    let form = match width >= MIN_FULL_WIDTH {
        true => PictureForm::Wide,
        false => PictureForm::Tall,
    };
    let picture = match (&view.strip, view.fresh) {
        (Some(strip), true) => picture_lines(width, form, strip),
        (Some(_), false) | (None, _) => Vec::new(),
    };
    let headline = match (&view.strip, picture.len()) {
        (None, _) => Headline::Down,
        (Some(_), 0) => Headline::Row,
        (Some(_), rows) => Headline::Picture(rows),
    };
    let width_cols = usize::from(width);
    // The shared board's card, laid out for this tile, and where its stop is.
    let field_card = view
        .shared_board
        .as_ref()
        .and_then(|card| card.lines(width_cols.saturating_sub(KEY_COLS)))
        .zip(
            view.stops
                .iter()
                .position(|stop| stop.stop == GameWorkspace::Field),
        );
    let plan = plan(
        usize::from(height),
        NowWants {
            stops: view.stops.len(),
            stop_picture: field_card.as_ref().map(|(lines, stop)| StopPicture {
                stop: *stop,
                extra: lines.len().saturating_sub(1),
            }),
            attention: attention.len(),
            headline,
            live: view.live_rows.len(),
            tables: view.tables.len(),
        },
    );
    let mut lines: Vec<NowLine> = Vec::new();

    let (shown, more) = cut(view.stops.len(), plan.stops);
    for stop in &view.stops[..shown] {
        let click = NowClick::Row {
            number: None,
            target: NowTarget::Stop(stop.stop),
        };
        // The shared board's card stands where its row would: every row of it
        // opens the board, the last one wears the key.
        let card = match (plan.stop_picture, stop.stop == GameWorkspace::Field) {
            (true, true) => field_card.as_ref().map(|(card, _)| card),
            (true, false) | (false, _) => None,
        };
        match card {
            Some(card) => {
                for (row, line) in card.iter().enumerate() {
                    let key = match row + 1 == card.len() {
                        true => HOP_KEY,
                        false => "",
                    };
                    let mut spans = line.spans.clone();
                    spans.push(key_span(key));
                    lines.push(NowLine {
                        line: Line::from(spans),
                        click: click.clone(),
                    });
                }
            }
            None => lines.push(NowLine {
                line: keyed_line(width_cols, stop.glyph, &stop.label, HOP_KEY),
                click,
            }),
        }
    }
    if more > 0 {
        lines.push(NowLine {
            line: more_line(width_cols, more, HOP_KEY),
            click: NowClick::Row {
                number: None,
                target: NowTarget::Hop,
            },
        });
    }

    // The `s` digits count down the rows from here.
    let mut number = 1;
    let (shown, more) = cut(attention.len(), plan.attention);
    for row in attention.into_iter().take(shown) {
        match row {
            AttentionRow::One(item) => {
                let keyed = keyed_number(number);
                number += 1;
                lines.push(NowLine {
                    line: keyed_line(width_cols, item.glyph(), &item.label(), &key_text(keyed)),
                    click: NowClick::Row {
                        number: keyed,
                        target: NowTarget::Attention(item),
                    },
                });
            }
            AttentionRow::Care(chores) => {
                let (line, chores) = care_line(width_cols, &chores);
                lines.push(NowLine {
                    line,
                    click: NowClick::Chores(chores),
                });
            }
        }
    }
    if more > 0 {
        lines.push(NowLine {
            line: more_line(width_cols, more, ""),
            click: NowClick::Nothing,
        });
    }

    if let Some(strip) = &view.strip
        && plan.headline > 0
    {
        let (keyed, click) = match strip.opens().map(NowTarget::Headline) {
            Some(target) => {
                let keyed = keyed_number(number);
                number += 1;
                (keyed, Some(target))
            }
            None => (None, None),
        };
        // The picture's rows open what the row does; the row wears the key.
        if plan.headline > 1 {
            for line in picture {
                lines.push(NowLine {
                    line,
                    click: match &click {
                        Some(target) => NowClick::Row {
                            number: None,
                            target: target.clone(),
                        },
                        None => NowClick::Nothing,
                    },
                });
            }
        }
        lines.push(NowLine {
            line: headline_line(width, strip, &key_text(keyed)),
            click: match click {
                Some(target) => NowClick::Row {
                    number: keyed,
                    target,
                },
                None => NowClick::Nothing,
            },
        });
    }

    let live = panel_lines(width, &view.live_rows, plan.live, number, view.live_now);
    for (line, keyed, target) in live {
        lines.push(NowLine {
            line,
            click: match target {
                Some(target) => NowClick::Row {
                    number: keyed,
                    target: NowTarget::Live(target),
                },
                None => NowClick::Nothing,
            },
        });
    }

    for line in feed_lines(width, &view.tables, plan.tables) {
        lines.push(NowLine {
            line,
            click: NowClick::Row {
                number: None,
                target: NowTarget::Lobby,
            },
        });
    }
    if plan.counts {
        lines.push(NowLine {
            line: counts_line(width, &view.counts),
            click: NowClick::Row {
                number: None,
                target: NowTarget::Lobby,
            },
        });
    }
    lines
}

/// The digit a row counted `number` from the top wears: none past `s9`.
fn keyed_number(number: usize) -> Option<usize> {
    (number <= LAST_KEYED_ROW).then_some(number)
}

/// `s3`, or blank for a row past the last digit.
fn key_text(keyed: Option<usize>) -> String {
    match keyed {
        Some(number) => format!("s{number}"),
        None => String::new(),
    }
}

/// One row of what waits on you.
enum AttentionRow {
    /// A result, a DM, a mention: its own row and `s` digit.
    One(Item),
    /// The companions' chores still due, each with the Home key that opens
    /// its modal.
    Care(Vec<(Item, HouseKey)>),
}

/// The attention items as rows, the companions' chores folded into one
/// care row last.
fn attention_rows(items: &[Item]) -> Vec<AttentionRow> {
    let mut rows: Vec<AttentionRow> = Vec::new();
    let mut chores: Vec<(Item, HouseKey)> = Vec::new();
    for item in items {
        match item.care_key() {
            Some(key) => chores.push((item.clone(), key)),
            None => rows.push(AttentionRow::One(item.clone())),
        }
    }
    if !chores.is_empty() {
        rows.push(AttentionRow::Care(chores));
    }
    rows
}

/// `∘ tree w  pet p  tank a`: each chore still due by its word and its
/// Home key, and the columns each takes for the click. Tight, one space
/// between chores; tighter still, the keys alone.
fn care_line(
    width: usize,
    chores: &[(Item, HouseKey)],
) -> (Line<'static>, Vec<(Range<u16>, NowTarget)>) {
    // Built only with a chore due, and every chore wears the care glyph.
    let head = format!("{} ", chores[0].0.glyph());
    let head_cols = text_layout::width(&head);
    let room = width.saturating_sub(head_cols);
    let parts: Vec<(String, &'static str, NowTarget)> = chores
        .iter()
        .map(|(item, key)| {
            (
                item.label(),
                key.text().0,
                NowTarget::Attention(item.clone()),
            )
        })
        .collect();
    let gaps = parts.len().saturating_sub(1);
    let worded: usize = parts
        .iter()
        .map(|(label, key, _)| text_layout::width(label) + 1 + text_layout::width(key))
        .sum();
    let (with_words, gap) = match () {
        _ if worded + 2 * gaps <= room => (true, 2),
        _ if worded + gaps <= room => (true, 1),
        _ => (false, 1),
    };
    let word_style = Style::default().fg(theme::TEXT_BRIGHT());
    let mut spans = vec![Span::styled(head, Style::default().fg(theme::AMBER()))];
    let mut at = head_cols;
    let mut hits: Vec<(Range<u16>, NowTarget)> = Vec::with_capacity(parts.len());
    for (index, (label, key, target)) in parts.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" ".repeat(gap)));
            at += gap;
        }
        let start = at;
        if with_words {
            spans.push(Span::styled(format!("{label} "), word_style));
            at += text_layout::width(&label) + 1;
        }
        spans.push(key_span_bare(key));
        at += text_layout::width(key);
        // The tile cuts the row at its edge, and a click past it is another
        // tile's: a chore answers only on the columns it is drawn in.
        let end = at.min(width);
        if start < end {
            hits.push((start as u16..end as u16, target));
        }
    }
    (Line::from(spans), hits)
}

/// `▶ chess vs eggy      `` ` ``: the glyph, the words cut to fit, and the
/// key flush right in the live rows' key style.
fn keyed_line(width: usize, glyph: &str, words: &str, key: &str) -> Line<'static> {
    let head = format!("{glyph} ");
    let room = width.saturating_sub(text_layout::width(&head) + KEY_COLS);
    let words = text_layout::ellipsize(words, room);
    Line::from(vec![
        Span::styled(head, Style::default().fg(theme::AMBER())),
        Span::styled(
            text_layout::pad_right(&words, room),
            Style::default().fg(theme::TEXT_BRIGHT()),
        ),
        key_span(key),
    ])
}

/// `+3 more` faint, and the key when the rows it stands for share one.
fn more_line(width: usize, more: usize, key: &str) -> Line<'static> {
    let room = width.saturating_sub(KEY_COLS);
    Line::from(vec![
        Span::styled(
            text_layout::pad_right(&format!("+{more} more"), room),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
        key_span(key),
    ])
}

fn key_span(key: &str) -> Span<'static> {
    key_span_bare(&text_layout::pad_left(key, KEY_COLS))
}

/// A key in the tile's key style, as wide as it is.
fn key_span_bare(key: &str) -> Span<'static> {
    Span::styled(
        key.to_string(),
        Style::default()
            .fg(theme::AMBER_DIM())
            .add_modifier(Modifier::BOLD),
    )
}

#[cfg(test)]
#[path = "now_ui_test.rs"]
mod now_ui_test;
