use crate::app::arcade::ui::*;
use ratatui::layout::Rect;

#[test]
fn centered_rect_centers_inside_larger_area() {
    let area = Rect::new(2, 3, 80, 24);
    let centered = centered_rect(area, 30, 10);

    assert_eq!(centered, Rect::new(27, 10, 30, 10));
}

#[test]
fn centered_rect_clamps_to_available_area() {
    let area = Rect::new(2, 3, 80, 24);
    let centered = centered_rect(area, 100, 40);

    assert_eq!(centered, area);
}

#[test]
fn keys_line_does_not_pad_key_only_hints() {
    let line = keys_line(vec![("hjkl↕↔", ""), ("q", "exit")]);
    let text = line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect::<String>();

    assert_eq!(text, "hjkl↕↔ · q exit");
}

/// A grown cat, drawn with the first of each pick.
const ADULT: late_core::models::pet::Form = late_core::models::pet::Form::Adult {
    top: late_core::models::pet::Pick::One,
    feet: late_core::models::pet::Pick::One,
};

fn cat(form: late_core::models::pet::Form) -> crate::app::pet::ui::Portrait {
    crate::app::pet::ui::Portrait::new(
        late_core::models::pet::PetSpecies::Cat,
        form,
        late_core::models::pet::PetMood::Idle,
        None,
    )
}

/// An open Le Word at `width` by `height`, drawn the way the Arcade draws
/// it today (`pet` is `None` and no `draw_beside_pet`) or beside a pet.
fn le_word(
    width: u16,
    height: u16,
    pet: Option<Option<crate::app::pet::ui::Portrait>>,
) -> ratatui::buffer::Buffer {
    use crate::app::arcade::le_word::{state::state_test::state_for, ui::draw_game};
    let state = state_for(
        chrono::NaiveDate::from_ymd_opt(2026, 11, 9).unwrap(),
        "crane",
    );
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
        .expect("terminal");
    terminal
        .draw(|frame| {
            let area = frame.area();
            let game =
                |frame: &mut ratatui::Frame| draw_game(frame, area, &state, SHOW_GAME_BOTTOM_BAR);
            match pet {
                None => game(frame),
                Some(pet) => draw_beside_pet(frame, area, pet, 0, game),
            }
        })
        .expect("draw");
    terminal.backend().buffer().clone()
}

/// The pet sits in the top right corner the board leaves spare, and
/// nothing else on the frame moves: not a board cell, not the bars.
#[test]
fn a_pet_with_room_sits_in_the_corner_and_the_board_is_untouched() {
    let today = le_word(80, 30, None);
    let beside = le_word(80, 30, Some(Some(cat(ADULT))));
    let seat = Rect::new(80 - 9, 0, 8, 3);

    let moved: Vec<(u16, u16)> = today
        .area
        .positions()
        .filter(|position| today[*position] != beside[*position])
        .map(|position| (position.x, position.y))
        .collect();
    assert!(!moved.is_empty(), "the pet is drawn");
    assert!(
        moved
            .iter()
            .all(|&(x, y)| seat.contains(ratatui::layout::Position { x, y })),
        "only the pet's seat changed: {moved:?}"
    );
    let rows: Vec<String> = (0..3)
        .map(|y| {
            (seat.x..seat.right())
                .map(|x| beside[(x, y)].symbol())
                .collect::<String>()
        })
        .collect();
    let drawn: Vec<String> = crate::app::pet::ui::portrait_lines(cat(ADULT), 0)
        .iter()
        .map(|line| format!("{:<8}", line.to_string()))
        .collect();
    assert_eq!(rows, drawn);
}

/// No room (a small terminal whose board reaches the corner), no pet, or
/// an egg: the frame is exactly the one the Arcade draws without a pet.
#[test]
fn without_room_a_pet_or_a_hatched_one_the_frame_is_todays() {
    assert_eq!(
        le_word(30, 16, Some(Some(cat(ADULT)))),
        le_word(30, 16, None)
    );
    assert_eq!(le_word(80, 30, Some(None)), le_word(80, 30, None));
    assert_eq!(
        le_word(80, 30, Some(Some(cat(late_core::models::pet::Form::Egg)))),
        le_word(80, 30, None)
    );
}

#[tokio::test]
async fn sliding_puzzle_card_renders_rewards_and_launches() {
    use crate::{
        app::common::primitives::Screen,
        test_helpers::{make_app, new_test_db, render_plain, strip_ansi},
    };
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "sliding-puzzle-ui-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "sliding-puzzle-ui-token");
    app.resize(80, 24).expect("resize test terminal");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = crate::app::arcade::state::LobbyCard::Game(
        late_core::models::leaderboard::ArcadeGame::Puzzle(
            late_core::models::leaderboard::DailyPuzzle::SlidingPuzzle,
        ),
    );

    let lobby = render_plain(&mut app);
    assert!(lobby.contains("Sliding Puzzle"));
    assert!(lobby.contains("✗100✗250✗500"));

    app.handle_input(b"\r");
    assert!(app.arcade.is_playing_game);
    // The art view is the default; an empty gallery backlog says so and
    // keeps the numbered tiles playable.
    app.sliding_puzzle_state
        .set_art_for_test(crate::app::arcade::sliding_puzzle::svc::ArtLoad::Empty);
    let launched = render_plain(&mut app);
    assert!(launched.contains("No gallery art yet"), "{launched}");
    app.handle_input(b"i");
    let numbered = render_plain(&mut app);
    assert!(numbered.contains("Numbered tiles."), "{numbered}");

    app.handle_input(b"]");
    app.resize(120, 30).expect("resize wide game terminal");
    let game = render_plain(&mut app);
    assert!(game.contains("moves"));
    assert!(game.contains("hard 5×5"));
    assert!(game.contains("500 chips"));
    assert!(game.contains("hjkl"), "{game}");
    assert!(game.contains("[]change diff"), "{game}");
    assert!(game.contains("iart"), "{game}");
    assert!(game.contains("n/rnew/reset"), "{game}");
    assert!(game.contains("d/pdaily/personal"), "{game}");
    assert!(game.contains("qexit"));
    assert!(game.contains("24"));
    assert!(!game.contains("Terminal too small"));

    app.resize(80, 24).expect("resize narrow game terminal");
    let narrow = render_plain(&mut app);
    assert!(narrow.contains("hjkl"), "{narrow}");
    assert!(narrow.contains("[]diff"), "{narrow}");
    assert!(narrow.contains("iart"), "{narrow}");
    assert!(narrow.contains("rreset"), "{narrow}");
    assert!(narrow.contains("d/pmode"), "{narrow}");
    assert!(narrow.contains("qexit"), "{narrow}");
    // The board itself has to be on screen, not just the footer: the
    // too-small fallback would satisfy every key hint above it.
    assert!(narrow.contains("│24│"), "{narrow}");
    assert!(!narrow.contains("Terminal too small"), "{narrow}");

    // Back to the art view: a failed load keeps the numbered tiles and says
    // how to retry; a landed piece replaces them, credited under the grid.
    app.handle_input(b"i");
    app.sliding_puzzle_state
        .set_art_for_test(crate::app::arcade::sliding_puzzle::svc::ArtLoad::Failed);
    app.reset_render();
    let failed_art = strip_ansi(&String::from_utf8_lossy(
        &app.render().expect("render failed art view"),
    ));
    assert!(
        failed_art.contains("Art unavailable; i twice to retry."),
        "{failed_art}"
    );
    assert!(failed_art.contains("│24│"), "{failed_art}");

    let mut canvas = dartboard_core::Canvas::with_size(12, 4);
    for y in 0..4 {
        for x in 0..12 {
            canvas.set(dartboard_core::Pos { x, y }, '#');
        }
    }
    app.sliding_puzzle_state.set_art_for_test(
        crate::app::arcade::sliding_puzzle::svc::ArtLoad::Featured(
            crate::app::arcade::sliding_puzzle::art::PuzzleArt {
                title: "sunset".to_string(),
                username: "painter".to_string(),
                canvas,
                width: 12,
                height: 4,
            },
        ),
    );
    let mut unsolved = (1..=24).chain(std::iter::once(0)).collect::<Vec<_>>();
    unsolved.swap(0, 1);
    app.sliding_puzzle_state.set_board_for_test(
        late_core::models::chips::Difficulty::Hard,
        unsolved,
        1,
    );
    app.reset_render();
    let ready_art = strip_ansi(&String::from_utf8_lossy(
        &app.render().expect("render ready art view"),
    ));
    assert!(ready_art.contains("############"), "{ready_art}");
    assert!(ready_art.contains("sunset by @painter"), "{ready_art}");
    assert!(!ready_art.contains("│24│"), "{ready_art}");

    let solved = (1..=24).chain(std::iter::once(0)).collect();
    app.sliding_puzzle_state.set_board_for_test(
        late_core::models::chips::Difficulty::Hard,
        solved,
        2,
    );
    app.reset_render();
    let solved_art = strip_ansi(&String::from_utf8_lossy(
        &app.render().expect("render solved art view"),
    ));
    assert!(solved_art.contains("SOLVED"), "{solved_art}");

    app.handle_input(b"I");
    assert!(render_plain(&mut app).contains("Numbered tiles."));

    app.handle_input(b"p");
    let personal = render_plain(&mut app);
    assert!(personal.contains("personal"), "{personal}");
    assert!(personal.contains("reward none"), "{personal}");
    assert!(!personal.contains("500 chips"), "{personal}");
    assert!(personal.contains("qexit"), "{personal}");
    assert!(
        personal.contains("Personal board. No reward; n starts a new scramble."),
        "{personal}"
    );
    assert_eq!(crate::app::workspace::arcade::active_daily_stop(&app), None);
}

/// The lobby card must turn green the moment this session banks a daily,
/// not on the next five-minute leaderboard pass. The signal is the session's
/// own `GameWon` Activity event, which the services publish only after the
/// win row commits; another player's win, and a win stamped on yesterday's
/// board, leave today's marks alone.
#[tokio::test]
async fn a_daily_win_turns_the_lobby_mark_green_before_the_leaderboard_refresh() {
    use crate::{
        app::{
            activity::event::{ActivityEvent, ActivityGame},
            common::primitives::Screen,
        },
        test_helpers::{make_app, new_test_db, render_plain},
    };
    use chrono::{Duration, Utc};
    use late_core::test_utils::create_test_user;
    use tokio::sync::broadcast;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "sliding-puzzle-instant-mark").await;
    let rival = create_test_user(&test_db.db, "sliding-puzzle-instant-rival").await;
    let mut app = make_app(test_db.db.clone(), user.id, "sliding-puzzle-instant-token");
    app.resize(80, 24).expect("resize test terminal");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection = crate::app::arcade::state::LobbyCard::Game(
        late_core::models::leaderboard::ArcadeGame::Puzzle(
            late_core::models::leaderboard::DailyPuzzle::SlidingPuzzle,
        ),
    );
    let (activity_tx, activity_rx) = broadcast::channel::<ActivityEvent>(8);
    app.activity_feed_rx = Some(activity_rx);

    let today = Utc::now().date_naive();
    activity_tx
        .send(ActivityEvent::game_won_at(
            rival.id,
            "rival",
            ActivityGame::SlidingPuzzle,
            Some("hard".to_string()),
            Some(90),
            ActivityEvent::occurred_on_utc_date(today),
        ))
        .expect("rival win");
    activity_tx
        .send(ActivityEvent::game_won_at(
            user.id,
            "me",
            ActivityGame::SlidingPuzzle,
            Some("medium".to_string()),
            Some(120),
            ActivityEvent::occurred_on_utc_date(today - Duration::days(1)),
        ))
        .expect("yesterday's win");
    app.tick();
    let untouched = render_plain(&mut app);
    assert!(untouched.contains("✗100✗250✗500"), "{untouched}");

    activity_tx
        .send(ActivityEvent::game_won_at(
            user.id,
            "me",
            ActivityGame::SlidingPuzzle,
            Some("easy".to_string()),
            Some(138),
            ActivityEvent::occurred_on_utc_date(today),
        ))
        .expect("today's win");
    assert!(app.tick(), "a banked daily is a frame worth painting");
    let marked = render_plain(&mut app);
    assert!(marked.contains("✓100✗250✗500"), "{marked}");
    assert!(
        marked.contains("✗100✗250✗500"),
        "the other tiered games stay unmarked: {marked}"
    );
}

/// The lobby card counts today's solvers from the leaderboard snapshot, and
/// `o` opens the roster over the selected daily: tiers hardest first, the
/// names grouped under them, Esc closes it. A solver of another daily is
/// neither counted nor listed.
/// The lobby names the day's rung above the cards and marks its card, so
/// the one board everyone is on today is never a guess.
#[tokio::test]
async fn the_lobby_draws_the_week_and_marks_the_rungs_card() {
    use crate::{
        app::common::primitives::Screen,
        test_helpers::{make_app, new_test_db, render_plain},
    };
    use late_core::{
        models::{daily_rung::rung_for, leaderboard::ArcadeGame},
        test_utils::create_test_user,
    };

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "rung-reader").await;
    let mut app = make_app(test_db.db.clone(), user.id, "rung-reader-token");
    app.resize(120, 40).expect("resize test terminal");
    app.set_screen(Screen::Arcade);

    let today = chrono::Utc::now().date_naive();
    let rung = rung_for(today);
    let lobby = render_plain(&mut app);
    // The week row: today first, then tomorrow, seven badges with
    // tomorrow's heavy, and the rotation sentence in one line under the
    // row. The plain render is one string with no line breaks and no
    // unstyled gap cells, so the checks count glyphs over the whole frame.
    let today_at = lobby.find("today").expect("today");
    let tomorrow_at = lobby.find("tomorrow").expect("tomorrow");
    assert!(today_at < tomorrow_at, "today comes first: {lobby}");
    assert_eq!(lobby.matches("┌───────┐").count(), 6, "{lobby}");
    assert_eq!(lobby.matches("┏━━━━━━━┓").count(), 1, "{lobby}");
    assert!(
        lobby.contains("11 boards, one a day, all new at 00:00 UTC."),
        "{lobby}"
    );
    assert!(lobby.contains("0 ✦"), "today's stars so far: {lobby}");
    assert!(
        lobby.contains("─── Daily Games ───"),
        "the list's head stays in view under the week: {lobby}"
    );
    // The rung's card can sit below the fold from the first card; selecting
    // its game scrolls it into view, whatever day it is.
    let first = app.arcade.game_selection;
    app.arcade.game_selection =
        crate::app::arcade::state::LobbyCard::Game(ArcadeGame::Puzzle(rung.puzzle));
    let lobby = render_plain(&mut app);
    let card = lobby
        .lines()
        .find(|line| line.contains(&format!("[ {} ]", rung.puzzle.title())))
        .expect("the rung's card is in the lobby");
    assert!(
        card.contains("✦ "),
        "the rung's card carries the star: {card}"
    );
    let other_cards = lobby
        .lines()
        .filter(|line| line.contains("[ ") && !line.contains(rung.puzzle.title()))
        .filter(|line| line.contains('✦'))
        .count();
    assert_eq!(other_cards, 0, "only the rung's card is starred: {lobby}");
    app.arcade.game_selection = first;

    // A terminal with the room gets the week as a panel down the right
    // instead, the list keeping its own width.
    app.resize(170, 50).expect("resize test terminal");
    let lobby = render_plain(&mut app);
    assert!(lobby.contains("─── The Week ───"), "{lobby}");
    assert!(lobby.contains("tomorrow · "), "{lobby}");
    assert!(lobby.contains("all new at 00:00 UTC."), "{lobby}");
    // The panel says the rotation in two lines; the one-line sentence is
    // the row's alone.
    assert!(
        !lobby.contains("one a day, all new at 00:00 UTC."),
        "the row is gone once the panel is up: {lobby}"
    );

    // A short terminal drops the week before the list loses its room, and
    // the list's head stays in view: nothing scrolls the first card away.
    app.resize(80, 24).expect("resize test terminal");
    let lobby = render_plain(&mut app);
    assert!(!lobby.contains("┌───────┐"), "no week at 80x24: {lobby}");
    assert!(lobby.contains("─── Daily Games ───"), "{lobby}");
    assert!(
        lobby.contains("Win each daily once per UTC day for chips."),
        "{lobby}"
    );
    app.resize(170, 50).expect("resize test terminal");
    let lobby = render_plain(&mut app);
    // The section header and the two keys, share and rules, are the whole
    // intro: a lobby row carries its game's title and what changes about it,
    // never a standing description (`DESIGN_GUIDE.md` §4.5), so the lobby
    // has to say where the rules went.
    assert!(
        lobby
            .lines()
            .any(|line| line.contains("Share your day card") && line.contains("! Rules")),
        "{lobby}"
    );
    assert!(
        !lobby.contains("Klondike with daily and personal deals"),
        "no per-game description on a lobby row: {lobby}"
    );
}

#[tokio::test]
async fn the_lobby_counts_todays_solvers_and_o_opens_the_roster() {
    use std::{
        collections::{HashMap, HashSet},
        sync::Arc,
    };

    use crate::{
        app::common::primitives::Screen,
        test_helpers::{make_app, new_test_db, render_plain},
    };
    use late_core::{
        models::leaderboard::{
            ArcadeGame, DailyCompletionStatus, DailyPuzzle, DailyStatuses, LeaderboardData,
        },
        test_utils::create_test_user,
    };
    use uuid::Uuid;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "solvers-roster-viewer").await;
    let mut app = make_app(test_db.db.clone(), user.id, "solvers-roster-token");
    app.resize(120, 30).expect("resize test terminal");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection =
        crate::app::arcade::state::LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Sudoku));

    let alice = Uuid::from_u128(0xa11ce);
    let bob = Uuid::from_u128(0xb0b);
    let carol = Uuid::from_u128(0xca401);
    let mut alice_status = DailyCompletionStatus::default();
    alice_status.mark_completed(DailyPuzzle::Sudoku, "hard".to_string());
    alice_status.mark_completed(DailyPuzzle::Sudoku, "easy".to_string());
    let mut bob_status = DailyCompletionStatus::default();
    bob_status.mark_completed(DailyPuzzle::Sudoku, "easy".to_string());
    let mut carol_status = DailyCompletionStatus::default();
    carol_status.mark_completed(DailyPuzzle::Minesweeper, "hard".to_string());
    app.leaderboard = Arc::new(LeaderboardData {
        user_daily_statuses: DailyStatuses::new(
            chrono::Utc::now().date_naive(),
            HashMap::from([
                (alice, alice_status),
                (bob, bob_status),
                (carol, carol_status),
            ]),
            HashSet::new(),
        ),
        ..LeaderboardData::default()
    });
    let names = Arc::new(HashMap::from([
        (alice, "alice-solves".to_string()),
        (bob, "bob-solves".to_string()),
        (carol, "carol-sweeps".to_string()),
    ]));
    app.username_directory = Some(Arc::new(std::sync::Mutex::new(Arc::clone(&names))));
    app.last_username_directory = Some(names);

    let lobby = render_plain(&mut app);
    assert!(lobby.contains("2 solved [o who]"), "{lobby}");
    assert!(
        lobby.contains("1 solved"),
        "minesweeper counts carol: {lobby}"
    );
    assert!(
        !lobby.contains("alice-solves"),
        "names stay off the cards: {lobby}"
    );

    app.handle_input(b"o");
    assert!(app.arcade.solvers_open);
    let roster = render_plain(&mut app);
    assert!(roster.contains("Sudoku · 2 solved today"), "{roster}");
    let hard = roster
        .find("hard · 500 chips · 1 solved")
        .expect("hard tier");
    let medium = roster
        .find("medium · 250 chips · nobody yet")
        .expect("medium tier");
    let easy = roster
        .find("easy · 100 chips · 2 solved")
        .expect("easy tier");
    assert!(hard < medium && medium < easy, "hardest first: {roster}");
    assert!(roster.contains("alice-solves"), "{roster}");
    assert!(roster.contains("bob-solves"), "{roster}");
    assert!(
        !roster.contains("carol-sweeps"),
        "another daily's solver: {roster}"
    );

    // Enter is swallowed while the roster is up: nothing launches behind it.
    app.handle_input(b"\r");
    assert!(!app.arcade.is_playing_game);
    assert!(app.arcade.solvers_open);

    // A lone Esc is held as a possible sequence prefix until the tick
    // times it out, so poll rather than assert on the spot.
    app.handle_input(b"\x1b");
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.arcade.solvers_open {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for esc to close the roster"
        );
        app.tick();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    let closed = render_plain(&mut app);
    assert!(!closed.contains("solved today"), "{closed}");
}

/// The snapshot's marks belong to the UTC day they were read on. A session up
/// across midnight (or one that connects in the minutes before the next
/// refresh) must see today's dailies open, not yesterday's ticks.
#[tokio::test]
async fn yesterdays_marks_do_not_show_on_todays_lobby() {
    use std::{
        collections::{HashMap, HashSet},
        sync::Arc,
    };

    use crate::{
        app::common::primitives::Screen,
        test_helpers::{make_app, new_test_db, render_plain},
    };
    use late_core::{
        models::leaderboard::{
            ArcadeGame, DailyCompletionStatus, DailyPuzzle, DailyStatuses, LeaderboardData,
        },
        test_utils::create_test_user,
    };
    use uuid::Uuid;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "stale-marks-viewer").await;
    let mut app = make_app(test_db.db.clone(), user.id, "stale-marks-token");
    app.resize(120, 30).expect("resize test terminal");
    app.set_screen(Screen::Arcade);
    app.arcade.game_selection =
        crate::app::arcade::state::LobbyCard::Game(ArcadeGame::Puzzle(DailyPuzzle::Sudoku));

    let mut own = DailyCompletionStatus::default();
    own.mark_completed(DailyPuzzle::Sudoku, "easy".to_string());
    let mut other = DailyCompletionStatus::default();
    other.mark_completed(DailyPuzzle::Sudoku, "easy".to_string());
    let statuses = HashMap::from([(user.id, own), (Uuid::from_u128(0xb0b), other)]);
    let today = chrono::Utc::now().date_naive();

    app.leaderboard = Arc::new(LeaderboardData {
        user_daily_statuses: DailyStatuses::new(today, statuses.clone(), HashSet::new()),
        ..LeaderboardData::default()
    });
    let fresh = render_plain(&mut app);
    assert!(fresh.contains("✓100"), "today's own tick: {fresh}");
    assert!(fresh.contains("2 solved"), "{fresh}");

    app.leaderboard = Arc::new(LeaderboardData {
        user_daily_statuses: DailyStatuses::new(
            today - chrono::Duration::days(1),
            statuses,
            HashSet::new(),
        ),
        ..LeaderboardData::default()
    });
    let stale = render_plain(&mut app);
    assert!(!stale.contains("✓100"), "yesterday's tick: {stale}");
    assert!(
        !stale.contains("2 solved") && !stale.contains("1 solved"),
        "yesterday's solvers: {stale}"
    );
}

/// Every game's rules card shows all of itself on a terminal with room for
/// it: the title on top and the close line at the bottom, with the wrapped
/// rules in between. The card is the only place a game's rules are written.
#[tokio::test]
async fn every_rules_card_draws_down_to_its_close_line() {
    use crate::{
        app::{arcade::state::LobbyCard, common::primitives::Screen},
        test_helpers::{make_app, new_test_db, render_plain},
    };
    use late_core::test_utils::create_test_user;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "rules-card-height-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "rules-card-height-token");
    app.resize(120, 50).expect("resize test terminal");
    app.set_screen(Screen::Arcade);

    for game in LobbyCard::all() {
        app.arcade.game_selection = game;
        app.handle_input(b"!");
        let card = render_plain(&mut app);
        let title = match game {
            LobbyCard::Field => crate::app::field::ui::title(app.field.standing_game()),
            LobbyCard::Game(game) => game.title(),
        };
        assert!(card.contains(&format!("{title} Rules")), "{card}");
        assert!(
            card.contains("! / q / Esc closes"),
            "{title}'s card is cut before its close line: {card}"
        );
        app.handle_input(b"!");
    }
}
