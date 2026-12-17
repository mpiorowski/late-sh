use late_core::mural::{PANEL_SIDE, Picture};

use super::board::Size;
use super::mural::{DoneLines, Place};

const SIZE: Size = Size { rows: 60, cols: 75 };

#[test]
fn a_cell_is_named_by_its_panel_and_its_place_inside_it() {
    // Five panels across: F is the first of the second row of them.
    let cell = SIZE.cell(17, 11);
    let place = Place::of(SIZE, cell);
    assert_eq!(
        place,
        Place {
            panel: 5,
            row: 2,
            col: 11
        }
    );
    assert_eq!(place.name(), "F 3,12");
    assert_eq!(Place::of(SIZE, SIZE.area() - 1).name(), "T 15,15");
    assert!((0..SIZE.area()).all(|cell| Place::of(SIZE, cell).cell(SIZE) == cell));
}

/// A line is finished when as many cells are filled as its clue adds up
/// to, and a line whose clue is empty is finished from the start.
#[test]
fn a_line_is_done_once_its_clue_is_filled() {
    let side = usize::from(PANEL_SIDE);
    let picture: String = (0..side * side)
        .map(|cell| match (cell / side, cell % side) {
            (0, 0..=2) | (1, 0) => '1',
            _ => '0',
        })
        .collect();
    let picture = Picture::parse(PANEL_SIDE, PANEL_SIDE, &picture).expect("a picture");
    let clues = picture.panel_clues(0);

    let before = DoneLines::read(&clues, |_, _| false);
    assert_eq!(before.rows[..3], [false, false, true]);
    assert_eq!(before.cols[..4], [false, false, false, true]);
    assert!(before.cross(2, 0), "an empty row");
    assert!(before.cross(0, 3), "an empty column");
    assert!(!before.cross(1, 1));

    let after = DoneLines::read(&clues, |row, col| row == 0 && col < 3);
    assert_eq!(after.rows[..2], [true, false]);
    assert_eq!(after.cols[..3], [false, true, true]);
    assert!(after.cross(1, 1), "its column is finished");
    assert!(!after.cross(1, 0));
}
