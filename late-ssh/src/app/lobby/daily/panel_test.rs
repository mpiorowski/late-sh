use super::*;

fn line_text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn props_with(open_count: usize) -> DailyPanelProps {
    DailyPanelProps {
        open_count,
        lobby_glow: false,
        entry_count: 1,
        entry_cap: 4,
    }
}

fn feed(n: usize, state: DailyFeedState) -> Vec<DailyFeedRow> {
    (0..n)
        .map(|i| DailyFeedRow {
            game: "chess",
            who: format!("p{i}·q{i}"),
            state,
            age: format!("{i}m"),
        })
        .collect()
}

#[test]
fn the_tables_take_the_rows_they_are_given_and_the_counts_name_the_key() {
    // A quiet board is one note, whatever the rows.
    let quiet: Vec<String> = feed_lines(40, &[], 3).iter().map(line_text).collect();
    assert_eq!(quiet, vec!["no tables yet".to_string()]);
    assert!(feed_lines(40, &[], 0).is_empty(), "no rows, no note");

    let busy: Vec<String> = feed_lines(40, &feed(6, DailyFeedState::Playing), 2)
        .iter()
        .map(line_text)
        .collect();
    assert_eq!(busy.len(), 2, "rows past what the tile gives drop");
    assert_eq!(busy[0], format!("● chess p0·q0{}0m", " ".repeat(40 - 15)));
    assert!(busy[1].starts_with("● chess p1·q1"));

    // The counts with the Lobby's key flush right.
    let counts = line_text(&counts_line(22, &props_with(2)));
    assert_eq!(counts, format!("2 open · 1/4{}^G", " ".repeat(22 - 12 - 2)));

    // An open challenge names the challenger alone behind the open marker;
    // a done table is the faint dot. Long names give way to the age.
    let open = DailyFeedRow {
        game: "backgammon",
        who: "someone_with_a_long_name".to_string(),
        state: DailyFeedState::Open,
        age: "3h".to_string(),
    };
    let line = line_text(&feed_line(21, &open));
    assert_eq!(line.chars().count(), 21, "{line:?}");
    assert!(line.starts_with("○ backgammon s"), "{line:?}");
    assert!(line.ends_with("… 3h"), "{line:?}");
    let done = line_text(&feed_line(21, &feed(1, DailyFeedState::Done)[0]));
    assert!(done.starts_with("· chess p0·q0"), "{done:?}");
}

#[test]
fn feed_ages_stay_flush_right_after_wide_names() {
    for who in ["alice", "界·界", "☀️·👨‍👩‍👧"] {
        let row = DailyFeedRow {
            game: "chess",
            who: who.to_string(),
            state: DailyFeedState::Playing,
            age: "2m".to_string(),
        };
        let line = feed_line(24, &row);
        assert_eq!(line.width(), 24);
        let text = line_text(&line);
        let age_start = text.rfind("2m").expect("age");
        assert_eq!(text_layout::width(&text[..age_start]), 22);
    }
}
