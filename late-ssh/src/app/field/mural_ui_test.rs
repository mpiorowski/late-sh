use chrono::{DateTime, TimeZone, Utc};
use late_core::models::field::{
    FieldBoard, FieldCell, FieldHand, FieldMark, FieldMarkKind, FieldSetup, FieldStatus,
};
use late_core::models::mural::MuralPicture;
use late_core::mural::Picture;
use ratatui::{layout::Rect, text::Line};
use uuid::Uuid;

use super::board::{BoardView, GameView, Size, Spec};
use super::mural::Place;
use super::mural_ui::{Map, MuralGrid, MuralHit, Zoom, card_lines, map_lines, panel_lines};
use super::ui::cell_story;

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap()
}

fn texts(lines: &[Line<'_>]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// Two panels across, one down: a bar of seven along the left panel's top
/// with one cell under its first, and a dot on the right one. kira filled the
/// bar's first six cells, smudged the one under its last, and crossed out
/// the one under its first, which is wrong of them.
fn fixture() -> BoardView {
    let kira = Uuid::now_v7();
    let picture: String = (0..15 * 30)
        .map(|cell| match cell {
            0..=6 | 30 | 80 => '1',
            _ => '0',
        })
        .collect();
    let picture = MuralPicture {
        id: Uuid::now_v7(),
        title: "a small key".to_string(),
        picture: Picture::parse(15, 30, &picture).expect("a picture"),
    };
    let board = FieldBoard {
        id: Uuid::now_v7(),
        number: 2,
        rows: 15,
        cols: 30,
        setup: FieldSetup::Mural {
            picture_id: picture.id,
        },
        status: FieldStatus::Standing,
        created: at(),
        opens_at: at(),
        announced_at: None,
        cleared_at: None,
    };
    let mut cells: Vec<FieldCell> = (0..6)
        .map(|cell| FieldCell {
            cell,
            adjacent: 0,
            crater: false,
            user_id: Some(kira),
        })
        .collect();
    cells.push(FieldCell {
        cell: 36,
        adjacent: 0,
        crater: true,
        user_id: Some(kira),
    });
    BoardView::build(
        &board,
        &Spec::mural(picture),
        &cells,
        vec![FieldHand {
            user_id: Some(kira),
            username: Some("kira".to_string()),
            opens: 7,
            cells: 6,
            craters: 1,
        }],
        vec![],
        vec![FieldMark {
            cell: 30,
            kind: FieldMarkKind::Flag,
            user_id: kira,
            username: "kira".to_string(),
            day: at().date_naive(),
        }],
    )
    .expect("view")
}

/// The panel is a nonogram: its clues, the filled run as one bar across
/// the guide, a smudge, a cross, a dot where nothing is settled, and
/// nothing at all on a line that is finished.
#[test]
fn the_panel_draws_its_clues_and_leaves_finished_lines_empty() {
    let board = fixture();
    let GameView::Mural { clues, .. } = &board.game else {
        panic!("a mural");
    };
    let cursor = Place {
        panel: 0,
        row: 1,
        col: 0,
    };
    let lines = texts(&panel_lines(&board, &clues[0], cursor, (3, 1), 0..3));
    assert_eq!(
        lines,
        [
            "    panel A 6 of 8",
            "     2  1  1  1  1   1  1",
            "   \u{250c}───────────────\u{252c}───────────────\u{252c}───────────────\u{2510}",
            " 7 │███████████████████ ·          │               │",
            " 1 │ x             │    ✕          │               │",
            "   │               │               │               │",
            "   └───────────────┴───────────────┴───────────────┘",
        ]
    );
}

#[test]
fn the_cursor_line_names_the_panel_and_who_did_what() {
    let board = fixture();
    assert_eq!(cell_story(&board, 5), "A 1,6: filled by kira");
    assert_eq!(
        cell_story(&board, 36),
        "A 2,7: kira made a smudge here, it is blank"
    );
    assert_eq!(cell_story(&board, 6), "A 1,7: nobody has settled it");
    assert_eq!(cell_story(&board, 60), "A 3,1: blank, its line is finished");
    assert_eq!(cell_story(&board, 80), "B 3,6: nobody has settled it");
}

/// The picture in small shows what is filled and nothing of what is not.
#[test]
fn the_small_picture_is_only_what_the_house_has_filled() {
    let board = fixture();
    let half = texts(&map_lines(&board, Zoom::Half, 0));
    assert_eq!(half.len(), 8);
    assert_eq!(
        half[0],
        "\u{2580}\u{2580}\u{2580}\u{2580}\u{2580}\u{2580}\u{2584}"
    );
    assert!(half[1..].iter().all(String::is_empty));

    let braille = texts(&map_lines(&board, Zoom::Braille, 0));
    assert_eq!(braille.len(), 4);
    assert_eq!(braille[0], "\u{2809}\u{2809}\u{2809}\u{2802}");

    let card = texts(&card_lines(&board, 8, 4));
    assert_eq!(card.len(), 4);
    assert!(!card[0].is_empty());
    assert!(card[1..].iter().all(String::is_empty));
}

/// A click on the panel is a cell to fill, whichever of its columns it
/// lands on; one on the small picture is only somewhere to go.
#[test]
fn a_click_tells_the_panel_from_the_small_picture() {
    let size = Size { rows: 60, cols: 75 };
    let grid = MuralGrid {
        size,
        panel: 6,
        cells: Rect::new(10, 5, 47, 8),
        first_row: 4,
        map: Some(Map {
            area: Rect::new(70, 2, 38, 15),
            zoom: Zoom::Braille,
        }),
    };
    let cell = |row, col| Some(MuralHit::Cell(Place { panel: 6, row, col }.cell(size)));
    assert_eq!(grid.hit(10, 5), cell(4, 0));
    assert_eq!(grid.hit(24, 6), cell(5, 4));
    assert_eq!(grid.hit(25, 6), None, "the guide after the fifth cell");
    assert_eq!(grid.hit(26, 6), cell(5, 5));
    assert_eq!(grid.hit(56, 12), cell(11, 14));
    assert_eq!(grid.hit(57, 12), None);
    assert_eq!(grid.hit(10, 13), None);
    assert_eq!(grid.hit(70, 2), Some(MuralHit::Map(0)));
    // The last character hangs over the picture's odd last column.
    assert_eq!(grid.hit(107, 16), Some(MuralHit::Map(size.cell(56, 74))));
    assert_eq!(grid.hit(108, 16), None);
}
