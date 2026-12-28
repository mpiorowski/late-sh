use chrono::{TimeZone, Utc};
use uuid::Uuid;

use super::*;
use crate::app::{
    live::{panel::PanelTarget, pick::LiveSource},
    lobby::daily::panel::DailyFeedState,
    stream::{live as stream_live, registry::LiveStreamView},
    workspace::cycle::GameWorkspace,
};

fn text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn view(attention: Vec<Item>) -> NowView<'static> {
    NowView {
        stops: vec![StopRow {
            stop: GameWorkspace::DailyBoard(Uuid::from_u128(1)),
            glyph: "▶",
            label: "chess vs eggy".to_string(),
        }],
        shared_board: None,
        attention,
        strip: None,
        fresh: false,
        live_rows: vec![LivePanelRow::News {
            article_id: Uuid::from_u128(9),
            title: "a quiet week".to_string(),
            unread: false,
        }],
        live_now: Utc.with_ymd_and_hms(2026, 11, 30, 21, 0, 0).unwrap(),
        tables: vec![DailyFeedRow {
            game: "chess",
            who: "srw·crk".to_string(),
            state: DailyFeedState::Playing,
            age: "5m".to_string(),
        }],
        counts: DailyPanelProps {
            open_count: 2,
            lobby_glow: false,
            entry_count: 1,
            entry_cap: 4,
        },
    }
}

/// A stream on the strip, the way the tile is handed it.
fn stream_strip() -> LiveStripView<'static> {
    let streams = [LiveStreamView {
        user_id: Uuid::from_u128(5),
        username: "mat".to_string(),
        title: "late night rust".to_string(),
        room_id: Uuid::from_u128(6),
        voice_channel_id: Uuid::from_u128(7),
        stream_id: "stream1".to_string(),
        live: true,
        went_live_at: Some(Utc.with_ymd_and_hms(2026, 11, 30, 20, 0, 0).unwrap()),
        watching: 0,
        watch_url: String::new(),
    }];
    LiveStripView::Stream(stream_live::view(&streams, Uuid::from_u128(5)).expect("a live view"))
}

/// The whole tile at the stock's width: the stop wears the backtick, then
/// every row that opens something counts `s1` on from the top (what waits
/// on you, the headline, the live row), the companions' chores share one
/// row naming each one's Home key, and the tables and the counts open the
/// Lobby.
#[test]
fn every_row_wears_its_key_and_opens_what_it_names() {
    let dm = Item::Dm {
        room_id: Uuid::from_u128(2),
        peer: "ana".to_string(),
        unread: 3,
    };
    let mut view = view(vec![dm.clone(), Item::PetPet, Item::FeedTank]);
    view.strip = Some(stream_strip());

    let rows = now_lines(22, 13, &view);

    let drawn: Vec<(String, NowClick)> = rows
        .iter()
        .map(|row| (text(&row.line), row.click.clone()))
        .collect();
    let row = |number, target| NowClick::Row { number, target };
    assert_eq!(
        drawn,
        vec![
            (
                "▶ chess vs eggy      `".to_string(),
                row(
                    None,
                    NowTarget::Stop(GameWorkspace::DailyBoard(Uuid::from_u128(1)))
                ),
            ),
            (
                "✉ @ana · 3 new      s1".to_string(),
                row(Some(1), NowTarget::Attention(dm)),
            ),
            (
                "∘ pet p  tank a".to_string(),
                NowClick::Chores(vec![
                    (2..7, NowTarget::Attention(Item::PetPet)),
                    (9..15, NowTarget::Attention(Item::FeedTank)),
                ]),
            ),
            (
                "\u{2022} stream mat · lat\u{2026} s2".to_string(),
                row(
                    Some(2),
                    NowTarget::Headline(LiveSource::Stream(Uuid::from_u128(5)))
                ),
            ),
            (
                "\u{2022} news    a quiet \u{2026} s3".to_string(),
                row(
                    Some(3),
                    NowTarget::Live(PanelTarget::News(Uuid::from_u128(9)))
                ),
            ),
            (
                format!("● chess srw·crk{}5m", " ".repeat(22 - 17)),
                row(None, NowTarget::Lobby),
            ),
            (
                format!("2 open · 1/4{}^G", " ".repeat(22 - 14)),
                row(None, NowTarget::Lobby),
            ),
        ]
    );
}

/// The care row names each chore due by its word and the key that opens
/// its companion, two spaces apart while they fit, one when tight, the
/// keys alone when even that does not fit; a click on a chore's columns
/// opens that one.
#[test]
fn the_care_row_narrows_to_its_keys() {
    let chores = [
        (Item::WaterTree, HouseKey::Tend),
        (Item::PetPet, HouseKey::Care),
        (Item::FeedTank, HouseKey::Reef),
    ];
    let drawn = |width: usize| text(&care_line(width, &chores).0);

    assert_eq!(drawn(23), "∘ tree w  pet p  tank a");
    assert_eq!(drawn(21), "∘ tree w pet p tank a");
    assert_eq!(drawn(12), "∘ w p a");

    let (_, hits) = care_line(21, &chores);
    assert_eq!(
        hits,
        vec![
            (2..8, NowTarget::Attention(Item::WaterTree)),
            (9..14, NowTarget::Attention(Item::PetPet)),
            (15..21, NowTarget::Attention(Item::FeedTank)),
        ]
    );
}

/// A tile narrower than the care row cuts it, and a chore cut off answers no
/// click: the columns past the edge are the next tile's.
#[test]
fn a_chore_cut_off_by_the_tiles_edge_answers_no_click() {
    let chores = [
        (Item::WaterTree, HouseKey::Tend),
        (Item::PetPet, HouseKey::Care),
        (Item::FeedTank, HouseKey::Reef),
    ];

    let (_, hits) = care_line(5, &chores);
    assert_eq!(
        hits,
        vec![
            (2..3, NowTarget::Attention(Item::WaterTree)),
            (4..5, NowTarget::Attention(Item::PetPet)),
        ]
    );
}

/// Past `s9` a row keeps its place but wears no key, and no digit names it.
#[test]
fn rows_past_s9_wear_no_key() {
    let mentions: Vec<Item> = (0..10)
        .map(|n| Item::Mention {
            room_id: Uuid::from_u128(n),
            message_id: Uuid::from_u128(100 + n),
            actor: format!("p{n}"),
            room: None,
        })
        .collect();
    let rows = now_lines(22, 20, &view(mentions));
    let numbers: Vec<Option<usize>> = rows
        .iter()
        .skip(1)
        .take(11)
        .map(|row| match &row.click {
            NowClick::Row { number, .. } => *number,
            NowClick::Nothing | NowClick::Chores(_) => None,
        })
        .collect();
    assert_eq!(
        numbers,
        vec![
            Some(1),
            Some(2),
            Some(3),
            Some(4),
            Some(5),
            Some(6),
            Some(7),
            Some(8),
            Some(9),
            None,
            None,
        ],
        "ten mentions, then the live row, past the last key"
    );
    assert!(
        text(&rows[10].line).ends_with("   "),
        "{:?}",
        text(&rows[10].line)
    );
}

/// A player with moves left sees the board in small where its stop's row
/// would be, the key on its last row, every row opening the board; a tile
/// without the rows keeps the plain stop.
#[test]
fn the_shared_board_draws_its_board_in_place_of_its_stop_while_the_tile_has_the_rows() {
    let mut view = view(Vec::new());
    view.stops.push(StopRow {
        stop: GameWorkspace::Field,
        glyph: "*",
        label: "mines 5 moves".to_string(),
    });
    view.shared_board = Some(crate::app::field::ui::NowCard {
        game: late_core::models::field::FieldGame::Minefield,
        picture: ["████████", "██▓░  *█", "█▒      ", "        "]
            .into_iter()
            .map(Line::from)
            .collect(),
        board: 3,
        left: 138,
        moves: 5,
    });

    // The stock right column's width.
    let lines = now_lines(21, 12, &view);
    let texts: Vec<String> = lines.iter().map(|row| text(&row.line)).collect();
    assert_eq!(
        texts[1..5],
        [
            "████████ minefield   ",
            "██▓░  *█ board 3     ",
            "█▒       138 left    ",
            "         5 moves    `",
        ]
    );
    for row in &lines[1..5] {
        assert_eq!(
            row.click,
            NowClick::Row {
                number: None,
                target: NowTarget::Stop(GameWorkspace::Field),
            }
        );
    }

    // Five rows: both stops, the live row, the tables and the counts.
    let short: Vec<String> = now_lines(21, 5, &view)
        .iter()
        .map(|row| text(&row.line))
        .collect();
    assert_eq!(short[1], "* mines 5 moves     `");
}
