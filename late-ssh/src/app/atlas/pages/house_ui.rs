//! What concerns everybody: the affairs of the house, its log, and the last
//! page of a finished atlas.

use chrono::{DateTime, Utc};
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
};

use super::house;
use super::lay::{self, Item};
use super::scene::Scene;
use super::state::{Pages, Tab, about};
use super::ui::{Drawn, Spot};
use super::words::{self, Tone};
use crate::app::atlas::house::model::WorldPhase;
use crate::app::atlas::ui::{count, time_left};
use crate::app::common::text_layout;

const LIST_COLS: u16 = 38;
const LIST_COLS_ROOMY: u16 = 50;
const ROOMY: u16 = 100;

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    pages: &Pages,
    scene: &Scene<'_>,
    drawn: &mut Drawn,
) {
    let affairs = house::affairs(scene);
    if affairs.is_empty() {
        let words = [
            "Nothing yet that takes more than one captain.",
            "Outposts, sieges, ground the dark is on, wrecks and ships that are out show here. An outpost is started on the spot: fly to a lit sector far enough from every base, then press b on the chart.",
        ];
        let width = usize::from(area.width);
        let lines = words
            .iter()
            .flat_map(|words| lay::wrap(words, width))
            .map(|words| Line::styled(words, lay::style(Tone::Faint)))
            .collect();
        lay::put(frame, area, lines);
        return;
    }
    let row = pages.row(Tab::House, affairs.len());
    let items: Vec<Item> = affairs
        .iter()
        .enumerate()
        .map(|(row, affair)| {
            let (left, right) = house::affair_line(scene, *affair);
            Item::Pick { row, left, right }
        })
        .collect();
    let left = Rect {
        width: match area.width >= ROOMY {
            true => LIST_COLS_ROOMY,
            false => LIST_COLS,
        },
        ..area
    };
    let list = Rect {
        width: left.width - 1,
        ..left
    };
    drawn.spots.extend(
        lay::list(frame, list, &items, Some(row))
            .into_iter()
            .map(|(at, row)| (at, Spot::Row(row))),
    );
    let right = Rect {
        x: area.x + left.width,
        width: area.width - left.width,
        ..area
    };
    lay::rule_down(frame, right);
    let words = Rect {
        x: right.x + 2,
        width: right.width - 2,
        ..right
    };
    let rows = house::affair(scene, affairs[row]);
    let lines = lay::lines(&rows, usize::from(words.width));
    let first = pages.read_from(about(pages, scene, Tab::House));
    drawn.reach = lay::read(frame, words, lines, first);
}

/// The news of the house, the newest first, a day at a time.
pub(super) fn log(frame: &mut Frame, area: Rect, pages: &Pages, scene: &Scene<'_>) {
    /// `23h 59m` and air.
    const WHEN: usize = 8;
    let now = scene.clock.now;
    let first = pages.row(Tab::Log, scene.house.log.len());
    let width = usize::from(area.width);
    let mut lines = Vec::new();
    let mut day = None;
    for line in scene.house.log.iter().skip(first) {
        if lines.len() >= usize::from(area.height) {
            break;
        }
        let Some(told) = words::deed(scene, line) else {
            continue;
        };
        let on = line.at.date_naive();
        if day != Some(on) {
            day = Some(on);
            lines.push(Line::styled(day_words(now, line.at), lay::heading()));
        }
        let when = Span::styled(
            text_layout::fit(&line.at.format("%H:%M").to_string(), WHEN),
            lay::style(Tone::Faint),
        );
        let mut when = Some(when);
        for words in lay::wrap(&told.words, width.saturating_sub(WHEN)) {
            let left = when.take().unwrap_or_else(|| Span::raw(" ".repeat(WHEN)));
            lines.push(Line::from(vec![
                left,
                Span::styled(words, lay::style(told.tone)),
            ]));
        }
    }
    if lines.is_empty() {
        lines.push(Line::styled(
            "Nobody has done anything yet.",
            lay::style(Tone::Faint),
        ));
    }
    lay::put(frame, area, lines);
}

fn day_words(now: DateTime<Utc>, at: DateTime<Utc>) -> String {
    match (now.date_naive() - at.date_naive()).num_days() {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        _ => at.format("%-d %B").to_string(),
    }
}

/// Everybody who was part of an atlas that is done.
pub(super) fn end(frame: &mut Frame, area: Rect, pages: &Pages, scene: &Scene<'_>) {
    let width = usize::from(area.width).min(76);
    let mut lines = vec![
        Line::default(),
        Line::styled("The atlas is finished.", lay::bright()),
        Line::styled(house::last_words(scene), lay::style(Tone::Plain)),
    ];
    if let WorldPhase::Closed { at, next_at } = scene.map().phase {
        let words = format!(
            "The Old Signal fell on {}. A new map opens in {}, and all of it will be dark.",
            at.format("%-d %B"),
            time_left(scene.clock.now, next_at)
        );
        lines.extend(
            lay::wrap(&words, width)
                .into_iter()
                .map(|words| Line::styled(words, lay::style(Tone::Faint))),
        );
    }
    lines.push(Line::default());
    let row = |name: &str, columns: [String; 4]| {
        let name = text_layout::fit(name, width.saturating_sub(4 * 11));
        columns.iter().fold(name, |line, column| {
            line + &text_layout::pad_left(column, 11)
        })
    };
    let heads = ["lit", "named", "built with", "defended"].map(str::to_string);
    lines.push(Line::styled(row("", heads), lay::heading()));
    let page = house::last_page(scene);
    let first = pages.row(Tab::End, page.len());
    lines.extend(page.into_iter().skip(first).map(|line| {
        let numbers = [line.lit, line.named, line.given, line.defended].map(|n| n.to_string());
        Line::styled(
            row(&line.name, numbers),
            match line.mine {
                true => lay::bright(),
                false => lay::style(Tone::Plain),
            },
        )
    }));
    lines.push(Line::default());
    let marks = scene.captain.marks;
    if marks > 0 {
        lines.push(Line::styled(
            format!(
                "You were there for {} before this one.",
                count(marks.into(), "atlas", "atlases")
            ),
            lay::style(Tone::Faint),
        ));
    }
    lay::put(frame, area, lines);
}
