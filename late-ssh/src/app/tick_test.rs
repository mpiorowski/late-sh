use std::time::{Duration, Instant};

use tokio::time::{sleep, timeout};

use crate::app::chat::svc::ChatEvent;
use crate::app::common::primitives::Screen;
use crate::app::state::App;
use crate::app::tick::{ANIM_HALF_TICK, ANIM_QUARTER_TICK, HOT_TICK, IDLE_TICK};
use crate::app::zen::state::{Dir, Look, Node, RiceLayout, TileKind, ZenState};
use crate::test_helpers::{chat_compose_app, render_plain};

const CLEAN_SETTLE_WINDOW: Duration = Duration::from_millis(250);
/// Watchdog, not the assertion: `CLEAN_SETTLE_WINDOW` is what the gate is
/// judged on. It has to outlast the whole session-startup prefetch cascade,
/// because every landing prefetch legitimately dirties a tick and restarts the
/// window. That cascade is a couple of seconds locally and much longer on a
/// loaded CI runner sharing one Postgres with the rest of the suite, so this is
/// sized like `test_helpers::ASYNC_TEST_TIMEOUT`: generously, and well inside
/// nextest's 5-minute terminate-after.
const CLEAN_SETTLE_TIMEOUT: Duration = Duration::from_secs(30);

/// An animated tile (eq strip, bonsai sway) paints on anim_half edges, so a
/// Home showing one never settles by design. Settle-based tests use a Home
/// without one, the rail and the chat alone, to exercise the gate beneath; the
/// tail of `idle_ticks_settle_clean_and_wake_for_relevant_events` swaps a music
/// tile in to cover the animated path.
fn quiet_home(app: &mut App) {
    let quiet = RiceLayout {
        root: Node::split_first(
            Dir::Row,
            23,
            Node::leaf(TileKind::Rooms),
            Node::leaf(TileKind::Chat),
        ),
        look: Look::default(),
    };
    app.home = ZenState::new(quiet.clone(), Some(quiet));
}

/// Undo [`quiet_home`] for the animated case, which shares the settled
/// app: a Home with a music tile, which paints its equalizer on the
/// anim_half edge.
fn home_with_music(app: &mut App) {
    let with_music = RiceLayout {
        root: Node::split_first(
            Dir::Row,
            23,
            Node::leaf(TileKind::Rooms),
            Node::split_second(
                Dir::Row,
                23,
                Node::leaf(TileKind::Chat),
                Node::leaf(TileKind::Music),
            ),
        ),
        look: Look::default(),
    };
    app.home = ZenState::new(with_music.clone(), Some(with_music));
}

/// Mirror the render loop's frame path: a changed tick renders and drains
/// the queued terminal commands, otherwise the queue keeps reporting a
/// pending output and the gate (correctly) never goes clean.
fn drain_frame(app: &mut App) {
    let _ = app.render().expect("render");
    let _ = std::mem::take(&mut app.pending_terminal_commands);
}

/// Drive ticks until the app stays clean for a wall-clock window. Initial
/// prefetches, the splash, chat refresh cadence, and at most one clock
/// rollover may keep early ticks dirty. Wall time, rather than a count of
/// 5ms sleeps, keeps scheduler load from changing the success condition.
async fn settle_clean(app: &mut App) {
    let deadline = Instant::now() + CLEAN_SETTLE_TIMEOUT;
    let mut clean_since = None;
    loop {
        let changed = app.tick();
        let now = Instant::now();
        if changed {
            clean_since = None;
            drain_frame(app);
        } else {
            let since = clean_since.get_or_insert(now);
            if now.duration_since(*since) >= CLEAN_SETTLE_WINDOW {
                return;
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        sleep(Duration::from_millis(5)).await;
    }
    let context_epoch_before = app.chat.context_epoch();
    let app_epoch_before = app.chat_ctx_epoch;
    let screen_before = app.screen;
    let dirty_again = app.tick();
    panic!(
        "app never stayed clean for {}ms\n\
         one more tick changed={dirty_again} screen={screen_before:?}->{:?}\n\
         chat_epoch {context_epoch_before}->{} app_epoch {app_epoch_before}->{}\n\
         splash={} banner={} outbox={} term_cmds={} clipboard={} image_modal={}\n\
         settings={} ultimate={} hub={} lobby={} profile={} bonsai={} poll={} icon={} booth={} search={}",
        CLEAN_SETTLE_WINDOW.as_millis(),
        app.screen,
        app.chat.context_epoch(),
        app.chat_ctx_epoch,
        app.show_splash,
        app.banner.is_some(),
        app.notify_outbox.has_pending(),
        app.pending_terminal_commands.len(),
        app.pending_clipboard.is_some(),
        app.chat.image_modal().is_some(),
        app.show_settings,
        app.show_ultimate_modal,
        app.show_hub_modal,
        app.show_lobby_modal,
        app.show_profile_modal,
        app.show_bonsai_modal,
        app.show_poll_modal,
        app.icon_picker_open,
        app.booth_modal_state.is_open(),
        app.room_search_modal_state.is_open(),
    );
}

/// The dirty gate's core promise: an untouched session on a static screen
/// settles to clean ticks (the render loop skips those frames), and a single
/// relevant event flips it back to changed once. These cases deliberately
/// share one settled app: they exercise one adaptive-cadence contract, and
/// session startup is much more expensive than any individual assertion.
#[tokio::test]
async fn idle_ticks_settle_clean_and_wake_for_relevant_events() {
    let (_test_db, mut app) = chat_compose_app("tick-gate").await;
    quiet_home(&mut app);

    settle_clean(&mut app).await;

    // A settled static session requests the idle floor, while even ignored
    // input opens the post-input hot window without changing app state.
    app.last_input_at = Instant::now() - Duration::from_secs(10);
    assert_eq!(app.wake_hint(), IDLE_TICK, "settled idle session");
    app.handle_input(b"\x02");
    assert_eq!(app.wake_hint(), HOT_TICK, "input opens the hot window");

    // A service event dirties exactly the next observable frame.
    let mut chat_events = app.chat.service.subscribe_events();
    let user_id = app.user_id;
    app.handle_input(b"hello\r");
    timeout(Duration::from_secs(5), async {
        loop {
            match chat_events.recv().await {
                Ok(ChatEvent::MessageCreated { message, .. })
                    if message.user_id == user_id && message.body == "hello" =>
                {
                    return;
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    panic!("chat event receiver lagged by {skipped} events");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    panic!("chat event channel closed before the message was created");
                }
            }
        }
    })
    .await
    .expect("chat send never produced MessageCreated");
    assert!(
        app.tick(),
        "queued chat message event did not dirty the tick"
    );
    drain_frame(&mut app);

    settle_clean(&mut app).await;

    // The ultimate cooldown label is minute-granularity. A running cooldown
    // stays clean, and its running -> ready edge pays one one-shot frame.
    app.ultimate_state.set_cooldown(
        crate::app::ultimates::UltimateKind::Wonderland.id(),
        Duration::from_secs(600),
    );
    app.show_ultimate_modal = true;
    drain_frame(&mut app);
    settle_clean(&mut app).await;

    app.ultimate_state.set_cooldown(
        crate::app::ultimates::UltimateKind::Wonderland.id(),
        Duration::from_millis(50),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut woke = false;
    while Instant::now() < deadline {
        if app.tick() {
            woke = true;
            drain_frame(&mut app);
            break;
        }
        sleep(Duration::from_millis(5)).await;
    }
    assert!(woke, "cooldown expiry never produced a changed tick");

    settle_clean(&mut app).await;

    // Settings is the busiest converted static modal: opening it fires a
    // feed-list load and drains profile/feed events, then it must settle.
    app.show_ultimate_modal = false;
    app.handle_input(&[0x0F]); // Ctrl+O
    assert!(app.show_settings, "ctrl+o opens the settings modal");
    drain_frame(&mut app);

    settle_clean(&mut app).await;

    // Home's music tile holds the half-rate tier for its equalizer. Drive
    // the wall-clock frame counter across known phases instead of sleeping
    // through several real animation periods: ticks inside a half-rate
    // period stay clean, and the boundary itself paints.
    app.show_settings = false;
    home_with_music(&mut app);
    app.last_input_at = Instant::now() - Duration::from_secs(10);
    assert_eq!(
        app.wake_hint(),
        ANIM_HALF_TICK,
        "the music tile holds the half-rate tier for its equalizer"
    );

    let even_tick = app.marquee_tick + app.marquee_tick % 2;
    set_marquee_transition(&mut app, even_tick, even_tick + 1);
    assert!(
        !app.tick(),
        "the music tile paid a frame between anim_half boundaries"
    );
    set_marquee_transition(&mut app, even_tick + 1, even_tick + 2);
    assert!(
        app.tick(),
        "the music tile did not pay a frame on an anim_half boundary"
    );
}

/// Home paints its equalizer tiles on the anim_half edge, so a layout
/// showing one has to wake that often too. Waking on the aquarium's quarter
/// tier instead halved the visualizer to ~3.8fps once the post-input hot
/// window ran out.
#[tokio::test]
async fn home_equalizer_tiles_hold_the_half_rate_tier() {
    let (_test_db, mut app) = chat_compose_app("tick-zen-eq").await;
    app.screen = Screen::Dashboard;
    app.last_input_at = Instant::now() - Duration::from_secs(10);

    // The stock zen layout carries a music tile, whose eq strip animates.
    app.home = ZenState::new(RiceLayout::default(), Some(RiceLayout::default()));
    assert_eq!(
        app.wake_hint(),
        ANIM_HALF_TICK,
        "a layout with a music tile wakes on its eq's paint edge"
    );

    app.home = ZenState::new(
        RiceLayout {
            root: Node::split(
                Dir::Row,
                500,
                Node::leaf(TileKind::Visualizer),
                Node::leaf(TileKind::Aquarium),
            ),
            look: Look::default(),
        },
        Some(RiceLayout::default()),
    );
    assert_eq!(
        app.wake_hint(),
        ANIM_HALF_TICK,
        "a layout with a visualizer tile wakes on its eq's paint edge"
    );

    // No eq tile: the reef's own quarter tier is enough.
    app.home = ZenState::new(
        RiceLayout {
            root: Node::split(
                Dir::Row,
                500,
                Node::leaf(TileKind::Clock),
                Node::leaf(TileKind::Aquarium),
            ),
            look: Look::default(),
        },
        Some(RiceLayout::default()),
    );
    // A pet drawn on an earlier frame holds the half tier until a frame
    // without one clears it: this page has none once it is drawn.
    render_plain(&mut app);
    assert_eq!(
        app.wake_hint(),
        ANIM_QUARTER_TICK,
        "a layout without an eq tile stays on the aquarium tier"
    );
}

#[tokio::test]
async fn an_idle_terminal_takes_the_quarter_tier_until_a_key_lands() {
    let (_test_db, mut app) = chat_compose_app("tick-idle-thin").await;
    app.set_screen(Screen::Dashboard);
    app.show_splash = false;
    home_with_music(&mut app);
    app.last_input_at = Instant::now() - Duration::from_secs(10);

    app.last_active_at = Instant::now() - Duration::from_secs(4 * 60);
    assert_eq!(app.wake_hint(), ANIM_HALF_TICK, "still at the keys");

    app.last_active_at = Instant::now() - Duration::from_secs(6 * 60);
    assert_eq!(
        app.wake_hint(),
        ANIM_QUARTER_TICK,
        "left open, no screensaver"
    );

    app.last_active_at = Instant::now();
    assert_eq!(app.wake_hint(), ANIM_HALF_TICK, "a key brings it back");
}

/// The default screensaver is the slow piece: it rides the idle floor and
/// its 1Hz edge, so an away session under it wakes no faster than an idle
/// one, and a pointer move over it opens no hot window.
#[tokio::test]
async fn the_default_screensaver_rides_the_idle_floor() {
    use crate::app::common::away::AWAY_AFTER;
    let (_test_db, mut app) = chat_compose_app("tick-slow-saver").await;
    app.set_screen(Screen::Dashboard);
    app.last_active_at = Instant::now() - AWAY_AFTER;
    assert!(app.sync_away());
    assert!(app.screensaver().is_some(), "the default is on");
    app.handle_input(b"\x1b[<35;20;5M");
    assert_eq!(app.wake_hint(), IDLE_TICK);
    app.last_one_hz_index = None;
    assert!(app.tick(), "a 1Hz edge is a new frame of the piece");
}

/// A lively screensaver plays on the half edge and holds that tier however
/// much else would wake faster: the hot window a pointer move over the
/// screensaver opens.
#[tokio::test]
async fn the_screensaver_holds_the_half_tier() {
    use crate::app::common::away::AWAY_AFTER;
    use late_core::models::user::{AsciiPiece, AsciiSelection, Scene, SceneStyle, Screensaver};
    let (_test_db, mut app) = chat_compose_app("tick-saver").await;
    app.set_screen(Screen::Dashboard);
    app.profile_state.profile.screensaver = Screensaver::On(AsciiSelection::Piece(AsciiPiece {
        scene: Scene::AlpineDawn,
        style: SceneStyle::Dots,
    }));
    app.last_active_at = Instant::now() - AWAY_AFTER;
    assert!(app.sync_away());
    assert!(app.screensaver().is_some(), "the chosen piece is up");
    app.handle_input(b"\x1b[<35;20;5M");
    assert_eq!(app.wake_hint(), ANIM_HALF_TICK);
    set_marquee_transition(&mut app, 400, 402);
    assert!(app.tick(), "a half edge is a new frame of the piece");
}

/// The same lively scene in pixels is several times the bytes a frame, so
/// it plays on the quarter edge and holds that tier instead.
#[tokio::test]
async fn a_pixel_screensaver_holds_the_quarter_tier() {
    use crate::app::common::away::AWAY_AFTER;
    use late_core::models::user::{AsciiPiece, AsciiSelection, Scene, SceneStyle, Screensaver};
    let (_test_db, mut app) = chat_compose_app("tick-pixel-saver").await;
    app.set_screen(Screen::Dashboard);
    app.profile_state.profile.screensaver = Screensaver::On(AsciiSelection::Piece(AsciiPiece {
        scene: Scene::AlpineDawn,
        style: SceneStyle::Pixels,
    }));
    app.last_active_at = Instant::now() - AWAY_AFTER;
    assert!(app.sync_away());
    app.handle_input(b"\x1b[<35;20;5M");
    assert_eq!(app.wake_hint(), ANIM_QUARTER_TICK);
    set_marquee_transition(&mut app, 403, 404);
    assert!(app.tick(), "a quarter edge is a new frame of the piece");
}

/// Make the next `tick` observe an exact wall-clock frame transition. Both
/// values remain forward of the app's natural startup phase; the small offset
/// leaves enough room that the call cannot cross into the following frame.
fn set_marquee_transition(app: &mut App, previous: usize, next: usize) {
    debug_assert!(next > previous);
    app.marquee_tick = previous;
    app.started_at =
        Instant::now() - Duration::from_millis(next as u64 * HOT_TICK.as_millis() as u64 + 5);
    app.last_one_hz_index = Some(next / 15);
}

/// Away rides the 1Hz edge end to end: a session quiet past the threshold
/// writes its flag to the roster, the presence read on the same edge resolves
/// the away set from it, and the chat row epoch bumps only when that set
/// moves. Forcing `last_one_hz_index` to `None` fires the edge on the next
/// tick so the test does not sleep out a real wall-clock second.
#[tokio::test]
async fn going_away_and_coming_back_ride_the_one_hz_edge() {
    use crate::app::common::away::AWAY_AFTER;
    use crate::state::{ActiveSession, ActiveUser, ActiveUsers};

    let (_test_db, mut app) = chat_compose_app("tick-away").await;
    quiet_home(&mut app);
    let roster: ActiveUsers = std::sync::Arc::new(std::sync::Mutex::new(
        [(
            app.user_id,
            ActiveUser {
                username: "tick-away".to_string(),
                fingerprint: None,
                audio_source: late_core::models::user::AudioSource::default(),
                sessions: vec![ActiveSession {
                    token: app.session_token.clone(),
                    fingerprint: None,
                    peer_ip: None,
                    away: false,
                }],
                connection_count: 1,
                last_login_at: Instant::now(),
            },
        )]
        .into(),
    ));
    app.active_users = Some(roster.clone());
    let user_id = app.user_id;
    let roster_says_away = || roster.lock().unwrap()[&user_id].sessions[0].away;
    settle_clean(&mut app).await;
    app.last_one_hz_index = None;
    app.tick();
    assert!(app.away_user_ids.is_empty(), "a fresh session is here");
    let epoch = app.chat_ctx_epoch;

    app.last_active_at = Instant::now() - AWAY_AFTER;
    app.last_one_hz_index = None;
    assert!(app.tick(), "going away repaints the badge");
    assert!(roster_says_away(), "the edge writes the flag to the roster");
    assert!(app.away_user_ids.contains(&app.user_id));
    assert!(
        app.chat_ctx_epoch > epoch,
        "a new away badge invalidates chat rows"
    );
    let epoch = app.chat_ctx_epoch;

    app.last_one_hz_index = None;
    app.tick();
    assert_eq!(
        app.chat_ctx_epoch, epoch,
        "an unchanged away set must not invalidate chat rows every second"
    );

    app.last_active_at = Instant::now();
    app.last_one_hz_index = None;
    app.tick();
    assert!(!roster_says_away(), "input brings the session back");
    assert!(app.away_user_ids.is_empty());
    assert!(app.chat_ctx_epoch > epoch);
}

/// The 1Hz edge names the place in front of the user and moves the visit
/// spot only when the screen or the place inside it changed: the Jobs
/// shelf is its own place on Profiles, a second edge on it is no new visit.
#[tokio::test]
async fn attention_follows_the_profiles_shelf() {
    use crate::app::directory::state::Shelf;
    use crate::metrics::Place;

    let (_test_db, mut app) = chat_compose_app("tick-place").await;
    app.set_screen(Screen::Profiles);
    app.last_one_hz_index = None;
    app.tick();
    assert_eq!(
        app.attention_spot,
        Some((Screen::Profiles, Place::MapShelf)),
        "the page opens on the map"
    );

    app.directory_state.set_shelf(Shelf::Profiles);
    app.last_one_hz_index = None;
    app.tick();
    assert_eq!(
        app.attention_spot,
        Some((Screen::Profiles, Place::PeopleShelf))
    );

    app.directory_state.set_shelf(Shelf::Jobs);
    app.last_one_hz_index = None;
    app.tick();
    assert_eq!(
        app.attention_spot,
        Some((Screen::Profiles, Place::JobsShelf))
    );

    app.set_screen(Screen::Arcade);
    assert_eq!(app.attention_place(), Place::Whole, "the lobby is no board");
}

/// A session counts as at the keys for five minutes after its last key,
/// then as a terminal left open. Attention time and output bytes both
/// split on it.
#[tokio::test]
async fn attention_presence_goes_idle_five_minutes_after_the_last_key() {
    use crate::metrics::Presence;
    let (_test_db, mut app) = chat_compose_app("tick-presence").await;

    app.last_active_at = Instant::now() - Duration::from_secs(4 * 60);
    assert_eq!(app.attention_presence(), Presence::Active);

    app.last_active_at = Instant::now() - Duration::from_secs(6 * 60);
    assert_eq!(app.attention_presence(), Presence::Idle);
}

/// Late Time grows only while someone is at the keys, never for a terminal
/// left open.
#[tokio::test]
async fn late_time_counts_active_seconds_only() {
    let (test_db, mut app) = chat_compose_app("tick-late-time").await;
    let client = test_db.db.get().await.expect("db client");
    let mut late_time_after = async |idle: Duration| {
        app.last_active_at = Instant::now() - idle;
        // A minute since the last mark, so the tick has a known span to
        // report, never just the moments the test itself took.
        app.attention_mark = Instant::now() - Duration::from_secs(60);
        app.last_one_hz_index = None;
        app.tick();
        app.leaderboard_service
            .flush_online_time()
            .await
            .expect("flush");
        late_core::models::leaderboard::total_online_milliseconds(&client, app.user_id)
            .await
            .expect("late time")
    };

    let idle = Duration::from_secs(6 * 60);
    // Setting the session up already ticked it, moments after it connected.
    let connected = late_time_after(idle).await;
    assert_eq!(late_time_after(idle).await, connected);
    let active = late_time_after(Duration::from_secs(4 * 60)).await;
    assert!(
        active >= connected + 30_000,
        "the active minute counts, less what setup already had: {connected} then {active}"
    );
    assert_eq!(late_time_after(idle).await, active);
}

#[tokio::test]
async fn randomer_screensaver_rotation_updates_the_wake_tier_without_input() {
    use crate::app::ascii::{
        piece::{Cadence, cadence},
        playback::Playback,
    };
    use late_core::models::user::{AsciiSelection, Screensaver};
    use rand::{SeedableRng, rngs::StdRng};
    let (_db, mut app) = chat_compose_app("randomer-cadence").await;
    app.set_screen(Screen::Dashboard);
    app.profile_state.profile.screensaver = Screensaver::On(AsciiSelection::Randomer);
    app.sent_away = true;
    app.sync_away();
    let mut rng = StdRng::seed_from_u64(15);
    // Make one rotation due on the next tick without sleeping five minutes.
    app.screensaver_playback = None;
    Playback::sync(
        &mut app.screensaver_playback,
        Some(AsciiSelection::Randomer),
        Instant::now() - Duration::from_secs(301),
        &mut rng,
    );
    let previous = app.screensaver().unwrap();
    app.last_one_hz_index = None;
    assert!(app.tick());
    let piece = app.screensaver().unwrap();
    assert_ne!(piece.scene, previous.scene);
    let tier = match cadence(piece) {
        Cadence::Half => ANIM_HALF_TICK,
        Cadence::Quarter => ANIM_QUARTER_TICK,
        Cadence::Slow { .. } => IDLE_TICK,
    };
    assert_eq!(app.wake_hint(), tier);
    assert!(!app.home_layout_dirty);
    assert_eq!(
        app.profile_state.profile.screensaver,
        Screensaver::On(AsciiSelection::Randomer)
    );
}

#[tokio::test]
async fn attention_follows_the_calendar_screen() {
    use crate::metrics::Place;

    let (_test_db, mut app) = chat_compose_app("tick-calendar-place").await;
    app.set_screen(Screen::Calendars);
    app.last_one_hz_index = None;
    app.tick();
    assert_eq!(app.attention_spot, Some((Screen::Calendars, Place::Whole)));

    app.set_screen(Screen::Arcade);
    app.last_one_hz_index = None;
    app.tick();
    assert_eq!(app.attention_spot, Some((Screen::Arcade, Place::Whole)));
}
