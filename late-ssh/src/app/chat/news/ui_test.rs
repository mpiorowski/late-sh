use crate::app::common::text_layout;

use super::{
    ArticleListView, COMPACT_UNDER_ROWS, ascii_preview_if_fit, draw_article_list, lay_out,
    lay_out_compact, lounge_card_lines,
};
use chrono::Utc;
use late_core::models::article::{Article, ArticleFeedItem};
use late_core::models::article_body::BodyStatus;
use late_core::models::article_read::WatchPosition;
use ratatui::{Terminal, backend::TestBackend, text::Line};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use uuid::Uuid;

const VIDEO_URL: &str = "https://www.youtube.com/watch?v=9_ZcoRae1kk";

/// No story has a picture.
fn no_pictures() -> &'static HashMap<Uuid, Vec<Line<'static>>> {
    static NONE: OnceLock<HashMap<Uuid, Vec<Line<'static>>>> = OnceLock::new();
    NONE.get_or_init(HashMap::new)
}

/// A painted thumbnail's shape, six rows of 21 columns, each row its own
/// digit so a test can tell which one sits where.
fn picture() -> Vec<Line<'static>> {
    (0..6)
        .map(|row| Line::from(row.to_string().repeat(21)))
        .collect()
}

fn card(body: BodyStatus) -> ArticleFeedItem {
    card_at("https://example.com/listen-notify", body)
}

fn card_at(url: &str, body: BodyStatus) -> ArticleFeedItem {
    let now = Utc::now();
    ArticleFeedItem {
        article: Article {
            id: Uuid::now_v7(),
            created: now,
            updated: now,
            lounge_message_id: None,
            user_id: Uuid::now_v7(),
            url: url.to_string(),
            title: "Why LISTEN/NOTIFY stops scaling".to_string(),
            summary: "• one\n• two\n• three".to_string(),
            ascii_art: String::new(),
            blurb: None,
        },
        author_username: "mat".to_string(),
        body,
    }
}

/// The list as drawn on a `width` by `height` terminal, one string a row.
fn drawn(view: &ArticleListView<'_>, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| draw_article_list(frame, frame.area(), view))
        .expect("draw");
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn view<'a>(
    articles: &'a [ArticleFeedItem],
    saved_len: usize,
    selected_index: usize,
    marker: &'a HashSet<Uuid>,
    watch_positions: &'a HashMap<Uuid, WatchPosition>,
) -> ArticleListView<'a> {
    ArticleListView {
        articles,
        saved_len,
        saved_count: saved_len,
        selected_index,
        marker,
        watch_positions,
        pictures: no_pictures(),
        mine_only: false,
        scroll: None,
    }
}

/// The card's meta row, as drawn.
fn meta_row(item: ArticleFeedItem) -> String {
    let marker = HashSet::new();
    let positions = HashMap::new();
    let articles = [item];
    drawn(&view(&articles, 0, 0, &marker, &positions), 140, 12)
        .into_iter()
        .find(|row| row.contains("@mat ·"))
        .expect("a meta row")
}

/// The meta row ends in the reading time once the body is in, `link` when
/// there is nothing to read here, and the domain while the fetch is pending.
#[test]
fn card_meta_reads_the_body_status() {
    assert!(meta_row(card(BodyStatus::Ready { reading_minutes: 7 })).ends_with("· 7 min read"));
    assert!(meta_row(card(BodyStatus::Unavailable)).ends_with("· link"));
    assert!(meta_row(card(BodyStatus::Pending)).ends_with("· example.com"));
}

/// A video reads `watch` for everyone, whatever its body row says; any
/// other story with no text still reads `link`.
#[test]
fn card_meta_reads_watch_for_a_video() {
    let video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    assert!(meta_row(card_at(video, BodyStatus::Unavailable)).ends_with("youtube.com · watch"));
    assert!(meta_row(card_at(video, BodyStatus::Pending)).ends_with("youtube.com · watch"));
    assert!(
        meta_row(card_at("https://x.com/a/status/1", BodyStatus::Unavailable))
            .ends_with("x.com · link")
    );
}

/// With a shelf, a rule heads the feed and another heads the shelf under
/// it. Every story shows whole, selected or not: title, meta, link and
/// bullets. Without a shelf a plain rule parts one story from the next.
#[test]
fn the_list_sections_the_feed_over_the_shelf_and_shows_every_story_whole() {
    let positions = HashMap::new();
    let mut kept = card_at("https://example.com/kept", BodyStatus::Unavailable);
    kept.article.title = "Kept for later".to_string();
    let articles = [card(BodyStatus::Ready { reading_minutes: 7 }), kept];
    // Both read, so no dot gets in the way of the rows.
    let marker: HashSet<Uuid> = articles.iter().map(|item| item.article.id).collect();

    let rows = drawn(&view(&articles, 1, 1, &marker, &positions), 80, 14);
    assert!(rows[0].starts_with("━━ latest ━━"), "{:?}", rows[0]);
    assert_eq!(rows[1], "  Why LISTEN/NOTIFY stops scaling");
    assert!(rows[2].ends_with("· 7 min read"));
    assert_eq!(rows[3], "  https://example.com/listen-notify");
    assert_eq!(rows[4], "  • one");
    assert_eq!(rows[5], "  • two");
    assert_eq!(rows[6], "  • three");
    assert!(
        rows[7].starts_with("━━ saved · 1 of 10 ━━"),
        "{:?}",
        rows[7]
    );
    assert_eq!(rows[8], "  Kept for later");
    assert!(rows[9].starts_with("  @mat ·"));
    assert_eq!(rows[10], "  https://example.com/kept");
    assert_eq!(rows[11], "  • one");
    assert_eq!(rows[12], "  • two");
    assert_eq!(rows[13], "  • three");

    let rows = drawn(&view(&articles, 0, 0, &marker, &positions), 80, 13);
    assert_eq!(rows[0], "  Why LISTEN/NOTIFY stops scaling");
    assert_eq!(rows[5], "  • three");
    assert_eq!(rows[6], "─".repeat(80));
    assert_eq!(rows[7], "  Kept for later");
    assert_eq!(rows[12], "  • three");
}

/// The unread dot marks a feed story the visit's marker has no read for,
/// and never a story on the shelf: the shelf is the reader's own list.
#[test]
fn a_short_list_is_one_row_a_story_with_the_title_giving_way_first() {
    let first = card_at(
        "https://example.com/one",
        BodyStatus::Ready { reading_minutes: 7 },
    );
    let second = card_at(
        "https://other.org/two",
        BodyStatus::Ready { reading_minutes: 7 },
    );
    let articles = vec![first.clone(), second.clone()];
    let marker: HashSet<Uuid> = HashSet::new();
    let positions: HashMap<Uuid, WatchPosition> = HashMap::new();
    let view = view(&articles, 0, 1, &marker, &positions);

    let layout = lay_out_compact(&view, 60);
    assert_eq!(layout.rows.len(), 2, "one row a story, no rules");
    assert_eq!(layout.selected, 1..2);
    assert_eq!(layout.context, 0..2, "the story above, nothing below");
    let texts: Vec<String> = layout
        .rows
        .iter()
        .map(|row| row.line.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert!(
        texts[0].starts_with("● Why LISTEN/NOTIFY stops scaling · example.com · now"),
        "{texts:?}"
    );
    assert!(texts[1].ends_with(" · other.org · now"), "{texts:?}");

    // Narrow, the tail keeps its width and the title is cut.
    let narrow = lay_out_compact(&view, 30);
    let row: String = narrow.rows[0]
        .line
        .spans
        .iter()
        .map(|s| s.content.as_ref())
        .collect();
    assert!(row.ends_with(" · example.com · now"), "{row:?}");
    assert!(row.chars().count() <= 30, "{row:?}");

    // The drawn list picks the compact form under the threshold and the
    // whole one at it.
    let short = drawn(&view, 60, COMPACT_UNDER_ROWS - 1);
    assert!(short[0].contains("· example.com · now"), "{short:?}");
    assert!(short[1].contains("· other.org · now"), "{short:?}");
    // The first story selected: the second one's would scroll this
    // story's headline off the top, the whole list being a row taller.
    let tall = drawn(
        &self::view(&articles, 0, 0, &marker, &positions),
        60,
        COMPACT_UNDER_ROWS,
    );
    assert!(
        tall[1].trim_start().starts_with("@mat"),
        "the full list's meta row: {tall:?}"
    );
}

#[test]
fn the_unread_dot_marks_the_feed_and_not_the_shelf() {
    let marker = HashSet::new();
    let positions = HashMap::new();
    let articles = [card(BodyStatus::Unavailable), card(BodyStatus::Unavailable)];
    let rows = drawn(&view(&articles, 1, 0, &marker, &positions), 80, 14);
    assert!(rows[1].starts_with("● Why"), "{:?}", rows[1]);
    assert!(rows[8].starts_with("  Why"), "{:?}", rows[8]);
}

/// A bullet that runs on takes two rows at most, the second hung under the
/// text after the bullet and cut with an ellipsis, so a story stays a card
/// and not a page.
#[test]
fn a_long_bullet_is_cut_at_two_rows() {
    let marker = HashSet::new();
    let positions = HashMap::new();
    let mut item = card(BodyStatus::Unavailable);
    item.article.summary = format!("• {}", "word ".repeat(60));
    let articles = [item];
    let layout = lay_out(&view(&articles, 0, 0, &marker, &positions), 60);
    // Title, meta, link, then the bullet's two rows.
    assert_eq!(layout.rows.len(), 5);
    assert_eq!(layout.selected, 0..5);
    let text = |row: usize| -> String {
        layout.rows[row]
            .line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    };
    assert!(text(3).starts_with("  • word"), "{:?}", text(3));
    assert!(text(4).starts_with("    word"), "{:?}", text(4));
    assert!(text(4).trim_end().ends_with('…'), "{:?}", text(4));
}

/// Real draws sharing one kept offset, on a list with a shelf: the window holds
/// while the selection moves inside it, scrolls when the story above would
/// leave it, and walking back to the first story brings the feed's rule back.
/// Stories are 6 rows: a rule at row 0, then 7 rows a story (a plain rule or,
/// over the shelf's one story, its rule), so 42 rows and a lowest offset of
/// 18 on a window of 24.
#[test]
fn the_kept_offset_holds_the_list_and_walks_back_to_the_feed_rule() {
    let marker = HashSet::new();
    let positions = HashMap::new();
    let articles: Vec<_> = (0..6).map(|_| card(BodyStatus::Pending)).collect();
    let scroll = Cell::new(0);
    let draw = |selected_index| {
        let list = ArticleListView {
            scroll: Some(&scroll),
            ..view(&articles, 1, selected_index, &marker, &positions)
        };
        drawn(&list, 80, 24)
    };

    draw(5);
    assert_eq!(scroll.get(), 18);
    draw(4);
    assert_eq!(scroll.get(), 18, "the story above is still in the window");
    draw(3);
    assert_eq!(scroll.get(), 15, "the story above would leave the window");
    draw(2);
    draw(1);
    let rows = draw(0);
    assert_eq!(scroll.get(), 0);
    assert!(rows[0].starts_with("━━ latest"), "{:?}", rows[0]);
}

/// A #lounge card is the story in six rows, the art down the right: the
/// title, a row per bullet, where it is from and what it takes, and the line
/// that sends the room to News. Too narrow for the art, every row keeps the
/// whole width, and a row cut short ends in an ellipsis even where the
/// width runs out exactly at the end of one of its parts (the meta row at 24
/// would otherwise drop "Enter to open" without a mark).
#[test]
fn a_lounge_card_is_the_story_beside_its_art() {
    let mut item = card(BodyStatus::Ready { reading_minutes: 7 });
    item.article.ascii_art = "aaaa\nbbbb\ncccc\ndddd\neeee\nffff".to_string();
    let text = |line: &ratatui::text::Line<'_>| -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    };

    let rows: Vec<String> = lounge_card_lines(&item, None, 60, item.article.created)
        .iter()
        .map(text)
        .collect();
    let beside = |words: &str, art: &str| {
        let pad = 47 - text_layout::width(words);
        format!("{words}{} {art}", " ".repeat(pad))
    };
    assert_eq!(
        rows,
        vec![
            beside("📰 Why LISTEN/NOTIFY stops scaling", "aaaa"),
            beside("• one", "bbbb"),
            beside("• two", "cccc"),
            beside("• three", "dddd"),
            beside("example.com · 7 min read · Enter to open", "eeee"),
            beside("share a link in News · +500 chips", "ffff"),
        ]
    );

    let rows: Vec<String> = lounge_card_lines(&item, None, 24, item.article.created)
        .iter()
        .map(text)
        .collect();
    assert_eq!(
        rows,
        vec![
            "📰 Why LISTEN/NOTIFY st…".to_string(),
            "• one".to_string(),
            "• two".to_string(),
            "• three".to_string(),
            "example.com · 7 min rea…".to_string(),
            "share a link in News · …".to_string(),
        ]
    );
}

/// A card past its thirty fresh minutes is folded to three rows, the title,
/// what it is about and where it is from, at the whole width: no bullets, no
/// line for News, and neither its art nor its thumbnail. A minute earlier it
/// is still whole. A story with no sentence of its own says its summary's
/// first point.
#[test]
fn an_old_lounge_card_folds_to_its_title_and_what_it_is_about() {
    let mut item = card_at(VIDEO_URL, BodyStatus::Unavailable);
    item.article.ascii_art = "aaaa\nbbbb\ncccc\ndddd\neeee\nffff".to_string();
    let picture = picture();
    let rows_at = |item: &ArticleFeedItem, minutes: i64| -> Vec<String> {
        let now = item.article.created + chrono::Duration::minutes(minutes);
        lounge_card_lines(item, Some(&picture), 60, now)
            .iter()
            .map(|line| line.to_string())
            .collect()
    };
    let folded = |about: &str| {
        vec![
            "📰 ▶ Why LISTEN/NOTIFY stops scaling".to_string(),
            about.to_string(),
            "youtube.com · watch · Enter to open".to_string(),
        ]
    };

    assert_eq!(rows_at(&item, 29).len(), 6, "still the whole card");
    assert_eq!(rows_at(&item, 30), folded("one"));
    item.article.blurb = Some("How a queue in Postgres runs out of road.".to_string());
    assert_eq!(
        rows_at(&item, 30),
        folded("How a queue in Postgres runs out of road.")
    );
}

/// A video card wide enough shows its painted thumbnail where the ascii art
/// was, the card padded to the picture's six rows so it is never cut. One
/// column narrower it keeps its ascii art, cut to the card's own rows.
#[test]
fn a_video_card_shows_its_picture_in_place_of_its_ascii_art() {
    let mut item = card_at(VIDEO_URL, BodyStatus::Unavailable);
    item.article.summary = "• one".to_string();
    item.article.ascii_art = "aaaa\nbbbb\ncccc\ndddd\neeee\nffff".to_string();
    let picture = picture();
    let text = |line: &Line<'_>| -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    };
    let beside = |text_width: usize, words: &str, art: &str| {
        let pad = text_width - text_layout::width(words);
        format!("{words}{} {art}", " ".repeat(pad))
    };

    let rows: Vec<String> = lounge_card_lines(&item, Some(&picture), 60, item.article.created)
        .iter()
        .map(text)
        .collect();
    assert_eq!(
        rows,
        vec![
            beside(38, "📰 ▶ Why LISTEN/NOTIFY stops scaling", &"0".repeat(21)),
            beside(38, "• one", &"1".repeat(21)),
            beside(38, "youtube.com · watch · Enter to open", &"2".repeat(21)),
            beside(38, "share a link in News · +500 chips", &"3".repeat(21)),
            beside(38, "", &"4".repeat(21)),
            beside(38, "", &"5".repeat(21)),
        ]
    );

    let rows: Vec<String> = lounge_card_lines(&item, Some(&picture), 59, item.article.created)
        .iter()
        .map(text)
        .collect();
    assert_eq!(
        rows,
        vec![
            beside(46, "📰 ▶ Why LISTEN/NOTIFY stops scaling", "aaaa"),
            beside(46, "• one", "bbbb"),
            beside(46, "youtube.com · watch · Enter to open", "cccc"),
            beside(46, "share a link in News · +500 chips", "dddd"),
        ]
    );
}

/// In the list a video story's painted thumbnail takes the art's place at
/// the right, 21 columns against the ascii art's 12, the story padded to
/// its six rows; the story under it has no picture and keeps its ascii art.
/// A list too narrow for art shows neither and pads nothing.
#[test]
fn a_video_story_shows_its_picture_in_place_of_its_ascii_art() {
    let mut video = card_at(VIDEO_URL, BodyStatus::Unavailable);
    video.article.summary = "• one".to_string();
    video.article.ascii_art = "aaaa\nbbbb\ncccc\ndddd\neeee\nffff".to_string();
    let mut page = card(BodyStatus::Pending);
    page.article.ascii_art = "gggg\nhhhh".to_string();
    let pictures = HashMap::from([(video.article.id, picture())]);
    let articles = [video, page];
    let marker = HashSet::new();
    let positions = HashMap::new();
    let list = ArticleListView {
        pictures: &pictures,
        ..view(&articles, 0, 0, &marker, &positions)
    };

    let rows = drawn(&list, 100, 16);
    for (row, digit) in ["0", "1", "2", "3", "4", "5"].iter().enumerate() {
        assert!(rows[row].ends_with(&digit.repeat(21)), "{:?}", rows[row]);
        assert_eq!(
            text_layout::width(rows[row].as_str()),
            100,
            "{:?}",
            rows[row]
        );
    }
    assert_eq!(rows[4], format!("{}{}", " ".repeat(79), "4".repeat(21)));
    assert_eq!(rows[5], format!("{}{}", " ".repeat(79), "5".repeat(21)));
    assert_eq!(rows[6], "─".repeat(100));
    assert!(rows.iter().all(|row| !row.contains("aaaa")), "{rows:?}");
    assert!(rows[7].ends_with("gggg"), "{:?}", rows[7]);
    assert_eq!(text_layout::width(rows[7].as_str()), 92, "{:?}", rows[7]);

    let rows = drawn(&list, 80, 16);
    assert!(rows[3].starts_with("  • one"), "{:?}", rows[3]);
    assert_eq!(rows[4], "─".repeat(80));
    assert!(
        rows.iter()
            .all(|row| !row.contains("00000") && !row.contains("gggg")),
        "{rows:?}"
    );
}

#[test]
fn ascii_preview_keeps_original_lines_when_fit() {
    let input = "abcd\nefgh\nijkl\nmnop";
    let out = ascii_preview_if_fit(input, 4, 2);
    assert_eq!(out, vec!["abcd".to_string(), "efgh".to_string()]);
}

#[test]
fn ascii_preview_hides_art_when_width_too_small() {
    let out = ascii_preview_if_fit("abcdef\n123456", 5, 6);
    assert!(out.is_empty());
}

#[test]
fn ascii_preview_returns_empty_for_empty_input() {
    assert!(ascii_preview_if_fit("", 10, 10).is_empty());
}

#[test]
fn ascii_preview_returns_empty_for_zero_dimensions() {
    assert!(ascii_preview_if_fit("abc", 0, 5).is_empty());
    assert!(ascii_preview_if_fit("abc", 5, 0).is_empty());
}

#[test]
fn ascii_preview_drops_blank_lines_before_width_check() {
    let out = ascii_preview_if_fit("\n   \n ab \n\\n cd  \n", 3, 6);
    assert_eq!(out, vec![" ab".to_string(), " cd".to_string()]);
}
