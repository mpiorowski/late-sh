//! The badge codes are authored in four places: `profile_award` names the
//! category and its code, the Leaderboards guide explains how to earn it, and
//! the help modal lists it. Nothing in the type system ties the last two to
//! the first, so a badge can ship working but undocumented — which is exactly
//! what happened when A Dark Room's second ending was added.

use late_core::models::profile_award::{
    MILESTONE_AWARD_CATEGORIES, SINGLE_HOLDER_AWARD_CATEGORIES, all_award_categories, award_badge,
    award_category_code,
};

/// Every badge granted outside the ranked monthly boards. The milestones are
/// one list already; the single-holder monthly awards (Late Time, and the
/// retired Top Drinkers its holders keep) are documented in the same two
/// places, so they are checked alongside them.
fn undocumentable_badges() -> Vec<String> {
    MILESTONE_AWARD_CATEGORIES
        .iter()
        .chain(SINGLE_HOLDER_AWARD_CATEGORIES.iter())
        .map(|category| award_badge(category, 1))
        .collect()
}

use crate::app::help_modal::data::{HelpTopic, lines_for};
use crate::app::profile_modal::badges;

/// Every line of the rendered guide, flattened back to plain text.
fn guide_text() -> String {
    badges::guide_lines()
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every badge there is, ranked monthly boards included. The settings
/// modal's Chat badges picker draws its rows from the same list
/// (`chat_badge_rows`), so it is never missing one; the guide is written by
/// hand and this is what keeps it level with the awards.
#[test]
fn the_leaderboards_guide_explains_every_badge() {
    let guide = guide_text();
    let missing: Vec<&str> = all_award_categories()
        .into_iter()
        .map(award_category_code)
        .filter(|code| !guide.contains(code))
        .collect();

    assert!(
        missing.is_empty(),
        "these badges are granted but absent from the Leaderboards badge guide: {missing:?}"
    );
}

/// The guide reads in stacking order (the order a chat label stacks badges,
/// and the picker's order), so the lists line up.
#[test]
fn the_leaderboards_guide_lists_badges_in_the_pickers_order() {
    let guide = guide_text();
    let entry_codes: Vec<&str> = guide
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter_map(|entry| entry.split_whitespace().next())
        .collect();
    let picker_codes: Vec<&str> = all_award_categories()
        .into_iter()
        .map(award_category_code)
        .collect();
    assert_eq!(entry_codes, picker_codes);
}

/// Every help topic's text, since the badge legend is one page of many.
fn help_text() -> String {
    HelpTopic::ALL
        .iter()
        .flat_map(|topic| lines_for(*topic, false, "https://late.sh/listen"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_help_modal_lists_every_milestone_badge() {
    let help = help_text();
    let missing: Vec<String> = undocumentable_badges()
        .into_iter()
        .filter(|code| !help.contains(code.as_str()))
        .collect();

    assert!(
        missing.is_empty(),
        "these badges are granted but absent from the help modal: {missing:?}"
    );
}

/// The overview lists every award it is handed. It used to cut off at six with
/// a "+N more" tail, which hid exactly the badges a long-running account earned.
#[test]
fn every_award_is_listed() {
    use chrono::{NaiveDate, Utc};
    use late_core::models::profile_award::ProfileAward;
    use uuid::Uuid;

    let awards: Vec<ProfileAward> = MILESTONE_AWARD_CATEGORIES
        .iter()
        .map(|category| ProfileAward {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            category: (*category).to_string(),
            period_month: NaiveDate::from_ymd_opt(2026, 1, 1).expect("valid month"),
            rank: 1,
            score_value: 0,
            awarded_at: Utc::now(),
        })
        .collect();

    let rendered: String = badges::badge_lines(&awards, 200)
        .iter()
        .flat_map(|line| line.spans.iter().map(|span| span.content.as_ref()))
        .collect();

    for award in &awards {
        assert!(
            rendered.contains(&award.badge()),
            "{} is missing from the rendered badge list: {rendered}",
            award.badge()
        );
    }
    assert!(
        !rendered.contains("more"),
        "badges were truncated: {rendered}"
    );
}

fn award(category: &str, year: i32, month: u32) -> late_core::models::profile_award::ProfileAward {
    late_core::models::profile_award::ProfileAward {
        id: uuid::Uuid::now_v7(),
        user_id: uuid::Uuid::now_v7(),
        category: category.to_string(),
        period_month: chrono::NaiveDate::from_ymd_opt(year, month, 1).expect("valid month"),
        rank: 1,
        score_value: 0,
        awarded_at: chrono::Utc::now(),
    }
}

fn line_text(line: &ratatui::text::Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

/// One row per month, newest first: the month in the left column, that
/// month's badges spelled out (`[SIG - Old Signal]`) in the right.
#[test]
fn badge_lines_group_by_month_and_spell_out_codes() {
    let awards = vec![
        award("deadchannel_old_signal", 2026, 11),
        award("artboard", 2025, 3),
        award("darkroom_escape", 2026, 11),
    ];
    let lines: Vec<String> = badges::badge_lines(&awards, 200)
        .iter()
        .map(line_text)
        .collect();
    assert_eq!(
        lines,
        vec![
            "Nov'26  [SIG - Old Signal]  [ADE - A Dark Room Escape]".to_string(),
            "Mar'25  [ART1 - Artboard Gallery]".to_string(),
        ]
    );
}

/// Every badge is listed however many there are: a month's badges wrap to
/// the width under their column, and nothing is folded into a "+N more".
#[test]
fn badge_lines_wrap_to_the_width_and_keep_every_badge() {
    let awards: Vec<_> = MILESTONE_AWARD_CATEGORIES
        .iter()
        .map(|category| award(category, 2026, 1))
        .collect();
    let width = 40;
    let lines = badges::badge_lines(&awards, width);
    assert!(lines.len() > 1, "a month of milestones does not fit one row");
    for (index, line) in lines.iter().enumerate() {
        let text = line_text(line);
        assert!(
            text.chars().count() <= width,
            "a badge row overflows the width: {text:?}"
        );
        if index == 0 {
            assert!(text.starts_with("Jan'26  "), "month column missing: {text:?}");
        } else {
            assert!(text.starts_with("        ["), "continuation not indented: {text:?}");
        }
    }
    let rendered: String = lines.iter().map(line_text).collect();
    for award in &awards {
        let code = format!("[{} - ", award.badge());
        assert!(rendered.contains(&code), "{code} was folded away");
    }
}
