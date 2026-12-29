//! Words onto the screen: a panel's rows as lines of a width, a list with
//! one row picked, a bar. What every page is drawn with.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::rows::Row;
use super::words::{Said, Tone};
use crate::app::common::{text_layout, theme};

pub(super) fn ink(tone: Tone) -> Color {
    match tone {
        Tone::Good => theme::SUCCESS(),
        Tone::Bad => theme::ERROR(),
        Tone::Plain => theme::TEXT(),
        Tone::Faint => theme::TEXT_DIM(),
    }
}

pub(super) fn style(tone: Tone) -> Style {
    Style::default().fg(ink(tone))
}

pub(super) fn heading() -> Style {
    Style::default()
        .fg(theme::AMBER())
        .add_modifier(Modifier::BOLD)
}

pub(super) fn bright() -> Style {
    Style::default()
        .fg(theme::TEXT_BRIGHT())
        .add_modifier(Modifier::BOLD)
}

/// Words broken between words to fit `width`, a longer one cut.
pub(super) fn wrap(words: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in words.split_whitespace() {
        let needed = text_layout::width(&line) + 1 + text_layout::width(word);
        if !line.is_empty() && needed > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&text_layout::ellipsize(word, width));
    }
    lines.push(line);
    lines
}

/// Rows as lines of at most `width` columns.
pub(super) fn lines(rows: &[Row], width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for row in rows {
        match row {
            Row::Head(words) => {
                let words = text_layout::ellipsize(words, width);
                lines.push(Line::from(Span::styled(words, heading())));
            }
            Row::Say(Said { tone, words }) => lines.extend(
                wrap(words, width)
                    .into_iter()
                    .map(|words| Line::from(Span::styled(words, style(*tone)))),
            ),
            Row::Pair(left, right) => lines.extend(pair(left, right, width)),
            Row::Gap => lines.push(Line::default()),
        }
    }
    lines
}

/// Both on one line, or the right one under the left where they do not fit.
fn pair(left: &Said, right: &Said, width: usize) -> Vec<Line<'static>> {
    let (l, r) = (
        text_layout::width(&left.words),
        text_layout::width(&right.words),
    );
    let one =
        |said: &Said| Span::styled(text_layout::ellipsize(&said.words, width), style(said.tone));
    if l + r < width || right.words.is_empty() {
        let air = " ".repeat(width.saturating_sub(l + r));
        return vec![Line::from(vec![one(left), Span::raw(air), one(right)])];
    }
    let mut lines = vec![Line::from(one(left))];
    lines.extend(
        wrap(&right.words, width.saturating_sub(2))
            .into_iter()
            .map(|words| Line::from(Span::styled(format!("  {words}"), style(right.tone)))),
    );
    lines
}

pub(super) fn put(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>) {
    frame.render_widget(Paragraph::new(lines), area);
}

/// How far words that do not fit their place can be read on: the last line
/// they can start at, and how many are shown at once. Nothing for words that
/// fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Reach {
    pub last: usize,
    pub page: usize,
}

/// Words from line `first` on. Where they do not all fit, the last row says
/// how many are left and the key that shows them.
pub(super) fn read(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<Line<'static>>,
    first: usize,
) -> Reach {
    let total = lines.len();
    if total <= usize::from(area.height) {
        put(frame, area, lines);
        return Reach::default();
    }
    let page = usize::from(area.height).saturating_sub(1).max(1);
    let last = total - page;
    let first = first.min(last);
    let mut shown: Vec<Line<'static>> = lines.into_iter().skip(first).take(page).collect();
    let more = match total - first - page {
        0 => "↑ PgUp".to_string(),
        1 => "↓ 1 more line, PgDn".to_string(),
        n => format!("↓ {n} more lines, PgDn"),
    };
    shown.push(Line::styled(more, style(Tone::Faint)));
    put(frame, area, shown);
    Reach { last, page }
}

/// One row of a list.
pub(super) enum Item {
    Head(&'static str),
    /// The number it is picked by, what it says, and what stands at its
    /// right.
    Pick {
        row: usize,
        left: Said,
        right: Said,
    },
}

/// A list with the picked row marked and in sight. Tells where each row
/// landed.
pub(super) fn list(
    frame: &mut Frame,
    area: Rect,
    items: &[Item],
    picked: Option<usize>,
) -> Vec<(Rect, usize)> {
    let height = usize::from(area.height);
    let at = items.iter().position(|item| match item {
        Item::Head(_) => false,
        Item::Pick { row, .. } => Some(*row) == picked,
    });
    let first = match at {
        // Its heading is above it, and the row after it below.
        Some(at) => (at + 2).min(items.len()).saturating_sub(height),
        None => 0,
    };
    // The last column is for the arrows that say there is more.
    let width = usize::from(area.width).saturating_sub(2);
    let mut landed = Vec::new();
    let shown = items.iter().enumerate().skip(first).take(height);
    for (y, (number, item)) in (area.y..).zip(shown) {
        let line = Rect {
            y,
            height: 1,
            ..area
        };
        let more_above = first > 0 && number == first;
        let words = match item {
            Item::Head(words) => Line::from(Span::styled(words.to_string(), heading())),
            Item::Pick { row, left, right } => {
                landed.push((line, *row));
                let is_on = Some(*row) == picked;
                // What the left one does not need is the right one's.
                let spare = width.saturating_sub(3 + text_layout::width(&left.words));
                let right_words = text_layout::ellipsize(&right.words, spare.max(width / 4));
                let room = width.saturating_sub(3 + text_layout::width(&right_words));
                let left_words = text_layout::fit(&text_layout::ellipsize(&left.words, room), room);
                let left_style = match (is_on, left.tone) {
                    (true, Tone::Good | Tone::Bad | Tone::Plain) => bright(),
                    (true, Tone::Faint) | (false, _) => style(left.tone),
                };
                Line::from(vec![
                    Span::styled(
                        match is_on {
                            true => "▸ ",
                            false => "  ",
                        },
                        heading(),
                    ),
                    Span::styled(left_words, left_style),
                    Span::raw(" "),
                    Span::styled(right_words, style(right.tone)),
                ])
                .style(theme::row_style(is_on))
            }
        };
        frame.render_widget(Paragraph::new(words), line);
        if more_above {
            let up = Rect {
                x: line.x + line.width - 1,
                width: 1,
                ..line
            };
            put(frame, up, vec![Line::styled("↑", style(Tone::Faint))]);
        }
    }
    if first + height < items.len() && area.height > 0 {
        let down = Rect {
            x: area.x + area.width - 1,
            y: area.y + area.height - 1,
            width: 1,
            height: 1,
        };
        put(frame, down, vec![Line::styled("↓", style(Tone::Faint))]);
    }
    landed
}

/// `━━━━━───` for how much of something is left.
pub(super) fn bar(now: u32, whole: u32, cells: usize) -> [Span<'static>; 2] {
    let whole = whole.max(1);
    let full = (now.min(whole) as usize * cells).div_ceil(whole as usize);
    let color = match now * 3 {
        n if n <= whole => theme::ERROR(),
        n if n <= whole * 2 => theme::AMBER(),
        _ => theme::SUCCESS(),
    };
    [
        Span::styled("━".repeat(full), Style::default().fg(color)),
        Span::styled(
            "─".repeat(cells - full),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
    ]
}

/// A line down the page, at the left edge of what comes after it.
pub(super) fn rule_down(frame: &mut Frame, area: Rect) {
    let lines = vec![
        Line::styled("│", Style::default().fg(theme::BORDER_DIM()));
        usize::from(area.height)
    ];
    put(frame, Rect { width: 1, ..area }, lines);
}

pub(super) fn rule_across(frame: &mut Frame, area: Rect) {
    let line = Line::styled(
        "─".repeat(usize::from(area.width)),
        Style::default().fg(theme::BORDER_DIM()),
    );
    put(frame, Rect { height: 1, ..area }, vec![line]);
}
