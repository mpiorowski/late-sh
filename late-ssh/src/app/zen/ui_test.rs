use crate::app::common::text_layout;

use super::{chat_tile_title, draw_board_day, draw_tile_chrome, hint_line_fitting, hints_shown};
use crate::app::chat::ui::PinTitle;
use crate::app::common::primitives::hint_line;
use crate::app::zen::layout::Chrome;
use crate::app::zen::state::{TileKind, TileTitle};
use ratatui::{Terminal, backend::TestBackend, layout::Rect};

#[test]
fn no_title_names_a_key_outside_arrange_mode() {
    for kind in TileKind::ALL {
        let keys = kind.hints();
        assert_eq!(hints_shown(keys, false, false), vec![], "{kind:?}");
        assert_eq!(hints_shown(keys, false, true), vec![], "{kind:?}");
    }
}

#[test]
fn a_key_that_works_only_on_the_focused_tile_shows_only_there() {
    let ascii = TileKind::Ascii.hints();
    assert_eq!(hints_shown(ascii, false, false), vec![]);
    assert_eq!(hints_shown(ascii, false, true), vec![]);
    assert_eq!(hints_shown(ascii, true, false), vec![]);
    assert_eq!(hints_shown(ascii, true, true), vec![("[ ] Enter", "pick")]);

    // Arranging, every tile names its house key, focused or not; a chat
    // tile adds its room cycling ahead of it only while focused.
    assert_eq!(
        hints_shown(TileKind::Bonsai.hints(), true, false),
        vec![("w", "tend")]
    );
    let chat = TileKind::Chat.hints();
    assert_eq!(hints_shown(chat, true, false), vec![("ctrl+/", "room")]);
    assert_eq!(
        hints_shown(chat, true, true),
        vec![("[ ]", "cycle"), ("ctrl+/", "room")]
    );
    // The tank and the pet name their house key and their click on every
    // tile, focused or not: `a` and `p` work the same off the tile.
    for (kind, named) in [
        (TileKind::Tank, [("a", "reef"), ("click", "feed")]),
        (TileKind::Aquarium, [("a", "reef"), ("click", "feed")]),
        (TileKind::Pet, [("p", "care"), ("click", "pet")]),
    ] {
        for focused in [false, true] {
            assert_eq!(
                hints_shown(kind.hints(), true, focused),
                named.to_vec(),
                "{kind:?}"
            );
        }
    }
    // The rail takes clicks on its rows and no key, so it names none.
    assert_eq!(hints_shown(TileKind::Rooms.hints(), true, true), vec![]);
}

#[test]
fn the_footer_drops_whole_hints_instead_of_cutting_one_in_half() {
    let hints = [("←→", "focus"), ("space", "kind"), ("S", "split")];
    let full = hint_line_fitting(&hints, 200);
    assert_eq!(full.width(), hint_line(&hints).width());
    // Room for the first two hints and part of the third: the third goes.
    let two = hint_line(&hints[..2]).width();
    let narrow = hint_line_fitting(&hints, two + 4);
    assert_eq!(narrow.width(), two);
    assert_eq!(hint_line_fitting(&hints, 3).width(), hint_line(&[]).width());
}

/// A stream room's tile carries the rail's watcher count after the room,
/// and on a narrow tile the room label shortens so the count is never the
/// part the border clips.
#[test]
fn a_stream_chat_tile_title_keeps_the_watcher_count_on_a_narrow_tile() {
    assert_eq!(chat_tile_title("#lounge", None, 40), "chat · #lounge");
    assert_eq!(
        chat_tile_title("#mat-live", Some("[3]"), 40),
        "chat · #mat-live [3]"
    );
    assert_eq!(
        chat_tile_title("#mat-live", Some("[…]"), 40),
        "chat · #mat-live […]"
    );

    // Four cells go to the corners and the title's padding spaces.
    let title = chat_tile_title("#mat-live", Some("[12]"), 20);
    assert_eq!(title, "chat · #ma… [12]");
    assert_eq!(text_layout::width(title.as_str()), 16);
}

/// The board's day reads at the left of its row with the board's key
/// flush right, one column in from each edge, the posts giving way to the
/// key when the row is short.
#[test]
fn the_boards_day_banner_is_the_posts_left_and_the_key_right() {
    use crate::app::calendar::banner::{DayPost, DayWhen};
    let posts = [
        DayPost {
            title: "Hackathon".into(),
            when: DayWhen::AllDay,
        },
        DayPost {
            title: "Movie night".into(),
            when: DayWhen::At {
                time: "21:00".into(),
                over: false,
            },
        },
    ];
    let drawn = |width: u16| -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, 1)).expect("terminal");
        terminal
            .draw(|frame| draw_board_day(frame, Rect::new(0, 0, width, 1), &posts))
            .expect("draw");
        (0..width)
            .map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_string())
            .collect()
    };

    let row = drawn(60);
    assert!(row.contains("Hackathon · Movie night (21:00)"), "{row:?}");
    assert!(row.ends_with("7 for the board "), "{row:?}");

    // Short of room the titles are cut, never the time or the key.
    let row = drawn(42);
    assert!(row.contains("… (21:00)"), "{row:?}");
    assert!(row.ends_with("7 for the board "), "{row:?}");
}

/// The top row of a narrow `now` tile wearing `title` in arrange mode, as
/// text.
fn now_top_row(title: TileTitle) -> String {
    let mut terminal = Terminal::new(TestBackend::new(23, 4)).expect("terminal");
    terminal
        .draw(|frame| {
            draw_tile_chrome(
                frame,
                Rect::new(0, 0, 23, 4),
                TileKind::Now,
                false,
                title,
                "now",
                None,
                &hints_shown(TileKind::Now.hints(), true, false),
                false,
                false,
                &Chrome::Rules { arrange: false },
            );
        })
        .expect("draw");
    (0..23)
        .map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_string())
        .collect()
}

/// In the right column's width the tile's name and its first key fit, the
/// rule between them, and the keys that do not fit drop whole; the rule
/// alone drops every word; hidden draws nothing on the row.
#[test]
fn the_three_title_modes_on_a_narrow_now_tile() {
    assert_eq!(now_top_row(TileTitle::Named), " ── now ─── s1-9 open  ");
    assert_eq!(
        now_top_row(TileTitle::Rule),
        format!(" {} ", "─".repeat(21))
    );
    assert_eq!(now_top_row(TileTitle::Hidden), " ".repeat(23));
}

/// The top row of a chat tile `width` wide showing #lounge, as text.
fn lounge_top_row(width: u16, chrome: Chrome, pin: Option<PinTitle<'_>>) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 4)).expect("terminal");
    terminal
        .draw(|frame| {
            draw_tile_chrome(
                frame,
                Rect::new(0, 0, width, 4),
                TileKind::Chat,
                true,
                TileTitle::Named,
                "chat · #lounge",
                pin,
                &[],
                false,
                false,
                &chrome,
            );
        })
        .expect("draw");
    (0..width)
        .map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_string())
        .collect()
}

/// A room's pinned headline rides its tile's title row, after the title
/// and inside the rule: whole with its key on the page's chat, without a
/// key on a tile that only watches, cut with an ellipsis when the row is
/// short (the key kept), and left off a row with no room for a readable
/// piece. No pin, the row is the plain rule it always was.
#[test]
fn a_chat_tiles_title_row_carries_the_rooms_pinned_headline() {
    const LINE: &str = "The November awards are in!";
    let rules = Chrome::Rules { arrange: false };
    let keyed = Some(PinTitle {
        line: LINE,
        keyed: true,
    });

    assert_eq!(
        lounge_top_row(60, rules, keyed),
        format!("── chat · #lounge ── {LINE} o open {}", "─".repeat(60 - 56))
    );
    assert_eq!(
        lounge_top_row(
            60,
            rules,
            Some(PinTitle {
                line: LINE,
                keyed: false
            })
        ),
        format!("── chat · #lounge ── {LINE} {}", "─".repeat(60 - 49))
    );
    assert_eq!(
        lounge_top_row(50, rules, keyed),
        "── chat · #lounge ── The November award… o open ──"
    );
    assert_eq!(
        lounge_top_row(40, rules, keyed),
        format!("── chat · #lounge {}", "─".repeat(40 - 18))
    );
    assert_eq!(
        lounge_top_row(60, rules, None),
        format!("── chat · #lounge {}", "─".repeat(60 - 18))
    );

    // Boxed, the pin sits on the border the same way.
    let boxed = Chrome::Boxed {
        border: ratatui::widgets::BorderType::Plain,
        titles: true,
    };
    assert_eq!(
        lounge_top_row(60, boxed, keyed),
        format!(
            "┌ chat · #lounge ── {LINE} o open {}┐",
            "─".repeat(60 - 55 - 1)
        )
    );
}
