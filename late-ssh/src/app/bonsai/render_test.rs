use super::*;
use crate::app::bonsai::state::BonsaiGraph;
use ratatui::{Terminal, backend::TestBackend};
use uuid::Uuid;

fn state_with_branches(branches: Vec<Branch>) -> BonsaiState {
    let mut state = BonsaiState::fallback(Uuid::nil(), 42);
    state.graph = BonsaiGraph {
        version: 1,
        next_id: branches
            .iter()
            .map(|branch| branch.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1),
        branches,
    };
    state
}

fn branch(id: i32, parent_id: Option<i32>, start: (i16, i16), end: (i16, i16)) -> Branch {
    Branch {
        id,
        parent_id,
        start_x: start.0,
        start_y: start.1,
        end_x: end.0,
        end_y: end.1,
        thickness: 1,
        age: 0,
        vigor: 70,
        status: BranchStatus::Growing,
        bend_x: 0,
        bend_y: 0,
        last_pruned_day: None,
        ramification: 0,
        last_pinched_age: None,
    }
}

#[test]
fn child_segments_do_not_redraw_parent_joint() {
    let mut grid = vec![vec![None; 8]; 4];
    let root = branch(1, None, (0, 0), (1, 0));
    let child = branch(2, Some(1), (1, 0), (2, 0));
    let branches = vec![root.clone(), child.clone()];

    plot_branch(&mut grid, &branches, &root, 2, 2);
    plot_branch(&mut grid, &branches, &child, 2, 2);

    let occupied = grid.iter().flatten().filter(|cell| cell.is_some()).count();
    assert_eq!(occupied, 3);
    assert_eq!(grid[2][3].map(|cell| cell.branch_id), Some(Some(1)));
    assert_eq!(grid[2][4].map(|cell| cell.branch_id), Some(Some(2)));
}

#[test]
fn horizontal_child_after_rising_diagonal_uses_upper_horizontal_glyph() {
    let mut grid = vec![vec![None; 8]; 5];
    let parent = branch(1, None, (0, 0), (1, 1));
    let child = branch(2, Some(1), (1, 1), (2, 1));
    let branches = vec![parent.clone(), child.clone()];

    plot_branch(&mut grid, &branches, &parent, 2, 3);
    plot_branch(&mut grid, &branches, &child, 2, 3);

    assert_eq!(grid[2][3].map(|cell| cell.branch_id), Some(Some(1)));
    assert_eq!(grid[2][4].map(|cell| cell.branch_id), Some(Some(2)));
    assert_eq!(grid[2][4].map(|cell| cell.ch), Some('¯'));
    assert_eq!(grid[1][4].map(|cell| cell.branch_id), None);
}

#[test]
fn the_canvas_is_the_one_size_with_the_pot_on_the_last_row() {
    let trunk = branch(1, None, (0, 0), (0, 4));
    let mut left = branch(2, Some(1), (0, 4), (-7, 8));
    left.status = BranchStatus::LeafPad;
    let state = state_with_branches(vec![trunk, left]);

    let rendered = render_ascii(&state, CANVAS_WIDTH, CANVAS_HEIGHT, false);

    assert_eq!(rendered.lines.len(), CANVAS_HEIGHT);
    assert!(
        rendered
            .lines
            .iter()
            .all(|line| line.chars().count() == CANVAS_WIDTH)
    );
    // The trunk roots on the row above the pot, at the center column.
    assert_eq!(
        rendered.lines[CANVAS_HEIGHT - 2]
            .chars()
            .nth(CANVAS_WIDTH / 2),
        Some('|')
    );
    assert!(rendered.lines[CANVAS_HEIGHT - 1].contains("[=======]"));
    assert!(rendered.selected_cells.is_empty());
}

fn line_text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// The profile's bonsai section: the canvas at its true size, never scaled. A wider
/// area centers it; a narrower one cuts both sides evenly around the trunk.
#[test]
fn canvas_in_an_area_is_centered_or_cut_evenly_never_scaled() {
    let trunk = branch(1, None, (0, 0), (0, 4));
    let mut left = branch(2, Some(1), (0, 4), (-30, 8));
    left.status = BranchStatus::LeafPad;
    let mut right = branch(3, Some(1), (0, 4), (30, 8));
    right.status = BranchStatus::LeafPad;
    let state = state_with_branches(vec![trunk, left, right]);
    let canvas = render_ascii(&state, CANVAS_WIDTH, CANVAS_HEIGHT, false).lines;

    let wide = canvas_lines_in(&state, CANVAS_WIDTH + 20);
    let expected = canvas
        .iter()
        .map(|line| format!("{}{line}", " ".repeat(10)))
        .collect::<Vec<_>>();
    assert_eq!(wide.iter().map(line_text).collect::<Vec<_>>(), expected);

    let narrow = canvas_lines_in(&state, 41);
    let expected = canvas
        .iter()
        .map(|line| line.chars().skip(20).take(41).collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(narrow.iter().map(line_text).collect::<Vec<_>>(), expected);
}

/// A tree that fits the preview box is the modal's own glyphs: nothing
/// merged, nothing invented, the pot on the last row.
#[test]
fn preview_keeps_exact_glyphs_when_the_tree_fits() {
    let trunk = branch(1, None, (0, 0), (0, 3));
    let mut left = branch(2, Some(1), (0, 3), (-3, 6));
    left.status = BranchStatus::LeafPad;
    let state = state_with_branches(vec![trunk, left]);

    let rendered = render_fitted_ascii(&state, PREVIEW_WIDTH, PREVIEW_HEIGHT);

    assert_eq!(rendered.lines.len(), PREVIEW_HEIGHT);
    assert!(rendered.lines[PREVIEW_HEIGHT - 1].contains("[=====]"));
    assert_eq!(
        rendered.lines[PREVIEW_HEIGHT - 2]
            .chars()
            .nth(PREVIEW_WIDTH / 2),
        Some('|')
    );
    let joined = rendered.lines.join("\n");
    assert!(
        joined.contains('\\'),
        "expected the real diagonal glyph: {joined}"
    );
}

/// A tree wider than the block is scaled by one factor on both axes, so
/// it keeps the modal's proportions, and the pot stays on the last row.
#[test]
fn preview_scales_a_wide_tree_uniformly() {
    let trunk = branch(1, None, (0, 0), (0, 2));
    let mut left = branch(2, Some(1), (0, 2), (-20, 5));
    left.status = BranchStatus::LeafPad;
    let mut right = branch(3, Some(1), (0, 2), (20, 5));
    right.status = BranchStatus::LeafPad;
    let state = state_with_branches(vec![trunk, left, right]);

    let rendered = render_fitted_ascii(&state, PREVIEW_WIDTH, PREVIEW_HEIGHT);

    assert_eq!(rendered.lines.len(), PREVIEW_HEIGHT);
    assert!(
        rendered
            .lines
            .iter()
            .all(|line| line.chars().count() == PREVIEW_WIDTH)
    );
    assert!(rendered.lines[PREVIEW_HEIGHT - 1].contains("[=====]"));
    assert!(rendered.occupied_cells > 0);
    // Six tree rows at scale 2 land on three, not stretched to fill twelve.
    let tree_rows = rendered.lines[..PREVIEW_HEIGHT - 1]
        .iter()
        .filter(|line| !line.trim().is_empty())
        .count();
    assert!(
        tree_rows <= 4,
        "expected a squat tree, got {tree_rows} rows"
    );
}

#[test]
fn horizontal_run_after_rising_diagonal_keeps_upper_glyph() {
    let mut grid = vec![vec![None; 9]; 5];
    let parent = branch(1, None, (0, 0), (1, 1));
    let child = branch(2, Some(1), (1, 1), (2, 1));
    let grandchild = branch(3, Some(2), (2, 1), (3, 1));
    let branches = vec![parent.clone(), child.clone(), grandchild.clone()];

    plot_branch(&mut grid, &branches, &parent, 2, 3);
    plot_branch(&mut grid, &branches, &child, 2, 3);
    plot_branch(&mut grid, &branches, &grandchild, 2, 3);

    assert_eq!(grid[2][4].map(|cell| cell.ch), Some('¯'));
    assert_eq!(grid[2][5].map(|cell| cell.ch), Some('¯'));
}

#[test]
fn diagonal_glyphs_follow_actual_slope() {
    let right_up = branch(1, None, (0, 0), (1, 1));
    let left_down = branch(2, None, (0, 1), (-1, 0));
    let left_up = branch(3, None, (0, 0), (-1, 1));
    let right_down = branch(4, None, (0, 1), (1, 0));

    assert_eq!(branch_glyph(&right_up, &[]), '/');
    assert_eq!(branch_glyph(&left_down, &[]), '/');
    assert_eq!(branch_glyph(&left_up, &[]), '\\');
    assert_eq!(branch_glyph(&right_down, &[]), '\\');
}

fn tile_rows(width: u16, height: u16) -> Vec<String> {
    tile_rows_of(&BonsaiState::fallback(Uuid::nil(), 42), width, height)
}

fn tile_rows_of(state: &BonsaiState, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| draw_tile(frame, Rect::new(0, 0, width, height), state, 0))
        .expect("draw");
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

/// A bare forked tree, every row structure only: `trunk_top` rows of trunk,
/// then two arms reaching `reach` columns out over `rise` more rows.
fn bare_fork(trunk_top: i16, rise: i16, reach: i16) -> BonsaiState {
    let trunk = branch(1, None, (0, 0), (0, trunk_top));
    let left = branch(2, Some(1), (0, trunk_top), (-reach, trunk_top + rise));
    let right = branch(3, Some(1), (0, trunk_top), (reach, trunk_top + rise));
    state_with_branches(vec![trunk, left, right])
}

/// The true canvas rows just above the pot, cut to the columns around the
/// trunk that a block `width` wide shows.
fn canvas_rows_above_pot(state: &BonsaiState, width: usize, count: usize) -> Vec<String> {
    let canvas = render_ascii(state, CANVAS_WIDTH, CANVAS_HEIGHT, false).lines;
    let cut = (CANVAS_WIDTH - width) / 2;
    canvas[CANVAS_HEIGHT - 1 - count..CANVAS_HEIGHT - 1]
        .iter()
        .map(|row| row.chars().skip(cut).take(width).collect())
        .collect()
}

/// A narrow tile taller than the small preview spends its spare rows on
/// the tree: a bare tree that fits keeps every row, none dropped from the
/// pot upward, with the pot and footer on the floor.
#[test]
fn a_tall_narrow_tile_keeps_every_row_of_a_tree_that_fits() {
    let state = bare_fork(8, 8, 8);

    let rows = tile_rows_of(&state, 21, 20);

    assert_eq!(rows[..18], canvas_rows_above_pot(&state, 21, 18)[..]);
    assert!(rows[18].contains("[=====]"), "pot row: {:?}", rows[18]);
    assert_eq!(
        rows[19].trim(),
        "alive · w care",
        "the age is the care box's"
    );
}

/// A narrow tile wider than the small preview spends its spare columns on
/// the tree too, instead of scaling it down. An even width fits one column
/// less, so the trunk stays over the middle of the pot.
#[test]
fn a_wide_narrow_tile_fits_the_tree_unscaled_with_the_trunk_over_the_pot() {
    let state = bare_fork(4, 4, 12);

    let rows = tile_rows_of(&state, 30, 20);

    let expected: Vec<String> = canvas_rows_above_pot(&state, 29, 18)
        .into_iter()
        .map(|row| format!("{row} "))
        .collect();
    assert_eq!(rows[..18], expected[..]);
    assert_eq!(rows[17].chars().nth(14), Some('|'));
    assert_eq!(rows[18].find("[=====]"), Some(14 - 3));
}

/// The rail's bonsai panel is 22 columns by `PREVIEW_HEIGHT` plus the footer:
/// exactly the fixed preview block, so a tall tree still shortens to fit.
#[test]
fn the_rail_panel_still_draws_the_fixed_preview_block() {
    let state = bare_fork(8, 8, 8);

    let rows = tile_rows_of(&state, 22, PREVIEW_HEIGHT as u16 + 1);

    let expected: Vec<String> = render_fitted_ascii(&state, PREVIEW_WIDTH, PREVIEW_HEIGHT)
        .lines
        .into_iter()
        .map(|row| format!("{row} "))
        .collect();
    assert_eq!(rows[..PREVIEW_HEIGHT], expected[..]);
    assert!(rows[PREVIEW_HEIGHT].contains("w care"));
}

/// The care modal's canvas as plain rows, each padded to the canvas width.
fn canvas_rows() -> Vec<String> {
    let state = BonsaiState::fallback(Uuid::nil(), 42);
    canvas_lines(&state, true)
        .iter()
        .map(|line| {
            let text: String = line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect();
            format!("{text:<width$}", width = CANVAS_WIDTH)
        })
        .collect()
}

#[test]
fn a_small_tile_shows_the_true_canvas_cut_evenly_around_the_trunk() {
    let (width, height) = (41u16, 12u16);
    let rows = tile_rows(width, height);
    let cut = (CANVAS_WIDTH - width as usize) / 2;
    let canvas = canvas_rows();
    let expected: Vec<String> = canvas[canvas.len() - height as usize..]
        .iter()
        .map(|row| row.chars().skip(cut).take(width as usize).collect())
        .collect();
    assert_eq!(rows, expected);
}

#[test]
fn a_roomy_tile_centers_the_whole_canvas() {
    let (width, height) = (CANVAS_WIDTH as u16 + 20, CANVAS_HEIGHT as u16 + 3);
    let rows = tile_rows(width, height);
    let canvas = canvas_rows();
    let tree_rows = &rows[rows.len() - canvas.len()..];
    let expected: Vec<String> = canvas
        .iter()
        .map(|row| format!("{:10}{row}{:10}", "", ""))
        .collect();
    assert_eq!(tree_rows, &expected[..]);
}

/// A click takes the cell's own branch, reaches the nearest one from empty
/// canvas close by, and picks nothing on the trunk's root, the pot, or
/// empty canvas further out.
#[test]
fn a_click_picks_the_branch_under_it_or_the_nearest_one() {
    let state = state_with_branches(vec![
        branch(1, None, (0, 0), (0, 1)),
        branch(2, Some(1), (0, 1), (0, 2)),
        branch(3, Some(2), (0, 2), (1, 3)),
        branch(4, Some(3), (1, 3), (2, 4)),
    ]);
    let at = |x: isize, y: isize| {
        branch_at(
            &state,
            CANVAS_WIDTH as isize / 2 + x,
            CANVAS_HEIGHT as isize - 2 - y,
        )
    };

    assert_eq!((at(0, 2), at(1, 3), at(2, 4)), (Some(2), Some(3), Some(4)));
    assert_eq!((at(4, 4), at(2, 5)), (Some(4), Some(4)), "close by");
    assert_eq!((at(5, 4), at(2, 6)), (None, None), "out of reach");
    assert_eq!((at(0, 0), at(0, -1)), (None, None), "the root and the pot");
}
