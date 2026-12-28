use super::mines_grid::*;
use crate::app::common::{text_layout, theme};

#[test]
fn a_board_is_drawn_in_the_rows_and_columns_its_size_says() {
    // `hit_test` finds a cell by this geometry, so the two are pinned
    // together: every line as wide as `width`, as many as `height`.
    let lines = lines(3, 5, |_, _| cell_span(CellLook::Open(0), false));

    assert_eq!(lines.len(), usize::from(height(3)));
    for line in &lines[1..] {
        let text: String = line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(text_layout::width(&text), usize::from(width(5)), "{text}");
    }
    let third_row: String = lines[usize::from(line_of_row(2))]
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();
    assert!(third_row.starts_with(" C "), "{third_row}");
}

#[test]
fn a_chord_target_is_a_faint_glyph_with_no_background() {
    let span = cell_span(CellLook::ChordTarget, false);

    assert_eq!(span.content, "\u{2591}\u{2591}\u{2591}");
    assert_eq!(span.style.fg, Some(theme::BORDER_DIM()));
    assert_eq!(span.style.bg, None);
}
