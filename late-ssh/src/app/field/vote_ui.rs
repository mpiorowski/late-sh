//! The vote on the Arcade page: the games the house can pick from, how the
//! count stands, and when it closes.

use chrono::{DateTime, Utc};
use late_core::models::field::FieldGame;
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::board::took;
use super::state::Hit;
use super::ui::FieldView;
use super::vote::VoteView;
use crate::app::arcade::ui::centered_rect;
use crate::app::common::theme;

const COLS: u16 = 64;
/// Lines a game takes: its name and count, a line about it, a blank.
const OPTION_ROWS: u16 = 3;
/// Lines above the first game.
const HEAD_ROWS: u16 = 2;
/// Columns a game's name gets, and the longest bar.
const NAME_COLS: usize = 12;
const BAR_COLS: u32 = 24;

/// Where the games were last drawn, so a click finds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ballot {
    pub area: Rect,
    pub options: usize,
}

impl Ballot {
    pub(super) fn hit(self, x: u16, y: u16) -> Option<Hit> {
        if !self.area.contains(Position { x, y }) {
            return None;
        }
        let line = (y - self.area.y).checked_sub(HEAD_ROWS)?;
        let option = usize::from(line / OPTION_ROWS);
        (option < self.options && line % OPTION_ROWS < OPTION_ROWS - 1)
            .then_some(Hit::Option(option))
    }
}

/// One line on what a game is, for somebody who has not played it.
fn pitch(game: FieldGame) -> &'static str {
    match game {
        FieldGame::Minefield => "Minesweeper on a huge board.",
        FieldGame::Mural => "A hidden picture in nonograms. Nobody knows what it is.",
        FieldGame::Quilt => "Sudokus sewn together at the corners.",
    }
}

pub(super) fn draw(frame: &mut Frame, area: Rect, view: &FieldView<'_>, vote: &VoteView) -> Ballot {
    let lines = lines(
        vote,
        view.state.option(),
        vote.pick_of(view.state.user_id()),
        view.now,
    );
    let block = centered_rect(
        area,
        COLS.min(area.width),
        (lines.len() as u16).min(area.height),
    );
    frame.render_widget(Paragraph::new(lines), block);
    Ballot {
        area: block,
        options: vote.options.len(),
    }
}

pub(super) fn lines(
    vote: &VoteView,
    cursor: usize,
    pick: Option<FieldGame>,
    now: DateTime<Utc>,
) -> Vec<Line<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    if let Some(game) = vote.decided() {
        return decided_lines(vote, game, now);
    }
    let mut lines = vec![
        Line::from(Span::styled(
            format!("  What do we play for board {}?", vote.next_number),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        )),
        Line::default(),
    ];
    for (index, option) in vote.options.iter().enumerate() {
        let on = index == cursor;
        let name_style = match on {
            true => Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
            false => Style::default().fg(theme::TEXT()),
        };
        let bar = match vote.votes() {
            0 => 0,
            all => (option.votes * BAR_COLS).div_ceil(all),
        };
        let mut spans = vec![
            Span::styled(if on { "> " } else { "  " }, name_style),
            Span::styled(format!("{:<NAME_COLS$}", option.game.title()), name_style),
            Span::styled(
                "\u{2588}".repeat(bar as usize),
                Style::default().fg(theme::AMBER_DIM()),
            ),
            Span::styled(
                match (bar, option.votes) {
                    (0, _) => "no votes".to_string(),
                    (_, 1) => " 1 vote".to_string(),
                    (_, votes) => format!(" {votes} votes"),
                },
                dim,
            ),
        ];
        if pick == Some(option.game) {
            spans.push(Span::styled(
                "  your vote",
                Style::default().fg(theme::SUCCESS()),
            ));
        }
        lines.push(Line::from(spans));
        lines.push(Line::from(Span::styled(
            format!("  {}", pitch(option.game)),
            dim,
        )));
        lines.push(Line::default());
    }
    let closes = match vote.is_open(now) {
        true => format!(
            "  Closes in {} ({} UTC), and the winner opens right then.",
            took(now, vote.closes_at),
            vote.closes_at.format("%H:%M")
        ),
        false => "  Voting is closed, the board is on its way.".to_string(),
    };
    lines.push(Line::from(Span::styled(closes, dim)));
    lines.push(Line::from(Span::styled(
        format!(
            "  We just played the {}, so it sits this one out.",
            vote.played.title()
        ),
        dim,
    )));
    lines
}

/// The page when one game is all there is to pick from, which is only when
/// the mural has no new picture.
fn decided_lines(vote: &VoteView, game: FieldGame, now: DateTime<Utc>) -> Vec<Line<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    let opens = match vote.is_open(now) {
        true => format!(
            "  It opens in {} ({} UTC).",
            took(now, vote.closes_at),
            vote.closes_at.format("%H:%M")
        ),
        false => "  It's on its way.".to_string(),
    };
    vec![
        Line::from(Span::styled(
            format!("  Board {} is the {}.", vote.next_number, game.title()),
            Style::default()
                .fg(theme::TEXT_BRIGHT())
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(format!("  {}", pitch(game)), dim)),
        Line::default(),
        Line::from(Span::styled(opens, dim)),
        Line::from(Span::styled(
            "  No vote this time, the Mural has no new picture yet.",
            dim,
        )),
    ]
}
