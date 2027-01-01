use super::*;
use crate::app::chat::news::state::Reads;
use crate::app::door::spectate::{proxy::LiveGame, state::SpectateGame};
use chrono::TimeZone;
use late_core::models::article::Article;
use std::collections::HashSet;

/// A viewer with nothing live of their own.
fn nobody() -> Viewer<'static> {
    Viewer {
        user_id: Uuid::nil(),
        username: "nobody",
    }
}

fn no_reads() -> Reads {
    Reads::Loaded(HashSet::new())
}

const NOW_UNIX: u64 = 1_790_000_000;
/// The rail's usable width: 24 columns less the separator, its padding
/// and the right inset.
const WIDTH: u16 = 21;

fn now() -> DateTime<Utc> {
    Utc.timestamp_opt(NOW_UNIX as i64, 0).unwrap()
}

fn ago(minutes: i64) -> DateTime<Utc> {
    now() - Duration::minutes(minutes)
}

fn game(playname: &str, status: &str, minutes_in: u64, watching: usize) -> LivePanelRow {
    game_on(SpectateGame::Dcss, playname, status, minutes_in, watching)
}

fn game_on(
    game: SpectateGame,
    playname: &str,
    status: &str,
    minutes_in: u64,
    watching: usize,
) -> LivePanelRow {
    LivePanelRow::DoorGame {
        key: LiveGameKey::new(game, playname).expect("a handle"),
        status: status.to_string(),
        started_unix: NOW_UNIX - minutes_in * 60,
        watching,
    }
}

/// The rows in four slots numbered from `s1`, as text.
fn texts(rows: &[LivePanelRow]) -> Vec<String> {
    texts_in(rows, 4, 1)
}

fn texts_in(rows: &[LivePanelRow], slots: usize, first_number: usize) -> Vec<String> {
    panel_lines(WIDTH, rows, slots, first_number, now())
        .iter()
        .map(|(line, _, _)| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect()
}

fn stream(username: &str, title: &str, went_live_at: Option<DateTime<Utc>>) -> LiveStreamView {
    LiveStreamView {
        user_id: Uuid::now_v7(),
        username: username.to_string(),
        title: title.to_string(),
        room_id: Uuid::now_v7(),
        voice_channel_id: Uuid::now_v7(),
        stream_id: format!("stream-{username}"),
        live: went_live_at.is_some(),
        went_live_at,
        watching: 3,
        watch_url: String::new(),
    }
}

fn door_game(game: SpectateGame, playname: &str, minutes_in: u64, status: &str) -> LiveRow {
    LiveRow {
        key: LiveGameKey::new(game, playname).expect("a handle"),
        entry: LiveGame {
            playname: playname.to_string(),
            started_unix: NOW_UNIX - minutes_in * 60,
            watchers: 0,
            status: status.to_string(),
        },
        username: None,
    }
}

fn article(shared_by: &str, title: &str, shared_at: DateTime<Utc>) -> ArticleFeedItem {
    ArticleFeedItem {
        article: Article {
            id: Uuid::now_v7(),
            created: shared_at,
            updated: shared_at,
            lounge_message_id: None,
            user_id: Uuid::now_v7(),
            url: format!("https://example.com/{title}"),
            title: title.to_string(),
            summary: String::new(),
            ascii_art: String::new(),
            blurb: None,
        },
        author_username: shared_by.to_string(),
        body: late_core::models::article_body::BodyStatus::Pending,
    }
}

/// The game in the first column, where its player is, the watchers when
/// there are any, and the row's key at the right; the time in until the
/// host has read a place. The handle is not on the row, and a slot with no
/// row draws nothing.
#[test]
fn a_row_names_what_where_and_how_many_watch_in_the_rails_width() {
    let rows = [
        game("mat", "XL3 Lair:2", 12, 3),
        game_on(SpectateGame::Nethack, "eggy", "", 12, 0),
        game_on(SpectateGame::Brogue, "longhandle", "Depth 4", 125, 12),
    ];

    assert_eq!(
        texts(&rows),
        vec![
            "\u{2022} dcss    XL3 … ·3 s1".to_string(),
            "\u{2022} nethack 12m in   s2".to_string(),
            "\u{2022} brogue  Dep… ·12 s3".to_string(),
        ]
    );
    for line in texts(&rows) {
        assert!(line.chars().count() <= usize::from(WIDTH), "{line:?}");
    }
}

/// A place too long for what the handle and the count leave is cut, never
/// wrapped or pushed out of the rail.
#[test]
fn a_long_place_is_cut_to_the_room_left() {
    let rows = [game("mat", "XL27 Zig:27 somewhere", 1, 100)];

    assert_eq!(texts(&rows)[0], "\u{2022} dcss    XL… ·100 s1");
}

/// More rows than slots: the last slot counts the rest, and a click there
/// opens nothing.
#[test]
fn more_rows_than_slots_fold_the_rest_into_the_last_row() {
    let rows: Vec<LivePanelRow> = ["ava", "bob", "cid", "dee", "eve", "fay"]
        .into_iter()
        .map(|name| game(name, "XL1 D:1", 1, 0))
        .collect();

    let lines = texts(&rows);
    assert_eq!(lines[2], "\u{2022} dcss    XL1 D:1  s3");
    assert_eq!(lines[3], "+3 more");
    let targets: Vec<Option<PanelTarget>> = panel_lines(WIDTH, &rows, 4, 1, now())
        .into_iter()
        .map(|(_, _, target)| target)
        .collect();
    assert_eq!(targets[2], Some(rows[2].target()));
    assert_eq!(targets[3], None);
}

/// The tile numbers its rows across its sections, so the panel's keys start
/// where the tile says; `s` takes one digit, so a row past `s9` has no key
/// and opens by its click alone.
#[test]
fn the_keys_count_on_from_the_tile_and_stop_at_s9() {
    let rows = [
        game("ava", "XL1 D:1", 1, 0),
        game_on(SpectateGame::Nethack, "bob", "Xp1", 1, 0),
    ];

    assert_eq!(
        texts_in(&rows, 2, 9),
        vec![
            "\u{2022} dcss    XL1 D:1  s9".to_string(),
            format!(
                "\u{2022} nethack Xp1{}",
                " ".repeat(usize::from(WIDTH) - 13)
            ),
        ]
    );
}

/// What the strip shows as the headline is listed there, not again here: a
/// stream or a game on the strip leaves its row out.
#[test]
fn the_headline_is_not_listed_twice() {
    let streams = [stream("dax", "late night coding", Some(ago(1)))];
    let games = [door_game(SpectateGame::Dcss, "mat", 12, "XL3 Lair:2")];
    let open_watches = OpenWatches::new();
    let key = LiveGameKey::new(SpectateGame::Dcss, "mat").expect("a handle");

    let listed = rows(
        &streams,
        &games,
        &[],
        &no_reads(),
        &open_watches,
        Some(LiveSource::DoorGame(key)),
        nobody(),
        now(),
    );

    assert_eq!(
        texts(&listed),
        vec!["\u{2022} stream  dax … ·3 s1".to_string()]
    );
}

/// The viewer's own stream and own door game are never listed for them:
/// a watch of yourself shows nothing you are not already doing. Anyone
/// else's are, and so is a game whose player the roster could not name.
#[test]
fn the_viewers_own_stream_and_game_are_not_listed_for_them() {
    let mine = stream("mat", "my own show", Some(ago(1)));
    let theirs = stream("dax", "late night coding", Some(ago(2)));
    let mut my_game = door_game(SpectateGame::Nethack, "matp", 3, "Dlvl:1");
    my_game.username = Some("mat".to_string());
    let mut their_game = door_game(SpectateGame::Dcss, "eggy", 5, "XL3 Lair:2");
    their_game.username = Some("eggy".to_string());
    let unnamed = door_game(SpectateGame::Brogue, "ghost", 9, "D4");
    let me = Viewer {
        user_id: mine.user_id,
        username: "mat",
    };

    let listed = rows(
        &[mine, theirs.clone()],
        &[my_game, their_game.clone(), unnamed.clone()],
        &[],
        &no_reads(),
        &OpenWatches::new(),
        None,
        me,
        now(),
    );

    let targets: Vec<Option<PanelTarget>> = panel_lines(WIDTH, &listed, 4, 1, now())
        .into_iter()
        .map(|(_, _, target)| target)
        .collect();
    assert_eq!(
        targets,
        vec![
            Some(PanelTarget::Stream(theirs.user_id)),
            Some(PanelTarget::DoorGame(their_game.key)),
            Some(PanelTarget::DoorGame(unnamed.key)),
        ]
    );
}

/// Each kind is newest first and the kinds are grouped, streams, games,
/// news; a pending stream (no media yet) is not listed, and a share older
/// than the lifetime is gone. A stream's row says `stream`, the streamer
/// and the title, and its viewers; a share's says `news`, the title, and
/// the dot while it is unread.
#[test]
fn each_kind_is_newest_first_and_stale_or_pending_things_are_not_listed() {
    let streams = [
        stream("dax", "late night coding", Some(ago(1))),
        stream("mira", "pending", None),
    ];
    let games = [
        door_game(SpectateGame::Dcss, "mat", 12, "XL3 Lair:2"),
        door_game(SpectateGame::Nethack, "eggy", 1, "Xp1 Dlvl:1"),
    ];
    let articles = [
        article("tom", "an old link", ago(61)),
        article("ann", "the freshest", ago(2)),
    ];
    let open_watches = OpenWatches::new();
    let _watching = open_watches.open(
        LiveGameKey::new(SpectateGame::Dcss, "mat").expect("a handle"),
        Uuid::now_v7(),
    );

    let rows = rows(
        &streams,
        &games,
        &articles,
        &no_reads(),
        &open_watches,
        None,
        nobody(),
        now(),
    );

    assert_eq!(
        texts(&rows),
        vec![
            "\u{2022} stream  dax … ·3 s1".to_string(),
            "\u{2022} nethack Xp1 Dlv… s2".to_string(),
            "\u{2022} dcss    XL3 … ·1 s3".to_string(),
            "\u{2022} news    the f… \u{25cf} s4".to_string(),
        ]
    );
    let targets: Vec<Option<PanelTarget>> = panel_lines(WIDTH, &rows, 4, 1, now())
        .into_iter()
        .map(|(_, _, target)| target)
        .collect();
    assert_eq!(targets[0], Some(PanelTarget::Stream(streams[0].user_id)));
    assert_eq!(
        targets[3],
        Some(PanelTarget::News(articles[1].article.id)),
        "each drawn row opens what it names"
    );
}

/// The dot follows the News badge's rule: a share the reader has read
/// carries none, and nothing is marked until the reads have loaded, so the
/// panel never guesses at what was read.
#[test]
fn a_share_is_dotted_while_unread() {
    let articles = [article("ann", "the freshest", ago(2))];
    let open_watches = OpenWatches::new();
    let text_at = |reads: Reads| {
        texts(&rows(
            &[],
            &[],
            &articles,
            &reads,
            &open_watches,
            None,
            nobody(),
            now(),
        ))[0]
            .clone()
    };

    assert_eq!(text_at(no_reads()), "\u{2022} news    the f… \u{25cf} s1");
    assert_eq!(
        text_at(Reads::Loaded(HashSet::from([articles[0].article.id]))),
        "\u{2022} news    the fre… s1",
        "a read article carries no dot"
    );
    assert_eq!(text_at(Reads::Loading), "\u{2022} news    the fre… s1");
}

/// The floor rule: every kind with something gets a row, the leftover goes
/// streams, then games, then news, the rest folds, and what made it shows
/// grouped by kind.
#[test]
fn every_kind_keeps_a_row_and_the_leftover_goes_by_priority() {
    let streams: Vec<LiveStreamView> = (0..4)
        .map(|n| stream(&format!("s{n}"), "show", Some(ago(n))))
        .collect();
    let games: Vec<LiveRow> = (0..4)
        .map(|n| {
            door_game(
                SpectateGame::Dcss,
                &format!("game{n}"),
                n as u64,
                &format!("g{n}"),
            )
        })
        .collect();
    let articles: Vec<ArticleFeedItem> = (0..4)
        .map(|n| article("ann", &format!("n{n}"), ago(n)))
        .collect();
    let open_watches = OpenWatches::new();
    // The word after the mark and the kind: the streamer, the game's
    // status, the title; the count row's `+N`.
    let heads = |rows: &[LivePanelRow]| -> Vec<String> {
        texts(rows)
            .into_iter()
            .map(|line| {
                let mut words = line.split_whitespace();
                match words.next() {
                    Some(count) if count.starts_with('+') => count.to_string(),
                    Some(_) => words.nth(1).unwrap_or("").to_string(),
                    None => String::new(),
                }
            })
            .collect()
    };

    // Four of everything: one of each, then the count.
    assert_eq!(
        heads(&rows(
            &streams,
            &games,
            &articles,
            &no_reads(),
            &open_watches,
            None,
            nobody(),
            now()
        )),
        vec!["s0", "g0", "n0", "+9"]
    );
    // Two streams and two games against four shares: three live, one share.
    assert_eq!(
        heads(&rows(
            &streams[..2],
            &games[..2],
            &articles,
            &no_reads(),
            &open_watches,
            None,
            nobody(),
            now()
        )),
        vec!["s0", "g0", "n0", "+5"]
    );
    // One game and four shares: the game, then the shares fill the rest.
    assert_eq!(
        heads(&rows(
            &[],
            &games[..1],
            &articles,
            &no_reads(),
            &open_watches,
            None,
            nobody(),
            now()
        )),
        vec!["g0", "n0", "n1", "+2"]
    );
    // Nothing live: four shares.
    assert_eq!(
        heads(&rows(
            &[],
            &[],
            &articles,
            &no_reads(),
            &open_watches,
            None,
            nobody(),
            now()
        )),
        vec!["n0", "n1", "n2", "n3"]
    );
    // Two streams and one game, nothing to read: the leftover is a stream,
    // shown with the other stream, above the game.
    assert_eq!(
        heads(&rows(
            &streams[..2],
            &games[..1],
            &[],
            &no_reads(),
            &open_watches,
            None,
            nobody(),
            now()
        )),
        vec!["s0", "s1", "g0"]
    );
}

/// A quiet house lists nothing: the tile gives the rows to its tables.
#[test]
fn a_quiet_house_lists_nothing() {
    assert!(texts(&[]).is_empty());
    assert!(panel_lines(WIDTH, &[game("ava", "XL1", 1, 0)], 0, 1, now()).is_empty());
}
