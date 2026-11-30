//! What the house can watch or read right now, one row per thing, as the
//! Home `now` tile lists it under the headline (`../zen/now.rs`). Three
//! kinds today: a stream that has gone live (who, the title, how many are
//! watching), a live game on a watchable door (which game, where its
//! player is or how long they have been in, how many have the watch open;
//! who is playing is the watch's to say, a handle is long and the row is
//! not), and a News share still fresh (the title, and a dot while it is
//! unread), still in view after its card in #lounge has scrolled away.
//! Every row leads with the event mark (`ui::EVENT_MARK`, the headline's
//! too) and says what it is next, `stream`, the game's name or `news`, the
//! mark and the word in the kind's own color, so a glance tells the rows
//! apart.
//! A deadchannel run or fight lands here as a new [`LivePanelRow`] variant
//! with its own row text and its own [`PanelTarget`] for the click.
//!
//! The tile hands the rows however many slots it can spare, and the floor
//! rule (`rows`, then `panel_lines`) shares them: every kind with something
//! gets one row first, then the leftover goes by priority, streams before
//! games before news, and what does not fit folds into a `+N more` row. So
//! two streams never push the games off, and a stream and a game never
//! push the one fresh link off. The rows that made it are then shown
//! grouped, streams on top, games, news last, newest first within a kind:
//! the floor rule decides what is listed, not where.
//!
//! Every row ends in its key, `s` and the number the tile gives it, drawn
//! the way the music panel draws `v1` to `v5`: `s` then the digit opens it
//! from the keyboard and a click on the row opens it, both off the targets
//! the tile's draw records (`../zen/input.rs`, `open_now_key`).

use crate::app::common::text_layout;

use chrono::{DateTime, Duration, Utc};
use late_core::models::article::ArticleFeedItem;
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use uuid::Uuid;

use crate::app::chat::news::state::{Reads, is_unread_at};
use crate::app::common::theme;
use crate::app::door::spectate::{
    state::{LiveGameKey, LiveRow},
    svc::OpenWatches,
    ui::duration_label,
};
use crate::app::stream::registry::LiveStreamView;

use super::pick::{LiveSource, Viewer};
use super::ui::EVENT_MARK;

/// How long a News share stays on the panel: reading it is still possible
/// long after, but after an hour it is the News room's, not the room's.
pub(crate) const NEWS_LIFETIME: Duration = Duration::hours(1);
/// The row's key at the right edge, `s1`, and the space before it.
const KEY_COLS: usize = 3;
/// The last row number a key reaches: `s` takes one digit.
pub(crate) const LAST_KEYED_ROW: usize = 9;
/// The first column: what the row is. `stream`, the game's name
/// (`nethack` fills it), or `news`.
const KIND_COLS: usize = 7;
const STREAM_KIND: &str = "stream";
const NEWS_KIND: &str = "news";

/// One thing the house can watch or read, as the panel lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LivePanelRow {
    /// A stream that has gone live (`LiveStreamView::went_live_at` set).
    Stream {
        user_id: Uuid,
        username: String,
        title: String,
        went_live_at: DateTime<Utc>,
        /// Viewers on the watch page, as the registry counts them.
        watching: usize,
    },
    DoorGame {
        key: LiveGameKey,
        /// Where the player is, as the host read it off the game; empty
        /// until it has, and the row shows the time in instead.
        status: String,
        started_unix: u64,
        /// People with the game's watch open.
        watching: usize,
    },
    /// A News article shared within [`NEWS_LIFETIME`].
    News {
        article_id: Uuid,
        title: String,
        /// Newer than the reader's News cursor: the badge's rule, so the
        /// dot clears when the News room is visited, as the badge does.
        unread: bool,
    },
}

impl LivePanelRow {
    /// The kind's place on the panel: streams on top, games, news last.
    /// Also the floor rule's priority for the leftover rows.
    fn rank(&self) -> usize {
        match self {
            LivePanelRow::Stream { .. } => 0,
            LivePanelRow::DoorGame { .. } => 1,
            LivePanelRow::News { .. } => 2,
        }
    }

    /// What a click on the row opens.
    pub fn target(&self) -> PanelTarget {
        match self {
            LivePanelRow::Stream { user_id, .. } => PanelTarget::Stream(*user_id),
            LivePanelRow::DoorGame { key, .. } => PanelTarget::DoorGame(*key),
            LivePanelRow::News { article_id, .. } => PanelTarget::News(*article_id),
        }
    }

    /// Whether this row lists what the strip is showing as `source`, so the
    /// tile lists it once: as the headline.
    fn is_source(&self, source: LiveSource) -> bool {
        match (self, source) {
            (LivePanelRow::Stream { user_id, .. }, LiveSource::Stream(streamer)) => {
                *user_id == streamer
            }
            (LivePanelRow::DoorGame { key, .. }, LiveSource::DoorGame(live)) => *key == live,
            (LivePanelRow::Stream { .. }, _)
            | (LivePanelRow::DoorGame { .. }, _)
            | (LivePanelRow::News { .. }, _) => false,
        }
    }
}

/// What a panel row opens, one per [`LivePanelRow`] kind. The first two
/// are things the strip can show too and open the way the strip opens
/// them; a News share is the panel's alone, since the strip never shows
/// one (a share is its card in #lounge).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelTarget {
    Stream(Uuid),
    DoorGame(LiveGameKey),
    News(Uuid),
}

/// The rows in floor order: the floor rule over the streams that have gone
/// live (a pending one has no stamp and is not listed, so the tile never
/// points at a black screen), the watchable doors' live games with the
/// open-watch count on each, and the News shares younger than
/// [`NEWS_LIFETIME`] (unread against `reads`), each kind newest first, the
/// kinds in `rank` order. What the strip shows as the headline (`headline`)
/// is left out: the tile lists it there. So are the `viewer`'s own stream
/// and game (`Viewer::owns`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn rows(
    streams: &[LiveStreamView],
    live: &[LiveRow],
    articles: &[ArticleFeedItem],
    reads: &Reads,
    open_watches: &OpenWatches,
    headline: Option<LiveSource>,
    viewer: Viewer<'_>,
    now: DateTime<Utc>,
) -> Vec<LivePanelRow> {
    let mut streams: Vec<(DateTime<Utc>, LivePanelRow)> = streams
        .iter()
        .filter(|stream| !viewer.owns(LiveSource::Stream(stream.user_id), live))
        .filter_map(|stream| {
            let went_live_at = stream.went_live_at?;
            Some((
                went_live_at,
                LivePanelRow::Stream {
                    user_id: stream.user_id,
                    username: stream.username.clone(),
                    title: stream.title.clone(),
                    went_live_at,
                    watching: stream.watching,
                },
            ))
        })
        .collect();
    let mut games: Vec<(u64, LivePanelRow)> = live
        .iter()
        .filter(|row| !viewer.owns(LiveSource::DoorGame(row.key), live))
        .map(|row| {
            (
                row.entry.started_unix,
                LivePanelRow::DoorGame {
                    key: row.key,
                    status: row.entry.status.clone(),
                    started_unix: row.entry.started_unix,
                    watching: open_watches.watchers_of(row.key),
                },
            )
        })
        .collect();
    let mut news: Vec<(DateTime<Utc>, LivePanelRow)> = articles
        .iter()
        .filter(|item| now.signed_duration_since(item.article.created) < NEWS_LIFETIME)
        .map(|item| {
            (
                item.article.created,
                LivePanelRow::News {
                    article_id: item.article.id,
                    title: item.article.title.clone(),
                    unread: is_unread_at(item, reads),
                },
            )
        })
        .collect();
    streams.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    games.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    news.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    if let Some(source) = headline {
        streams.retain(|(_, row)| !row.is_source(source));
        games.retain(|(_, row)| !row.is_source(source));
    }
    arrange([
        streams.into_iter().map(|(_, row)| row).collect(),
        games.into_iter().map(|(_, row)| row).collect(),
        news.into_iter().map(|(_, row)| row).collect(),
    ])
}

/// The floor rule. `kinds` is each kind's rows newest first, in `rank`
/// order. The first row of every kind that has one comes first, then every
/// kind's rest in rank order: so whatever the slots, the floors are listed
/// before any kind's second row, and the leftover goes to the
/// highest-ranked kind with a second row. `panel_lines` groups what made it.
fn arrange<const KINDS: usize>(kinds: [Vec<LivePanelRow>; KINDS]) -> Vec<LivePanelRow> {
    let mut arranged = Vec::with_capacity(kinds.iter().map(Vec::len).sum());
    let mut rests: Vec<std::vec::IntoIter<LivePanelRow>> = Vec::with_capacity(KINDS);
    for kind in kinds {
        let mut rows = kind.into_iter();
        if let Some(first) = rows.next() {
            arranged.push(first);
        }
        rests.push(rows);
    }
    for rest in rests {
        arranged.extend(rest);
    }
    arranged
}

/// The rows in `slots` lines, each with what a click or its key opens: all
/// of them when they fit, else one fewer than the slots and a `+N more`
/// line that opens nothing, or the first alone in a single slot. The rows that made it show grouped by kind,
/// streams on top, newest first within a kind (the sort is stable). Each
/// row's key is `s` and its number, counting from `first_number`; a row
/// past `s9` has none. Nothing at all is no lines: the tile says nothing of
/// a quiet house.
pub(crate) fn panel_lines(
    width: u16,
    rows: &[LivePanelRow],
    slots: usize,
    first_number: usize,
    now: DateTime<Utc>,
) -> Vec<(Line<'static>, Option<PanelTarget>)> {
    if slots == 0 {
        return Vec::new();
    }
    // All of them when they fit, else all but one with `+N more` closing
    // them, or the first alone in a single slot.
    let shown = match (rows.len() <= slots, slots) {
        (true, _) => rows.len(),
        (false, 1) => 1,
        (false, _) => slots - 1,
    };
    let mut listed: Vec<&LivePanelRow> = rows[..shown].iter().collect();
    listed.sort_by_key(|row| row.rank());
    let mut lines: Vec<(Line<'static>, Option<PanelTarget>)> = listed
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            let number = first_number + index;
            let key = (number <= LAST_KEYED_ROW).then_some(number);
            (
                row_line(usize::from(width), key, row, now),
                Some(row.target()),
            )
        })
        .collect();
    if rows.len() > shown && slots > 1 {
        lines.push((
            Line::from(Span::styled(
                format!("+{} more", rows.len() - shown),
                Style::default().fg(theme::TEXT_FAINT()),
            )),
            None,
        ));
    }
    lines
}

/// What sits at a row's right edge: the viewers for something being
/// watched, the unread dot for a link.
enum Edge {
    Watching(usize),
    Unread(bool),
}

/// The unread mark on a link's row.
const UNREAD: &str = "\u{25cf}";

/// `• stream  dax late… ·3 s1`, `• nethack Xp3 Dlvl:4 s2`, `• news    a
/// titl… ● s3`: the event mark, what it is, then the middle, then the edge,
/// then the row's key at the right, `s` and its number, in the music
/// panel's key style (blank past the last digit a key reaches).
/// The mark and the kind take the kind's color: `stream` in
/// amber, since someone is on air; the game's name, since which game it
/// is matters more than who is in it; `news` faint, since a link is not
/// happening. The middle is the streamer and the title, where the player
/// is (or `12m in`; the handle is left to the watch's header), or the
/// link's title. It takes whatever the first column and the edge leave.
fn row_line(
    width: usize,
    number: Option<usize>,
    row: &LivePanelRow,
    now: DateTime<Utc>,
) -> Line<'static> {
    let (kind, kind_style, middle, edge) = match row {
        LivePanelRow::Stream {
            username,
            title,
            watching,
            ..
        } => (
            STREAM_KIND,
            Style::default().fg(theme::AMBER()),
            format!("{username} {title}"),
            Edge::Watching(*watching),
        ),
        LivePanelRow::DoorGame {
            key,
            status,
            started_unix,
            watching,
        } => {
            let place = match status.is_empty() {
                true => {
                    let now_unix = u64::try_from(now.timestamp()).unwrap_or(0);
                    format!(
                        "{} in",
                        duration_label(now_unix.saturating_sub(*started_unix) / 60)
                    )
                }
                false => status.clone(),
            };
            (
                key.game().slug(),
                Style::default().fg(theme::TEXT_DIM()),
                place,
                Edge::Watching(*watching),
            )
        }
        LivePanelRow::News { title, unread, .. } => (
            NEWS_KIND,
            Style::default().fg(theme::TEXT_FAINT()),
            title.clone(),
            Edge::Unread(*unread),
        ),
    };
    let edge = match edge {
        Edge::Watching(0) => String::new(),
        Edge::Watching(n) => format!(" \u{b7}{n}"),
        Edge::Unread(true) => format!(" {UNREAD}"),
        Edge::Unread(false) => String::new(),
    };
    let room = width.saturating_sub(
        text_layout::width(EVENT_MARK) + KIND_COLS + 1 + text_layout::width(&edge) + KEY_COLS,
    );
    let middle = text_layout::ellipsize(&middle, room);
    Line::from(vec![
        Span::styled(EVENT_MARK, kind_style),
        Span::styled(
            format!("{} ", text_layout::pad_right(kind, KIND_COLS)),
            kind_style,
        ),
        Span::styled(
            text_layout::pad_right(&middle, room),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
        Span::styled(edge, Style::default().fg(theme::AMBER_DIM())),
        Span::styled(
            match number {
                Some(number) => format!(" s{number}"),
                None => " ".repeat(KEY_COLS),
            },
            Style::default()
                .fg(theme::AMBER_DIM())
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

#[cfg(test)]
#[path = "panel_test.rs"]
mod panel_test;
