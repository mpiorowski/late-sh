use super::board::{FieldRules, Size};
use super::quilt::{self, Digit, Layout, Quilt, Stitch, name, patches, patches_of, peers};

/// The smallest quilt with a patch between the others: five of them.
const SMALL: Layout = Layout { across: 2, down: 2 };

#[test]
fn the_house_s_quilt_is_23_patches_each_sharing_its_corners() {
    let layout = FieldRules::HOUSE.quilt;
    let size = layout.size();
    assert_eq!(size, Size { rows: 33, cols: 57 });
    assert_eq!(patches(size).len(), 23);
    assert_eq!(layout.patches(), 23);
    // Patch F is the first of the second row, set in and down by six: its
    // top left box is A's bottom right one.
    assert_eq!(patches(size)[5], (6, 6));
    let shared = size.cell(7, 8);
    let of: Vec<usize> = patches_of(size, shared).map(|(patch, _)| patch).collect();
    assert_eq!(of, [0, 5]);
    assert_eq!(name(size, shared), "A 8,9");
    assert_eq!(name(size, size.cell(9, 10)), "F 4,5");
    // The gap between A and B, above F.
    assert_eq!(patches_of(size, size.cell(0, 10)).count(), 0);
    // A cell of one sudoku has 20 peers, a shared one those of both.
    assert_eq!(peers(size, size.cell(0, 0)).len(), 20);
    assert_eq!(peers(size, shared).len(), 32);
}

#[test]
fn a_quilt_is_solved_from_its_givens_without_a_guess() {
    let quilt = Quilt::sew(SMALL, 7).expect("sew");
    let size = quilt.size();
    let digit = |cell| match quilt.stitch(cell) {
        Stitch::Hole => None,
        Stitch::Given(digit) | Stitch::Blank(digit) => Some(digit),
    };
    for cell in 0..size.area() {
        let Some(own) = digit(cell) else { continue };
        for peer in peers(size, cell) {
            assert_ne!(digit(peer), Some(own), "cells {cell} and {peer}");
        }
    }
    assert!(quilt.solves_from_its_givens());
    // Most of it is left for the house.
    assert!(quilt.blanks() > 230, "{} blanks", quilt.blanks());

    assert_eq!(Quilt::sew(SMALL, 7).expect("sew"), quilt);
    assert_ne!(Quilt::sew(SMALL, 8).expect("sew"), quilt);
    let written = quilt.encode();
    assert_eq!(Quilt::parse(size, &written).expect("parse"), quilt);
    assert!(Quilt::parse(size, &written[1..]).is_err());
    assert!(Quilt::parse(size, &written.replace('.', "0")).is_err());
}

#[test]
fn a_digit_on_show_in_either_patch_of_a_shared_cell_rules_it_out() {
    let size = SMALL.size();
    let seven = Digit::new(7).expect("a digit");
    let shared = size.cell(7, 7);
    let shown = |at: u32| move |cell: u32| (cell == at).then_some(seven);
    // Row 8 of patch A, and the same row in the patch it shares the box with.
    for at in [size.cell(7, 0), size.cell(7, 14)] {
        assert_eq!(quilt::clash(size, shown(at), shared, seven), Some(at));
    }
    assert_eq!(
        quilt::clash(size, shown(size.cell(0, 0)), shared, seven),
        None
    );
    assert_eq!(
        quilt::clash(size, shown(size.cell(7, 0)), shared, Digit::new(8).unwrap()),
        None
    );
}
