//! The house's tables (daily correspondence games) as the Home `now` tile
//! lists them under its other rows (`../../zen/now.rs`): passive, every
//! interaction lives in the modal (`Ctrl+G`), and a click on any of these
//! rows opens it.

use crate::app::common::text_layout;

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::app::common::theme;

use super::{
    state::DailyState,
    svc::{DailyChallengeItem, DailyFinishedItem, DailyMatchItem},
};
use crate::app::common::primitives::format_relative_time_short;

/// Inputs for the counts row, bundled so the pure line builder is easy to
/// drive from tests.
pub(crate) struct DailyPanelProps {
    pub open_count: usize,
    pub lobby_glow: bool,
    pub entry_count: usize,
    pub entry_cap: usize,
}

/// The key the counts row names at its right edge: `Ctrl+G` opens the Lobby.
const LOBBY_KEY: &str = " ^G";

/// One table in the Home tile's feed.
pub(crate) struct DailyFeedRow {
    pub game: &'static str,
    /// The challenger alone for an open challenge, `a·b` for a match.
    pub who: String,
    pub state: DailyFeedState,
    /// `2m`, `3h`: how long since the row's last change, computed by the
    /// caller so the line builder stays clock-free.
    pub age: String,
}

/// Where a table in the feed stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DailyFeedState {
    Open,
    Playing,
    Done,
}

/// Every table the snapshot knows, newest change first: open challenges by
/// their posting, matches by their last move, finished ones by their
/// finish. Finished tables stay only while a player has not seen the
/// result, which is as long as the snapshot carries them.
pub(crate) fn daily_feed_rows(state: &DailyState) -> Vec<DailyFeedRow> {
    let name = |username: &Option<String>| username.clone().unwrap_or_else(|| "player".to_string());
    let mut rows: Vec<(chrono::DateTime<chrono::Utc>, DailyFeedRow)> = Vec::new();
    for item in state.lobby() {
        let DailyChallengeItem {
            game,
            created,
            challenger_username,
            ..
        } = item;
        rows.push((
            *created,
            DailyFeedRow {
                game: game.label(),
                who: name(challenger_username),
                state: DailyFeedState::Open,
                age: format_relative_time_short(*created),
            },
        ));
    }
    for item in state.all_matches() {
        let DailyMatchItem {
            game,
            challenger_username,
            opponent_username,
            updated,
            ..
        } = item;
        rows.push((
            *updated,
            DailyFeedRow {
                game: game.label(),
                who: format!("{}·{}", name(challenger_username), name(opponent_username)),
                state: DailyFeedState::Playing,
                age: format_relative_time_short(*updated),
            },
        ));
    }
    for item in state.all_finished() {
        let DailyFinishedItem {
            game,
            challenger_username,
            opponent_username,
            finished_at,
            ..
        } = item;
        rows.push((
            *finished_at,
            DailyFeedRow {
                game: game.label(),
                who: format!("{}·{}", name(challenger_username), name(opponent_username)),
                state: DailyFeedState::Done,
                age: format_relative_time_short(*finished_at),
            },
        ));
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// The counts row's inputs off the board; `lobby_glow` is whether an open
/// challenge is unseen (`LobbyState::glow`).
pub(crate) fn daily_panel_props(state: &DailyState, lobby_glow: bool) -> DailyPanelProps {
    DailyPanelProps {
        open_count: state.lobby().len(),
        lobby_glow,
        entry_count: state.entry_count(),
        entry_cap: state.entry_cap(),
    }
}

/// The latest tables, newest change first, as many as `rows` holds, each
/// `○ chess srw 2m`: the state as the marker, the age flush right. A quiet
/// board says so in one faint row.
pub(crate) fn feed_lines(width: u16, feed: &[DailyFeedRow], rows: usize) -> Vec<Line<'static>> {
    if rows == 0 {
        return Vec::new();
    }
    if feed.is_empty() {
        return vec![Line::from(Span::styled(
            "no tables yet",
            Style::default().fg(theme::TEXT_FAINT()),
        ))];
    }
    feed.iter()
        .take(rows)
        .map(|row| feed_line(width, row))
        .collect()
}

/// The counts row the tile closes on: `2 open · 1/4` with ` ^G` at the
/// right edge, the open count glowing while a challenge is unseen.
pub(crate) fn counts_line(width: u16, props: &DailyPanelProps) -> Line<'static> {
    let key_cols = text_layout::width(LOBBY_KEY);
    let mut line = status_line(width.saturating_sub(key_cols as u16), props);
    let used = line.width();
    line.spans.push(Span::raw(
        " ".repeat(usize::from(width).saturating_sub(used + key_cols)),
    ));
    line.spans.push(Span::styled(
        LOBBY_KEY,
        Style::default()
            .fg(theme::AMBER_DIM())
            .add_modifier(Modifier::BOLD),
    ));
    line
}

/// `○ chess srw        2m` / `● pool srw·crk     5m` / `· chess crk·srw    1h`:
/// the state as a marker, the game dim, the names bright while the table is
/// live and faint once it is done, the age flush right.
fn feed_line(width: u16, row: &DailyFeedRow) -> Line<'static> {
    let (marker, marker_style, who_style) = match row.state {
        DailyFeedState::Open => (
            "○ ",
            Style::default().fg(theme::AMBER()),
            Style::default().fg(theme::TEXT_BRIGHT()),
        ),
        DailyFeedState::Playing => (
            "● ",
            Style::default().fg(theme::SUCCESS()),
            Style::default().fg(theme::TEXT_BRIGHT()),
        ),
        DailyFeedState::Done => (
            "· ",
            Style::default().fg(theme::TEXT_FAINT()),
            Style::default().fg(theme::TEXT_DIM()),
        ),
    };
    let age_w = text_layout::width(&row.age);
    let game = format!("{} ", row.game);
    let fixed = 2 + text_layout::width(&game) + age_w + 1;
    let who = text_layout::ellipsize(&row.who, (width as usize).saturating_sub(fixed));
    let pad = (width as usize)
        .saturating_sub(2 + text_layout::width(&game) + text_layout::width(&who) + age_w)
        .max(1);
    Line::from(vec![
        Span::styled(marker.to_string(), marker_style),
        Span::styled(game, Style::default().fg(theme::TEXT_DIM())),
        Span::styled(who, who_style),
        Span::raw(" ".repeat(pad)),
        Span::styled(row.age.clone(), Style::default().fg(theme::TEXT_FAINT())),
    ])
}

/// `2 open · 1/4`: open lobby challenges and your entry usage in one row.
/// The open count glows while there are unseen challenges; the entries part
/// stays faint so the liquidity signal carries the row.
fn status_line(width: u16, props: &DailyPanelProps) -> Line<'static> {
    let open_style = if props.lobby_glow {
        Style::default()
            .fg(theme::AMBER())
            .add_modifier(Modifier::BOLD)
    } else if props.open_count > 0 {
        Style::default().fg(theme::TEXT_DIM())
    } else {
        Style::default().fg(theme::TEXT_FAINT())
    };
    let open_text = format!("{} open", props.open_count);
    let entries_text = format!(" · {}/{}", props.entry_count, props.entry_cap);
    let budget = (width as usize).saturating_sub(text_layout::width(&open_text));
    Line::from(vec![
        Span::styled(open_text, open_style),
        Span::styled(
            text_layout::ellipsize(&entries_text, budget),
            Style::default().fg(theme::TEXT_FAINT()),
        ),
    ])
}

#[cfg(test)]
#[path = "panel_test.rs"]
mod panel_test;
