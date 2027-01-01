use super::*;

#[test]
fn custom_title_paste_strips_markers_filters_controls_and_flattens_newlines() {
    assert_eq!(
        custom_title_paste_text(b"\x1b[200~Night\r\nClerk\x00\x7f\x1b[201~"),
        "Night Clerk"
    );
}
