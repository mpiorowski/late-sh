//! Earned-award list for the profile.
//!
//! Profile awards are stored permanently, and the profile shows every one of
//! them, grouped into one row per month (newest first): the month in the
//! left column, that month's badges in the right, each spelled out as
//! `[CODE - Name]` and wrapped under the column as the width needs. Never
//! folded into a "+N more". The badges are the reason to scroll down that far.

use crate::app::common::text_layout;

use late_core::models::profile_award::ProfileAward;
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::app::common::theme;

/// One badge as the profile spells it: the code, then the name it stands for.
pub(crate) fn badge_text(award: &ProfileAward) -> String {
    format!("[{} - {}]", award.badge(), award.label())
}

pub(crate) fn badge_lines(awards: &[ProfileAward], width: usize) -> Vec<Line<'static>> {
    let badge_style = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let month_style = Style::default().fg(theme::TEXT_DIM());
    const GAP: &str = "  ";

    // Group by month, newest first. The query already orders this way; the
    // stable sort keeps its within-month order (rank, then category).
    let mut sorted: Vec<&ProfileAward> = awards.iter().collect();
    sorted.sort_by(|a, b| b.period_month.cmp(&a.period_month));
    let mut groups: Vec<(String, Vec<&ProfileAward>)> = Vec::new();
    for award in sorted {
        match groups.last_mut() {
            Some((_, group)) if group[0].period_month == award.period_month => group.push(award),
            _ => groups.push((award.month_label(), vec![award])),
        }
    }

    let label_width = groups
        .iter()
        .map(|(label, _)| text_layout::width(label))
        .max()
        .unwrap_or(0);
    let indent = label_width + GAP.len();
    let column = width.saturating_sub(indent).max(1);

    let mut lines = Vec::new();
    for (label, group) in groups {
        let mut rows: Vec<Vec<Span<'static>>> = Vec::new();
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut used = 0usize;
        for award in group {
            let mut text = badge_text(award);
            if text_layout::width(&text) > column {
                // Too long for the column even alone: shorten the name, keep the code.
                let code = award.badge();
                let room = column.saturating_sub(text_layout::width(&code) + 5);
                text = format!("[{code} - {}]", text_layout::ellipsize(award.label(), room));
            }
            let text_width = text_layout::width(&text);
            if !spans.is_empty() && used + GAP.len() + text_width > column {
                rows.push(std::mem::take(&mut spans));
                used = 0;
            }
            if !spans.is_empty() {
                spans.push(Span::raw(GAP));
                used += GAP.len();
            }
            spans.push(Span::styled(text, badge_style));
            used += text_width;
        }
        if !spans.is_empty() {
            rows.push(spans);
        }
        for (index, row) in rows.into_iter().enumerate() {
            let lead = if index == 0 {
                Span::styled(format!("{label:<label_width$}{GAP}"), month_style)
            } else {
                Span::raw(" ".repeat(indent))
            };
            let mut line = vec![lead];
            line.extend(row);
            lines.push(Line::from(line));
        }
    }
    lines
}

/// The full badge guide: what each code means, how it is earned, and whether
/// it pays chips. Lives here because the badges themselves are `ProfileAward`
/// data (`late_core::models::profile_award`); rendered on the Leaderboards
/// page (`leaderboard::ui::draw_detail`), which has the room a one-line
/// profile legend never did.
pub(crate) fn guide_lines() -> Vec<Line<'static>> {
    let dim = Style::default().fg(theme::TEXT_DIM());
    let heading = Style::default()
        .fg(theme::AMBER())
        .add_modifier(Modifier::BOLD);
    let code = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let text = Style::default().fg(theme::TEXT());

    let mut lines = vec![
        Line::from(Span::styled(
            "Every code below also shows in your profile's Badges list and in your chat username \
             stack.",
            dim,
        )),
        Line::from(""),
        Line::from(Span::styled("Monthly awards", heading)),
        Line::from(Span::styled(
            "Snapshotted at month end from last month's totals on the boards to the left. Top 3 only, \
             rank digit 1-3 (AW1 is that month's #1). Prestige only, no chips of their own, with two \
             exceptions: Late Time has one holder, so no digit; and the Artboard \
             gallery pays its three places 40,000 / 15,000 / 10,000 chips.",
            dim,
        )),
        Line::from(""),
    ];
    for (item_code, name, source) in [
        (
            "AW",
            "Arcade Wins",
            "last month's daily-puzzle points (Arcade Wins board)",
        ),
        (
            "CHIP",
            "Top Chips",
            "last month's chips earned (Top Chips board; table money, gifts, and spending ignored)",
        ),
        ("LA", "Lateris", "best Tetris score last month"),
        ("24#", "2048", "best 2048 score last month"),
        ("SN", "Snake", "best Snake score last month"),
        (
            "ART",
            "Artboard Gallery",
            "last month's most applauded piece, one per hanger, 3 applause to count (Artboard page, Hang a piece); pays 40,000 / 15,000 / 10,000 chips",
        ),
        (
            "LATE",
            "Late Time",
            "most active time last month, idle time left out, first place only (Late Time board)",
        ),
        (
            "DRNK",
            "Top Drinkers",
            "retired, no longer awarded: most buzz from drinks taken in a month, first place only, no chips",
        ),
    ] {
        lines.push(entry_line(item_code, name, source, code, text, dim));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("One-off feats", heading)));
    lines.push(Line::from(Span::styled(
        "Earned once per account and kept forever, no rank digit. The badge lands the first \
         time; the chips land again every time the feat's own gate allows, shown below.",
        dim,
    )));
    lines.push(Line::from(""));
    for (item_code, name, source) in [
        (
            "LMG",
            "Lateania Archdemon",
            "slay the Archdemon Mal'gareth (10,000 chips per character, 30-day gap)",
        ),
        (
            "LKN",
            "Lateania Frontier King",
            "slay the King Who Was Promised Nothing (10,000 chips per character, 30-day gap)",
        ),
        (
            "LYS",
            "Lateania Sundering Deep",
            "slay Yssgar, the Sundering Deep (10,000 chips per character, 30-day gap)",
        ),
        (
            "LKA",
            "Kaethyr Ascendant",
            "slay Kaethyr Ascendant in Kaelmyr (10,000 chips per character, 30-day gap)",
        ),
        (
            "NHA",
            "NetHack Amulet",
            "pick up the Amulet of Yendor (20,000 chips per run, 30-day gap)",
        ),
        (
            "NHY",
            "NetHack Ascension",
            "ascend to demigodhood (40,000 chips per run, 30-day gap)",
        ),
        (
            "GDS",
            "Green Dragon Slayer",
            "slay the green dragon (10,000 chips per kill, 30-day gap)",
        ),
        (
            "DCO",
            "DCSS Orb of Zot",
            "pick up the Orb of Zot (20,000 chips per run, 30-day gap)",
        ),
        (
            "DCW",
            "DCSS Escape",
            "escape the dungeon with the Orb (40,000 chips per run, 30-day gap)",
        ),
        (
            "BRE",
            "Brogue Escape",
            "escape the Dungeons of Doom (20,000 chips per run, 30-day gap)",
        ),
        (
            "BRM",
            "Brogue Mastery",
            "the Dungeons of Doom's super-victory (40,000 chips per run, 30-day gap)",
        ),
        (
            "ADE",
            "A Dark Room Escape",
            "fly the starship off the rock (15,000 chips per run, 30-day gap)",
        ),
        (
            "ADB",
            "A Dark Room Homefleet",
            "fly out holding the fleet beacon (20,000 chips per run, 30-day gap)",
        ),
        (
            "SIG",
            "Old Signal",
            "put down the Old Signal in deadchannel (40,000 chips per mark, 30-day gap)",
        ),
    ] {
        lines.push(entry_line(item_code, name, source, code, text, dim));
    }

    lines
}

fn entry_line(
    item_code: &'static str,
    name: &'static str,
    source: &'static str,
    code_style: Style,
    name_style: Style,
    dim_style: Style,
) -> Line<'static> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled(format!("{item_code:<4}"), code_style),
        Span::styled(format!(" {name} "), name_style),
        Span::styled(format!("— {source}"), dim_style),
    ])
}
