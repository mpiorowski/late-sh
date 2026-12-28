use super::*;

#[test]
fn duplicate_detection_uses_only_visible_grid_rules() {
    let mut grid = [[0u8; 9]; 9];
    grid[0][0] = 5;
    grid[0][8] = 5;
    assert!(cell_has_duplicate(&grid, 0, 0));
    assert!(cell_has_duplicate(&grid, 0, 8));

    grid[0][8] = 0;
    grid[8][0] = 5;
    assert!(cell_has_duplicate(&grid, 0, 0));

    grid[8][0] = 0;
    grid[2][2] = 5;
    assert!(cell_has_duplicate(&grid, 0, 0));
}

#[test]
fn duplicate_detection_does_not_mark_non_conflicting_guess() {
    let mut grid = [[0u8; 9]; 9];
    grid[0][0] = 5;
    grid[1][2] = 6;
    grid[4][4] = 5;

    assert!(!cell_has_duplicate(&grid, 0, 0));
}

#[test]
fn every_digit_has_a_distinct_colour() {
    let colours: Vec<Color> = (1..=9).map(digit_color).collect();
    for (i, a) in colours.iter().enumerate() {
        for b in colours.iter().skip(i + 1) {
            assert_ne!(a, b, "digit colours must all differ");
        }
        assert!(
            matches!(a, Color::Rgb(..)),
            "each digit should map to an explicit RGB colour"
        );
    }
}

#[test]
fn dim_darkens_rgb_and_passes_other_colours_through() {
    assert_eq!(dim(Color::Rgb(200, 100, 50), 50), Color::Rgb(100, 50, 25));
    assert_eq!(dim(Color::Reset, 50), Color::Reset);
}

fn blank_state() -> State {
    let db = late_core::db::Db::new(&late_core::db::DbConfig::default()).expect("lazy db");
    let mut state = State::new(
        uuid::Uuid::nil(),
        super::super::svc::SudokuService::new(db, tokio::sync::broadcast::channel(4).0),
        Vec::new(),
    );
    state.show_personal();
    state.grid = [[0; 9]; 9];
    state.fixed_mask = [[false; 9]; 9];
    state
}

/// The cursor is a solid amber fill like Solitaire's, and a conflicting entry
/// under it fills red instead.
#[test]
fn cursor_is_a_solid_fill_that_turns_red_on_a_conflict() {
    let mut state = blank_state();
    state.cursor = (0, 0);
    state.grid[0][0] = 5;
    assert_eq!(
        cell_span(&state, 0, 0).style,
        theme::punch_through(theme::AMBER()).add_modifier(Modifier::BOLD)
    );

    state.grid[0][8] = 5;
    assert_eq!(
        cell_span(&state, 0, 0).style,
        theme::punch_through(theme::ERROR()).add_modifier(Modifier::BOLD)
    );
}

/// A digit placed all nine times fades to a faint shade of its colour, given
/// or entered, so the digits still to place stand out; eight is not enough.
#[test]
fn a_digit_placed_nine_times_fades() {
    // A legal spread of one digit: row r, column 3*(r%3) + r/3.
    let place = |row: usize| (row, 3 * (row % 3) + row / 3);
    let mut state = blank_state();
    state.cursor = (0, 1);
    for row in 0..8 {
        let (r, c) = place(row);
        state.grid[r][c] = 4;
    }
    state.fixed_mask[0][0] = true;
    let entered = Style::default()
        .fg(digit_color(4))
        .add_modifier(Modifier::BOLD);
    assert_eq!(cell_span(&state, 1, 3).style, entered);

    let (r, c) = place(8);
    state.grid[r][c] = 4;
    let faded = Style::default().fg(dim(digit_color(4), 35));
    assert_eq!(
        (cell_span(&state, 0, 0).style, cell_span(&state, 1, 3).style),
        (faded, faded)
    );
}
