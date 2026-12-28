use super::{PANEL_SIDE, Picture};

/// A picture one panel tall and two wide, drawn as text.
fn picture(draw: impl Fn(u16, u16) -> bool) -> Picture {
    let cells: String = (0..PANEL_SIDE)
        .flat_map(|row| (0..2 * PANEL_SIDE).map(move |col| (row, col)))
        .map(|(row, col)| if draw(row, col) { '1' } else { '0' })
        .collect();
    Picture::parse(PANEL_SIDE, 2 * PANEL_SIDE, &cells).expect("a whole picture")
}

#[test]
fn a_picture_is_whole_panels_of_ones_and_zeros_with_something_in_it() {
    let side = usize::from(PANEL_SIDE);
    let blank = "0".repeat(side * side);
    let full = "1".repeat(side * side);
    let parsed = Picture::parse(PANEL_SIDE, PANEL_SIDE, &full).expect("a full panel");
    assert_eq!((parsed.panels(), parsed.fills()), (1, 225));
    assert_eq!(parsed.to_cells(), full);

    assert!(Picture::parse(PANEL_SIDE, PANEL_SIDE, &blank).is_err());
    assert!(Picture::parse(PANEL_SIDE, PANEL_SIDE, &full[1..]).is_err());
    assert!(Picture::parse(PANEL_SIDE - 1, PANEL_SIDE, &full).is_err());
    assert!(Picture::parse(PANEL_SIDE, PANEL_SIDE, &full.replacen('1', "#", 1)).is_err());
}

/// Each panel counts its own runs: one that crosses the cut is two.
#[test]
fn a_run_across_two_panels_is_a_clue_in_each() {
    let bar = picture(|row, col| row == 3 && (12..18).contains(&col));
    assert_eq!(bar.panel_clues(0).rows[3], [3]);
    assert_eq!(bar.panel_clues(1).rows[3], [3]);
    assert_eq!(bar.panel_clues(1).cols[0], [1]);
    assert!(bar.panel_clues(1).rows[4].is_empty());
}

/// Two dots on a diagonal read the same the other way round, so a panel of
/// them takes a guess; the repair nudges the drawing until none does.
#[test]
fn a_panel_that_takes_a_guess_is_nudged_until_it_does_not() {
    let mut dots = picture(|row, col| matches!((row, col), (4, 4) | (5, 5) | (2, 20)));
    assert_eq!(dots.stuck_cells(0), [(4, 4), (4, 5), (5, 4), (5, 5)]);
    assert!(dots.stuck_cells(1).is_empty());

    let flips = dots.make_solvable().expect("a nudge settles it");
    assert_eq!(flips, 1);
    assert!((0..dots.panels()).all(|panel| dots.stuck_cells(panel).is_empty()));
    assert!(dots.filled(2, 20), "the panel that was fine is left alone");
}
