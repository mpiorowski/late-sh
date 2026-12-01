use super::*;
use crate::app::stream::registry::LiveStreamView;
use chrono::{TimeZone, Utc};
use uuid::Uuid;

fn text(lines: &[Line<'static>]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect()
}

/// A live stream on the strip, the way the tile is handed it.
fn stream_strip() -> LiveStripView<'static> {
    let streams = [LiveStreamView {
        user_id: Uuid::from_u128(1),
        username: "mat".to_string(),
        title: "late night rust".to_string(),
        room_id: Uuid::from_u128(101),
        voice_channel_id: Uuid::from_u128(201),
        stream_id: "stream1".to_string(),
        live: true,
        went_live_at: Some(Utc.with_ymd_and_hms(2026, 10, 1, 21, 0, 0).unwrap()),
        watching: 3,
        watch_url: String::new(),
    }];
    LiveStripView::Stream(stream_live::view(&streams, Uuid::from_u128(1)).expect("a live view"))
}

#[test]
fn a_picture_wider_than_its_column_never_touches_the_words() {
    let picture_row = "x".repeat(usize::from(PICTURE_COLS) + 5);
    let body = StripBody {
        picture: (0..PICTURE_ROWS)
            .map(|_| Line::from(picture_row.clone()))
            .collect(),
        words: (0..PICTURE_ROWS)
            .map(|_| vec![Span::raw("words")])
            .collect(),
    };
    let lines = frame_lines(body);
    let words_at = usize::from(PICTURE_COLS + GAP);
    for line in &text(&lines) {
        let chars: Vec<char> = line.chars().collect();
        assert_eq!(
            chars[words_at..].iter().collect::<String>(),
            "words",
            "the words start at their column: {line:?}"
        );
        assert!(
            chars[usize::from(PICTURE_COLS)..words_at]
                .iter()
                .all(|c| *c == ' '),
            "the gap stays blank: {line:?}"
        );
    }
}

/// In a narrow tile the picture is its own rows, centred and cut to the
/// tile. The headline row the tile draws under it is the event mark, the
/// source's one line, and the key the tile hands it at the right edge,
/// blank when it has none.
#[test]
fn the_tall_picture_fits_the_tile_and_the_headline_row_wears_its_key() {
    let strip = stream_strip();
    let width = 22;

    let picture = text(&picture_lines(width, PictureForm::Tall, &strip));
    let marks: Vec<&str> = picture.iter().map(|line| line.trim()).collect();
    assert_eq!(
        marks,
        vec!["\u{29bf} LIVE"],
        "a stream draws its on-air mark"
    );
    for line in &picture {
        assert!(
            text_layout::width(line) <= usize::from(width),
            "every row fits the tile: {line:?}"
        );
    }

    assert_eq!(
        text(&[headline_line(width, &strip, "s2")]),
        vec!["\u{2022} stream mat · lat\u{2026} s2".to_string()]
    );
    assert_eq!(
        text(&[headline_line(width, &strip, "")]),
        vec!["\u{2022} stream mat · lat\u{2026}   ".to_string()]
    );
}

#[test]
fn every_key_in_a_hint_stands_out_until_it_no_longer_fits() {
    let parts = [
        HintPart::Key("o"),
        HintPart::Text(" read · "),
        HintPart::Key("r"),
        HintPart::Text(" reply"),
    ];
    let spans = key_hint_spans(16, &parts);
    let colours: Vec<(String, Option<ratatui::style::Color>)> = spans
        .iter()
        .map(|span| (span.content.to_string(), span.style.fg))
        .collect();
    assert_eq!(
        colours,
        vec![
            ("o".to_string(), Some(theme::AMBER_DIM())),
            (" read · ".to_string(), Some(theme::TEXT_FAINT())),
            ("r".to_string(), Some(theme::AMBER_DIM())),
            (" reply".to_string(), Some(theme::TEXT_FAINT())),
        ]
    );

    let narrow = key_hint_spans(10, &parts);
    assert_eq!(narrow.len(), 1, "too narrow, one faint run");
    assert_eq!(narrow[0].content, "o read · …");
    assert_eq!(narrow[0].style.fg, Some(theme::TEXT_FAINT()));
}
