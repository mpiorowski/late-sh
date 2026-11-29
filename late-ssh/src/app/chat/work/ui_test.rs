use super::{apply_inline_ellipsis, display_link, summary_lines};

#[test]
fn summary_lines_wrap_to_budget() {
    let (lines, truncated) = summary_lines("hello wide world", 8, 2);
    assert_eq!(lines, vec!["hello", "wide"]);
    assert!(truncated);
}

#[test]
fn a_cut_summary_ends_in_an_ellipsis() {
    let (mut lines, truncated) = summary_lines("hello wide world", 8, 2);
    assert!(truncated);
    apply_inline_ellipsis(lines.last_mut().expect("a row"), 8);
    assert_eq!(lines, vec!["hello", "wide…"]);
    let mut full = "exactly8".to_string();
    apply_inline_ellipsis(&mut full, 8);
    assert_eq!(full, "exactly…");
}

#[test]
fn display_link_strips_protocol_and_trailing_slash() {
    assert_eq!(display_link("https://github.com/me/"), "github.com/me");
    assert_eq!(display_link("http://cv.example/"), "cv.example");
    assert_eq!(display_link("ftp://no-strip"), "ftp://no-strip");
}
