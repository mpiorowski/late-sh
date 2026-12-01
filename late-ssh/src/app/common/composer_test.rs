use crate::app::common::composer::*;
use crate::app::common::theme;
use ratatui::{buffer::Buffer, layout::Rect, style::Modifier, widgets::Widget};
use ratatui_textarea::WrapMode;

/// Rows the textarea itself paints for `text`: with the cursor at the end of
/// the text, its screen row is the last one.
fn textarea_rows(text: &str, width: u16) -> usize {
    let mut textarea = new_themed_textarea("", WrapMode::Word, false);
    textarea.insert_str(text);
    let area = Rect::new(0, 0, width, 30);
    let mut buffer = Buffer::empty(area);
    (&textarea).render(area, &mut buffer);
    textarea.screen_cursor().row + 1
}

#[test]
fn composer_rows_are_the_rows_the_textarea_paints() {
    for (text, width) in [
        // A word that ends on the right edge: the space gets a row of its own.
        ("hello world", 5),
        ("hello wide world", 8),
        // A run of spaces moves to the next row whole.
        ("one two  six", 4),
        // A token wider than the row breaks at its word bounds only.
        ("see https://example.com/a/long/path now", 10),
        ("unbreakablewordhere ok", 6),
        ("界界界 ☀️ 界界 e\u{301}", 6),
        ("first\nsecond line here", 7),
    ] {
        assert_eq!(
            composer_line_count(text, usize::from(width)),
            textarea_rows(text, width),
            "{text:?} at {width}"
        );
    }
}

#[test]
fn composer_rows_keep_their_spaces_and_character_offsets() {
    let rows = build_composer_rows("hello world\nok", 5);
    let seen: Vec<(&str, usize, usize)> = rows
        .iter()
        .map(|row| (row.text.as_str(), row.start, row.end))
        .collect();
    assert_eq!(
        seen,
        vec![
            ("hello", 0, 5),
            (" ", 5, 6),
            ("world", 6, 11),
            ("ok", 12, 14)
        ]
    );
}

#[test]
fn read_only_rows_start_at_a_word_and_carry_no_spaces() {
    assert_eq!(
        wrap_read_only("hello wide world", 8),
        vec!["hello", "wide", "world"]
    );
    assert_eq!(wrap_read_only("hello world", 5), vec!["hello", "world"]);
    assert_eq!(wrap_read_only("one\n\ntwo", 8), vec!["one", "", "two"]);
}

#[test]
fn themed_textarea_uses_theme_text_color() {
    let textarea = new_themed_textarea("Type a message...", WrapMode::Word, false);
    assert_eq!(textarea.style().fg, Some(theme::TEXT()));
    assert_eq!(textarea.cursor_line_style().fg, Some(theme::TEXT()));
    assert_eq!(textarea.cursor_style().fg, Some(theme::TEXT()));
    assert_eq!(textarea.cursor_style().bg, None);
}

/// On the terminal palette both `TEXT()` and `BG_CANVAS()` resolve to
/// `Color::Reset`, so a cursor built as an explicit fg/bg pair of the two
/// paints nothing. The visible cursor inverts the cell instead and lets the
/// terminal supply the pair, which holds on every palette.
#[test]
fn themed_textarea_visible_cursor_inverts_the_cell() {
    theme::set_current_by_id("terminal");
    let textarea = new_themed_textarea("Type a message...", WrapMode::Word, true);
    let style = textarea.cursor_style();
    theme::set_current_by_id("contrast");

    assert!(
        style.add_modifier.contains(Modifier::REVERSED),
        "visible cursor does not invert the cell: {style:?}"
    );
    assert_eq!(style.bg, None);
}

#[test]
fn apply_themed_textarea_style_refreshes_existing_textarea_colors() {
    theme::set_current_by_id("late");
    let mut textarea = new_themed_textarea("Type a message...", WrapMode::Word, false);
    let late_text = textarea.style().fg;

    theme::set_current_by_id("contrast");
    apply_themed_textarea_style(&mut textarea, true);

    assert_ne!(textarea.style().fg, late_text);
    assert_eq!(textarea.style().fg, Some(theme::TEXT()));
    assert_eq!(textarea.cursor_line_style().fg, Some(theme::TEXT()));
    assert!(
        textarea
            .cursor_style()
            .add_modifier
            .contains(Modifier::REVERSED)
    );

    theme::set_current_by_id("late");
}
