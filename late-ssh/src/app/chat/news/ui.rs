//! The News room's list: the reader's shelf above the feed, every story
//! with its link, its summary and its art (a video's thumbnail once the
//! session has painted it), a rule between stories. Every
//! row is laid out first (`lay_out`, pure) and the draw paints the window
//! of rows that keeps the selected story in view.

use crate::app::chat::list_ui::{draw_mine_only_status, filtered_list_areas, scroll_offset};
use crate::app::chat::news::reader::state::domain_label;
use crate::app::chat::news::state::{CardForm, card_form, is_unread};
use crate::app::chat::ui_text::format_news_ascii_art_for_display;
use crate::app::common::markdown::wrap_plain_line;
use crate::app::common::primitives::format_relative_time_short;
use crate::app::common::text_layout;
use crate::app::common::theme;
use crate::app::video::state::{is_watchable, position_label};
use chrono::{DateTime, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::Paragraph,
};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use uuid::Uuid;

use late_core::models::article::{Article, ArticleFeedItem, NEWS_SHARE_REWARD_CHIPS};
use late_core::models::article_body::BodyStatus;
use late_core::models::article_read::WatchPosition;
use late_core::models::article_save::NEWS_SAVED_LIMIT;

pub struct ArticleListView<'a> {
    /// The feed, then the shelf (`news::state::display_order`).
    pub articles: &'a [ArticleFeedItem],
    /// How many trailing `articles` are the shelf.
    pub saved_len: usize,
    /// How many stories the shelf holds, filter or no filter.
    pub saved_count: usize,
    pub selected_index: usize,
    pub marker: &'a HashSet<Uuid>,
    /// Where the reader left each video they are partway through.
    pub watch_positions: &'a HashMap<Uuid, WatchPosition>,
    /// The video stories' thumbnails as this terminal paints them, by
    /// article id (`news::State::pictures`).
    pub pictures: &'a HashMap<Uuid, Vec<Line<'static>>>,
    pub mine_only: bool,
    /// The first row the last draw showed. The list only scrolls when the
    /// selection would leave the window, so it is carried from draw to draw.
    /// `None` draws as if the list had never scrolled.
    pub scroll: Option<&'a Cell<usize>>,
}

/// The unread dot's column and the space after it.
const GUTTER: usize = 2;
/// Under this many rows the list is compact: one row a story, the title
/// with its source and age, no link, summary or art. A small Home tile
/// bound to News reads as a headlines strip this way.
pub(crate) const COMPACT_UNDER_ROWS: u16 = 12;
/// The ascii art beside each story, the width the service draws it at.
const ART_WIDTH: u16 = 12;
/// Narrower than this a story keeps its whole width for text.
const ART_MIN_LIST_WIDTH: u16 = 90;
/// The summary's bullets on a story, and the rows each may take.
const SUMMARY_BULLETS: usize = 3;
const BULLET_ROWS: usize = 2;
/// The bullet and its space: a point's later rows hang this far in.
const BULLET_HANG: usize = 2;

/// One row of the list as drawn: its text, and the slice of art that sits
/// at its right.
pub(crate) struct ListRow<'a> {
    pub(crate) line: Line<'static>,
    pub(crate) art: Option<RowArt<'a>>,
}

/// A row's slice of its story's art, and the columns the whole art takes.
/// A picture's row is borrowed from the session's painted thumbnail: only
/// the rows a draw shows are ever copied.
pub(crate) struct RowArt<'a> {
    pub(crate) line: Cow<'a, Line<'static>>,
    pub(crate) width: u16,
}

/// What a story shows at its right.
#[derive(Clone, Copy)]
enum Art<'a> {
    /// Nothing: the story keeps its whole width for text.
    None,
    /// The ascii art it was shared with.
    Ascii(&'a str),
    /// Its video's thumbnail, as this terminal paints it.
    Picture(&'a [Line<'static>]),
}

impl<'a> Art<'a> {
    /// The columns the art itself takes.
    fn width(self) -> usize {
        match self {
            Self::None => 0,
            Self::Ascii(_) => usize::from(ART_WIDTH),
            Self::Picture(picture) => picture.iter().map(Line::width).max().unwrap_or(0),
        }
    }

    /// The columns it takes from the text: itself and the gap before it.
    fn columns(self) -> usize {
        match self {
            Self::None => 0,
            Self::Ascii(_) | Self::Picture(_) => self.width() + 1,
        }
    }

    /// Its slices, one a row, beside a story `rows` rows tall. Ascii art is
    /// cut to the story. A picture comes whole: cut short it reads as
    /// broken, so the story is padded to it instead.
    fn pieces(self, rows: usize) -> Vec<Cow<'a, Line<'static>>> {
        match self {
            Self::None => Vec::new(),
            Self::Ascii(ascii_art) => ascii_preview_if_fit(ascii_art, usize::from(ART_WIDTH), rows)
                .into_iter()
                .map(|piece| {
                    Cow::Owned(Line::from(Span::styled(
                        piece,
                        Style::default().fg(theme::AMBER_DIM()),
                    )))
                })
                .collect(),
            Self::Picture(picture) => picture.iter().map(Cow::Borrowed).collect(),
        }
    }
}

pub(crate) struct ListLayout<'a> {
    pub(crate) rows: Vec<ListRow<'a>>,
    /// The rows of the selected story: highlighted, and the ones a draw
    /// must keep in view.
    pub(crate) selected: Range<usize>,
    /// The rows of the selected story and its neighbours: the story above
    /// through the story below. The draw keeps as much of it in view as fits,
    /// so the list scrolls a story before the selection reaches the edge.
    pub(crate) context: Range<usize>,
}

pub fn draw_article_list(frame: &mut Frame, area: Rect, view: &ArticleListView<'_>) {
    let (status_area, list_area) = filtered_list_areas(area, view.mine_only);
    if let Some(status_area) = status_area {
        draw_mine_only_status(frame, status_area, "news");
    }

    if view.articles.is_empty() {
        let text = Text::from(format!(
            "No news yet. Press 'i' to share a link and earn {NEWS_SHARE_REWARD_CHIPS} chips."
        ));
        let empty_p = Paragraph::new(text).style(Style::default().fg(theme::TEXT_DIM()));
        frame.render_widget(empty_p, list_area);
        return;
    }

    let ListLayout {
        rows,
        selected,
        context,
    } = match list_area.height < COMPACT_UNDER_ROWS {
        true => lay_out_compact(view, list_area.width),
        false => lay_out(view, list_area.width),
    };
    let height = usize::from(list_area.height);
    let previous = view.scroll.map_or(0, Cell::get);
    let offset = scroll_offset(previous, rows.len(), &selected, &context, height);
    if let Some(scroll) = view.scroll {
        scroll.set(offset);
    }
    for (row_index, row) in rows.into_iter().enumerate().skip(offset).take(height) {
        let y = list_area.y + (row_index - offset) as u16;
        let row_area = Rect::new(list_area.x, y, list_area.width, 1);
        let style = theme::row_style(selected.contains(&row_index));
        frame.render_widget(Paragraph::new(row.line).style(style), row_area);
        if let Some(art) = row.art {
            let art_x = list_area.right().saturating_sub(art.width);
            let art_area = Rect::new(art_x, y, art.width, 1);
            frame.render_widget(Paragraph::new(art.line.into_owned()).style(style), art_area);
        }
    }
}

/// Every row of the list for `width` columns: a rule over the feed and
/// one over the shelf under it when there is a shelf, and every story whole (its
/// title, then who shared it, when, where, and what reading it takes, then
/// its link and up to three bullets of its summary, its art beside them
/// when the list is wide enough: a video's thumbnail once the session has
/// painted it, the story padded to the picture's rows, else its ascii art)
/// with a plain rule between stories.
pub(crate) fn lay_out<'a>(view: &ArticleListView<'a>, width: u16) -> ListLayout<'a> {
    let mut rows: Vec<ListRow<'a>> = Vec::new();
    let mut stories: Vec<Range<usize>> = Vec::with_capacity(view.articles.len());
    let selected_index = view
        .selected_index
        .min(view.articles.len().saturating_sub(1));
    let sectioned = view.saved_len > 0;
    let shelf_start = view.articles.len() - view.saved_len;
    let full_width = usize::from(width);
    let with_art = width >= ART_MIN_LIST_WIDTH;

    for (index, item) in view.articles.iter().enumerate() {
        // A section's rule heads its first story; any other story is
        // parted from the one above by a plain rule.
        if sectioned && index == shelf_start {
            rows.push(section_rule(
                &format!("saved · {} of {NEWS_SAVED_LIMIT}", view.saved_count),
                full_width,
            ));
        } else if sectioned && index == 0 {
            rows.push(section_rule("latest", full_width));
        } else if index > 0 {
            rows.push(story_rule(full_width));
        }
        let art = match (with_art, view.pictures.get(&item.article.id)) {
            (false, _) => Art::None,
            (true, Some(picture)) => Art::Picture(picture),
            (true, None) => Art::Ascii(&item.article.ascii_art),
        };
        let text_width = full_width.saturating_sub(GUTTER + art.columns());
        let mut lines = story_rows(item, view, index >= shelf_start, text_width);
        lines.extend(detail_rows(&item.article, text_width));
        let pieces = art.pieces(lines.len());
        lines.resize(lines.len().max(pieces.len()), Line::default());
        let mut pieces = pieces.into_iter();
        let art_width = art.width() as u16;
        let start = rows.len();
        for line in lines {
            rows.push(ListRow {
                line,
                art: pieces.next().map(|line| RowArt {
                    line,
                    width: art_width,
                }),
            });
        }
        stories.push(start..rows.len());
    }
    let selected = stories.get(selected_index).cloned().unwrap_or(0..0);
    let context_start = selected_index
        .checked_sub(1)
        .and_then(|above| stories.get(above))
        // The first story reaches row 0, so walking back to it brings back
        // the section rule above it.
        .map_or(0, |above| above.start);
    let context_end = stories
        .get(selected_index + 1)
        .map_or(selected.end, |below| below.end);
    ListLayout {
        rows,
        selected,
        context: context_start..context_end,
    }
}

/// The compact list: one row a story in the same order as the full list,
/// the shelf last with no rules, each row the title behind its unread
/// dot, then `· example.com · 4m` dim, the title giving way first.
pub(crate) fn lay_out_compact(view: &ArticleListView<'_>, width: u16) -> ListLayout<'static> {
    let mut rows: Vec<ListRow<'static>> = Vec::new();
    let mut selected = 0..0;
    let selected_index = view
        .selected_index
        .min(view.articles.len().saturating_sub(1));
    let full_width = usize::from(width);
    let shelf_start = view.articles.len() - view.saved_len;
    for (index, item) in view.articles.iter().enumerate() {
        let on_shelf = index >= shelf_start;
        rows.push(ListRow {
            line: compact_row(item, view, on_shelf, full_width),
            art: None,
        });
        if index == selected_index {
            selected = index..index + 1;
        }
    }
    let context = selected_index.saturating_sub(1)..(selected_index + 2).min(rows.len());
    ListLayout {
        rows,
        selected,
        context,
    }
}

/// `● Title · example.com · 4m`: the dot as the full list draws it, the
/// title bright, the tail dim; the tail keeps its width and the title is
/// cut to what is left.
fn compact_row(
    item: &ArticleFeedItem,
    view: &ArticleListView<'_>,
    on_shelf: bool,
    width: usize,
) -> Line<'static> {
    let article = &item.article;
    let unread = !on_shelf && is_unread(item, view.marker);
    let dot = if unread {
        Span::styled(
            "● ",
            Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw(" ".repeat(GUTTER))
    };
    let tail = format!(
        " · {} · {}",
        domain_label(&article.url),
        format_relative_time_short(article.created)
    );
    let title_width = width.saturating_sub(GUTTER + text_layout::width(tail.as_str()));
    Line::from(vec![
        dot,
        Span::styled(
            text_layout::ellipsize(article.title.trim(), title_width),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(tail, Style::default().fg(theme::TEXT_DIM())),
    ])
}

/// What follows a story's title and meta: its link, then up to
/// `SUMMARY_BULLETS` bullets of its summary.
fn detail_rows(article: &Article, text_width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(vec![
        Span::raw(" ".repeat(GUTTER)),
        Span::styled(
            text_layout::ellipsize(&article.url, text_width),
            Style::default()
                .fg(theme::TEXT_FAINT())
                .add_modifier(Modifier::ITALIC),
        ),
    ])];
    for point in summary_points(&article.summary)
        .iter()
        .take(SUMMARY_BULLETS)
    {
        for text in bullet_rows(point, text_width) {
            lines.push(Line::from(vec![
                Span::raw(" ".repeat(GUTTER)),
                Span::styled(text, Style::default().fg(theme::TEXT())),
            ]));
        }
    }
    lines
}

/// A story's two rows: the title behind its unread dot, and the meta.
fn story_rows(
    item: &ArticleFeedItem,
    view: &ArticleListView<'_>,
    on_shelf: bool,
    text_width: usize,
) -> Vec<Line<'static>> {
    let article = &item.article;
    // The dot says "new since your last visit", which is the feed's story
    // to tell: the shelf is a list the reader made.
    let unread = !on_shelf && is_unread(item, view.marker);
    let dot = if unread {
        Span::styled(
            "● ",
            Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw(" ".repeat(GUTTER))
    };
    let title = Line::from(vec![
        dot,
        Span::styled(
            text_layout::ellipsize(article.title.trim(), text_width),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        ),
    ]);

    let separator = || Span::styled(" · ", Style::default().fg(theme::TEXT_FAINT()));
    let mut meta = vec![
        Span::raw(" ".repeat(GUTTER)),
        // Amber but not bold: the title leads the story.
        Span::styled(
            format!("@{}", item.author_username),
            Style::default().fg(theme::AMBER()),
        ),
        separator(),
        Span::styled(
            format_relative_time_short(article.created),
            Style::default().fg(theme::TEXT_DIM()),
        ),
        separator(),
        Span::styled(
            domain_label(&article.url),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
    ];
    if let Some(label) = reading_label(item, view.watch_positions) {
        meta.push(separator());
        meta.push(Span::styled(
            label.text(),
            match label {
                ReadingLabel::Watch | ReadingLabel::Resume(_) => {
                    Style::default().fg(theme::AMBER())
                }
                ReadingLabel::Minutes(_) | ReadingLabel::Link => {
                    Style::default().fg(theme::TEXT_DIM())
                }
            },
        ));
    }
    vec![title, Line::from(meta)]
}

/// `━━ label ━━━…` across the width: a tile title rule's shape, drawn heavy
/// so a section stands out from the light rules between stories, in the
/// News list's own colours (a bold dim amber label on `BORDER`).
fn section_rule(label: &str, width: usize) -> ListRow<'static> {
    let lead = "━━ ";
    let used = text_layout::width(lead) + text_layout::width(label) + 1;
    let tail = "━".repeat(width.saturating_sub(used));
    ListRow {
        line: Line::from(vec![
            Span::styled(lead, Style::default().fg(theme::BORDER())),
            Span::styled(
                label.to_string(),
                Style::default()
                    .fg(theme::AMBER_DIM())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {tail}"), Style::default().fg(theme::BORDER())),
        ]),
        art: None,
    }
}

/// The `───…` that parts one story from the next, in `BORDER`.
fn story_rule(width: usize) -> ListRow<'static> {
    ListRow {
        line: Line::from(Span::styled(
            "─".repeat(width),
            Style::default().fg(theme::BORDER()),
        )),
        art: None,
    }
}

/// A summary point behind its bullet, wrapped to `width` with its later
/// rows hung under the text, the way the reader sets bullets: at most
/// `BULLET_ROWS` rows, the last one clipped with an ellipsis when the point
/// runs on.
fn bullet_rows(point: &str, width: usize) -> Vec<String> {
    let text_width = width.saturating_sub(BULLET_HANG).max(1);
    let mut wrapped = wrap_plain_line(point, text_width);
    if wrapped.len() > BULLET_ROWS {
        wrapped.truncate(BULLET_ROWS);
        if let Some(last) = wrapped.last_mut() {
            *last = text_layout::ellipsize(&format!("{last} …"), text_width);
        }
    }
    let mut rows = Vec::new();
    for (index, text) in wrapped.into_iter().enumerate() {
        let lead = if index == 0 { "• " } else { "  " };
        rows.push(format!("{lead}{text}"));
    }
    rows
}

/// The #lounge card is this wide at least before its art goes beside it.
const LOUNGE_ART_MIN_WIDTH: usize = 40;
/// And this wide before a video's thumbnail does: the picture is wider
/// than the ascii art, and narrower than this it would leave the text a
/// sliver. Under it a video card keeps its ascii art.
const LOUNGE_PICTURE_MIN_WIDTH: usize = 60;

/// In front of the title of a video to watch: a News video's card (Enter
/// opens its reader, where `w` plays it), and the preview of a YouTube link
/// in chat (Enter plays it).
pub(crate) const WATCH_MARK: &str = "▶ ";

/// What a folded card says its story is about: the sentence written for it,
/// else its summary's first point.
fn card_blurb(article: &Article) -> Option<String> {
    match &article.blurb {
        Some(blurb) => Some(blurb.clone()),
        None => summary_points(&article.summary).into_iter().next(),
    }
}

/// A News share's card in #lounge, drawn in place of its message's line
/// (`📰 Title url`), in `width` columns. Fresh (`card_form` at `now_utc`):
/// the title, up to three bullets of the summary one row each, where it is
/// from and what it takes, and the line that sends the room to News; the
/// story's art at the right when the card is wide enough. `picture` is its
/// video's thumbnail as this terminal paints it (`news::State::pictures`):
/// it takes the art's place on a card wide enough for it, the card padded
/// to its rows. Folded: the title, one line on what it is about and where
/// it is from, the whole width and no art. A video's title is behind
/// [`WATCH_MARK`] in both. Chat lays the rows under the author's header.
pub(crate) fn lounge_card_lines(
    item: &ArticleFeedItem,
    picture: Option<&[Line<'static>]>,
    width: usize,
    now_utc: DateTime<Utc>,
) -> Vec<Line<'static>> {
    let article = &item.article;
    let form = card_form(article.created, now_utc);
    let art = match (form, picture) {
        (CardForm::Folded, _) => Art::None,
        (CardForm::Fresh, Some(picture)) if width >= LOUNGE_PICTURE_MIN_WIDTH => {
            Art::Picture(picture)
        }
        (CardForm::Fresh, Some(_) | None) if width >= LOUNGE_ART_MIN_WIDTH => {
            Art::Ascii(&article.ascii_art)
        }
        (CardForm::Fresh, Some(_) | None) => Art::None,
    };
    let text_width = width.saturating_sub(art.columns());
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let watch_mark = match is_watchable(&article.url) {
        true => WATCH_MARK,
        false => "",
    };

    let mut rows: Vec<Vec<Span<'static>>> = vec![vec![Span::styled(
        text_layout::ellipsize(
            &format!("📰 {watch_mark}{}", article.title.trim()),
            text_width,
        ),
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD),
    )]];
    match form {
        CardForm::Fresh => {
            for point in summary_points(&article.summary)
                .iter()
                .take(SUMMARY_BULLETS)
            {
                rows.push(vec![Span::styled(
                    text_layout::ellipsize(&format!("• {point}"), text_width),
                    Style::default().fg(theme::CHAT_BODY()),
                )]);
            }
        }
        CardForm::Folded => {
            if let Some(line) = card_blurb(article) {
                rows.push(vec![Span::styled(
                    text_layout::ellipsize(&line, text_width),
                    Style::default().fg(theme::CHAT_BODY()),
                )]);
            }
        }
    }

    let mut meta = vec![Span::styled(domain_label(&article.url), faint)];
    if let Some(label) = reading_label(item, &HashMap::new()) {
        meta.push(Span::styled(" · ", faint));
        meta.push(Span::styled(
            label.text(),
            match label {
                ReadingLabel::Watch | ReadingLabel::Resume(_) => {
                    Style::default().fg(theme::AMBER())
                }
                ReadingLabel::Minutes(_) | ReadingLabel::Link => {
                    Style::default().fg(theme::TEXT_DIM())
                }
            },
        ));
    }
    meta.push(Span::styled(" · Enter to open", faint));
    rows.push(meta);
    match form {
        CardForm::Fresh => rows.push(vec![
            Span::styled("share a link in News · ", faint),
            Span::styled(
                format!("+{NEWS_SHARE_REWARD_CHIPS} chips"),
                Style::default().fg(theme::AMBER_DIM()),
            ),
        ]),
        CardForm::Folded => {}
    }

    let pieces = art.pieces(rows.len());
    rows.resize(rows.len().max(pieces.len()), Vec::new());
    let mut pieces = pieces.into_iter();
    rows.into_iter()
        .map(|spans| {
            let spans = text_layout::clip_spans(spans, text_width);
            match pieces.next() {
                Some(piece) => {
                    let used: usize = spans.iter().map(Span::width).sum();
                    let mut spans = spans;
                    spans.push(Span::raw(" ".repeat(text_width - used + 1)));
                    spans.extend(piece.into_owned().spans);
                    Line::from(spans)
                }
                None => Line::from(spans),
            }
        })
        .collect()
}

/// The card meta's last segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadingLabel {
    /// How long the story's text takes to read.
    Minutes(u16),
    /// No text to read here: an X post, a page the fetch could not read.
    Link,
    /// A video, for everyone: watching is the user's intent, and `w` says
    /// what their setup needs when it cannot play.
    Watch,
    /// A video this reader is partway through: `w` picks up here.
    Resume(WatchPosition),
}

impl ReadingLabel {
    pub(crate) fn text(self) -> String {
        match self {
            Self::Minutes(minutes) => format!("{minutes} min read"),
            Self::Link => "link".to_string(),
            Self::Watch => "watch".to_string(),
            Self::Resume(position) => format!("▶ {}", position_label(position)),
        }
    }
}

/// The card's reading label; nothing while a page's fetch is pending. A
/// video never gets text, so it reads `watch` whatever its body says, or
/// where this reader left it when they are partway through.
pub(crate) fn reading_label(
    item: &ArticleFeedItem,
    watch_positions: &HashMap<Uuid, WatchPosition>,
) -> Option<ReadingLabel> {
    if is_watchable(&item.article.url) {
        return Some(match watch_positions.get(&item.article.id) {
            Some(position) => ReadingLabel::Resume(*position),
            None => ReadingLabel::Watch,
        });
    }
    match item.body {
        BodyStatus::Ready { reading_minutes } => Some(ReadingLabel::Minutes(reading_minutes)),
        BodyStatus::Pending => None,
        BodyStatus::Unavailable => Some(ReadingLabel::Link),
    }
}

fn ascii_preview_if_fit(ascii_art: &str, target_width: usize, max_lines: usize) -> Vec<String> {
    if target_width == 0 || max_lines == 0 {
        return Vec::new();
    }

    let lines = format_news_ascii_art_for_display(ascii_art, max_lines);
    if lines.is_empty() {
        return Vec::new();
    }

    let max_line_width = lines
        .iter()
        .map(|line| text_layout::width(line.as_str()))
        .max()
        .unwrap_or(0);
    if max_line_width > target_width {
        return Vec::new();
    }

    lines.into_iter().take(max_lines).collect()
}

/// The summary's points, one a line, each without the bullet mark it came
/// with.
fn summary_points(text: &str) -> Vec<String> {
    text.replace("\\n", "\n")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.trim_start_matches('•')
                .trim_start_matches('-')
                .trim()
                .to_string()
        })
        .collect()
}

pub(crate) fn split_summary_bullets(text: &str) -> Vec<String> {
    summary_points(text)
        .into_iter()
        .map(|point| format!("• {point}"))
        .collect()
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
