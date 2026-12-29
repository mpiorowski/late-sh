//! App-level dashboard input integration tests against a real ephemeral DB.

use crate::app::common::text_layout;

use crate::paired_clients::PairControlMessage;
use crate::test_helpers::{
    make_app, make_app_with_paired_client, new_test_db, render_plain, wait_for_app,
    wait_for_render_contains,
};
use late_core::models::{
    chat_message::{ChatMessage, ChatMessageParams},
    chat_room::ChatRoom,
    chat_room_member::ChatRoomMember,
};
use late_core::test_utils::create_test_user;

async fn make_app_harness() -> (late_core::test_utils::TestDb, crate::app::state::App) {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "todo-it").await;
    let app = make_app(test_db.db.clone(), user.id, "todo-flow-it");
    (test_db, app)
}

#[tokio::test]
async fn guide_routing_preserves_dashboard_content_input_and_lateania_context() {
    let (_test_db, mut app) = make_app_harness().await;

    wait_for_render_contains(&mut app, " Home ").await;

    app.handle_input(b"\x12");
    let frame = render_plain(&mut app);
    assert!(!frame.contains("Install `late` / Listen Anywhere"));
    assert!(!frame.contains("Browser pairing"));

    // The old terminal FAQ byte no longer opens a standalone modal; those
    // topics now live in the guide.
    app.handle_input(b"\x0c");
    assert!(
        !render_plain(&mut app).contains("Why copy sometimes silently fails"),
        "the legacy help byte must remain inert"
    );

    app.handle_input(b"b");
    assert!(
        !render_plain(&mut app).contains("Install `late` / Listen Anywhere"),
        "lowercase b should not open the guide"
    );

    app.handle_input(b"?");
    wait_for_render_contains(&mut app, "Install `late` / Listen Anywhere").await;
    wait_for_render_contains(&mut app, "https://cli.late.sh/install.sh | bash").await;
    wait_for_render_contains(&mut app, "https://cli.late.sh/install.ps1 | iex").await;
    wait_for_render_contains(&mut app, "What `late` unlocks").await;
    wait_for_render_contains(&mut app, "CLI YouTube").await;
    wait_for_render_contains(&mut app, "?/Esc/q close").await;

    app.handle_input(b"\x1b[<35;20;5M");
    wait_for_render_contains(&mut app, "Install `late` / Listen Anywhere").await;

    app.handle_input(b"?");
    assert!(
        !render_plain(&mut app).contains("Install `late` / Listen Anywhere"),
        "? should close the guide"
    );

    app.handle_input(b"?");
    wait_for_render_contains(&mut app, "Install `late` / Listen Anywhere").await;
    for _ in 0..30 {
        app.handle_input(b"j");
    }
    wait_for_render_contains(&mut app, "Listen without the CLI").await;
    wait_for_render_contains(&mut app, "█▀▀▀▀▀█").await;

    app.handle_input(b"q");
    assert!(
        !render_plain(&mut app).contains("Listen without the CLI"),
        "q should close the guide"
    );

    // Lateania has no top-level key: open Games and launch its default card,
    // then verify that ? selects the screen-specific guide section.
    app.handle_input(b"3");
    wait_for_render_contains(&mut app, " Games ").await;
    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, " Lateania ").await;

    app.handle_input(b"?");
    wait_for_render_contains(&mut app, "Lateania is the persistent BBS-style world").await;
    assert!(
        !render_plain(&mut app).contains("Install `late` / Listen Anywhere"),
        "Lateania should select its own guide section"
    );
}

#[tokio::test]
async fn r_refresh_on_dashboard_keeps_dashboard_visible() {
    let (_test_db, mut app) = make_app_harness().await;

    wait_for_render_contains(&mut app, " Home ").await;
    app.handle_input(b"r");
    wait_for_render_contains(&mut app, " Home ").await;
}

#[tokio::test]
async fn m_on_dashboard_sends_toggle_to_paired_client() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paired-browser-it").await;
    let (mut app, mut rx) =
        make_app_with_paired_client(test_db.db.clone(), user.id, "paired-browser-flow-it");

    app.handle_input(b"m");

    assert_eq!(rx.try_recv().unwrap(), PairControlMessage::ToggleMute);
    wait_for_render_contains(&mut app, "Sent mute toggle to paired client").await;
}

#[tokio::test]
async fn plus_and_minus_send_volume_controls_to_paired_client() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paired-volume-it").await;
    let (mut app, mut rx) =
        make_app_with_paired_client(test_db.db.clone(), user.id, "paired-volume-flow-it");

    app.handle_input(b"+");
    assert_eq!(rx.try_recv().unwrap(), PairControlMessage::VolumeUp);
    wait_for_render_contains(&mut app, "Sent volume up to paired client").await;

    app.handle_input(b"-");
    assert_eq!(rx.try_recv().unwrap(), PairControlMessage::VolumeDown);
    wait_for_render_contains(&mut app, "Sent volume down to paired client").await;
}

#[tokio::test]
async fn c_on_dashboard_copies_selected_message() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "dashboard-copy-priority-it").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, user.id)
        .await
        .expect("join lounge room");
    ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: lounge.id,
            user_id: user.id,
            body: "copy me from dashboard".to_string(),
        },
    )
    .await
    .expect("create dashboard message");

    let mut app = make_app(
        test_db.db.clone(),
        user.id,
        "dashboard-copy-priority-flow-it",
    );
    wait_for_render_contains(&mut app, "copy me from dashboard").await;

    app.handle_input(b"j");
    app.handle_input(b"c");
    wait_for_render_contains(&mut app, "Message copied to clipboard!").await;
}

/// The headline's `s` digit on Home opens the match the live strip is
/// showing; no strip up, no row wears it and it opens nothing.
#[tokio::test]
async fn the_headline_digit_opens_the_live_strip_match_from_home() {
    use crate::app::activity::{event::ActivityEvent, publisher::ActivityPublisher};
    use crate::app::common::primitives::Screen;
    use crate::app::games::chips::svc::ChipService;
    use crate::app::lobby::daily::{games::DailyGame, svc::DailyService};

    let test_db = new_test_db().await;
    // The `now` tile's headline row names each player in three cells.
    let me = create_test_user(&test_db.db, "key-me").await;
    let them = create_test_user(&test_db.db, "key-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-key-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    app.handle_input(b"s1");
    assert_eq!(app.screen, Screen::Dashboard, "no strip, nothing to open");

    // The challenge is posted by another service over the same database;
    // claiming it through the app's own puts it in the app's snapshot.
    let (activity_tx, _activity_rx) = tokio::sync::broadcast::channel::<ActivityEvent>(8);
    let poster = DailyService::new(
        test_db.db.clone(),
        ChipService::new(test_db.db.clone()),
        ActivityPublisher::new(test_db.db.clone(), activity_tx),
    );
    let posted = poster
        .post_challenge(them.id, DailyGame::Chess)
        .await
        .expect("post");
    app.daily.claim_challenge(posted.id);
    wait_for_render_contains(&mut app, "ke\u{2026} v ke\u{2026}").await;

    app.handle_input(b"s1");
    assert_eq!(
        app.screen,
        Screen::DailyMatch,
        "s1 opens the featured match"
    );
    wait_for_render_contains(&mut app, "Daily Match").await;
}

/// A board opened from the live strip closes back to Home: the viewer never
/// opened the Lobby modal, so it stays shut and the challenge
/// they have not looked at keeps its glow.
#[tokio::test]
async fn closing_a_board_opened_from_the_live_strip_returns_home() {
    use crate::app::activity::{event::ActivityEvent, publisher::ActivityPublisher};
    use crate::app::common::primitives::Screen;
    use crate::app::games::chips::svc::ChipService;
    use crate::app::lobby::daily::{games::DailyGame, svc::DailyService};

    let test_db = new_test_db().await;
    // The `now` tile's headline row names each player in three cells.
    let me = create_test_user(&test_db.db, "shut-me").await;
    let them = create_test_user(&test_db.db, "shut-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-close-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    let (activity_tx, _activity_rx) = tokio::sync::broadcast::channel::<ActivityEvent>(8);
    let poster = DailyService::new(
        test_db.db.clone(),
        ChipService::new(test_db.db.clone()),
        ActivityPublisher::new(test_db.db.clone(), activity_tx),
    );
    let posted = poster
        .post_challenge(them.id, DailyGame::Chess)
        .await
        .expect("post");
    // A second challenge stays open: news the viewer has not looked at.
    poster
        .post_challenge(them.id, DailyGame::Reversi)
        .await
        .expect("post the open one");
    app.daily.claim_challenge(posted.id);
    wait_for_render_contains(&mut app, "sh\u{2026} v sh\u{2026}").await;
    assert!(app.lobby.glow(), "the open challenge glows");

    app.handle_input(b"s1");
    assert_eq!(app.screen, Screen::DailyMatch);
    wait_for_render_contains(&mut app, "Daily Match").await;

    app.handle_input(b"q");
    assert_eq!(app.screen, Screen::Dashboard);
    assert!(!app.show_lobby_modal, "the modal was never open");
    assert!(app.lobby.glow(), "nothing looked at the lobby");
}

/// A page tall enough for the stock `now` tile, which takes what the right
/// column leaves over the bonsai, to show its headline's picture and rows.
const STRIP_CLICK_COLS: u16 = 160;
const STRIP_CLICK_ROWS: u16 = 60;

/// A viewer on Home with a chess match of their own on the live strip, and
/// the service and opponent to post more matches with. Returns the match on
/// the strip.
async fn app_with_a_match_on_the_strip(
    name: &str,
) -> (
    late_core::test_utils::TestDb,
    crate::app::state::App,
    crate::app::lobby::daily::svc::DailyService,
    uuid::Uuid,
    uuid::Uuid,
) {
    use crate::app::activity::{event::ActivityEvent, publisher::ActivityPublisher};
    use crate::app::games::chips::svc::ChipService;
    use crate::app::lobby::daily::{games::DailyGame, svc::DailyService};

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, &format!("{name}-me")).await;
    let them = create_test_user(&test_db.db, &format!("{name}-them")).await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, &format!("{name}-flow-it"));
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    let (activity_tx, _activity_rx) = tokio::sync::broadcast::channel::<ActivityEvent>(8);
    let poster = DailyService::new(
        test_db.db.clone(),
        ChipService::new(test_db.db.clone()),
        ActivityPublisher::new(test_db.db.clone(), activity_tx),
    );
    let posted = poster
        .post_challenge(them.id, DailyGame::Chess)
        .await
        .expect("post");
    app.daily.claim_challenge(posted.id);
    // The `now` tile's headline row: `• chess st… v st… s1`.
    wait_for_render_contains(&mut app, &format!("{}\u{2026} v ", &name[..2])).await;
    (test_db, app, poster, them.id, posted.id)
}

/// Click the status line's Live segment on the bottom border.
fn click_the_live_segment(app: &mut crate::app::state::App) {
    app.tick();
    app.reset_render();
    let mut terminal = vt100::Parser::new(STRIP_CLICK_ROWS, STRIP_CLICK_COLS, 0);
    terminal.process(&app.render().expect("render"));
    let screen = terminal.screen().contents();
    let bottom_row = screen.lines().last().expect("bottom border row");
    let byte = bottom_row.find("now ").expect("the now segment");
    let live_col = text_layout::width(&bottom_row[..byte]);
    // SGR mouse coords are 1-indexed.
    app.handle_input(format!("\x1b[<0;{};{STRIP_CLICK_ROWS}M", live_col + 1).as_bytes());
}

/// Click the frame where `needle` starts, as the test terminal shows it: the
/// render records the `now` tile's rows, so the click lands on what is drawn.
fn click_on(app: &mut crate::app::state::App, needle: &str) {
    app.tick();
    app.reset_render();
    let mut terminal = vt100::Parser::new(STRIP_CLICK_ROWS, STRIP_CLICK_COLS, 0);
    terminal.process(&app.render().expect("render"));
    let screen = terminal.screen().contents();
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(needle))
        .unwrap_or_else(|| panic!("{needle:?} is not on the screen:\n{screen}"));
    let byte = line.find(needle).expect("the line holds it");
    let col = text_layout::width(&line[..byte]);
    // SGR mouse coords are 1-indexed.
    app.handle_input(format!("\x1b[<0;{};{}M", col + 1, row + 1).as_bytes());
}

/// The status line's Live segment is on every page, the board of the match
/// it names included. Clicked there it has nothing to open: the board stays
/// as the player left it, cursor and all, and still closes to the page it
/// was opened from.
#[tokio::test]
async fn clicking_the_live_segment_on_its_own_board_leaves_the_board_alone() {
    use crate::app::common::primitives::Screen;

    let (_test_db, mut app, _poster, _them, _on_strip) =
        app_with_a_match_on_the_strip("strip-own").await;
    app.handle_input(b"s1");
    assert_eq!(app.screen, Screen::DailyMatch);
    wait_for_render_contains(&mut app, "Daily Match").await;

    let cursor = |app: &crate::app::state::App| app.daily.board.as_ref().expect("a board").cursor;
    let start = cursor(&app);
    app.handle_input(b"d");
    let moved = cursor(&app);
    assert_ne!(moved, start, "d moves the cursor");

    click_the_live_segment(&mut app);
    assert_eq!(app.screen, Screen::DailyMatch);
    assert_eq!(cursor(&app), moved, "the board was not opened again");

    app.handle_input(b"q");
    assert_eq!(app.screen, Screen::Dashboard);
}

/// Clicked on the board of another match, the Live segment swaps in the
/// match the strip shows and keeps the first board's way out: closing lands
/// on the page that board was opened from, never on a board page with no
/// board.
#[tokio::test]
async fn clicking_the_live_segment_on_another_board_keeps_that_boards_way_out() {
    use crate::app::common::primitives::Screen;
    use crate::app::lobby::daily::{games::DailyGame, state::BoardEntry};

    let (_test_db, mut app, poster, them, on_strip) =
        app_with_a_match_on_the_strip("strip-other").await;
    let other = poster
        .post_challenge(them, DailyGame::Reversi)
        .await
        .expect("post the other match");
    app.daily.claim_challenge(other.id);
    wait_for_app(&mut app, "the other match to start", |app| {
        app.daily.live_item(other.id).is_some()
    })
    .await;

    // The other match's board, opened from Home the way the Lobby opens it.
    // The strip still holds the first match for its minute.
    let item = app.daily.live_item(other.id).expect("the other match");
    app.daily
        .open_board(&item, Screen::Dashboard, BoardEntry::Lobby);
    app.set_screen(Screen::DailyMatch);
    wait_for_render_contains(&mut app, "Daily Match").await;

    click_the_live_segment(&mut app);
    assert_eq!(app.screen, Screen::DailyMatch);
    assert_eq!(
        app.daily.board.as_ref().map(|board| board.match_id),
        Some(on_strip),
        "the click opens the match on the strip"
    );

    app.handle_input(b"q");
    assert_eq!(
        app.screen,
        Screen::Dashboard,
        "closing hands back the page the first board was opened from"
    );
}

/// Ctrl+E on a board is the layouts chord: it closes the board and walks
/// Home in arrange mode, where a digit picks a layout and Esc is done.
#[tokio::test]
async fn ctrl_e_on_a_board_walks_home_into_arrange_mode() {
    use crate::app::activity::{event::ActivityEvent, publisher::ActivityPublisher};
    use crate::app::common::primitives::Screen;
    use crate::app::games::chips::svc::ChipService;
    use crate::app::lobby::daily::{games::DailyGame, svc::DailyService};

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "strip-zen-me").await;
    let them = create_test_user(&test_db.db, "strip-zen-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-zen-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;

    let (activity_tx, _activity_rx) = tokio::sync::broadcast::channel::<ActivityEvent>(8);
    let poster = DailyService::new(
        test_db.db.clone(),
        ChipService::new(test_db.db.clone()),
        ActivityPublisher::new(test_db.db.clone(), activity_tx),
    );
    let posted = poster
        .post_challenge(them.id, DailyGame::Chess)
        .await
        .expect("post");
    app.daily.claim_challenge(posted.id);
    wait_for_render_contains(&mut app, "st\u{2026} v st\u{2026}").await;

    app.handle_input(b"s1");
    assert_eq!(app.screen, Screen::DailyMatch);
    app.handle_input(b"\x05");
    assert_eq!(
        app.screen,
        Screen::Dashboard,
        "Ctrl+E on the board walks Home"
    );
    assert!(app.home.arrange, "in arrange mode, ready for a digit");
    app.handle_input(b"\x05");
    assert!(!app.home.arrange, "the chord again is done");
    assert_eq!(app.screen, Screen::Dashboard);
}

/// A track somebody queued in the booth goes up on the live strip, and its
/// row's digit tunes a viewer on another source in to YouTube; once there,
/// the same digit opens the booth.
#[tokio::test]
async fn the_headline_on_a_booth_track_tunes_in_then_opens_the_booth() {
    use crate::app::audio::youtube::YoutubeVideo;
    use late_core::models::user::AudioSource;

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "strip-booth-me").await;
    let them = create_test_user(&test_db.db, "strip-booth-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-booth-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;
    app.set_paired_playback_source(AudioSource::Radio);

    app.audio
        .service()
        .submit_validated_video(
            them.id,
            YoutubeVideo {
                video_id: "ggggggggggg".to_string(),
                title: Some("Blue in Green".to_string()),
                channel: Some("Late Night Tapes".to_string()),
                duration_ms: Some(225_000),
                is_stream: false,
            },
        )
        .await
        .expect("queue a track");
    // The `now` tile's headline row: `• Blue in Green s1`. The row is too
    // narrow to name who queued it after the title.
    wait_for_render_contains(&mut app, "\u{2022} Blue in Green").await;

    app.handle_input(b"s1");
    assert_eq!(app.paired_source, AudioSource::Youtube, "s1 tunes in");
    assert!(!app.booth_modal_state.is_open());

    app.handle_input(b"s1");
    assert!(app.booth_modal_state.is_open(), "then s1 opens the booth");
}

/// A track that left the booth between the strip's last tick and the key
/// has nothing to tune in to: its digit leaves the viewer's audio source
/// alone.
#[tokio::test]
async fn the_headline_on_a_booth_track_that_left_the_booth_changes_nothing() {
    use crate::app::audio::youtube::YoutubeVideo;
    use late_core::models::user::AudioSource;

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "strip-gone-me").await;
    let them = create_test_user(&test_db.db, "strip-gone-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-gone-flow-it");
    app.resize(160, 40).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;
    app.set_paired_playback_source(AudioSource::Radio);

    app.audio
        .service()
        .submit_validated_video(
            them.id,
            YoutubeVideo {
                video_id: "hhhhhhhhhhh".to_string(),
                title: Some("Naima".to_string()),
                channel: Some("Late Night Tapes".to_string()),
                duration_ms: Some(225_000),
                is_stream: false,
            },
        )
        .await
        .expect("queue a track");
    // A page this short has no row for the `now` tile's headline: the
    // status bar's strip is what says the track is up.
    wait_for_render_contains(&mut app, "now Naima").await;

    // The track is skipped, and the key lands before the next tick.
    app.audio
        .service()
        .force_skip()
        .await
        .expect("skip the track");
    let snapshot = app.audio.queue_snapshot();
    assert!(
        snapshot.current.is_none() && snapshot.queue.is_empty(),
        "the track left the booth"
    );

    app.handle_input(b"s1");
    assert_eq!(
        app.paired_source,
        AudioSource::Radio,
        "nothing to tune in to"
    );
    assert!(!app.booth_modal_state.is_open());
}

/// A share's card in #lounge: the sharer's line draws as the story (its
/// title, its bullets, the line that sends the room to News) instead of the
/// raw link, and Enter on it opens the reader on the story.
#[tokio::test]
async fn enter_on_a_lounge_card_opens_the_reader() {
    use crate::app::ai::svc::AiService;
    use crate::app::chat::news::svc::{ArticleService, ThumbnailSource};
    use crate::app::chat::notifications::svc::NotificationService;
    use crate::app::chat::svc::ChatService;
    use late_core::models::article::{Article, ArticleParams};

    let url = "https://example.com/terminal-renaissance";
    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "lounge-card-me").await;
    let them = create_test_user(&test_db.db, "lounge-card-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let article = Article::create_by_user_id(
        &client,
        them.id,
        ArticleParams {
            user_id: them.id,
            url: url.to_string(),
            title: "The terminal renaissance".to_string(),
            summary: "• terminals are back".to_string(),
            ascii_art: "############\n#  late.sh #\n############".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("share an article");
    let chat = ChatService::new(
        test_db.db.clone(),
        NotificationService::new(test_db.db.clone()),
    );
    ArticleService::new(
        test_db.db.clone(),
        AiService::new(false, None),
        chat,
        ThumbnailSource::Off,
    )
    .post_lounge_card(&article)
    .await;
    let mut app = make_app(test_db.db.clone(), me.id, "lounge-card-flow-it");
    app.resize(160, 40).expect("resize test terminal");
    wait_for_render_contains(&mut app, "share a link in News").await;
    let frame = render_plain(&mut app);
    assert!(frame.contains("The terminal renaissance"), "{frame}");
    assert!(frame.contains("• terminals are back"), "{frame}");
    assert!(
        !frame.contains(url),
        "the card stands in for the raw line: {frame}"
    );

    app.handle_input(b"j");
    app.handle_input(b"\r");
    assert_eq!(
        app.chat.reader().map(|reader| reader.url()),
        Some(url),
        "Enter opens the story"
    );
}

/// A session in #lounge with one hung piece's card in it: the piece is
/// hung through the gallery service, the way the Artboard page hangs it,
/// and the cards are re-read as the notify worker would.
async fn app_with_a_gallery_card(
    test_db: &late_core::test_utils::TestDb,
    name: &str,
    title: &str,
) -> (
    crate::app::state::App,
    crate::app::artboard::gallery::svc::GalleryService,
    late_core::models::user::User,
    uuid::Uuid,
) {
    use crate::app::artboard::gallery::frame::FramedPiece;
    use crate::app::artboard::gallery::svc::{GalleryResult, GalleryService};
    use crate::app::chat::notifications::svc::NotificationService;
    use crate::app::chat::svc::ChatService;
    use late_core::models::artboard_piece::ArtboardPiece;

    let me = create_test_user(&test_db.db, &format!("{name}-me")).await;
    let artist = create_test_user(&test_db.db, &format!("{name}-artist")).await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");

    let chat = ChatService::new(
        test_db.db.clone(),
        NotificationService::new(test_db.db.clone()),
    );
    let gallery = GalleryService::new(
        test_db.db.clone(),
        chat.clone(),
        "http://localhost:3000".to_string(),
    );
    let mut canvas = dartboard_core::Canvas::with_size(12, 4);
    canvas.set(dartboard_core::Pos { x: 0, y: 0 }, '#');
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    gallery.hang_task(
        artist.id,
        title.to_string(),
        FramedPiece {
            width: 12,
            height: 4,
            canvas,
            provenance: Default::default(),
            glyph_count: 40,
            own_share_percent: 100,
            credits: Vec::new(),
            content_hash: format!("hash-{name}"),
        },
        tx,
    );
    let Some(GalleryResult::Hung(piece)) = rx.recv().await else {
        panic!("the piece did not hang");
    };
    crate::test_helpers::wait_until(
        || async {
            ArtboardPiece::find(&client, artist.id, piece.id)
                .await
                .expect("piece row")
                .is_some_and(|row| row.lounge_message_id.is_some())
        },
        "the piece has its card",
    )
    .await;
    gallery
        .refresh_lounge_cards()
        .await
        .expect("refresh lounge cards");

    let world = crate::test_helpers::SessionWorld {
        gallery_service: Some(gallery.clone()),
        chat_service: Some(chat),
        ..Default::default()
    };
    let mut app = crate::test_helpers::make_app_in_world(test_db.db.clone(), me.id, name, world);
    app.resize(160, 40).expect("resize test terminal");
    (app, gallery, artist, piece.id)
}

/// The card stands in for its line. While the content disclaimer is still
/// to answer it shows no piece and Enter goes to the Artboard to ask;
/// after that Enter opens the piece over the chat, where `v` applauds it
/// and `o` opens it in the gallery.
#[tokio::test]
async fn enter_on_a_gallery_lounge_card_opens_the_piece_over_the_chat() {
    use crate::app::artboard::gallery::state::Focus;
    use crate::app::common::primitives::Screen;
    use late_core::models::artboard_piece::ArtboardPiece;

    let test_db = new_test_db().await;
    let (mut app, _gallery, _artist, piece_id) =
        app_with_a_gallery_card(&test_db, "gallery-card-flow-it", "Sunset Over Late").await;
    let client = test_db.db.get().await.expect("db client");

    wait_for_render_contains(&mut app, "Artboard content disclaimer is on").await;
    let gated = render_plain(&mut app);
    assert!(gated.contains("🎨 \"Sunset Over Late\""), "{gated}");
    assert!(
        !gated.contains("http://localhost:3000/gallery/pieces/"),
        "the card stands in for the raw line: {gated}"
    );

    app.handle_input(b"j");
    app.handle_input(b"\r");
    assert_eq!(app.screen, Screen::Artboard);
    assert!(app.artboard_disclaimer_visible());
    assert!(app.gallery_cards.modal().is_none());

    // Answered for this device: the piece that was waiting opens.
    app.handle_input(b"A");
    assert!(!app.artboard_disclaimer_visible());
    let gallery_view = |app: &crate::app::state::App| {
        app.dartboard_state.as_ref().map(|state| {
            (
                state.gallery().selected_piece().map(|piece| piece.id),
                state.gallery().focus(),
            )
        })
    };
    assert_eq!(gallery_view(&app), Some((Some(piece_id), Focus::Piece)));

    app.set_screen(Screen::Dashboard);
    wait_for_render_contains(&mut app, "Enter to view").await;
    app.handle_input(b"j");
    app.handle_input(b"\r");
    assert_eq!(app.screen, Screen::Dashboard);
    wait_for_render_contains(&mut app, " Artboard piece ").await;
    wait_for_render_contains(&mut app, "v applaud").await;

    // `v` is the modal's, never the page's under it.
    app.handle_input(b"v");
    wait_for_render_contains(&mut app, "Applauded. 1 applause.").await;
    assert_eq!(app.screen, Screen::Dashboard);
    assert_eq!(
        ArtboardPiece::applause_count(&client, piece_id)
            .await
            .expect("applause count"),
        1
    );
    wait_for_render_contains(&mut app, "(yours too)").await;
    app.handle_input(b"v");
    wait_for_render_contains(&mut app, "Applause withdrawn. 0 applause.").await;

    app.handle_input(b"o");
    assert!(app.gallery_cards.modal().is_none());
    assert_eq!(app.screen, Screen::Artboard);
    assert_eq!(gallery_view(&app), Some((Some(piece_id), Focus::Piece)));
}

/// A piece taken down while it is open over the chat closes the modal and
/// says why, with no key pressed.
#[tokio::test]
async fn a_piece_taken_down_under_its_open_card_closes_the_modal() {
    use crate::app::artboard::gallery::svc::GalleryResult;
    use late_core::models::artboard_piece::TakeDownOutcome;

    let test_db = new_test_db().await;
    let (mut app, gallery, artist, piece_id) =
        app_with_a_gallery_card(&test_db, "gallery-card-gone-it", "Dawn Canvas").await;
    app.set_device_artboard_disclaimer(false);
    wait_for_render_contains(&mut app, "Enter to view").await;
    app.handle_input(b"j");
    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, " Artboard piece ").await;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    gallery.take_down_task(piece_id, artist.id, tx);
    let Some(GalleryResult::TakeDown {
        outcome: TakeDownOutcome::TakenDown { .. },
        ..
    }) = rx.recv().await
    else {
        panic!("the piece did not come down");
    };

    gallery
        .refresh_lounge_cards()
        .await
        .expect("refresh lounge cards");
    wait_for_render_contains(&mut app, "That piece was taken down.").await;
    assert!(app.gallery_cards.modal().is_none());
}

/// A piece taken down while the content disclaimer waits for its answer:
/// consent lands on the Artboard without the piece.
#[tokio::test]
async fn a_piece_taken_down_behind_the_disclaimer_does_not_open() {
    use crate::app::artboard::gallery::svc::GalleryResult;
    use crate::app::common::primitives::Screen;
    use late_core::models::artboard_piece::TakeDownOutcome;

    let test_db = new_test_db().await;
    let (mut app, gallery, artist, piece_id) =
        app_with_a_gallery_card(&test_db, "gallery-card-gated-it", "Dusk Canvas").await;
    wait_for_render_contains(&mut app, "Artboard content disclaimer is on").await;
    app.handle_input(b"j");
    app.handle_input(b"\r");
    assert_eq!(app.screen, Screen::Artboard);
    assert!(app.artboard_disclaimer_visible());

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    gallery.take_down_task(piece_id, artist.id, tx);
    let Some(GalleryResult::TakeDown {
        outcome: TakeDownOutcome::TakenDown { .. },
        ..
    }) = rx.recv().await
    else {
        panic!("the piece did not come down");
    };
    gallery
        .refresh_lounge_cards()
        .await
        .expect("refresh lounge cards");
    render_plain(&mut app);

    app.handle_input(b"A");
    assert!(!app.artboard_disclaimer_visible());
    assert_eq!(
        app.dartboard_state
            .as_ref()
            .and_then(|state| state.gallery().selected_piece())
            .map(|piece| piece.id),
        None
    );
}

/// `r` in the reader on a story with a #lounge card is `r` on the card: the
/// reply quotes the card's first line and points at it, so Enter on it jumps
/// back to the card.
#[tokio::test]
async fn r_in_the_reader_replies_to_the_storys_lounge_card() {
    use crate::app::ai::svc::AiService;
    use crate::app::chat::news::svc::{ArticleService, ThumbnailSource};
    use crate::app::chat::notifications::svc::NotificationService;
    use crate::app::chat::svc::ChatService;
    use late_core::models::article::{Article, ArticleParams};

    let url = "https://example.com/terminal-renaissance";
    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "card-reply-me").await;
    let them = create_test_user(&test_db.db, "card-reply-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let article = Article::create_by_user_id(
        &client,
        them.id,
        ArticleParams {
            user_id: them.id,
            url: url.to_string(),
            title: "The terminal renaissance".to_string(),
            summary: "• terminals are back".to_string(),
            ascii_art: "############\n#  late.sh #\n############".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("share an article");
    let chat = ChatService::new(
        test_db.db.clone(),
        NotificationService::new(test_db.db.clone()),
    );
    ArticleService::new(
        test_db.db.clone(),
        AiService::new(false, None),
        chat,
        ThumbnailSource::Off,
    )
    .post_lounge_card(&article)
    .await;
    let card = ChatMessage::list_recent(&client, lounge.id, 1)
        .await
        .expect("list lounge")
        .remove(0);
    let mut app = make_app(test_db.db.clone(), me.id, "card-reply-flow-it");
    app.resize(160, 40).expect("resize test terminal");
    wait_for_render_contains(&mut app, "share a link in News").await;

    app.handle_input(b"j");
    app.handle_input(b"\r");
    assert_eq!(
        app.chat.reader().map(|reader| reader.url()),
        Some(url),
        "Enter on the card opens the story"
    );
    // One reply only: its quote carries the card's link, and a fresh
    // account's link cooldown refuses a second link for half an hour.
    app.handle_input(b"r");
    app.handle_input(b"from the reader\r");
    wait_for_render_contains(&mut app, "from the reader").await;

    let reply = ChatMessage::list_recent(&client, lounge.id, 1)
        .await
        .expect("list lounge")
        .remove(0);
    assert_eq!(
        (reply.body.as_str(), reply.reply_to_message_id),
        (
            "> @card-reply-them: 📰 The terminal renaissance https://example.com/t...\nfrom the reader",
            Some(card.id)
        ),
        "the reader's reply quotes the card and points at it"
    );

    app.handle_input(b"j");
    app.handle_input(b"\r");
    assert_eq!(
        app.chat.selected_message_id,
        Some(card.id),
        "Enter on the reader's reply jumps to the card"
    );
}

/// In the News room `Enter` opens the reader on the selected card and `c`
/// copies its link, in the room and in the reader alike. A share whose body
/// has not landed reads as pending.
#[tokio::test]
async fn enter_on_a_news_card_opens_the_reader_and_c_copies_the_link() {
    use late_core::models::article::{Article, ArticleParams};

    let url = "https://example.com/terminal-renaissance";
    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "news-reader-me").await;
    let them = create_test_user(&test_db.db, "news-reader-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    Article::create_by_user_id(
        &client,
        them.id,
        ArticleParams {
            user_id: them.id,
            url: url.to_string(),
            title: "The terminal renaissance".to_string(),
            summary: "• terminals are back".to_string(),
            ascii_art: "####\n####".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("share an article");
    let mut app = make_app(test_db.db.clone(), me.id, "news-reader-flow-it");
    app.resize(160, 40).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;
    app.chat.select_news();
    wait_for_render_contains(&mut app, "@news-reader-them").await;

    app.handle_input(b"c");
    assert_eq!(
        app.pending_clipboard.as_deref(),
        Some(url),
        "c copies the link"
    );
    assert!(app.chat.reader().is_none(), "c opens nothing");
    app.pending_clipboard = None;

    app.handle_input(b"\r");
    assert_eq!(
        app.chat.reader().map(|reader| reader.url()),
        Some(url),
        "Enter opens the reader"
    );
    wait_for_render_contains(&mut app, " Reading ").await;
    wait_for_render_contains(&mut app, "Fetching the article").await;

    app.handle_input(b"c");
    assert_eq!(
        app.pending_clipboard.as_deref(),
        Some(url),
        "c in the reader copies the story's link"
    );
    // A lone Esc lands on the tick after it (`flush_pending_escape`).
    app.handle_input(b"\x1b");
    wait_for_app(&mut app, "Esc to close the reader", |app| {
        app.chat.reader().is_none()
    })
    .await;
}

/// `r` on the selected story in the News room takes you to #lounge with
/// the composer replying to it, quoting its title.
#[tokio::test]
async fn r_on_a_news_story_replies_in_lounge_with_its_title_quoted() {
    use crate::app::chat::state::RoomSlot;
    use late_core::models::article::{Article, ArticleParams};

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "news-reply-me").await;
    let them = create_test_user(&test_db.db, "news-reply-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    Article::create_by_user_id(
        &client,
        them.id,
        ArticleParams {
            user_id: them.id,
            url: "https://example.com/terminal-renaissance".to_string(),
            title: "The terminal renaissance".to_string(),
            summary: "• terminals are back".to_string(),
            ascii_art: "############\n#  late.sh #\n############".to_string(),
            blurb: None,
        },
    )
    .await
    .expect("share an article");
    let mut app = make_app(test_db.db.clone(), me.id, "news-reply-flow-it");
    app.resize(160, 40).expect("resize");
    wait_for_render_contains(&mut app, "lounge").await;
    app.chat.select_room_slot(RoomSlot::News);
    app.sync_visible_chat_room();
    wait_for_render_contains(&mut app, "r reply in #lounge").await;

    app.handle_input(b"r");
    assert_eq!(
        (
            app.chat.news_selected,
            app.chat.selected_room_id,
            app.chat.is_composing()
        ),
        (false, Some(lounge.id), true),
        "r leaves News for #lounge with the composer open"
    );
    app.handle_input(b"worth a read\r");
    wait_for_render_contains(&mut app, "worth a read").await;

    let sent = ChatMessage::list_recent(&client, lounge.id, 1)
        .await
        .expect("list lounge");
    assert_eq!(
        sent.iter()
            .map(|message| (message.body.as_str(), message.reply_to_message_id))
            .collect::<Vec<_>>(),
        vec![(
            "> @news-reply-them: 📰 The terminal renaissance\nworth a read",
            None
        )],
        "the reply quotes the article, with no message to point at"
    );
}

/// `s` in the News room saves the selected story: the room keeps the key on
/// Home, where it is otherwise the `now` tile's row prefix.
#[tokio::test]
async fn s_in_the_news_room_saves_the_selected_story() {
    use late_core::models::article::{Article, ArticleParams};
    use late_core::models::article_save::ArticleSave;

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "news-save-me").await;
    let them = create_test_user(&test_db.db, "news-save-them").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let story = Article::create_by_user_id(
        &client,
        them.id,
        ArticleParams {
            user_id: them.id,
            url: "https://example.com/bouba-kiki".to_string(),
            title: "Dogs agree bouba is round".to_string(),
            summary: "• dogs and shapes".to_string(),
            ascii_art: String::new(),
            blurb: None,
        },
    )
    .await
    .expect("share an article");
    let mut app = make_app(test_db.db.clone(), me.id, "news-save-flow-it");
    app.resize(160, 40).expect("resize");
    wait_for_render_contains(&mut app, "lounge").await;
    app.chat.select_news();
    wait_for_render_contains(&mut app, "Dogs agree bouba is round").await;

    app.handle_input(b"s");
    assert!(!app.live_prefix_armed, "s must not arm the Live prefix");
    wait_for_render_contains(&mut app, "saved · 1 of 10").await;
    let (client_ref, me_id, story_id) = (&client, me.id, story.id);
    crate::test_helpers::wait_until(
        || async move {
            ArticleSave::list_for_user(client_ref, me_id)
                .await
                .expect("list saves")
                .iter()
                .map(|row| row.article.id)
                .collect::<Vec<_>>()
                == vec![story_id]
        },
        "the save lands",
    )
    .await;
}

/// Somebody starts a DCSS game: it goes up on the live strip, its digit
/// opens the watch on it (the game across the Games page, its chat beside it), and the
/// watch is a stop on the backtick cycle, so `` ` `` toggles between it and
/// Home. Reaching the Games page by its number shows the hub's cards, and
/// the watch is still on the cycle. No render runs between the keys: the
/// test door host is unreachable, so a tick would see the stream end and
/// drop the watch.
#[tokio::test]
async fn the_headline_on_a_live_door_game_opens_the_watch_and_backtick_toggles_it_with_home() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{
        proxy::LiveGame,
        state::{SpectateGame, WatchMode},
    };

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "strip-door-me").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-door-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    let started_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("wall clock after the unix epoch")
        .as_secs()
        - 30;
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix,
            watchers: 0,
            status: "XL3 Lair:2".to_string(),
        }],
    );
    wait_for_render_contains(&mut app, "dcss crawler").await;

    app.handle_input(b"s1");
    let watch = |app: &crate::app::state::App| {
        app.spectate_state
            .as_ref()
            .map(|state| (state.game(), state.playname().to_string(), state.mode()))
    };
    assert_eq!(app.screen, Screen::Games, "s1 opens the Games page");
    assert_eq!(
        watch(&app),
        Some((SpectateGame::Dcss, "crawler".to_string(), WatchMode::Open)),
        "on the open watch of that game"
    );

    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Dashboard, "backtick hops home");

    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Games, "and backtick hops back in");
    assert_eq!(watch(&app).map(|(_, _, mode)| mode), Some(WatchMode::Open));

    app.handle_input(b"1");
    app.handle_input(b"3");
    assert_eq!(app.screen, Screen::Games, "3 is the Games page");
    assert_eq!(
        watch(&app),
        None,
        "its cards, with no watch drawn over them"
    );

    app.handle_input(b"1");
    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Games, "the watch is still on the cycle");
    assert_eq!(
        watch(&app),
        Some((SpectateGame::Dcss, "crawler".to_string(), WatchMode::Open)),
        "the same open watch"
    );
}

/// Two watches kept at once: open one from the hub's rail, go Home, come back
/// with `3` (the cards, no watch), open another, and the backtick cycles
/// Home, the first, the second, Home. No render runs between the keys: the
/// test door hosts are unreachable, so a tick would see the streams end.
#[tokio::test]
async fn every_watch_opened_stays_a_stop_on_the_backtick_cycle() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{
        proxy::LiveGame,
        state::{SpectateGame, WatchMode},
    };

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "two-watches-me").await;
    let mut app = make_app(test_db.db.clone(), me.id, "two-watches-flow-it");
    app.resize(160, 40).expect("resize");
    let live = |playname: &str| LiveGame {
        playname: playname.to_string(),
        started_unix: 1_790_000_000,
        watchers: 0,
        status: String::new(),
    };
    app.live_games
        .publish_roster_for_tests(SpectateGame::Dcss, vec![live("crawler")]);
    app.live_games
        .publish_roster_for_tests(SpectateGame::Nethack, vec![live("digger")]);
    let watch = |app: &crate::app::state::App| {
        app.spectate_state
            .as_ref()
            .map(|state| (state.playname().to_string(), state.mode()))
    };
    let open = |playname: &str| Some((playname.to_string(), WatchMode::Open));

    // Up from the top card wraps to the rail's last live row (digger), then
    // the one above it (crawler).
    app.handle_input(b"3");
    app.handle_input(b"k");
    app.handle_input(b"k");
    app.handle_input(b"\r");
    assert_eq!(watch(&app), open("crawler"), "the first watch is open");

    app.handle_input(b"1");
    app.handle_input(b"3");
    assert_eq!(app.screen, Screen::Games);
    assert_eq!(watch(&app), None, "3 shows the cards");
    app.handle_input(b"k");
    app.handle_input(b"\r");
    assert_eq!(watch(&app), open("digger"), "the second watch is open");

    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Dashboard, "the last watch hops home");
    app.handle_input(b"`");
    assert_eq!(
        (app.screen, watch(&app)),
        (Screen::Games, open("crawler")),
        "then the first watch"
    );
    app.handle_input(b"`");
    assert_eq!(
        (app.screen, watch(&app)),
        (Screen::Games, open("digger")),
        "then the second"
    );
    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Dashboard, "and home again");
}

/// Who is watching is the people with the watch open, counted in the
/// process: a preview counts nobody, opening counts you, stepping away keeps
/// counting you, Esc back to the preview drops you. The watch chat's header
/// says so: you and the other user holding the same watch open are two.
#[tokio::test]
async fn an_open_watch_counts_its_watcher_until_it_closes() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{
        proxy::LiveGame,
        state::{LiveGameKey, SpectateGame, WatchMode},
    };

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "watch-count-me").await;
    let mut app = make_app(test_db.db.clone(), me.id, "watch-count-flow-it");
    app.resize(160, 40).expect("resize");
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix: 1_790_000_000,
            watchers: 0,
            status: String::new(),
        }],
    );
    let key = LiveGameKey::new(SpectateGame::Dcss, "crawler").expect("a handle");
    let someone_else = uuid::Uuid::now_v7();
    let _their_watch = app.live_games.open_watch(key, someone_else);
    let mode = |app: &crate::app::state::App| app.spectate_state.as_ref().map(|state| state.mode());

    // Up from the top card wraps to the rail's live row: the preview.
    app.handle_input(b"3");
    app.handle_input(b"k");
    assert_eq!(mode(&app), Some(WatchMode::Preview));
    assert_eq!(
        app.live_games.watchers_of(key),
        1,
        "a preview counts nobody"
    );

    app.handle_input(b"\r");
    assert_eq!(mode(&app), Some(WatchMode::Open));
    assert_eq!(
        app.live_games.watchers_of(key),
        2,
        "opening the watch counts you"
    );
    assert!(
        render_plain(&mut app).contains(" 2 watching"),
        "the open watch's chat header counts everyone with it open, you included"
    );

    app.handle_input(b"`");
    assert_eq!(app.screen, Screen::Dashboard);
    assert_eq!(
        app.live_games.watchers_of(key),
        2,
        "an away watch still counts"
    );

    app.handle_input(b"`");
    // Esc in the open watch (`spectate::input::handle_escape`). A bare Esc
    // byte is only flushed by a tick, and a tick here would see the
    // unreachable test host end the stream, so the key's effect is called.
    app.close_watch();
    assert_eq!(
        mode(&app),
        Some(WatchMode::Preview),
        "Esc closes the watch to its preview"
    );
    assert_eq!(
        app.live_games.watchers_of(key),
        1,
        "and takes you out of the count"
    );

    drop(_their_watch);
    assert_eq!(app.live_games.watchers_of(key), 0);
}

/// The watcher's chat is the player's column: up beside the watched screen
/// when the watch opens, F4 hides it (out of the chat keys and the read
/// mark, the screen taking the page) and F4 brings it back. F4 hides it from
/// the composer too, the half-typed line going with it, so no keys are left
/// typing into a chat that is not drawn.
#[tokio::test]
async fn f4_hides_and_shows_an_open_watchs_chat() {
    use crate::app::door::spectate::{
        proxy::LiveGame,
        state::{SpectateGame, WatchMode},
    };
    use late_core::models::chat_room::WatchDoor;

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "watch-f4-me").await;
    // The watched player's room, joined ahead of the session so the room
    // list the app loads carries it.
    let client = test_db.db.get().await.expect("db client");
    let room = ChatRoom::get_or_create_watch_room(&client, WatchDoor::Dcss, "crawler")
        .await
        .expect("the watched player's room");
    ChatRoomMember::join(&client, room.id, me.id)
        .await
        .expect("join the watch room");
    let mut app = make_app(test_db.db.clone(), me.id, "watch-f4-flow-it");
    app.resize(160, 40).expect("resize");
    wait_for_app(&mut app, "the room list", |app| {
        app.chat.room_by_id(room.id).is_some()
    })
    .await;
    app.live_games
        .publish_chat_room_for_tests(SpectateGame::Dcss, "crawler", room.id);
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix: 1_790_000_000,
            watchers: 0,
            status: String::new(),
        }],
    );

    app.handle_input(b"3");
    app.handle_input(b"k");
    app.handle_input(b"\r");
    assert_eq!(
        app.spectate_state.as_ref().map(|state| state.mode()),
        Some(WatchMode::Open)
    );
    assert!(
        render_plain(&mut app).contains(" 1 watching"),
        "the chat column is up when the watch opens"
    );
    // One tick takes the watch's room, so the column's chat keys are live.
    app.tick();
    assert_eq!(app.spectate_chat_room_id(), Some(room.id));

    app.handle_input(b"\x1bOS");
    assert!(
        !render_plain(&mut app).contains(" 1 watching"),
        "F4 hides it"
    );
    assert_eq!(
        app.spectate_state.as_ref().map(|state| state.mode()),
        Some(WatchMode::Open),
        "the watch stays open"
    );
    assert_eq!(app.spectate_chat_room_id(), None, "out of the chat keys");

    app.handle_input(b"\x1b[14~");
    assert!(
        render_plain(&mut app).contains(" 1 watching"),
        "F4 brings it back"
    );

    app.handle_input(b"i");
    assert_eq!(
        app.chat.composer_room_id(),
        Some(room.id),
        "i writes in the watch room"
    );
    app.handle_input(b"draft");
    app.handle_input(b"\x1bOS");
    assert!(
        !render_plain(&mut app).contains(" 1 watching"),
        "F4 hides it from the composer"
    );
    assert!(!app.chat.is_composing(), "the draft goes with the column");

    app.handle_input(b"\x1b[14~");
    assert!(render_plain(&mut app).contains(" 1 watching"));
    assert!(
        !app.chat.is_composing(),
        "it comes back with nothing in hand"
    );
    app.handle_input(b"i");
    assert_eq!(
        app.chat.composer().lines().join("\n"),
        "",
        "the draft did not come back"
    );
}

/// The `now` tile lists the live door games, who and where, under the care
/// row a fresh account wears (its chores' keys, no digit), and a click on a
/// row opens that game's watch, as the headline's click does.
#[tokio::test]
async fn a_click_on_a_live_row_opens_the_watch() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{
        proxy::LiveGame,
        state::{SpectateGame, WatchMode},
    };

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "live-panel-me").await;
    let mut app = make_app(test_db.db.clone(), me.id, "live-panel-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize to a width that shows the rail");
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix: 1_790_000_000,
            watchers: 0,
            status: "XL3 Lair:2".to_string(),
        }],
    );
    wait_for_render_contains(&mut app, "── now").await;
    wait_for_render_contains(&mut app, "dcss    XL3 Lai\u{2026} s1").await;

    click_on(&mut app, "dcss    XL3");
    assert_eq!(app.screen, Screen::Games, "the row opens the Games page");
    assert_eq!(
        app.spectate_state
            .as_ref()
            .map(|state| (state.playname().to_string(), state.mode())),
        Some(("crawler".to_string(), WatchMode::Open)),
        "on the open watch of that game"
    );
}

/// Your own stream is never on your `now` tile: a watch of yourself shows
/// nothing you are not already doing. Yours went live first and is still
/// inside its minimum, yet the headline is the other stream, and yours is
/// no live row either.
#[tokio::test]
async fn your_own_stream_is_never_on_your_now_tile() {
    use crate::app::stream::registry::LiveStreamView;

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "mat").await;
    let other = create_test_user(&test_db.db, "dax").await;
    let mut app = make_app(test_db.db.clone(), me.id, "own-stream-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize to a width that shows the rail");
    let stream = |user_id: uuid::Uuid, username: &str, seconds_ago: i64| LiveStreamView {
        user_id,
        username: username.to_string(),
        title: format!("{username}'s show"),
        room_id: uuid::Uuid::now_v7(),
        voice_channel_id: uuid::Uuid::now_v7(),
        stream_id: format!("stream-{username}"),
        live: true,
        went_live_at: Some(chrono::Utc::now() - chrono::Duration::seconds(seconds_ago)),
        watching: 0,
        watch_url: String::new(),
    };
    // After the registry's first snapshot, which would replace them.
    wait_for_render_contains(&mut app, "── now").await;
    app.chat
        .set_live_streams(vec![stream(me.id, "mat", 60), stream(other.id, "dax", 30)]);

    wait_for_render_contains(&mut app, "stream dax").await;
    let screen = render_plain(&mut app);
    assert!(
        !screen.contains("stream mat") && !screen.contains("stream  mat"),
        "my own stream is on my tile:\n{screen}"
    );
}

/// The care row names each chore still due with the Home key that opens
/// its companion (`tank a`, `tree w`, `pet p`), and a click on a chore's
/// words opens that companion's box, as its key does, without doing the
/// chore for the viewer.
#[tokio::test]
async fn a_click_on_a_care_chore_opens_its_companions_box() {
    use crate::app::zen::attention::Chore;

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "care-chore-me").await;
    let mut app = make_app(test_db.db.clone(), me.id, "care-chore-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize to a width that shows the rail");
    wait_for_render_contains(&mut app, "── now").await;
    assert_eq!(app.care_today().bonsai, Chore::Due, "a new tree is dry");

    click_on(&mut app, "tree w");
    assert!(app.show_bonsai_modal, "the tree's chore opens Bonsai Care");
    assert_eq!(
        app.care_today().bonsai,
        Chore::Due,
        "the watering is still the viewer's to do"
    );
}

/// `s` then the row's number opens that `now` row from the keyboard; a
/// digit no row wears opens nothing, and any other suffix is swallowed
/// rather than read as a chat key.
#[tokio::test]
async fn s_then_a_digit_opens_the_now_row_wearing_it() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{
        proxy::LiveGame,
        state::{SpectateGame, WatchMode},
    };

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "live-prefix-me").await;
    let mut app = make_app(test_db.db.clone(), me.id, "live-prefix-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize to a width that shows the rail");
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix: 1_790_000_000,
            watchers: 0,
            status: "XL3 Lair:2".to_string(),
        }],
    );
    wait_for_render_contains(&mut app, "dcss    XL3 Lai\u{2026} s1").await;

    app.handle_input(b"sl");
    assert_eq!(
        app.screen,
        Screen::Dashboard,
        "a stray suffix opens nothing"
    );
    assert!(!app.live_prefix_armed, "and disarms the prefix");

    app.handle_input(b"s9");
    assert_eq!(
        app.screen,
        Screen::Dashboard,
        "a key no row wears opens nothing"
    );

    app.handle_input(b"s1");
    assert_eq!(app.screen, Screen::Games, "the row opens the Games page");
    assert_eq!(
        app.spectate_state
            .as_ref()
            .map(|state| (state.playname().to_string(), state.mode())),
        Some(("crawler".to_string(), WatchMode::Open)),
        "on the open watch of that game"
    );
}

/// Opening a share's article modal reads that article and no other: `s1`
/// on the newer of two unread shares (the care row a new account owes names
/// its chores' keys, not a digit) drops its dot on the `now` tile while the
/// older keeps its own, and a later session of the same reader still finds
/// it read.
#[tokio::test]
async fn opening_a_shares_modal_marks_that_article_read() {
    use late_core::models::article::{Article, ArticleParams};
    use late_core::models::article_read::ArticleRead;

    // The live row carrying `key`, from its mark to the key: `• news`,
    // the title, the dot while unread. Rows sit between the rail's borders.
    fn news_row(frame: &str, key: &str) -> String {
        frame
            .split('\u{2502}')
            .find_map(|cell| {
                let row = cell.strip_suffix(&format!(" {key}"))?;
                row.starts_with("\u{2022} news    ")
                    .then(|| row.to_string())
            })
            .unwrap_or_else(|| panic!("no news row for {key} in:\n{frame}"))
    }

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "news-read-me").await;
    let them = create_test_user(&test_db.db, "news-read-them").await;
    let client = test_db.db.get().await.expect("db client");
    let share = |url: &str, title: &str| ArticleParams {
        user_id: them.id,
        url: url.to_string(),
        title: title.to_string(),
        summary: "• summary".to_string(),
        ascii_art: "#".to_string(),
        blurb: None,
    };
    Article::create_by_user_id(
        &client,
        them.id,
        share("https://example.com/alpha", "alpha"),
    )
    .await
    .expect("share the older article");
    let newer =
        Article::create_by_user_id(&client, them.id, share("https://example.com/beta", "beta"))
            .await
            .expect("share the newer article");

    let mut app = make_app(test_db.db.clone(), me.id, "news-read-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize to a width that shows the rail");
    wait_for_render_contains(&mut app, "\u{25cf} s2").await;
    let frame = render_plain(&mut app);
    let (beta, alpha) = (news_row(&frame, "s1"), news_row(&frame, "s2"));
    assert!(beta.starts_with("\u{2022} news    beta") && beta.ends_with('\u{25cf}'));
    assert!(alpha.starts_with("\u{2022} news    alpha") && alpha.ends_with('\u{25cf}'));

    app.handle_input(b"s1");
    assert_eq!(
        app.chat.reader().map(|reader| reader.url()),
        Some("https://example.com/beta"),
        "s1 opens the newer share"
    );
    app.chat.close_reader();
    let frame = render_plain(&mut app);
    assert!(
        !news_row(&frame, "s1").contains('\u{25cf}'),
        "the opened share is read: {frame}"
    );
    assert!(
        news_row(&frame, "s2").ends_with('\u{25cf}'),
        "the other share is still unread: {frame}"
    );

    crate::test_helpers::wait_until(
        || async {
            ArticleRead::rows_for_user(&client, me.id)
                .await
                .expect("reads")
                .iter()
                .any(|row| row.article_id == newer.id)
        },
        "the read is stored",
    )
    .await;
    let mut later = make_app(test_db.db.clone(), me.id, "news-read-later-flow-it");
    later
        .resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize to a width that shows the rail");
    wait_for_render_contains(&mut later, "\u{25cf} s2").await;
    let frame = render_plain(&mut later);
    assert!(
        !news_row(&frame, "s1").contains('\u{25cf}'),
        "a later session finds it read: {frame}"
    );
}

/// A #lounge draft belongs to #lounge. Clicking a live door game on the strip
/// while one is half typed opens the watch without it: the watch chat's
/// composer is the watch room's alone. Carried along, the draft would draw
/// under the watch's messages while Enter still sent it to #lounge.
#[tokio::test]
async fn opening_a_watch_from_the_strip_drops_a_lounge_draft() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{proxy::LiveGame, state::SpectateGame};

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "strip-draft-me").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "strip-draft-flow-it");
    app.resize(160, 40).expect("resize test terminal");
    let started_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("wall clock after the unix epoch")
        .as_secs()
        - 30;
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix,
            watchers: 0,
            status: String::new(),
        }],
    );
    wait_for_render_contains(&mut app, "dcss crawler").await;
    // The headline is up before the room list lands; the composer needs
    // the rail's #lounge.
    wait_for_render_contains(&mut app, "lounge").await;

    app.handle_input(b"i");
    app.handle_input(b"nice sling");
    assert!(app.chat.is_composing(), "i opens the lounge composer");
    assert_eq!(app.chat.composer_room_id(), Some(lounge.id));

    // The frame records where the headline is; the click lands on it. No
    // render runs after the click: the test door host is unreachable, so a
    // tick would see the stream end and drop the watch.
    click_on(&mut app, "dcss crawler");
    assert_eq!(app.screen, Screen::Games, "the click opens the watch");
    assert!(
        app.spectate_state
            .as_ref()
            .is_some_and(|state| state.is_open()),
        "on the open watch"
    );
    assert!(
        !app.chat.is_composing(),
        "the lounge draft does not come along into the watch"
    );
    assert_eq!(app.chat.composer_room_id(), None);
}

/// A kept watch's row on the `now` tile clicked with a #lounge line half
/// typed: the watch comes back without the draft, as one opened from the
/// strip does. The hop is called as the row's click calls it
/// (`workspace::cycle::hop_to`): a frame to click on needs a tick, and the
/// test door host is unreachable, so a tick would see the stream end and
/// drop the watch.
#[tokio::test]
async fn hopping_to_a_kept_watch_drops_a_lounge_draft() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{proxy::LiveGame, state::SpectateGame};
    use crate::app::workspace::cycle::{GameWorkspace, hop_to};

    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "kept-draft-me").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    let mut app = make_app(test_db.db.clone(), me.id, "kept-draft-flow-it");
    app.resize(STRIP_CLICK_COLS, STRIP_CLICK_ROWS)
        .expect("resize test terminal");
    let started_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("wall clock after the unix epoch")
        .as_secs()
        - 30;
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "crawler".to_string(),
            started_unix,
            watchers: 0,
            status: String::new(),
        }],
    );
    wait_for_render_contains(&mut app, "dcss crawler").await;
    // The composer needs the rail's #lounge.
    wait_for_render_contains(&mut app, "lounge").await;

    app.handle_input(b"s1");
    let key = app
        .spectate_state
        .as_ref()
        .expect("s1 opens the watch")
        .key();
    app.handle_input(b"`");
    assert_eq!(
        app.screen,
        Screen::Dashboard,
        "backtick hops home and keeps the watch"
    );

    app.handle_input(b"i");
    app.handle_input(b"nice sling");
    assert_eq!(app.chat.composer_room_id(), Some(lounge.id));

    assert!(
        hop_to(&mut app, GameWorkspace::Watch(key)),
        "the row's click hops to the kept watch"
    );
    assert_eq!(app.screen, Screen::Games);
    assert!(
        app.spectate_state
            .as_ref()
            .is_some_and(|state| state.is_open()),
        "on the open watch"
    );
    assert!(
        !app.chat.is_composing(),
        "the lounge draft does not come along into the watch"
    );
    assert_eq!(app.chat.composer_room_id(), None);
}

/// `s` is the Live prefix on Home, but the RSS and Discover panes spend `s`
/// themselves (share the selected entry, cycle the sort): with either pane
/// selected the key is theirs, and nothing is armed.
#[tokio::test]
async fn s_on_the_rss_and_discover_panes_stays_theirs() {
    let (_test_db, mut app) = make_app_harness().await;
    app.resize(160, 40).expect("resize");

    app.chat.select_discover();
    let sort_before = app.chat.discover.sort();
    app.handle_input(b"s");
    assert_ne!(
        app.chat.discover.sort(),
        sort_before,
        "s cycles the Discover sort"
    );
    assert!(!app.live_prefix_armed, "and arms nothing");

    app.chat.select_feeds();
    app.banner = None;
    app.handle_input(b"s");
    assert!(
        app.banner.is_some(),
        "s on the RSS pane shares the selection (here: complains there is none)"
    );
    assert!(!app.live_prefix_armed, "and arms nothing");
}

/// A roster name outside the handle shape is not a live row anywhere: the
/// hub rail does not list it, so stepping onto the rail never previews it
/// and the frame that would key it never panics.
#[tokio::test]
async fn a_roster_name_outside_the_handle_shape_is_not_listed() {
    use crate::app::common::primitives::Screen;
    use crate::app::door::spectate::{proxy::LiveGame, state::SpectateGame};

    let (_test_db, mut app) = make_app_harness().await;
    app.resize(160, 40).expect("resize");
    app.live_games.publish_roster_for_tests(
        SpectateGame::Dcss,
        vec![LiveGame {
            playname: "1not_a_handle".to_string(),
            started_unix: 1_790_000_000,
            watchers: 0,
            status: String::new(),
        }],
    );
    assert!(app.live_games.live_rows().is_empty(), "no row for it");

    // Up from the top card would wrap to the last live row, were there one.
    app.handle_input(b"3");
    app.handle_input(b"k");
    assert_eq!(app.screen, Screen::Games);
    assert!(app.spectate_state.is_none(), "nothing is previewed");
    let _frame = render_plain(&mut app);
}

/// Any key after `s` is swallowed, including the ones Home otherwise takes
/// early: `s/` opens no slash composer and leaves nothing armed.
#[tokio::test]
async fn a_slash_after_the_live_prefix_is_swallowed() {
    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, "slash-prefix-me").await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge");
    let mut app = make_app(test_db.db.clone(), me.id, "slash-prefix-flow-it");
    app.resize(160, 40).expect("resize");
    wait_for_render_contains(&mut app, "lounge").await;

    app.handle_input(b"/");
    assert!(app.chat.is_composing(), "a bare slash opens the composer");
    app.chat.reset_composer();

    app.handle_input(b"s/");
    assert!(
        !app.chat.is_composing(),
        "the slash never opens the composer"
    );
    assert!(!app.live_prefix_armed, "and the prefix is spent");
}

/// The video messages that reached the fake paired CLI, in order.
fn video_messages(
    rx: &mut tokio::sync::mpsc::Receiver<PairControlMessage>,
) -> Vec<PairControlMessage> {
    let mut messages = Vec::new();
    while let Ok(message) = rx.try_recv() {
        match message {
            PairControlMessage::VideoPlay { .. }
            | PairControlMessage::VideoPlace { .. }
            | PairControlMessage::VideoControl { .. }
            | PairControlMessage::VideoStop { .. } => messages.push(message),
            _ => {}
        }
    }
    messages
}

/// A paired CLI's report, as the pair socket would record it.
fn report_paired_cli(
    app: &crate::app::state::App,
    token: &str,
    capabilities: &[&str],
    blockers: &[crate::app::audio::client_state::VideoBlocker],
) {
    use crate::app::audio::client_state::{
        ClientAudioState, ClientKind, ClientPlatform, ClientSshMode,
    };
    app.paired_client_registry
        .as_ref()
        .expect("paired registry")
        .update_state_and_enforce_mute_policy(
            token,
            1,
            ClientAudioState {
                client_kind: ClientKind::Cli,
                ssh_mode: ClientSshMode::Native,
                platform: ClientPlatform::Linux,
                capabilities: capabilities
                    .iter()
                    .map(|name| {
                        crate::app::audio::client_state::Capability::parse(name)
                            .expect("a capability this server knows")
                    })
                    .collect(),
                video_blockers: blockers.to_vec(),
                muted: false,
                volume_percent: 30,
            },
        )
        .expect("paired entry");
}

/// A YouTube share in the News room, with this session's lounge joined.
async fn news_room_with_a_video(
    test_db: &late_core::test_utils::TestDb,
    token: &str,
) -> (
    crate::app::state::App,
    tokio::sync::mpsc::Receiver<PairControlMessage>,
) {
    use late_core::models::article::{Article, ArticleParams};

    let me = create_test_user(&test_db.db, &format!("{token}-me")).await;
    let them = create_test_user(&test_db.db, &format!("{token}-them")).await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    Article::create_by_user_id(
        &client,
        them.id,
        ArticleParams {
            user_id: them.id,
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            title: "Never gonna give you up".to_string(),
            summary: "• a song".to_string(),
            ascii_art: String::new(),
            blurb: None,
        },
    )
    .await
    .expect("share a video");
    let (mut app, rx) = make_app_with_paired_client(test_db.db.clone(), me.id, token);
    app.resize(160, 40).expect("resize test terminal");
    wait_for_render_contains(&mut app, "lounge").await;
    app.chat.select_news();
    wait_for_render_contains(&mut app, "youtube.com · watch").await;
    (app, rx)
}

/// With a paired CLI that advertises `video`, `w` on a YouTube card opens
/// the player, and the CLI hears a play with the window's body, a place
/// with the full-screen body on `f`, and a stop on Esc. Closing partway
/// through leaves the position on the card and in the database, and the
/// next `w` resumes three seconds before it.
#[tokio::test]
async fn w_on_a_video_plays_it_through_the_paired_cli() {
    use crate::app::files::terminal_image::TerminalImageProtocol;

    let token = "news-watch-play-flow-it";
    let test_db = new_test_db().await;
    let (mut app, mut rx) = news_room_with_a_video(&test_db, token).await;
    report_paired_cli(&app, token, &["voice", "video"], &[]);
    // WezTerm: the server draws its images as iTerm2, the CLI's `video`
    // says the terminal takes Kitty graphics, and the CLI's word decides.
    app.detected_image_protocol = Some(TerminalImageProtocol::Iterm2);
    video_messages(&mut rx);

    app.handle_input(b"w");
    wait_for_render_contains(&mut app, " Watching ").await;
    let played = video_messages(&mut rx);
    let play_id = match played.as_slice() {
        [
            PairControlMessage::VideoPlay {
                play_id,
                url,
                left,
                top,
                cols,
                rows,
                start_s: 0,
            },
        ] => {
            assert_eq!(url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
            // 90 percent of 160x40 is 144x36, centered at (8, 2); the body
            // sits inside the border below the two header rows.
            assert_eq!((*left, *top, *cols, *rows), (9, 5, 142, 31));
            *play_id
        }
        other => panic!("expected one video_play, got {other:?}"),
    };

    app.handle_input(b"f");
    app.render().expect("render");
    assert_eq!(
        video_messages(&mut rx),
        vec![PairControlMessage::VideoPlace {
            play_id,
            left: 0,
            top: 0,
            cols: 160,
            rows: 39,
        }]
    );

    crate::app::video::svc::apply_report(
        &mut app,
        play_id,
        &crate::paired_clients::VideoReport::Playing {
            position_s: 1394,
            duration_s: Some(2910),
        },
    );
    app.handle_input(b"\x1b");
    wait_for_app(&mut app, "Esc to close the player", |app| {
        !app.video.is_open()
    })
    .await;
    app.render().expect("render");
    assert_eq!(
        video_messages(&mut rx),
        vec![PairControlMessage::VideoStop { play_id }]
    );
    wait_for_render_contains(&mut app, "youtube.com · ▶ 23:14 / 48:30").await;
    let client = test_db.db.get().await.expect("db client");
    let me = app.user_id;
    crate::test_helpers::wait_until(
        || async {
            late_core::models::article_read::ArticleRead::rows_for_user(&client, me)
                .await
                .expect("reads")
                .iter()
                .any(|row| {
                    row.watch_position
                        == Some(late_core::models::article_read::WatchPosition {
                            position_s: 1394,
                            duration_s: Some(2910),
                        })
                })
        },
        "the position is stored",
    )
    .await;

    app.handle_input(b"w");
    wait_for_render_contains(&mut app, "resuming from 23:14…").await;
    match video_messages(&mut rx).as_slice() {
        [
            PairControlMessage::VideoPlay {
                start_s,
                play_id: resumed,
                ..
            },
        ] => {
            assert_eq!(*start_s, 1391, "three seconds before where it was left");
            assert_ne!(*resumed, play_id, "a fresh play id");
        }
        other => panic!("expected one resumed video_play, got {other:?}"),
    }
}

/// A video outlasts the idle limit without a key. The session goes away,
/// but the screensaver waits for the player to close: mpv keeps painting
/// its rectangle, so a screensaver drawn under it would fight the video
/// for the screen, and the key that dismisses one would never reach the
/// player.
#[tokio::test]
async fn a_video_playing_past_the_idle_limit_keeps_the_screen_and_the_keys() {
    use crate::app::common::away::AWAY_AFTER;

    let token = "news-watch-away-flow-it";
    let test_db = new_test_db().await;
    let (mut app, mut rx) = news_room_with_a_video(&test_db, token).await;
    report_paired_cli(&app, token, &["voice", "video"], &[]);
    app.handle_input(b"w");
    wait_for_render_contains(&mut app, " Watching ").await;
    let play_id = match video_messages(&mut rx).as_slice() {
        [PairControlMessage::VideoPlay { play_id, .. }] => *play_id,
        other => panic!("expected one video_play, got {other:?}"),
    };
    crate::app::video::svc::apply_report(
        &mut app,
        play_id,
        &crate::paired_clients::VideoReport::Playing {
            position_s: 1800,
            duration_s: Some(2910),
        },
    );

    app.last_active_at = std::time::Instant::now() - AWAY_AFTER;
    assert!(app.sync_away(), "the session goes away as ever");
    let frame = render_plain(&mut app);
    assert!(frame.contains(" Watching "), "{frame}");

    app.handle_input(b" ");
    assert_eq!(
        video_messages(&mut rx),
        vec![PairControlMessage::VideoControl {
            play_id,
            control: crate::paired_clients::VideoControl::TogglePause,
        }]
    );
}

/// A paired CLI that is missing mpv: the card still reads `watch`, `w`
/// opens the setup box with the mpv row failing and yt-dlp holding, and
/// nothing reaches the CLI.
#[tokio::test]
async fn w_without_mpv_opens_the_setup_box_and_sends_nothing() {
    use crate::app::audio::client_state::VideoBlocker;
    use crate::app::files::terminal_image::TerminalImageProtocol;

    let token = "news-watch-setup-flow-it";
    let test_db = new_test_db().await;
    let (mut app, mut rx) = news_room_with_a_video(&test_db, token).await;
    report_paired_cli(&app, token, &["voice"], &[VideoBlocker::NoMpv]);
    app.detected_image_protocol = Some(TerminalImageProtocol::Kitty);
    video_messages(&mut rx);

    app.handle_input(b"w");
    wait_for_render_contains(&mut app, " Watch in the terminal ").await;
    let frame = render_plain(&mut app);
    assert!(frame.contains("✗ mpv 0.36 or newer"), "{frame}");
    assert!(frame.contains("✓ yt-dlp"), "{frame}");
    assert!(frame.contains("✓ the late CLI"), "{frame}");
    assert_eq!(video_messages(&mut rx), Vec::new());
}

/// A YouTube link in a chat message plays through the same player: Enter
/// on the selected message opens it on the canonical watch link, Esc stops
/// it, and the next Enter resumes three seconds before where it was left.
/// A chat link has no row to keep that on, so it lasts the session.
#[tokio::test]
async fn enter_on_a_youtube_message_plays_it_and_resumes_within_the_session() {
    let token = "chat-video-play-flow-it";
    let test_db = new_test_db().await;
    let me = create_test_user(&test_db.db, &format!("{token}-me")).await;
    let client = test_db.db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client)
        .await
        .expect("ensure lounge room");
    ChatRoomMember::join(&client, lounge.id, me.id)
        .await
        .expect("join lounge room");
    ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: lounge.id,
            user_id: me.id,
            body: "watch this https://youtu.be/dQw4w9WgXcQ?si=share".to_string(),
        },
    )
    .await
    .expect("create video message");
    let (mut app, mut rx) = make_app_with_paired_client(test_db.db.clone(), me.id, token);
    app.resize(160, 40).expect("resize test terminal");
    report_paired_cli(&app, token, &["voice", "video"], &[]);
    wait_for_render_contains(&mut app, "watch this").await;
    video_messages(&mut rx);

    app.handle_input(b"j");
    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, " Watching ").await;
    let play_id = match video_messages(&mut rx).as_slice() {
        [
            PairControlMessage::VideoPlay {
                play_id,
                url,
                start_s: 0,
                ..
            },
        ] => {
            assert_eq!(url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
            *play_id
        }
        other => panic!("expected one video_play, got {other:?}"),
    };

    crate::app::video::svc::apply_report(
        &mut app,
        play_id,
        &crate::paired_clients::VideoReport::Playing {
            position_s: 600,
            duration_s: Some(2910),
        },
    );
    app.handle_input(b"\x1b");
    wait_for_app(&mut app, "Esc to close the player", |app| {
        !app.video.is_open()
    })
    .await;
    app.render().expect("render");
    assert_eq!(
        video_messages(&mut rx),
        vec![PairControlMessage::VideoStop { play_id }]
    );

    app.handle_input(b"\r");
    wait_for_render_contains(&mut app, "resuming from 10:00…").await;
    match video_messages(&mut rx).as_slice() {
        [
            PairControlMessage::VideoPlay {
                start_s,
                play_id: resumed,
                ..
            },
        ] => {
            assert_eq!(*start_s, 597, "three seconds before where it was left");
            assert_ne!(*resumed, play_id, "a fresh play id");
        }
        other => panic!("expected one resumed video_play, got {other:?}"),
    }
}
