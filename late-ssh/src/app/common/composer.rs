//! Two word-wrap models: `build_composer_rows` is the rows the composer's
//! `ratatui_textarea::TextArea` paints, for height estimation and click
//! mapping, and `wrap_read_only` wraps text that is only shown (a feed card,
//! the nightcap wall). The interactive composer/editor state lives in the
//! `TextArea`, but common theme styling for those text areas belongs here so
//! every composer can refresh after the active theme changes.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui_textarea::{TextArea, WrapMode};
use unicode_segmentation::UnicodeSegmentation;

use super::{text_layout, theme};

#[derive(Clone, Debug)]
pub struct ComposerRow {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

/// The rows a `WrapMode::Word` textarea paints for `text`, with each row's
/// character range. Newlines count as one character.
pub fn build_composer_rows(text: &str, width: usize) -> Vec<ComposerRow> {
    let mut rows = Vec::new();
    let mut offset = 0;

    for paragraph in text.split('\n') {
        let wrapped = wrap_composer_paragraph(paragraph, width);
        if wrapped.is_empty() {
            rows.push(ComposerRow {
                text: String::new(),
                start: offset,
                end: offset,
            });
        } else {
            for (row_text, start, end) in wrapped {
                rows.push(ComposerRow {
                    text: row_text,
                    start: offset + start,
                    end: offset + end,
                });
            }
        }
        offset += paragraph.chars().count() + 1;
    }

    rows
}

/// Mirrors ratatui-textarea's `WrapMode::Word`: the chunks are UAX 29 word
/// segments (a run of spaces is one), measured per character as the widget
/// measures them. A chunk that does not fit starts the next row, spaces
/// included, and a chunk wider than the row keeps a row to itself, unsplit.
/// Tabs are the one difference: the widget pads them to a tab stop.
fn wrap_composer_paragraph(paragraph: &str, width: usize) -> Vec<(String, usize, usize)> {
    if paragraph.is_empty() {
        return Vec::new();
    }
    if width == 0 {
        return vec![(String::new(), 0, 0)];
    }
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut row_width = 0;
    let mut start = 0;
    for chunk in paragraph.split_word_bounds() {
        let chunk_width: usize = chunk.chars().map(text_layout::char_width).sum();
        if !row.is_empty() && row_width + chunk_width > width {
            let end = start + row.chars().count();
            rows.push((std::mem::take(&mut row), start, end));
            start = end;
            row_width = 0;
        }
        row.push_str(chunk);
        row_width += chunk_width;
    }
    let end = start + row.chars().count();
    rows.push((row, start, end));
    rows
}

/// Wrap text that is only shown: rows break at spaces, start at a word and
/// carry no trailing spaces, and a word wider than the row is split. One
/// entry per row, an empty one for an empty line.
pub fn wrap_read_only(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() || width == 0 {
            rows.push(String::new());
            continue;
        }
        rows.extend(
            text_layout::wrap_ranges(paragraph, width, width, true)
                .into_iter()
                .map(|range| {
                    paragraph[range]
                        .trim_end_matches(char::is_whitespace)
                        .to_string()
                }),
        );
    }
    rows
}

pub fn composer_line_count(text: &str, width: usize) -> usize {
    if text.is_empty() {
        1
    } else {
        build_composer_rows(text, width).len().max(1)
    }
}

pub fn new_themed_textarea(
    placeholder: impl Into<String>,
    wrap_mode: WrapMode,
    cursor_visible: bool,
) -> TextArea<'static> {
    let mut ta = TextArea::default();
    apply_themed_textarea_style(&mut ta, cursor_visible);
    ta.set_placeholder_text(placeholder);
    ta.set_wrap_mode(wrap_mode);
    ta
}

pub fn apply_themed_textarea_style(ta: &mut TextArea<'static>, cursor_visible: bool) {
    ta.set_style(Style::default().fg(theme::TEXT()));
    ta.set_placeholder_style(Style::default().fg(theme::TEXT_DIM()));
    ta.set_cursor_line_style(Style::default().fg(theme::TEXT()));
    set_themed_textarea_cursor_visible(ta, cursor_visible);
}

pub fn set_themed_textarea_cursor_visible(ta: &mut TextArea<'static>, visible: bool) {
    let style = if visible {
        visible_textarea_cursor_style()
    } else {
        hidden_textarea_cursor_style()
    };
    ta.set_cursor_style(style);
}

/// An empty input's hint, drawn with the block cursor sitting **on** its first
/// character rather than in a cell of its own before it. A `TextArea` renders
/// its own placeholder after the cursor cell, which reads as a stray block
/// floating to the left of the text; every composer in the app draws the empty
/// state itself for that reason.
pub fn placeholder_with_cursor(text: &str) -> Line<'static> {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return Line::from(Span::styled(" ", visible_textarea_cursor_style()));
    };
    Line::from(vec![
        Span::styled(first.to_string(), visible_textarea_cursor_style()),
        Span::styled(
            chars.collect::<String>(),
            Style::default().fg(theme::TEXT_DIM()),
        ),
    ])
}

fn hidden_textarea_cursor_style() -> Style {
    Style::default().fg(theme::TEXT())
}

/// An inverted block of the text color. Punched through rather than painted
/// as an explicit fg/bg pair because on the terminal palette both `TEXT()`
/// and `BG_CANVAS()` resolve to `Color::Reset`, and that pair paints no
/// visible cursor at all.
fn visible_textarea_cursor_style() -> Style {
    theme::punch_through(theme::TEXT()).add_modifier(Modifier::BOLD)
}
