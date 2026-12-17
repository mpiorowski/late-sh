use anyhow::Result;
use chrono::{NaiveDate, TimeZone, Utc};
use late_core::models::field::{
    FieldBoard, FieldCell, FieldDayUse, FieldHand, FieldLogRow, FieldMark, FieldMarkKind,
    FieldOutcome, FieldSetup, FieldStatus, FieldUserDay,
};
use uuid::Uuid;

use super::board::{
    BoardView, CellView, FieldRules, FieldSnapshot, GONE_NAME, LogWhat, Play, Ration, Resolved,
    Size, Spec, Stage, resolve,
};

fn board(rows: i16, cols: i16, mines: i32, safe_cell: Option<i32>) -> (FieldBoard, Result<Spec>) {
    let board = FieldBoard {
        id: Uuid::now_v7(),
        number: 3,
        rows,
        cols,
        setup: FieldSetup::Minefield {
            mines,
            seed: 7,
            safe_cell,
        },
        status: FieldStatus::Standing,
        created: Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap(),
        opens_at: Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap(),
        announced_at: None,
        cleared_at: None,
    };
    let spec = Spec::minefield(&board, mines, 7, safe_cell);
    (board, spec)
}

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).expect("a day")
}

#[test]
fn the_first_open_of_a_board_is_never_a_mine_wherever_it_lands() {
    let spec = board(6, 8, 12, None).1.expect("spec");
    let hidden = vec![false; spec.size.area() as usize];
    for cell in 0..spec.size.area() {
        let Resolved::Opened(opened) = resolve(&spec, &hidden, cell, Play::Open).expect("resolve")
        else {
            panic!("the first open at {cell} was a mine");
        };
        assert_eq!(opened[0].0, cell, "the opened cell leads");
        // Its neighbours are kept clear too, so it always shows a blank
        // and floods at least to them.
        assert_eq!(opened[0].1, 0);
        assert!(opened.len() >= 4, "{cell} opened only {}", opened.len());
    }
}

#[test]
fn opening_every_cell_in_turn_uncovers_each_safe_cell_once_and_finds_every_mine() {
    let spec = board(6, 8, 12, Some(20)).1.expect("spec");
    let mut uncovered = vec![false; spec.size.area() as usize];
    let mut craters = 0;
    for cell in 0..spec.size.area() {
        if uncovered[cell as usize] {
            continue;
        }
        match resolve(&spec, &uncovered, cell, Play::Open).expect("resolve") {
            Resolved::Miss => panic!("a minefield takes no digit"),
            Resolved::Crater => craters += 1,
            Resolved::Opened(opened) => {
                for (opened_cell, adjacent) in opened {
                    assert!(
                        !uncovered[opened_cell as usize],
                        "{opened_cell} was uncovered twice"
                    );
                    assert!(adjacent <= 8);
                    uncovered[opened_cell as usize] = true;
                }
            }
        }
    }
    assert_eq!(craters, 12);
    assert_eq!(
        uncovered.iter().filter(|open| **open).count() as u32,
        spec.total()
    );
}

#[test]
fn a_cell_is_named_as_the_grid_labels_it_by_its_row_letter_and_its_column_from_one() {
    let size = Size { rows: 16, cols: 16 };
    assert_eq!(size.name(size.cell(2, 6)), "C7");
    assert_eq!(size.name(0), "A1");
    assert_eq!(size.name(size.area() - 1), "P16");
    assert_eq!(size.row_col(size.cell(15, 3)), (15, 3));
}

#[test]
fn a_board_taller_than_its_letters_or_too_full_for_a_safe_open_is_refused() {
    assert!(board(27, 4, 10, None).1.is_err());
    assert!(board(4, 4, 8, None).1.is_err());
    assert!(board(4, 4, 7, None).1.is_ok());
}

#[test]
fn the_ration_is_the_day_s_opens_less_the_spent_and_a_mine_takes_the_rest() {
    let used = |opens, crater| FieldDayUse { opens, crater };
    assert_eq!(
        Ration::after(used(0, false), 5),
        Ration {
            opens_left: 5,
            crater: false
        }
    );
    assert_eq!(Ration::after(used(5, false), 5).opens_left, 0);
    assert_eq!(Ration::after(used(9, false), 5).opens_left, 0);
    assert_eq!(
        Ration::after(used(2, true), 5),
        Ration {
            opens_left: 0,
            crater: true
        }
    );
}

#[test]
fn a_snapshot_read_yesterday_gives_a_full_ration_today() {
    let user_id = Uuid::now_v7();
    let snapshot = FieldSnapshot::new(
        Stage::Unread,
        vec![FieldUserDay {
            user_id,
            day: day(1),
            used: FieldDayUse {
                opens: 3,
                crater: true,
            },
        }],
    );
    assert_eq!(
        snapshot.ration(user_id, day(1), 5),
        Ration {
            opens_left: 0,
            crater: true
        }
    );
    assert_eq!(
        snapshot.ration(user_id, day(2), 5),
        Ration {
            opens_left: 5,
            crater: false
        }
    );
    assert_eq!(snapshot.ration(Uuid::now_v7(), day(1), 5).opens_left, 5);
}

#[test]
fn a_board_reads_as_who_opened_what_with_no_mine_in_it() {
    let (kira, mo) = (Uuid::now_v7(), Uuid::now_v7());
    let at = Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap();
    let cell = |cell, adjacent, crater, user_id| FieldCell {
        cell,
        adjacent,
        crater,
        user_id,
    };
    let (row, spec) = board(4, 6, 5, Some(0));
    let view = BoardView::build(
        &row,
        &spec.expect("spec"),
        &[
            cell(0, 0, false, Some(kira)),
            cell(1, 2, false, Some(kira)),
            cell(7, 0, true, Some(mo)),
            cell(8, 3, false, None),
        ],
        vec![
            FieldHand {
                user_id: Some(kira),
                username: Some("kira".to_string()),
                opens: 1,
                cells: 2,
                craters: 0,
            },
            FieldHand {
                user_id: Some(mo),
                username: Some("mo".to_string()),
                opens: 1,
                cells: 0,
                craters: 1,
            },
            FieldHand {
                user_id: None,
                username: None,
                opens: 1,
                cells: 1,
                craters: 0,
            },
        ],
        vec![FieldLogRow {
            user_id: Some(mo),
            username: Some("mo".to_string()),
            cell: 7,
            outcome: FieldOutcome::Crater,
            cells: 0,
            created: at,
        }],
        vec![FieldMark {
            cell: 12,
            kind: FieldMarkKind::Flag,
            user_id: mo,
            username: "mo".to_string(),
            day: day(1),
        }],
        &[],
    )
    .expect("view");

    assert_eq!(
        view.cells()[..9],
        [
            CellView::Open {
                adjacent: 0,
                hand: 0
            },
            CellView::Open {
                adjacent: 2,
                hand: 0
            },
            CellView::Hidden,
            CellView::Hidden,
            CellView::Hidden,
            CellView::Hidden,
            CellView::Hidden,
            CellView::Crater { hand: 1 },
            CellView::Open {
                adjacent: 3,
                hand: 2
            },
        ]
    );
    assert!(view.cells()[9..].iter().all(|c| *c == CellView::Hidden));
    assert_eq!(
        (view.total, view.opened(), view.left(), view.craters()),
        (19, 3, 16, 1)
    );
    assert_eq!(view.hands[2].name, GONE_NAME);
    assert_eq!((view.hand_of(kira), view.hand_of(mo)), (Some(0), Some(1)));
    assert_eq!(view.hand_of(Uuid::now_v7()), None);
    assert_eq!(view.mark(12).map(|mark| mark.name.as_str()), Some("mo"));
    assert_eq!(view.log[0].what, LogWhat::Crater);
}

/// A board cleared any time on a UTC day opens at the house hour the next
/// day, whether it fell just after midnight or just before the next one.
#[test]
fn the_next_board_opens_at_the_house_hour_the_day_after_the_clear() {
    let rules = FieldRules::HOUSE;
    let opens = Utc.with_ymd_and_hms(2026, 12, 4, 20, 0, 0).unwrap();
    for cleared in [
        Utc.with_ymd_and_hms(2026, 12, 3, 0, 5, 0).unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 3, 20, 0, 0).unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 3, 23, 59, 0).unwrap(),
    ] {
        assert_eq!(rules.next_opening(cleared), opens, "{cleared}");
    }
}

/// A board takes opens from its `opens_at` on, not a moment before.
#[test]
fn a_board_is_open_from_its_opening_on() {
    let (mut row, spec) = board(4, 6, 5, None);
    row.opens_at = Utc.with_ymd_and_hms(2026, 12, 4, 20, 0, 0).unwrap();
    let view = BoardView::build(&row, &spec.expect("spec"), &[], vec![], vec![], vec![], &[])
        .expect("view");
    assert!(!view.is_open(row.opens_at - chrono::Duration::seconds(1)));
    assert!(view.is_open(row.opens_at));
}
