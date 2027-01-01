use super::*;
use late_core::models::chat_message_reaction::ChatMessageReactionSummary;
use ratatui::style::Color;

fn lines_to_strings(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn parse_report_payload_requires_marker_at_start() {
    assert_eq!(
        parse_report_payload("---BUG--- the door ate my hat"),
        Some((ReportKind::Bug, "the door ate my hat"))
    );
    assert_eq!(
        parse_report_payload("  ---SUGGESTION--- more cats"),
        Some((ReportKind::Suggestion, "more cats"))
    );
    assert!(parse_report_payload("hello ---BUG--- fake").is_none());
    assert!(parse_report_payload("regular message").is_none());
}

#[test]
fn wrap_chat_entry_to_lines_renders_report_card() {
    let wrapped = wrap_chat_entry_to_lines(
        "---BUG--- the door ate my hat",
        "[now]",
        "mat",
        40,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[],
        None,
        None,
        None,
    );
    let lines = lines_to_strings(&wrapped.lines);
    assert_eq!(lines[0], " mat filed a bug [now]");
    assert!(lines[1].contains('─'), "{lines:?}");
    assert!(lines[2].contains("🐛 the door ate my hat"), "{lines:?}");
    assert!(lines.last().unwrap().contains('─'), "{lines:?}");
    assert_eq!(wrapped.header_line_index, None);
}

#[test]
fn wrap_chat_entry_to_lines_renders_report_card_with_bug_issue_status() {
    let cases = [
        (
            BugIssueSummary {
                status: IssueStatus::Pending,
                number: None,
                url: None,
            },
            "⧗ sending to GitHub…",
            80,
        ),
        (
            BugIssueSummary {
                status: IssueStatus::Failed,
                number: None,
                url: None,
            },
            "! GitHub sync failed",
            80,
        ),
        (
            BugIssueSummary {
                status: IssueStatus::Open,
                number: Some(412),
                url: Some("https://github.com/late-sh/late-sh/issues/412".to_string()),
            },
            "● open  #412  https://github.com/late-sh/late-sh/issues/412",
            80,
        ),
        (
            BugIssueSummary {
                status: IssueStatus::Fixed,
                number: Some(412),
                url: Some("https://github.com/late-sh/late-sh/issues/412".to_string()),
            },
            "✓ fixed  #412",
            32,
        ),
        (
            BugIssueSummary {
                status: IssueStatus::NotPlanned,
                number: Some(7),
                url: Some("https://github.com/late-sh/late-sh/issues/7".to_string()),
            },
            "✗ won't fix  #7",
            32,
        ),
        (
            BugIssueSummary {
                status: IssueStatus::Duplicate,
                number: Some(8),
                url: Some("https://github.com/late-sh/late-sh/issues/8".to_string()),
            },
            "≡ duplicate  #8",
            32,
        ),
        (
            BugIssueSummary {
                status: IssueStatus::Deleted,
                number: Some(9),
                url: Some("https://github.com/late-sh/late-sh/issues/9".to_string()),
            },
            "– issue removed",
            80,
        ),
    ];
    for (summary, expected, width) in cases {
        let wrapped = wrap_chat_entry_to_lines(
            "---BUG--- the door ate my hat",
            "[now]",
            "mat",
            width,
            Style::default(),
            None,
            Style::default(),
            false,
            false,
            None,
            None,
            None,
            &[],
            None,
            None,
            Some(&summary),
        );
        let lines = lines_to_strings(&wrapped.lines);
        assert!(
            lines.iter().any(|l| l.contains(expected)),
            "expected {expected:?} in {lines:?}"
        );
        assert!(lines.last().unwrap().contains('─'), "{lines:?}");
    }
}

#[test]
fn wrap_chat_entry_to_lines_renders_action_message() {
    let body = crate::app::chat::action::encode_action_body("waves").expect("action");
    let wrapped = wrap_chat_entry_to_lines(
        &body,
        "[now]",
        "mat",
        80,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[],
        None,
        None,
        None,
    );
    assert_eq!(lines_to_strings(&wrapped.lines), vec![" * mat waves"]);
    assert_eq!(wrapped.header_line_index, None);
}

/// An inline preview's rows start in the message text's column.
#[test]
fn wrap_chat_entry_to_lines_seats_a_preview_in_the_text_column() {
    let preview = [Line::from("picture"), Line::from("hint")];
    let wrapped = wrap_chat_entry_to_lines(
        "look at this",
        "[now]",
        "mat",
        40,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        Some(&preview),
        None,
        &[],
        None,
        None,
    );
    assert_eq!(
        lines_to_strings(&wrapped.lines),
        vec![" mat [now]", " look at this", " picture", " hint"]
    );
    assert_eq!(wrapped.image_line_range, Some((2, 4)));
}

#[test]
fn format_news_ascii_art_for_display_limits_to_requested_rows() {
    let art = "abc\ndef\nghi\njkl";
    let lines = format_news_ascii_art_for_display(art, 2);
    assert_eq!(lines, vec!["abc".to_string(), "def".to_string()]);
}

#[test]
fn format_news_ascii_art_for_display_drops_blank_rows_and_trims_right_edge() {
    let art = "\n   \n  abc  \n\\n def\t \n";
    let lines = format_news_ascii_art_for_display(art, 6);
    assert_eq!(lines, vec!["  abc".to_string(), " def".to_string()]);
}

#[test]
fn format_news_ascii_art_for_display_allows_short_or_empty_art() {
    assert_eq!(
        format_news_ascii_art_for_display("one\n\n", 6),
        vec!["one".to_string()]
    );
    assert!(format_news_ascii_art_for_display("\n  \n", 6).is_empty());
    assert!(format_news_ascii_art_for_display("one", 0).is_empty());
}

#[test]
fn wrap_chat_entry_to_lines_appends_reaction_footer() {
    let wrapped = wrap_chat_entry_to_lines(
        "hello world",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[
            ChatMessageReactionSummary {
                icon: "🧡".to_string(),
                count: 3,
            },
            ChatMessageReactionSummary {
                icon: "🔥".to_string(),
                count: 1,
            },
        ],
        None,
        None,
        None,
    );
    let rendered = lines_to_strings(&wrapped.lines).join("\n");
    assert!(rendered.contains("[🧡 3]"));
    assert!(rendered.contains("[🔥 1]"));
}

/// The gild marker leads the footer, ahead of the reactions, and only shows
/// a count once more than one person has paid.
#[test]
fn wrap_chat_entry_to_lines_marks_a_gilded_message() {
    use late_core::models::chat_message_gild::{ChatMessageGildSummary, GildTier};

    let single = wrap_chat_entry_to_lines(
        "hello world",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[],
        Some(ChatMessageGildSummary {
            top_tier: GildTier::Silver,
            count: 1,
        }),
        None,
        None,
    );
    let rendered = lines_to_strings(&single.lines);
    assert!(
        rendered.iter().all(|line| line.starts_with('┃')),
        "the tier bar runs the full height of the message: {rendered:?}"
    );
    assert_eq!(
        single.lines[0].spans[0].style.fg,
        Some(theme::BADGE_SILVER()),
        "the bar is painted in the tier color"
    );
    let rendered = rendered.join("\n");
    assert!(rendered.contains("◆◆"), "{rendered:?}");
    assert!(!rendered.contains("◆◆◆"), "{rendered:?}");
    assert!(!rendered.contains("×1"), "{rendered:?}");

    let stacked = wrap_chat_entry_to_lines(
        "hello world",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[ChatMessageReactionSummary {
            icon: "🔥".to_string(),
            count: 1,
        }],
        Some(ChatMessageGildSummary {
            top_tier: GildTier::Gold,
            count: 3,
        }),
        None,
        None,
    );
    let footer = lines_to_strings(&stacked.lines)
        .pop()
        .expect("a footer row");
    assert!(footer.contains("◆◆◆ ×3"), "{footer:?}");
    assert!(footer.contains("[🔥 1]"), "{footer:?}");
    assert!(
        footer.find("◆◆◆").unwrap() < footer.find("[🔥").unwrap(),
        "the gild marker leads the footer: {footer:?}"
    );
}

#[test]
fn wrap_chat_entry_to_lines_renders_ready_translation_under_the_body() {
    let translation = TranslationDisplay::Ready("hello, i just found this place".to_string());
    let wrapped = wrap_chat_entry_to_lines(
        "你好，我刚发现这个地方",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[],
        None,
        Some(&translation),
        None,
    );
    let rendered = lines_to_strings(&wrapped.lines).join("\n");
    assert!(rendered.contains("你好，我刚发现这个地方"), "{rendered}");
    assert!(
        rendered.contains("↳ hello, i just found this place"),
        "{rendered}"
    );
}

#[test]
fn wrap_chat_entry_to_lines_renders_no_translation_line_when_hidden() {
    // A `t`-collapsed (or never-requested) message passes `None`; the body
    // must render without any translation annotation.
    let wrapped = wrap_chat_entry_to_lines(
        "你好，我刚发现这个地方",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        false,
        false,
        None,
        None,
        None,
        &[],
        None,
        None,
        None,
    );
    let rendered = lines_to_strings(&wrapped.lines).join("\n");
    assert!(rendered.contains("你好，我刚发现这个地方"), "{rendered}");
    assert!(!rendered.contains('↳'), "{rendered}");
}

#[test]
fn wrap_message_has_left_padding() {
    let lines = wrap_message_to_lines(
        "hello",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        Gutter::Plain,
        false,
    );
    let strings = lines_to_strings(&lines);
    assert!(strings[0].starts_with(" alice"));
    assert!(strings[1].starts_with(" hello"));
}

#[test]
fn wrap_message_respects_newlines() {
    let lines = wrap_message_to_lines(
        "line1\nline2\nline3",
        "[1m]",
        "bob",
        80,
        Style::default(),
        None,
        Style::default(),
        Gutter::Plain,
        false,
    );
    let strings = lines_to_strings(&lines);
    assert_eq!(strings.len(), 4);
    assert!(strings[1].contains("line1"));
    assert!(strings[2].contains("line2"));
    assert!(strings[3].contains("line3"));
}

#[test]
fn wrap_message_empty_body() {
    let lines = wrap_message_to_lines(
        "",
        "[1m]",
        "alice",
        80,
        Style::default(),
        None,
        Style::default(),
        Gutter::Plain,
        false,
    );
    assert_eq!(lines.len(), 1);
}

/// The ladder's marks after the name: the moon and the star both in the
/// name's color, the rest of the prefix untouched.
#[test]
fn wrap_message_author_tint_paints_the_ladder_marks_as_the_name() {
    let tint = AuthorTint {
        range: (0, 3),
        marks_range: Some((3, 11)), // " ☽ ✦", the glyphs three bytes each
        title_range: None,
        runner: None,
        word: None,
        name_style: None,
    };
    let author = Style::default().fg(Color::Cyan);
    let lines = wrap_message_to_lines(
        "hello",
        "[1m]",
        "bob ☽ ✦ 🌱",
        80,
        author,
        Some(tint),
        Style::default(),
        Gutter::Plain,
        false,
    );
    let header = &lines[0];
    let texts: Vec<&str> = header.spans.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(texts, [" ", "bob", " ☽ ✦", " 🌱", " [1m]"]);
    assert_eq!(header.spans[1].style.fg, Some(Color::Cyan));
    assert_eq!(header.spans[2].style.fg, Some(Color::Cyan));
}

#[test]
fn wrap_message_author_tint_splits_only_the_username() {
    let tint = AuthorTint {
        range: (4, 9), // "alice" inside "★ alice 🌱" ("★" is 3 bytes)
        marks_range: None,
        title_range: None,
        runner: None,
        word: None,
        name_style: None,
    };
    let lines = wrap_message_to_lines(
        "hello",
        "[1m]",
        "★ alice 🌱",
        80,
        Style::default(),
        Some(tint),
        Style::default(),
        Gutter::Plain,
        false,
    );
    // pad + prefix-before + tinted-username + prefix-after + stamp
    let header = &lines[0];
    assert_eq!(header.spans.len(), 5);
    assert_eq!(header.spans[2].content.as_ref(), "alice");
    // Text is identical to the untinted render.
    let untinted = wrap_message_to_lines(
        "hello",
        "[1m]",
        "★ alice 🌱",
        80,
        Style::default(),
        None,
        Style::default(),
        Gutter::Plain,
        false,
    );
    assert_eq!(lines_to_strings(&lines), lines_to_strings(&untinted));
}

#[test]
fn wrap_message_author_tint_ignores_bad_ranges() {
    let tint = AuthorTint {
        range: (0, 99),
        marks_range: None,
        title_range: None,
        runner: None,
        word: None,
        name_style: None,
    };
    let lines = wrap_message_to_lines(
        "hello",
        "[1m]",
        "alice",
        80,
        Style::default(),
        Some(tint),
        Style::default(),
        Gutter::Plain,
        false,
    );
    assert_eq!(lines[0].spans.len(), 3);
}

#[test]
fn wrap_message_name_style_paints_per_char_over_author_style() {
    let tint = AuthorTint {
        range: (0, 5),
        marks_range: None,
        title_range: None,
        runner: None,
        word: None,
        name_style: Some(NameStyle::Solid(Color::Rgb(255, 200, 80))),
    };
    let author_style = Style::default()
        .fg(Color::Rgb(1, 2, 3))
        .add_modifier(Modifier::BOLD);
    let lines = wrap_message_to_lines(
        "hello",
        "12:04",
        "alice",
        80,
        author_style,
        Some(tint),
        Style::default(),
        Gutter::Plain,
        false,
    );
    // pad + 5 per-char spans + stamp
    let header = &lines[0];
    assert_eq!(header.spans.len(), 7);
    let name: String = header.spans[1..6]
        .iter()
        .map(|span| span.content.as_ref())
        .collect();
    assert_eq!(name, "alice");
    for span in &header.spans[1..6] {
        // Effect fg wins over the author fg; BOLD survives.
        assert_eq!(span.style.fg, Some(Color::Rgb(255, 200, 80)));
        assert!(span.style.add_modifier.contains(Modifier::BOLD));
    }
}

#[test]
fn wrap_message_prints_drunk_word_between_name_and_stamp() {
    let tint = AuthorTint {
        range: (0, 5),
        marks_range: None,
        title_range: None,
        runner: None,
        word: Some(("wasted", Color::Rgb(120, 40, 35))),
        name_style: None,
    };
    let lines = wrap_message_to_lines(
        "hello",
        "12:04",
        "alice",
        80,
        Style::default(),
        Some(tint),
        Style::default(),
        Gutter::Plain,
        false,
    );
    // pad + tinted-username + " (wasted)" + " 12:04"
    let header = &lines[0];
    assert_eq!(header.spans.len(), 4);
    assert_eq!(header.spans[2].content.as_ref(), " (wasted)");
    // The level's hue carries the state; italic keeps it an aside.
    assert_eq!(header.spans[2].style.fg, Some(Color::Rgb(120, 40, 35)));
    assert!(
        header.spans[2]
            .style
            .add_modifier
            .contains(Modifier::ITALIC)
    );
    assert_eq!(header.spans[3].content.as_ref(), " 12:04");
}

#[test]
fn wrap_message_omits_drunk_word_when_absent() {
    // A name_style-only tint with no drunk word: header stays lean.
    let tint = AuthorTint {
        range: (0, 5),
        marks_range: None,
        title_range: None,
        runner: None,
        word: None,
        name_style: None,
    };
    let lines = wrap_message_to_lines(
        "hello",
        "12:04",
        "alice",
        80,
        Style::default(),
        Some(tint),
        Style::default(),
        Gutter::Plain,
        false,
    );
    // pad + tinted-username + " 12:04" — no aside.
    assert_eq!(lines[0].spans.len(), 3);
    assert_eq!(lines[0].spans[2].content.as_ref(), " 12:04");
}

#[test]
fn nerd_font_glyphs_are_dropped_and_everything_else_kept() {
    // BMP PUA (nf-dev-rust), supplementary PUA (nf-md), then emoji, box
    // drawing and a flag that must all survive.
    let text = "ship it \u{e7a8} now \u{f0001}! 🚀 ─ 🇵🇱";
    assert_eq!(without_nerd_font_glyphs(text), "ship it  now ! 🚀 ─ 🇵🇱");
    assert!(matches!(
        without_nerd_font_glyphs("plain 🚀"),
        std::borrow::Cow::Borrowed(_)
    ));
}
