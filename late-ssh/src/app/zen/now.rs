//! Home's `now` tile: what is happening and what waits on you, in one
//! list. Top to bottom: the backtick stops (each a stop on the workspace
//! cycle, `` ` `` at its right edge), what waits on you (`attention.rs`,
//! the companions' chores folded into one care row naming each one's Home
//! key), the live strip's headline (its picture over its row while it is
//! fresh), the live things to join (`live/panel.rs`), the house's tables,
//! and the counts row with `^G`. Every row that opens something between
//! the stops and the tables wears `s1`..`s9`, counted from the top.
//! `plan` is the pure rule that shares the tile's rows among them;
//! `now_ui.rs` draws them and records which row is where (`NowHits`), so
//! the `s` digits and the clicks (`input.rs`) open the row on screen.

use ratatui::layout::{Position, Rect};

use super::attention::Item;
use crate::app::{
    live::{panel::PanelTarget, pick::LiveSource},
    workspace::cycle::GameWorkspace,
};

/// What a row of the tile opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NowTarget {
    /// A stop on the backtick cycle: straight there.
    Stop(GameWorkspace),
    /// The `+N more` under the stops: the next stop, as backtick goes.
    Hop,
    /// What waits on you: the row's item, or on the care row the chore
    /// under the click.
    Attention(Item),
    /// The headline row: the strip's source.
    Headline(LiveSource),
    /// A live row: the stream, the game, the link.
    Live(PanelTarget),
    /// The tables and the counts: the Lobby.
    Lobby,
}

/// One drawn row, or one chore's words on the care row: where it is, the
/// `s` digit it wears, what it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NowHit {
    pub area: Rect,
    pub number: Option<usize>,
    pub target: NowTarget,
}

/// The rows the tile drew this frame, for the `s` digits and the clicks.
#[derive(Debug, Default)]
pub struct NowHits {
    rows: Vec<NowHit>,
}

impl NowHits {
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
    }

    pub(crate) fn record(&mut self, hit: NowHit) {
        self.rows.push(hit);
    }

    /// What the row under the click opens.
    pub(crate) fn at(&self, x: u16, y: u16) -> Option<NowTarget> {
        self.rows
            .iter()
            .find(|hit| hit.area.contains(Position::new(x, y)))
            .map(|hit| hit.target.clone())
    }

    /// What the row wearing `s{number}` opens.
    pub(crate) fn numbered(&self, number: usize) -> Option<NowTarget> {
        self.rows
            .iter()
            .find(|hit| hit.number == Some(number))
            .map(|hit| hit.target.clone())
    }
}

/// How the strip's headline asks to be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Headline {
    /// Nothing is up.
    Down,
    /// Its one row.
    Row,
    /// Fresh: its picture, this many rows, over its row.
    Picture(usize),
}

/// A stop that would draw a picture in its row's place: where it is among
/// the stops, and the rows the picture takes past the row it replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StopPicture {
    pub stop: usize,
    pub extra: usize,
}

/// What each section of the tile has to list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NowWants {
    pub stops: usize,
    /// The shared board's card, while it holds moves for the viewer.
    pub stop_picture: Option<StopPicture>,
    /// The attention rows, the care row counted once.
    pub attention: usize,
    pub headline: Headline,
    pub live: usize,
    pub tables: usize,
}

/// The rows each section gets, top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NowPlan {
    pub stops: usize,
    /// The stop that asked for a picture draws it, on rows of its own
    /// past `stops`.
    pub stop_picture: bool,
    pub attention: usize,
    /// The headline's rows, its picture's included: 0 while it is down, 1
    /// for its row alone.
    pub headline: usize,
    pub live: usize,
    pub tables: usize,
    /// The counts row, last.
    pub counts: bool,
}

/// Share `height` rows: the counts row first, then a row for every
/// section with something to say, then what waits on you (the stops, the
/// attention rows), then a stop's picture, whole or not at all and only
/// when its own row is listed, then the fresh headline's picture, whole
/// or not at all, then the live rows and the tables. A quiet board's one
/// note takes a row only when one is left over.
pub(crate) fn plan(height: usize, wants: NowWants) -> NowPlan {
    let mut plan = NowPlan::default();
    let mut budget = height;
    if budget == 0 {
        return plan;
    }
    plan.counts = true;
    budget -= 1;
    let headline_up = match wants.headline {
        Headline::Down => false,
        Headline::Row | Headline::Picture(_) => true,
    };
    plan.stops = take(wants.stops.min(1), &mut budget);
    plan.attention = take(wants.attention.min(1), &mut budget);
    plan.headline = take(usize::from(headline_up), &mut budget);
    plan.live = take(wants.live.min(1), &mut budget);
    plan.tables = take(wants.tables.min(1), &mut budget);
    plan.stops += take(wants.stops - plan.stops, &mut budget);
    plan.attention += take(wants.attention - plan.attention, &mut budget);
    if let Some(picture) = wants.stop_picture {
        let (shown, _) = cut(wants.stops, plan.stops);
        if picture.stop < shown && picture.extra <= budget {
            budget -= picture.extra;
            plan.stop_picture = true;
        }
    }
    match wants.headline {
        Headline::Picture(rows) if plan.headline == 1 && rows <= budget => {
            plan.headline += take(rows, &mut budget);
        }
        Headline::Picture(_) | Headline::Row | Headline::Down => {}
    }
    plan.live += take(wants.live - plan.live, &mut budget);
    plan.tables += take(wants.tables.max(1) - plan.tables, &mut budget);
    plan
}

/// Up to `want` rows out of `budget`.
fn take(want: usize, budget: &mut usize) -> usize {
    let got = want.min(*budget);
    *budget -= got;
    got
}

/// How a list of `len` rows shows in `rows`: all of them when they fit,
/// else all but one with a `+N more` row closing them, or the first alone
/// in a single row. `(shown, more)`, `more` the rows left unlisted with a
/// `+N more` row for them.
pub(crate) fn cut(len: usize, rows: usize) -> (usize, usize) {
    match (len <= rows, rows) {
        (true, _) => (len, 0),
        (false, 0) => (0, 0),
        (false, 1) => (1, 0),
        (false, _) => (rows - 1, len - (rows - 1)),
    }
}

#[cfg(test)]
#[path = "now_test.rs"]
mod now_test;
