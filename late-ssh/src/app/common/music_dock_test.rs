use super::*;
use ratatui::{Terminal, backend::TestBackend};

fn line_text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn empty_queue() -> QueueSnapshot {
    QueueSnapshot {
        audio_mode: crate::app::audio::svc::AudioMode::Icecast,
        current: None,
        queue: Vec::new(),
        history: Vec::new(),
        skip_progress: None,
    }
}

fn station(key: &str) -> RadioStation {
    RadioStation::from_key(key).expect("an enabled catalogue station")
}

fn stage_lines_with(
    source: AudioSource,
    selected_station: RadioStation,
    radio_slots: RadioSlots,
    radio_now_playing: Option<&str>,
) -> Vec<Line<'static>> {
    let queue = empty_queue();
    music_stage_lines(
        21,
        &MusicStageProps {
            paired_client: None,
            queue: &queue,
            source,
            selected_station,
            radio_slots,
            radio_now_playing,
            youtube_source_count: 3,
            radio_source_count: 1,
            marquee_tick: 0,
            picture: None,
        },
        YoutubeRows::Queue,
    )
}

fn stage_lines(source: AudioSource) -> Vec<Line<'static>> {
    stage_lines_with(source, station("chillsynth"), RadioSlots::default(), None)
}

const ALL_SOURCES: [AudioSource; 2] = [AudioSource::Youtube, AudioSource::Radio];

fn stage_texts(source: AudioSource) -> Vec<String> {
    stage_lines(source).iter().map(line_text).collect()
}

#[test]
fn music_stage_height_is_constant() {
    for source in ALL_SOURCES {
        let texts = stage_texts(source);
        assert_eq!(texts.len(), MUSIC_DOCK_HEIGHT as usize, "{source:?}");
        assert!(texts[0].starts_with("vol"), "{source:?}");
        assert_eq!(texts[1], "- = volume  m mute", "{source:?}");
        assert!(texts[2].starts_with("▌ radio"), "{source:?}");
        assert!(texts[12].contains("v+x source"), "{source:?}");
    }
}

#[test]
fn on_radio_the_stage_reads_radio_then_its_stations_then_the_youtube_peek() {
    let texts: Vec<String> = stage_lines_with(
        AudioSource::Radio,
        station("datawave"),
        RadioSlots::default(),
        None,
    )
    .iter()
    .map(line_text)
    .collect();
    assert!(texts[2].starts_with("▌ radio"));
    // The track row falls back to the station label without live metadata.
    assert_eq!(texts[3], "datawave");
    // The heading names the station and credits its provider.
    assert_eq!(texts[4], "datawave · nightride");
    assert!(texts[5].starts_with("○ chillsynth"));
    assert!(texts[5].trim_end().ends_with("v1"));
    assert!(texts[6].starts_with("○ nightride"));
    assert!(texts[7].starts_with("● datawave"));
    assert!(texts[7].trim_end().ends_with("v3"));
    assert!(texts[8].starts_with("○ mellow"));
    assert!(texts[9].starts_with("○ plaza"));
    assert!(texts[9].trim_end().ends_with("v5"));
    assert!(texts[10].starts_with("▌ youtube"));
    assert_eq!(texts[11], "fallback stream");
    assert!(texts[12].contains("v+r tune"));
}

#[test]
fn on_youtube_radio_collapses_to_its_title_bar() {
    let texts: Vec<String> = stage_lines_with(
        AudioSource::Youtube,
        station("chillsynth"),
        RadioSlots::default(),
        Some("An Artist - A Track"),
    )
    .iter()
    .map(line_text)
    .collect();
    assert!(texts[2].starts_with("▌ radio"));
    assert!(texts[3].starts_with("▌ youtube"));
    assert_eq!(texts[4], "fallback stream");
    assert!(texts[12].contains("v+v queue"), "{}", texts[12]);
    assert!(
        texts.iter().all(|row| !row.contains("An Artist")),
        "the radio track is hidden on youtube: {texts:?}"
    );
}

#[test]
fn both_title_bars_keep_their_listener_counts() {
    let texts = stage_texts(AudioSource::Radio);
    assert!(texts[2].trim_end().ends_with('1'));
    assert!(texts[10].trim_end().ends_with('3'));
    let texts = stage_texts(AudioSource::Youtube);
    assert!(texts[2].trim_end().ends_with('1'));
    assert!(texts[3].trim_end().ends_with('3'));
}

#[test]
fn an_off_slot_station_lights_no_slot_row_and_credits_its_own_provider() {
    let mut slots = RadioSlots::default();
    slots.unpin(2);
    let texts: Vec<String> = stage_lines_with(AudioSource::Radio, station("chill"), slots, None)
        .iter()
        .map(line_text)
        .collect();
    assert!(
        texts[5..10].iter().all(|row| row.starts_with("○ ")),
        "{texts:?}"
    );
    assert!(texts[7].starts_with("○ pin via v+r"), "{}", texts[7]);
    assert!(texts[7].trim_end().ends_with("v3"));
    assert_eq!(texts[4], "lofi · late.sh", "the heading still names it");
}

/// The rail is 21 columns: a long station keeps its whole label and the
/// provider credit gives way first.
#[test]
fn the_heading_truncates_the_provider_before_the_station() {
    let heading = |key: &str| line_text(&station_heading_line(21, station(key)));
    assert_eq!(heading("darksynth"), "darksynth · nightride");
    assert_eq!(heading("horrorsynth"), "horrorsynth · nightr…");
    assert_eq!(heading("swissclassic"), "swiss classic · radi…");
}

#[test]
fn the_radio_track_row_prefers_live_metadata() {
    let texts: Vec<String> = stage_lines_with(
        AudioSource::Radio,
        station("chillsynth"),
        RadioSlots::default(),
        Some("An Artist - A Track"),
    )
    .iter()
    .map(line_text)
    .collect();
    assert_eq!(texts[3], "An Artist - A Track");
}

fn music_short_rows(width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| {
            draw_music_short(frame, Rect::new(0, 0, width, height), "Ambition", "youtube")
        })
        .expect("draw");
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

#[test]
fn a_short_music_tile_centres_the_track_over_the_station_and_draws_no_band() {
    let rows = music_short_rows(24, 9);
    assert!(rows[3].contains("♪ Ambition"), "{rows:#?}");
    assert!(rows[4].contains("youtube"), "{rows:#?}");
    // Nothing else is drawn: the equalizer is the visualizer tile's.
    for (y, row) in rows.iter().enumerate() {
        if y != 3 && y != 4 {
            assert_eq!(row.trim(), "", "{rows:#?}");
        }
    }

    // Two rows is text only; one row keeps the track.
    assert_eq!(music_short_rows(24, 2)[0].trim(), "♪ Ambition");
    assert_eq!(music_short_rows(24, 2)[1].trim(), "youtube");
    assert_eq!(music_short_rows(24, 1)[0].trim(), "♪ Ambition");
}

#[test]
fn the_player_names_the_station_for_the_streams_that_have_one() {
    let datawave = RadioStation::from_key("datawave").unwrap();
    let classical = RadioStation::from_key("classical").unwrap();
    assert_eq!(
        station_text(AudioSource::Radio, datawave),
        "radio · datawave"
    );
    // House mounts are stations like any other.
    assert_eq!(
        station_text(AudioSource::Radio, classical),
        "radio · classical"
    );
    // YouTube plays the queue, not a station: one word.
    assert_eq!(station_text(AudioSource::Youtube, datawave), "youtube");
}

#[test]
fn an_overflowing_friends_row_scrolls_only_while_the_presence_tile_is_up() {
    let friends: Vec<ActiveFriend> = (0..8)
        .map(|index| ActiveFriend {
            user_id: uuid::Uuid::now_v7(),
            username: format!("friend-number-{index}"),
            audio_source: AudioSource::Radio,
            online_since: std::time::Instant::now(),
            away: false,
        })
        .collect();
    let queue = empty_queue();
    let inputs = |presence_visible| HomeMarqueeInputs {
        presence_visible,
        music_visible: false,
        active_friends: &friends,
        radio_now_playing: None,
        selected_station: station("chillsynth"),
        source: AudioSource::Radio,
        queue: &queue,
    };

    assert!(home_marquee_scrolling(&inputs(true)));
    assert!(!home_marquee_scrolling(&inputs(false)));
}

fn queue_item(n: u128, title: &str) -> QueueItemView {
    QueueItemView {
        id: uuid::Uuid::from_u128(n),
        video_id: format!("video-{n}"),
        title: Some(title.to_string()),
        channel: Some("A Channel".to_string()),
        duration_ms: Some(180_000),
        started_at_ms: None,
        is_stream: false,
        submitter: "mat".to_string(),
        submitter_id: uuid::Uuid::from_u128(99),
        vote_score: 0,
        unskippable: false,
        queued_at: chrono::DateTime::UNIX_EPOCH,
        thumbnail: None,
    }
}

/// A track playing with two more behind it.
fn playing_queue() -> QueueSnapshot {
    QueueSnapshot {
        audio_mode: crate::app::audio::svc::AudioMode::Youtube,
        current: Some(queue_item(1, "Now")),
        queue: vec![queue_item(2, "Second"), queue_item(3, "Third")],
        history: Vec::new(),
        skip_progress: None,
    }
}

const TILE: Rect = Rect {
    x: 2,
    y: 1,
    width: 21,
    height: MUSIC_DOCK_HEIGHT,
};

/// The picture's rectangle in [`TILE`]: over the `next` list, centered.
const TILE_PICTURE: Rect = Rect {
    x: 3,
    y: 8,
    width: 18,
    height: 5,
};

/// Draw music tiles at `tiles` in one frame and return the screen's rows
/// with the cells drawn black.
fn draw_tiles(
    tiles: &[Rect],
    source: AudioSource,
    queue: &QueueSnapshot,
    picture: Option<PictureSeat<'_>>,
) -> (Vec<String>, Vec<(u16, u16)>) {
    let (width, height) = (60, 16);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| {
            for tile in tiles {
                draw_music_tile(
                    frame,
                    *tile,
                    &MusicStageProps {
                        paired_client: None,
                        queue,
                        source,
                        selected_station: station("chillsynth"),
                        radio_slots: RadioSlots::default(),
                        radio_now_playing: None,
                        youtube_source_count: 3,
                        radio_source_count: 1,
                        marquee_tick: 0,
                        picture,
                    },
                );
            }
        })
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let rows = (0..height)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    let black = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| buffer[(x, y)].bg == Color::Black)
        .collect();
    (rows, black)
}

/// The rows of the tile at `tile`, cut out of the screen.
fn tile_rows(rows: &[String], tile: Rect) -> Vec<String> {
    rows[tile.y as usize..(tile.y + tile.height) as usize]
        .iter()
        .map(|row| {
            row.chars()
                .skip(tile.x as usize)
                .take(tile.width as usize)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn told(picture: &mut crate::app::audio::picture::QueuePicture) -> Option<PairControlMessage> {
    picture.after_frame(Some(1)).map(|seat| seat.control())
}

use crate::app::audio::picture::QueuePicture;
use crate::paired_clients::PairControlMessage;

#[test]
fn the_picture_takes_the_next_list_and_nothing_above_it_moves() {
    let queue = playing_queue();
    let (plain, no_black) = draw_tiles(&[TILE], AudioSource::Youtube, &queue, None);
    let plain = tile_rows(&plain, TILE);
    assert_eq!(plain[7], "next ⌄");
    assert_eq!(plain[12], "v+v queue  v+x source");
    assert_eq!(no_black, Vec::new());

    let mut picture = QueuePicture::default();
    let (shown, black) = draw_tiles(&[TILE], AudioSource::Youtube, &queue, Some(picture.seat()));
    let shown = tile_rows(&shown, TILE);

    assert_eq!(shown.len(), MUSIC_DOCK_HEIGHT as usize);
    assert_eq!(shown[..7], plain[..7]);
    assert_eq!(shown[7..12], ["", "", "", "", ""]);
    assert_eq!(shown[12], "v+v queue  v+p list");
    // Black exactly under the picture, and that rectangle is the seat.
    let expected: Vec<(u16, u16)> = (TILE_PICTURE.y..TILE_PICTURE.y + TILE_PICTURE.height)
        .flat_map(|y| (TILE_PICTURE.x..TILE_PICTURE.x + TILE_PICTURE.width).map(move |x| (x, y)))
        .collect();
    assert_eq!(black, expected);
    assert_eq!(
        told(&mut picture),
        Some(PairControlMessage::QueuePlace {
            left: TILE_PICTURE.x,
            top: TILE_PICTURE.y,
            cols: TILE_PICTURE.width,
            rows: TILE_PICTURE.height,
        })
    );
}

#[test]
fn radio_and_a_short_tile_take_no_seat() {
    let queue = playing_queue();
    let mut picture = QueuePicture::default();

    let (plain, _) = draw_tiles(&[TILE], AudioSource::Radio, &queue, None);
    let (offered, black) = draw_tiles(&[TILE], AudioSource::Radio, &queue, Some(picture.seat()));
    assert_eq!(offered, plain);
    assert_eq!(black, Vec::new());
    assert_eq!(told(&mut picture), None);

    let short = Rect { height: 9, ..TILE };
    let (_, black) = draw_tiles(&[short], AudioSource::Youtube, &queue, Some(picture.seat()));
    assert_eq!(black, Vec::new());
    assert_eq!(told(&mut picture), None);
}

#[test]
fn a_second_music_tile_keeps_its_list() {
    let queue = playing_queue();
    let picture = QueuePicture::default();
    let second = Rect { x: 30, ..TILE };
    let (rows, _) = draw_tiles(
        &[TILE, second],
        AudioSource::Youtube,
        &queue,
        Some(picture.seat()),
    );
    assert_eq!(tile_rows(&rows, TILE)[7], "");
    assert_eq!(tile_rows(&rows, TILE)[12], "v+v queue  v+p list");
    assert_eq!(tile_rows(&rows, second)[7], "next ⌄");
    assert_eq!(tile_rows(&rows, second)[12], "v+v queue  v+x source");
}
