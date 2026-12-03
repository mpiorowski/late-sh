//! The live strip's frame: one thing happening in the house, the headline
//! of the Home `now` tile (`../zen/now.rs`). It is up only while something
//! just happened (`state.rs`), so it appearing is the news; it never draws
//! an empty state. The tile draws it as its headline row (`headline_line`,
//! wearing the tile's `s` digit for it), and while it is fresh the picture
//! over that row (`picture_lines`): beside its words where the tile is wide,
//! alone where it is narrow (`PictureForm`). The picture is the source's own: a daily match paints its board
//! (`lobby/daily/live_strip.rs`), a booth track its thumbnail
//! (`audio/booth/live.rs`), a stream its on-air mark (`stream/live.rs`), a
//! door game its own door's dungeon in ASCII (`door/spectate/live.rs`), all
//! unframed: the tile is the frame.

use crate::app::common::text_layout;

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::app::{
    audio::booth::live as booth_live,
    common::theme,
    door::{realm::live as realm_live, spectate::live as door_live},
    games::pool_core::canvas::Rgb,
    lobby::daily::{live_board::canvas_background, live_strip as match_strip},
    statusline::data::TITLE_COLS,
    stream::live as stream_live,
};

use super::state::LiveStripView;

/// Rows of the picture column: tall enough for a chess board at one row a
/// rank. Anything shorter is centred in it.
pub(crate) const PICTURE_ROWS: u16 = 8;
/// The picture's column: wide enough for an eight-cell grid board at two
/// columns a cell.
pub(crate) const PICTURE_COLS: u16 = 21;
/// Narrower than this and the words beside the picture have no room.
pub(crate) const MIN_FULL_WIDTH: u16 = 56;
/// Columns between the picture and the words.
pub(crate) const GAP: u16 = 2;
/// The headline row's key at its right edge and the space before it, as
/// every row of the tile lays its key out.
const KEY_COLS: usize = 3;
/// The mark the tile's event rows lead with, the headline's and the live
/// rows' (`panel.rs`), as the tables lead with theirs.
pub(crate) const EVENT_MARK: &str = "\u{2022} ";

/// How the picture is drawn over the headline row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PictureForm {
    /// The picture in its column with the words beside it:
    /// `PICTURE_ROWS` rows, on a tile `MIN_FULL_WIDTH` wide.
    Wide,
    /// The picture's own rows, each centred in the tile.
    Tall,
}

/// What a source paints in the full form.
pub(crate) struct StripBody {
    /// Up to `PICTURE_ROWS` lines, each `PICTURE_COLS` wide at most.
    pub picture: Vec<Line<'static>>,
    /// One entry per picture row, each inside the budget it was given.
    pub words: Vec<Vec<Span<'static>>>,
}

/// The picture in `form`, `width` columns wide: what the tile paints over
/// the headline row while the strip is fresh. The tile measures it by its
/// lines, so its height is never guessed apart from its drawing.
pub(crate) fn picture_lines(
    width: u16,
    form: PictureForm,
    strip: &LiveStripView<'_>,
) -> Vec<Line<'static>> {
    match form {
        PictureForm::Wide => wide_lines(width, strip, canvas_background()),
        PictureForm::Tall => body(width, strip, canvas_background())
            .picture
            .into_iter()
            .take(usize::from(PICTURE_ROWS))
            .map(|row| centred_in(width, row))
            .collect(),
    }
}

/// The wide form: the picture in its column with the words beside it,
/// `PICTURE_ROWS` rows. `background` is what a painted picture blends into.
pub(crate) fn wide_lines(
    width: u16,
    strip: &LiveStripView<'_>,
    background: Rgb,
) -> Vec<Line<'static>> {
    frame_lines(body(width, strip, background))
}

/// Whether the source asks to be lit: the tile's rule glows while it does.
pub(crate) fn glows(strip: &LiveStripView<'_>) -> bool {
    match strip {
        LiveStripView::Match(strip) => match_strip::glow(strip),
        LiveStripView::Track(track) => booth_live::glow(track),
        LiveStripView::Stream(_) => stream_live::glow(),
        LiveStripView::DoorGame(_) => door_live::glow(),
        LiveStripView::Realm(realm) => realm_live::glow(realm),
    }
}

/// A source's full body, the words laid out beside the picture column.
/// `background` is what a painted picture blends into.
fn body(width: u16, strip: &LiveStripView<'_>, background: Rgb) -> StripBody {
    let budget = usize::from(width.saturating_sub(PICTURE_COLS + GAP));
    match strip {
        LiveStripView::Match(strip) => match_strip::body(budget, strip, background),
        LiveStripView::Track(track) => booth_live::body(budget, track),
        LiveStripView::Stream(stream) => stream_live::body(budget, stream),
        LiveStripView::DoorGame(game) => door_live::body(budget, game),
        LiveStripView::Realm(realm) => realm_live::body(budget, realm),
    }
}

/// One picture row cut to `width` and centred in it.
fn centred_in(width: u16, row: Line<'static>) -> Line<'static> {
    let mut spans = text_layout::clip_spans_plain(row.spans, usize::from(width));
    let drawn: usize = spans.iter().map(|span| span.width()).sum();
    let left = usize::from(width).saturating_sub(drawn) / 2;
    spans.insert(0, Span::raw(" ".repeat(left)));
    Line::from(spans)
}

/// A source's body in the wide form: the picture centred in its column, the
/// words beside it.
fn frame_lines(body: StripBody) -> Vec<Line<'static>> {
    let StripBody { mut picture, words } = body;
    let mut lines = Vec::with_capacity(usize::from(PICTURE_ROWS));

    picture.truncate(PICTURE_ROWS as usize);
    // Centre whatever the source drew in the fixed band.
    let top = (PICTURE_ROWS as usize).saturating_sub(picture.len()) / 2;
    let mut rows: Vec<Line<'static>> = (0..top).map(|_| Line::from("")).collect();
    rows.append(&mut picture);
    while rows.len() < PICTURE_ROWS as usize {
        rows.push(Line::from(""));
    }

    for (row, words) in rows.into_iter().zip(words) {
        let mut spans = text_layout::clip_spans_plain(row.spans, usize::from(PICTURE_COLS));
        let drawn: usize = spans.iter().map(|span| span.width()).sum();
        let pad = usize::from(PICTURE_COLS + GAP).saturating_sub(drawn);
        spans.push(Span::raw(" ".repeat(pad)));
        spans.extend(words);
        lines.push(Line::from(spans));
    }
    lines
}

/// The headline row: the event mark lit, what the source says in a line,
/// and `key` at the right edge (the tile's `s` digit for it, blank when it
/// has none), as every row of the tile wears its own.
pub(crate) fn headline_line(width: u16, strip: &LiveStripView<'_>, key: &str) -> Line<'static> {
    let room = usize::from(width).saturating_sub(text_layout::width(EVENT_MARK) + KEY_COLS);
    let body = compact_body_spans(room as u16, strip);
    let used: usize = body.iter().map(|span| span.width()).sum();
    let mut spans = vec![Span::styled(
        EVENT_MARK,
        Style::default().fg(theme::AMBER()),
    )];
    spans.extend(body);
    spans.push(Span::raw(" ".repeat(room.saturating_sub(used))));
    spans.push(Span::styled(
        text_layout::pad_left(key, KEY_COLS),
        Style::default()
            .fg(theme::AMBER_DIM())
            .add_modifier(Modifier::BOLD),
    ));
    Line::from(spans)
}

/// What the source says in a line, `rest` columns at most.
fn compact_body_spans(rest: u16, strip: &LiveStripView<'_>) -> Vec<Span<'static>> {
    match strip {
        LiveStripView::Match(strip) => match_strip::compact_spans(rest, strip),
        LiveStripView::Track(track) => booth_live::compact_spans(rest, track),
        LiveStripView::Stream(stream) => stream_live::compact_spans(rest, stream),
        LiveStripView::DoorGame(game) => door_live::compact_spans(rest, game),
        LiveStripView::Realm(realm) => realm_live::compact_spans(rest, realm),
    }
}

/// What the strip shows, as the status line's Live segment reads it
/// (`statusline/`): the source's own one-row form, laid out for the bar's
/// one title cap, `statusline::data::TITLE_COLS` (each source leads with
/// what matters most at that width).
pub(crate) fn status_text(strip: &LiveStripView<'_>) -> String {
    compact_body_spans(TITLE_COLS as u16, strip)
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// One piece of a key hint: a key to press, or the words around it.
pub(crate) enum HintPart<'a> {
    Key(&'a str),
    Text(&'a str),
}

/// A key hint in words (`7 for the board`, Home's board-day row): each key in
/// amber like the hint bars, the words faint. Too narrow for the whole hint,
/// it falls back to one faint truncated run.
pub(crate) fn key_hint_spans(budget: usize, parts: &[HintPart<'_>]) -> Vec<Span<'static>> {
    let faint = Style::default().fg(theme::TEXT_FAINT());
    let full: String = parts
        .iter()
        .map(|part| match part {
            HintPart::Key(text) | HintPart::Text(text) => *text,
        })
        .collect();
    if text_layout::width(&full) > budget {
        return vec![Span::styled(text_layout::ellipsize(&full, budget), faint)];
    }
    parts
        .iter()
        .map(|part| match part {
            HintPart::Key(key) => Span::styled(
                key.to_string(),
                Style::default()
                    .fg(theme::AMBER_DIM())
                    .add_modifier(Modifier::BOLD),
            ),
            HintPart::Text(text) => Span::styled(text.to_string(), faint),
        })
        .collect()
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
