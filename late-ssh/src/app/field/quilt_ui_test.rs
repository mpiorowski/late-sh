//! The quilt as it is drawn, on five patches sewn under a fixed seed.

use chrono::{DateTime, TimeZone, Utc};
use late_core::models::field::{
    FieldBoard, FieldCell, FieldHand, FieldMiss, FieldSetup, FieldStatus,
};
use ratatui::{layout::Rect, text::Line};
use uuid::Uuid;

use super::board::{BoardView, Spec};
use super::quilt::{Layout, Quilt, Stitch};
use super::quilt_ui::{QuiltGrid, board_lines, extent, map_lines};
use super::state::Hit;
use super::ui::cell_story;

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 4, 6, 0, 0).unwrap()
}

/// The quilt, the first cell to place, and the board with it placed by
/// kira and a wrong digit tried by mo on the second.
fn fixture() -> (Quilt, [u32; 2], BoardView) {
    let quilt = Quilt::sew(Layout { across: 2, down: 2 }, 7).expect("sew");
    let size = quilt.size();
    let blanks: Vec<(u32, i16)> = (0..size.area())
        .filter_map(|cell| match quilt.stitch(cell) {
            Stitch::Blank(digit) => Some((cell, i16::from(digit.get()))),
            Stitch::Hole | Stitch::Given(_) => None,
        })
        .collect();
    let board = FieldBoard {
        id: Uuid::nil(),
        number: 4,
        rows: size.rows as i16,
        cols: size.cols as i16,
        setup: FieldSetup::Quilt {
            cells: quilt.encode(),
        },
        status: FieldStatus::Standing,
        created: at(),
        opens_at: at(),
        announced_at: None,
        cleared_at: None,
    };
    let (kira, mo) = (Uuid::now_v7(), Uuid::now_v7());
    let hand = |user_id, name: &str, cells, craters| FieldHand {
        user_id: Some(user_id),
        username: Some(name.to_string()),
        opens: 1,
        cells,
        craters,
    };
    let view = BoardView::build(
        &board,
        &Spec::quilt(&board, &quilt.encode()).expect("spec"),
        &[FieldCell {
            cell: blanks[0].0 as i32,
            adjacent: blanks[0].1,
            crater: false,
            user_id: Some(kira),
        }],
        vec![hand(kira, "kira", 1, 0), hand(mo, "mo", 0, 1)],
        vec![],
        vec![],
        &[FieldMiss {
            cell: blanks[1].0 as i32,
            digit: blanks[1].1 % 9 + 1,
            user_id: Some(mo),
        }],
    )
    .expect("view");
    (quilt, [blanks[0].0, blanks[1].0], view)
}

fn texts(lines: &[Line<'_>]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.spans.iter().map(|span| &*span.content).collect())
        .collect()
}

#[test]
fn the_board_shows_what_is_given_placed_and_wrong_and_no_digit_nobody_placed() {
    let (quilt, [placed, missed], view) = fixture();
    let size = quilt.size();
    let (width, height) = extent(size);
    assert_eq!((width, height), (57, 29));
    let drawn = texts(&board_lines(&view, placed, Rect::new(0, 0, width, height)));
    // Two patches with a gap between them, then the middle one's first row.
    let top = "\u{250c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{252c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{252c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2510}";
    assert_eq!(drawn[0], format!("{top}       {top}"));
    assert_eq!(drawn[8].chars().nth(24), Some('\u{253c}'));
    assert_eq!(drawn[8].chars().nth(28), Some('\u{2500}'));

    for cell in 0..size.area() {
        let (row, col) = size.row_col(cell);
        let (x, y) = (col / 3 * 8 + 2 + 2 * (col % 3), row / 3 * 4 + 1 + row % 3);
        let glyph = drawn[usize::from(y)].chars().nth(usize::from(x));
        let expected = match quilt.stitch(cell) {
            Stitch::Hole => ' ',
            Stitch::Given(digit) => (b'0' + digit.get()) as char,
            Stitch::Blank(digit) if cell == placed => (b'0' + digit.get()) as char,
            Stitch::Blank(_) if cell == missed => '\u{2715}',
            Stitch::Blank(_) => '\u{b7}',
        };
        assert_eq!(glyph, Some(expected), "cell {cell}");
        // And a click there finds it, unless it is a gap.
        let found = match quilt.stitch(cell) {
            Stitch::Hole => None,
            Stitch::Given(_) | Stitch::Blank(_) => Some(Hit::Cell(cell)),
        };
        let grid = QuiltGrid {
            size,
            board: Rect::new(3, 2, width, height),
            from: (0, 0),
            map: None,
        };
        assert_eq!(grid.hit(x + 3, y + 2), found, "cell {cell}");
    }
}

#[test]
fn the_line_under_the_board_says_who_placed_a_digit_and_what_was_wrong() {
    let (quilt, [placed, missed], view) = fixture();
    let Stitch::Blank(digit) = quilt.stitch(missed) else {
        panic!("a blank");
    };
    assert!(cell_story(&view, placed).ends_with(": placed by kira"));
    assert!(
        cell_story(&view, missed).ends_with(&format!(": not {} (mo)", digit.get() % 9 + 1)),
        "{}",
        cell_story(&view, missed)
    );
}

#[test]
fn the_cursor_steps_over_the_gaps() {
    let (quilt, _, view) = fixture();
    let size = quilt.size();
    // From the right edge of patch A, across the gap, into B.
    assert_eq!(view.step(size.cell(0, 8), 0, 1), size.cell(0, 12));
    assert_eq!(view.step(size.cell(0, 12), 0, -1), size.cell(0, 8));
    // Below the box the two share there is no gap.
    assert_eq!(view.step(size.cell(7, 8), 0, 1), size.cell(7, 9));
    assert_eq!(view.step(size.cell(0, 0), -1, 0), size.cell(0, 0));
}

#[test]
fn the_small_quilt_letters_its_patches() {
    let (quilt, _, view) = fixture();
    let drawn = texts(&map_lines(&view, quilt.size().cell(0, 0)));
    assert_eq!(drawn.len(), 7);
    let letters: String = drawn
        .concat()
        .chars()
        .filter(char::is_ascii_alphabetic)
        .collect();
    assert_eq!(letters, "ABCDE");
    assert_eq!(drawn[0].chars().skip(6).take(2).collect::<String>(), "  ");
}

/// The fixture's quilt is two patches across with a gap between them, from
/// column 9 to 11 of its top rows.
#[test]
fn a_click_in_a_gap_finds_nothing() {
    let (quilt, _, _) = fixture();
    let size = quilt.size();
    let grid = QuiltGrid {
        size,
        board: Rect::new(0, 0, 57, 29),
        from: (0, 0),
        map: Some(Rect::new(60, 0, 14, 7)),
    };
    assert_eq!(grid.hit(2, 1), Some(Hit::Cell(size.cell(0, 0))));
    assert_eq!(grid.hit(26, 1), None, "a hole of the board");
    assert_eq!(grid.hit(60, 0), Some(Hit::Map(size.cell(1, 1))));
    assert_eq!(grid.hit(66, 0), None, "a gap of the small quilt");
}
