use super::*;

#[test]
fn custom_gradient_paste_drops_residual_markers() {
    assert_eq!(
        custom_gradient_paste_text(b"\x1b[200~#ff8800\x1b[201~"),
        "#ff8800"
    );
    assert_eq!(custom_gradient_paste_text(b"[200~#abc123[201~"), "#abc123");
}
