use super::{Headline, NowPlan, NowWants, StopPicture, cut, plan};

fn wants(
    stops: usize,
    attention: usize,
    headline: Headline,
    live: usize,
    tables: usize,
) -> NowWants {
    NowWants {
        stops,
        stop_picture: None,
        attention,
        headline,
        live,
        tables,
    }
}

/// A quiet house: the counts row, and the board's one note in the rows
/// nothing else wants.
#[test]
fn a_quiet_tile_is_the_counts_and_the_boards_note() {
    assert_eq!(
        plan(13, wants(0, 0, Headline::Down, 0, 0)),
        NowPlan {
            tables: 1,
            counts: true,
            ..NowPlan::default()
        }
    );
    assert_eq!(
        plan(0, wants(2, 2, Headline::Row, 2, 2)),
        NowPlan::default()
    );
}

/// Busy: every section keeps a row, what waits on you fills next, and a
/// fresh picture with no room left whole draws as its row.
#[test]
fn what_waits_on_you_fills_before_the_picture_and_the_picture_never_cuts() {
    assert_eq!(
        plan(13, wants(2, 3, Headline::Picture(8), 4, 5)),
        NowPlan {
            stops: 2,
            stop_picture: false,
            attention: 3,
            headline: 1,
            live: 4,
            tables: 2,
            counts: true,
        }
    );
    // Quieter, the picture fits whole and the rest keep their floor row.
    assert_eq!(
        plan(13, wants(0, 1, Headline::Picture(8), 2, 3)),
        NowPlan {
            stops: 0,
            stop_picture: false,
            attention: 1,
            headline: 9,
            live: 1,
            tables: 1,
            counts: true,
        }
    );
    // Too short for every floor: the counts, then the order a glance wants.
    assert_eq!(
        plan(3, wants(1, 1, Headline::Row, 1, 1)),
        NowPlan {
            stops: 1,
            attention: 1,
            counts: true,
            ..NowPlan::default()
        }
    );
}

/// A stop's picture is drawn whole or not at all, after what waits on you
/// and before the headline's, and only while its own row is listed.
#[test]
fn a_stops_picture_takes_its_rows_whole_once_what_waits_on_you_is_listed() {
    let with_picture = |stop| NowWants {
        stop_picture: Some(StopPicture { stop, extra: 3 }),
        ..wants(2, 1, Headline::Picture(8), 1, 1)
    };
    // Thirteen rows: the six floor rows and the second stop, the picture's
    // three, and the headline's eight no longer fit.
    assert_eq!(
        plan(13, with_picture(1)),
        NowPlan {
            stops: 2,
            stop_picture: true,
            attention: 1,
            headline: 1,
            live: 1,
            tables: 1,
            counts: true,
        }
    );
    // Two rows short of it, the stop keeps its plain row.
    assert!(!plan(8, with_picture(1)).stop_picture);
    // Its row cut from the list, there is nothing to stand in for.
    assert!(!plan(13, with_picture(2)).stop_picture);
}

#[test]
fn a_cut_list_closes_on_how_many_more_unless_one_row_is_all_it_has() {
    assert_eq!(cut(2, 2), (2, 0), "they fit");
    assert_eq!(cut(5, 3), (2, 3), "two and `+3 more`");
    assert_eq!(cut(3, 1), (1, 0), "the first alone");
    assert_eq!(cut(3, 0), (0, 0));
}
