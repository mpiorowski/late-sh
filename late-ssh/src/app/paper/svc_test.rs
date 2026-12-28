use std::time::Duration;

use chrono::{TimeZone, Utc};
use late_core::models::chat_message::{ChatMessage, ChatMessageParams};
use late_core::models::chat_room::ChatRoom;
use late_core::models::chat_room_member::ChatRoomMember;
use late_core::models::paper::{PaperRoomEdition, PaperSectionKind, PaperSectionRow};
use late_core::test_utils::create_test_user;

use super::svc::{
    Booth, PAPER_MAX_ATTEMPTS, PAPER_ROOM_LINES, PaperEvent, PaperOutcome, PaperService,
    PaperTrigger, PressOutcome, PrintJob, edition_for, edition_window, outside_prompt, tidy_column,
    yesterday_column,
};
use crate::app::ai::svc::AiService;
use crate::test_helpers::{
    assert_render_not_contains_for, chat_compose_app, make_app, new_test_db, render_plain,
    wait_for_render_contains, wait_for_render_not_contains,
};
use late_core::models::paper::PaperEdition;
use late_core::models::user::User;

#[test]
fn an_edition_covers_the_whole_utc_day_before_it() {
    let now = Utc.with_ymd_and_hms(2026, 9, 3, 15, 30, 0).unwrap();
    let edition = edition_for(now);
    assert_eq!(
        edition,
        chrono::NaiveDate::from_ymd_opt(2026, 9, 3).unwrap()
    );
    let (floor, ceiling) = edition_window(edition);
    assert_eq!(floor, Utc.with_ymd_and_hms(2026, 9, 2, 0, 0, 0).unwrap());
    assert_eq!(ceiling, Utc.with_ymd_and_hms(2026, 9, 3, 0, 0, 0).unwrap());
    // A minute past midnight is already the next edition.
    assert_eq!(
        edition_for(Utc.with_ymd_and_hms(2026, 9, 4, 0, 1, 0).unwrap()),
        chrono::NaiveDate::from_ymd_opt(2026, 9, 4).unwrap()
    );
}

/// YESTERDAY: the radio's stations by listener under their rail labels
/// (a key gone from the catalogue prints as the key), the booth's
/// listeners next to its tracks queued (either alone when the other is
/// none), then a line per shelf with its finishes and its most played game (or
/// the one game that had them all), the doors by their openings with the
/// runs won; the radio, the booth or a shelf with nothing has no line,
/// and a day with nothing is no column.
#[test]
fn yesterday_counts_each_shelf_the_radio_and_the_booth() {
    use late_core::models::door_opening::DoorCard;
    use late_core::models::leaderboard::{DailyPuzzle, DayGame, DayTally, LobbyGame, ScoreGame};
    use late_core::models::radio_listen::StationListeners;
    let tally = |game, plays, won| DayTally { game, plays, won };
    let station = |station: &str, listeners| StationListeners {
        station: station.to_string(),
        listeners,
    };
    let tallies = [
        tally(DayGame::Daily(DailyPuzzle::Sudoku), 39, 39),
        tally(DayGame::Daily(DailyPuzzle::Minesweeper), 61, 61),
        tally(DayGame::Score(ScoreGame::Lateris), 61, 0),
        tally(DayGame::Lobby(LobbyGame::Chess), 1, 1),
        tally(DayGame::Door(DoorCard::Nethack), 5, 1),
        tally(DayGame::Door(DoorCard::Brogue), 4, 0),
    ];
    let stations = [
        station("chillsynth", 14),
        station("rektify", 9),
        station("gone", 1),
    ];
    assert_eq!(
        yesterday_column(
            &tallies,
            &[],
            &stations,
            Booth {
                listeners: 7,
                queued: 17
            }
        )
        .as_deref(),
        Some(
            "Radio: chillsynth 14 listeners, ambient 9, gone 1\n\
             Booth: 7 listeners, 17 tracks queued\n\
             Arcade: 161 games finished, Minesweeper most played\n\
             Lobby: 1 match finished: Chess\n\
             Doors: 9 opened, NetHack 5, Brogue 4, 1 run won"
        )
    );
    assert_eq!(
        yesterday_column(
            &[tally(DayGame::Lobby(LobbyGame::Snooker), 3, 2)],
            &[],
            &[station("nightride", 1)],
            Booth {
                listeners: 1,
                queued: 1
            }
        )
        .as_deref(),
        Some(
            "Radio: nightride 1 listener\nBooth: 1 listener, 1 track queued\nLobby: 3 matches finished, all Snooker"
        )
    );
    assert_eq!(
        yesterday_column(
            &[],
            &[],
            &[],
            Booth {
                listeners: 3,
                queued: 0
            }
        )
        .as_deref(),
        Some("Booth: 3 listeners"),
        "listeners on a day nothing was queued"
    );
    assert_eq!(
        yesterday_column(
            &[],
            &[],
            &[],
            Booth {
                listeners: 0,
                queued: 2
            }
        )
        .as_deref(),
        Some("Booth: 2 tracks queued"),
        "a queue nobody was tuned in to"
    );
    assert_eq!(
        yesterday_column(
            &[tally(DayGame::Door(DoorCard::Dcss), 3, 0)],
            &[],
            &[],
            Booth::default()
        )
        .as_deref(),
        Some("Doors: 3 opened, all DCSS")
    );
    assert_eq!(
        yesterday_column(
            &[tally(DayGame::Door(DoorCard::Zork), 1, 0)],
            &[],
            &[],
            Booth::default()
        )
        .as_deref(),
        Some("Doors: 1 opened, Zork Trilogy")
    );
    assert_eq!(
        yesterday_column(
            &[
                tally(DayGame::Door(DoorCard::Dcss), 0, 1),
                tally(DayGame::Door(DoorCard::Brogue), 0, 2),
            ],
            &[],
            &[],
            Booth::default()
        )
        .as_deref(),
        Some("Doors: 3 runs won"),
        "a run won on a day its door was not opened"
    );
    let busy = [
        tally(DayGame::Door(DoorCard::Lateania), 12, 0),
        tally(DayGame::Door(DoorCard::Nethack), 9, 1),
        tally(DayGame::Door(DoorCard::Dcss), 7, 0),
        tally(DayGame::Door(DoorCard::Brogue), 3, 0),
        tally(DayGame::Door(DoorCard::GreenDragon), 2, 0),
        tally(DayGame::Door(DoorCard::Zork), 5, 0),
        tally(DayGame::Door(DoorCard::Darkroom), 2, 0),
    ];
    assert_eq!(
        yesterday_column(&busy, &[], &[], Booth::default()).as_deref(),
        Some(
            "Doors: 40 opened, Lateania 12, NetHack 9, DCSS 7, Zork Trilogy 5, Brogue 3, others 4, 1 run won"
        ),
        "every card counts, the five most opened by name, the roster's order on a tie, the rest folded"
    );
    assert_eq!(
        yesterday_column(&busy[..6], &[], &[], Booth::default()).as_deref(),
        Some(
            "Doors: 38 opened, Lateania 12, NetHack 9, DCSS 7, Zork Trilogy 5, Brogue 3, Green Dragon 2, 1 run won"
        ),
        "one card past the five is named, not folded"
    );
    assert_eq!(yesterday_column(&[], &[], &[], Booth::default()), None);
}

/// YESTERDAY's Lobby line counts the matches started next to the ones
/// finished, either alone when the other is none, and names the busiest
/// game by the two together, the roster's order on a tie, or the one game
/// that had it all.
#[test]
fn yesterday_counts_the_lobby_by_its_starts_and_finishes() {
    use late_core::models::leaderboard::{DayGame, DayTally, LobbyGame, LobbyStarts};
    let finished = |game, plays| DayTally {
        game: DayGame::Lobby(game),
        plays,
        won: plays,
    };
    let started = |game, started| LobbyStarts { game, started };
    let lobby = |tallies: &[DayTally], starts: &[LobbyStarts]| {
        yesterday_column(tallies, starts, &[], Booth::default())
    };
    assert_eq!(
        lobby(
            &[
                finished(LobbyGame::Chess, 1),
                finished(LobbyGame::Snooker, 2)
            ],
            &[started(LobbyGame::Chess, 3), started(LobbyGame::Reversi, 1)],
        )
        .as_deref(),
        Some("Lobby: 4 matches started, 3 finished, Chess most played"),
        "chess: three started and one finished outweighs snooker's two finishes"
    );
    assert_eq!(
        lobby(&[], &[started(LobbyGame::Backgammon, 1)]).as_deref(),
        Some("Lobby: 1 match started: Backgammon")
    );
    assert_eq!(
        lobby(&[], &[started(LobbyGame::Chess, 2)]).as_deref(),
        Some("Lobby: 2 matches started, all Chess"),
        "a day of starts and no finishes still has its line"
    );
    assert_eq!(
        lobby(
            &[finished(LobbyGame::Snooker, 1)],
            &[started(LobbyGame::Chess, 1)]
        )
        .as_deref(),
        Some("Lobby: 1 match started, 1 finished, Chess most played"),
        "a tie goes to the roster's order"
    );
}

#[test]
fn a_column_is_tidied_to_plain_bullets_under_the_cap() {
    let raw = "Here is the column:\n```\n* **alice** shipped the thing\n\n- bob argued about tabs, again\n• carol asked a question\n-dave left\n- extra one\n- extra two\n```\n";
    assert_eq!(
        tidy_column(raw, PAPER_ROOM_LINES).as_deref(),
        Some(
            "- Here is the column:\n- alice shipped the thing\n- bob argued about tabs, again\n- carol asked a question\n- dave left"
        )
    );
    assert_eq!(tidy_column("   \n\n", 5), None);
    assert_eq!(tidy_column("- one\n- two", 1).as_deref(), Some("- one"));
}

async fn wait_event(rx: &mut tokio::sync::broadcast::Receiver<PaperEvent>) -> PaperEvent {
    tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("paper event in time")
        .expect("paper event")
}

/// The next newsstand answer as `(user, trigger, outcome)`; a press event
/// here is a test bug.
async fn wait_open(
    rx: &mut tokio::sync::broadcast::Receiver<PaperEvent>,
) -> (uuid::Uuid, PaperTrigger, PaperOutcome) {
    match wait_event(rx).await {
        PaperEvent::Open {
            user_id,
            trigger,
            outcome,
        } => (user_id, trigger, outcome),
        PaperEvent::Press { .. } => panic!("expected a newsstand answer"),
    }
}

async fn wait_press(rx: &mut tokio::sync::broadcast::Receiver<PaperEvent>) -> PressOutcome {
    match wait_event(rx).await {
        PaperEvent::Press { outcome, .. } => outcome,
        PaperEvent::Open { .. } => panic!("expected a press answer"),
    }
}

async fn seed_lounge_page(db: &late_core::db::Db, text: &str) -> ChatRoom {
    seed_lounge_page_for(db, edition_for(Utc::now()), text).await
}

async fn seed_lounge_page_for(
    db: &late_core::db::Db,
    edition: chrono::NaiveDate,
    text: &str,
) -> ChatRoom {
    let client = db.get().await.expect("db client");
    let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
    assert!(
        PaperRoomEdition::claim_printing(
            &client,
            lounge.id,
            edition,
            12,
            4,
            Utc::now(),
            PAPER_MAX_ATTEMPTS
        )
        .await
        .expect("claim")
    );
    PaperRoomEdition::finish(&client, lounge.id, edition, Some(text))
        .await
        .expect("finish");
    lounge
}

/// One `#announcements` post by `author`, stamped inside today's edition
/// window (yesterday, UTC), as the operator would have written it.
async fn post_announcement(db: &late_core::db::Db, author: uuid::Uuid, body: &str) {
    post_announcement_for(db, author, edition_for(Utc::now()), body).await
}

/// The same post, stamped inside `edition`'s window instead.
async fn post_announcement_for(
    db: &late_core::db::Db,
    author: uuid::Uuid,
    edition: chrono::NaiveDate,
    body: &str,
) {
    let client = db.get().await.expect("db client");
    let room = ChatRoom::find_non_dm_by_slug(&client, "announcements")
        .await
        .expect("find announcements")
        .expect("announcements room");
    let message = ChatMessage::create(
        &client,
        ChatMessageParams {
            room_id: room.id,
            user_id: author,
            body: body.to_string(),
        },
    )
    .await
    .expect("announcement");
    let (floor, _) = edition_window(edition);
    client
        .execute(
            "UPDATE chat_messages SET created = $2 WHERE id = $1",
            &[&message.id, &(floor + chrono::Duration::hours(9))],
        )
        .await
        .expect("backdate announcement");
}

#[tokio::test]
async fn the_newsstand_answers_empty_and_ready_and_claims_the_login_pop_once() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paper-reader").await;

    // Nothing printed: empty, and no login claim spent. Reading needs no
    // AI: the rows are the paper. Printing does.
    let service = PaperService::new(test_db.db.clone(), AiService::new(false, None));
    let mut rx = service.subscribe();
    service.request_print(user.id, PrintJob::Today);
    assert!(matches!(
        wait_press(&mut rx).await,
        PressOutcome::Unavailable
    ));
    service.request(user.id, PaperTrigger::Login);
    let (_, trigger, outcome) = wait_open(&mut rx).await;
    assert_eq!(trigger, PaperTrigger::Login);
    assert!(matches!(outcome, PaperOutcome::Empty));

    // One announcement and no column is still a paper: the post prints
    // whole, with no threshold and no press behind it. `/paper` answers
    // at once. The login pop waits until the sweeper has left rows, so a
    // reader in just after midnight does not spend the day's stamp on a
    // paper whose columns are still coming.
    let operator = create_test_user(&test_db.db, "paper-operator").await;
    post_announcement(&test_db.db, operator.id, "maintenance tonight at 22:00 UTC").await;
    let early = create_test_user(&test_db.db, "paper-early-bird").await;
    service.request(early.id, PaperTrigger::Login);
    let (_, _, outcome) = wait_open(&mut rx).await;
    assert!(
        matches!(outcome, PaperOutcome::Empty),
        "an unswept edition must not pop on an announcement alone, got {outcome:?}"
    );
    service.request(user.id, PaperTrigger::Command);
    let (_, _, outcome) = wait_open(&mut rx).await;
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected a paper with the announcement, got {outcome:?}");
    };
    assert!(issue.edition.rooms.is_empty());
    assert_eq!(
        issue
            .announcements
            .iter()
            .map(|post| (post.author.as_str(), post.body.as_str()))
            .collect::<Vec<_>>(),
        vec![("paper-operator", "maintenance tonight at 22:00 UTC")]
    );
    // The sweeper settles a section as quiet: rows exist, nothing is
    // ready, and the announcement alone now pops at login, once.
    {
        let client = test_db.db.get().await.expect("db client");
        let today = edition_for(Utc::now());
        assert!(
            PaperSectionRow::claim_printing(
                &client,
                today,
                PaperSectionKind::Reading,
                Utc::now(),
                PAPER_MAX_ATTEMPTS
            )
            .await
            .expect("claim reading")
        );
        PaperSectionRow::finish(&client, today, PaperSectionKind::Reading, None)
            .await
            .expect("settle reading quiet");
    }
    service.request(early.id, PaperTrigger::Login);
    let (_, _, outcome) = wait_open(&mut rx).await;
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected the announcement to pop over a swept edition, got {outcome:?}");
    };
    assert!(!issue.edition.has_print());
    assert_eq!(issue.announcements.len(), 1);
    service.request(early.id, PaperTrigger::Login);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), rx.recv())
            .await
            .is_err(),
        "the announcement-only pop spends the stamp like any other"
    );

    // A printed page: the login pop is won once per account per edition,
    // the command reopens it for free every time.
    let lounge = seed_lounge_page(&test_db.db, "- someone said something").await;
    service.request(user.id, PaperTrigger::Login);
    let (_, _, outcome) = wait_open(&mut rx).await;
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected a ready paper, got {outcome:?}");
    };
    assert_eq!(issue.edition.rooms.len(), 1);
    assert_eq!(issue.edition.rooms[0].room_id, lounge.id);
    assert_eq!(
        issue.edition.rooms[0].text.as_deref(),
        Some("- someone said something")
    );
    assert_eq!(issue.announcements.len(), 1);

    // Second device, same day: nothing arrives for the login trigger.
    service.request(user.id, PaperTrigger::Login);
    service.request(user.id, PaperTrigger::Command);
    let (_, trigger, outcome) = wait_open(&mut rx).await;
    assert_eq!(trigger, PaperTrigger::Command);
    assert!(matches!(outcome, PaperOutcome::Ready(..)));
    assert!(
        tokio::time::timeout(Duration::from_millis(300), rx.recv())
            .await
            .is_err(),
        "a lost login claim must send nothing"
    );

    // Another account is its own claim.
    let other = create_test_user(&test_db.db, "paper-other").await;
    service.request(other.id, PaperTrigger::Login);
    let (user_id, _, outcome) = wait_open(&mut rx).await;
    assert_eq!(user_id, other.id);
    assert!(matches!(outcome, PaperOutcome::Ready(..)));

    // `/paper reset` drops the rows and the caller's stamp: the edition
    // reads empty again and the login pop can be won again.
    service.request_reset(user.id);
    assert!(matches!(wait_press(&mut rx).await, PressOutcome::Reset));
    {
        let client = test_db.db.get().await.expect("db client");
        let edition = PaperEdition::load(&client, edition_for(Utc::now()))
            .await
            .expect("load");
        assert!(edition.rooms.is_empty() && edition.sections.is_empty());
    }
    seed_lounge_page(&test_db.db, "- printed again").await;
    service.request(user.id, PaperTrigger::Login);
    let (_, trigger, outcome) = wait_open(&mut rx).await;
    assert_eq!(trigger, PaperTrigger::Login);
    assert!(matches!(outcome, PaperOutcome::Ready(..)));

    // The newsstand sells today's edition and nothing else: rows dated
    // tomorrow (there should be none; a preview never writes any) are
    // neither shown by `/paper` nor popped at login.
    let today = edition_for(Utc::now());
    seed_lounge_page_for(&test_db.db, today + chrono::Duration::days(1), "- tomorrow").await;
    service.request(user.id, PaperTrigger::Command);
    let (_, _, outcome) = wait_open(&mut rx).await;
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected today's paper, got {outcome:?}");
    };
    assert_eq!(issue.edition.edition, today);
    assert_eq!(
        issue.edition.rooms[0].text.as_deref(),
        Some("- printed again")
    );
    service.request(other.id, PaperTrigger::Login);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), rx.recv())
            .await
            .is_err(),
        "today's pop was already spent and tomorrow's rows must not pop"
    );

    // A preview needs the press (a configured AI service), which the test
    // harness does not have, so it is unavailable here rather than a
    // model call; the in-memory layout itself is `preview_edition`.
    service.request_print(user.id, PrintJob::Preview);
    assert!(matches!(
        wait_press(&mut rx).await,
        PressOutcome::Unavailable
    ));
}

#[tokio::test]
async fn a_dated_request_reads_only_what_the_press_already_printed() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paper-archivist").await;
    let operator = create_test_user(&test_db.db, "paper-operator").await;
    let service = PaperService::new(test_db.db.clone(), AiService::new(false, None));
    let mut rx = service.subscribe();
    let today = edition_for(Utc::now());

    // Tomorrow's paper does not exist yet.
    let tomorrow = today + chrono::Duration::days(1);
    service.request_edition(user.id, tomorrow);
    let (_, trigger, outcome) = wait_open(&mut rx).await;
    assert_eq!(trigger, PaperTrigger::Command);
    assert!(
        matches!(outcome, PaperOutcome::NotPrinted(day) if day == tomorrow),
        "a future edition is not printed, got {outcome:?}"
    );

    // The operator posted that day but the sweeper never reached it: an
    // announcement alone is not a back issue.
    let unswept = today - chrono::Duration::days(5);
    post_announcement_for(&test_db.db, operator.id, unswept, "posted, never swept").await;
    service.request_edition(user.id, unswept);
    let (_, _, outcome) = wait_open(&mut rx).await;
    assert!(
        matches!(outcome, PaperOutcome::NotPrinted(day) if day == unswept),
        "an unswept day must not open on an announcement alone, got {outcome:?}"
    );

    // Swept, every page quiet, and nothing from the operator: no paper.
    let quiet = today - chrono::Duration::days(7);
    {
        let client = test_db.db.get().await.expect("db client");
        assert!(
            PaperSectionRow::claim_printing(
                &client,
                quiet,
                PaperSectionKind::Reading,
                Utc::now(),
                PAPER_MAX_ATTEMPTS
            )
            .await
            .expect("claim reading")
        );
        PaperSectionRow::finish(&client, quiet, PaperSectionKind::Reading, None)
            .await
            .expect("settle reading quiet");
    }
    service.request_edition(user.id, quiet);
    let (_, _, outcome) = wait_open(&mut rx).await;
    assert!(
        matches!(outcome, PaperOutcome::NotPrinted(day) if day == quiet),
        "a swept day with no print and no announcement is not a paper, got {outcome:?}"
    );

    // A printed back issue opens with that day's column and announcement.
    // NEW WORK stays off it (the shelf only knows what is open today), and
    // reading it spends no login stamp.
    let printed = today - chrono::Duration::days(3);
    let lounge = seed_lounge_page_for(&test_db.db, printed, "- three days ago").await;
    post_announcement_for(&test_db.db, operator.id, printed, "back issue notice").await;
    service.request_edition(user.id, printed);
    let (user_id, _, outcome) = wait_open(&mut rx).await;
    assert_eq!(user_id, user.id);
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected the printed back issue, got {outcome:?}");
    };
    assert_eq!(issue.edition.edition, printed);
    assert_eq!(
        issue
            .edition
            .rooms
            .iter()
            .map(|room| (room.room_id, room.text.as_deref()))
            .collect::<Vec<_>>(),
        vec![(lounge.id, Some("- three days ago"))]
    );
    assert_eq!(
        issue
            .announcements
            .iter()
            .map(|post| (post.author.as_str(), post.body.as_str()))
            .collect::<Vec<_>>(),
        vec![("paper-operator", "back issue notice")]
    );
    assert!(
        issue.work.is_none(),
        "a back issue carries no NEW WORK, got {:?}",
        issue.work
    );
    let client = test_db.db.get().await.expect("db client");
    let reader = User::get(&client, user.id)
        .await
        .expect("load reader")
        .expect("reader");
    assert_eq!(reader.settings.get("paper_shown_on"), None);
}

#[tokio::test]
async fn an_issue_names_the_nearest_printed_editions_on_either_side() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paper-leafer").await;
    let service = PaperService::new(test_db.db.clone(), AiService::new(false, None));
    let mut rx = service.subscribe();
    let today = edition_for(Utc::now());
    let older = today - chrono::Duration::days(4);
    seed_lounge_page(&test_db.db, "- today's column").await;
    seed_lounge_page_for(&test_db.db, older, "- four days back").await;

    // The days between were never printed, so the neighbour is four back.
    service.request(user.id, PaperTrigger::Command);
    let (_, _, outcome) = wait_open(&mut rx).await;
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected today's edition, got {outcome:?}");
    };
    assert_eq!((issue.earlier, issue.later), (Some(older), None));

    // Leafing back is its own trigger and reads the back issue as dated.
    service.request_browse(user.id, older);
    let (user_id, trigger, outcome) = wait_open(&mut rx).await;
    assert_eq!((user_id, trigger), (user.id, PaperTrigger::Browse));
    let PaperOutcome::Ready(issue) = outcome else {
        panic!("expected the older edition, got {outcome:?}");
    };
    assert_eq!(issue.edition.edition, older);
    assert_eq!((issue.earlier, issue.later), (None, Some(today)));
    assert!(issue.work.is_none(), "a back issue carries no NEW WORK");
}

#[tokio::test]
async fn arrows_in_the_paper_leaf_through_the_printed_editions() {
    let (test_db, mut app) = chat_compose_app("paper-arrows").await;
    let today = edition_for(Utc::now());
    let older = today - chrono::Duration::days(2);
    seed_lounge_page(&test_db.db, "- the lounge talked about lunch").await;
    seed_lounge_page_for(&test_db.db, older, "- the lounge talked about dinner").await;
    let title = |day: chrono::NaiveDate| format!("The Late Edition · {}", day.format("%a %b %-d"));

    app.handle_input(b"/paper\r");
    wait_for_render_contains(&mut app, "the lounge talked about lunch").await;
    let frame = render_plain(&mut app);
    assert!(
        frame.contains(&format!("← {}", older.format("%b %-d"))),
        "{frame}"
    );
    assert!(
        !frame.contains(" →"),
        "nothing is newer than today: {frame}"
    );

    app.handle_input(b"\x1b[D");
    wait_for_render_contains(&mut app, "the lounge talked about dinner").await;
    let frame = render_plain(&mut app);
    assert!(frame.contains(&title(older)), "{frame}");
    assert!(
        frame.contains(&format!("{} →", today.format("%b %-d"))),
        "{frame}"
    );
    assert!(!frame.contains("← "), "nothing is older: {frame}");

    // At the first edition, a step back has nowhere to go.
    app.handle_input(b"h");
    assert_render_not_contains_for(&mut app, &title(today), Duration::from_millis(300)).await;
    assert!(render_plain(&mut app).contains(&title(older)));

    app.handle_input(b"l");
    wait_for_render_contains(&mut app, "the lounge talked about lunch").await;
    assert!(render_plain(&mut app).contains(&title(today)));

    // A step still in flight when the paper closes is dropped.
    app.handle_input(b"\x1b[D");
    app.handle_input(b"q");
    assert_render_not_contains_for(&mut app, "The Late Edition", Duration::from_millis(400)).await;
}

#[tokio::test]
async fn the_login_pop_opens_once_after_the_splash_and_esc_closes_it() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paper-login").await;
    let operator = create_test_user(&test_db.db, "paper-login-operator").await;
    seed_lounge_page(&test_db.db, "- alice fixed the build, bob broke it again").await;
    post_announcement(
        &test_db.db,
        operator.id,
        "the presses move to a new box tonight",
    )
    .await;

    {
        let client = test_db.db.get().await.expect("db client");
        let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
        ChatRoomMember::join(&client, lounge.id, user.id)
            .await
            .expect("join lounge");
    }
    let mut app = make_app(test_db.db.clone(), user.id, "paper-login-token");
    app.skip_splash_for_tests();
    // Rooms must be in before the paper lays out, or lounge would read as
    // a room the viewer is not in.
    wait_for_render_contains(&mut app, "lounge").await;
    // The test harness builds sessions with the tweak off; arm it by hand.
    app.paper.login_pop_pending = true;

    wait_for_render_contains(&mut app, "The Late Edition").await;
    let frame = render_plain(&mut app);
    // The operator's post comes first and as written, above the columns.
    let announcements = frame.find("ANNOUNCEMENTS").expect("announcements heading");
    let announced = frame
        .find("the presses move to a new box tonight")
        .expect("the announcement");
    let your_rooms = frame.find("YOUR ROOMS").expect("your rooms heading");
    assert!(
        announcements < announced && announced < your_rooms,
        "{frame}"
    );
    assert!(frame.contains("@paper-login-operator · 09:00"), "{frame}");
    assert!(frame.contains("#lounge · 12 messages"), "{frame}");
    assert!(
        frame.contains("- alice fixed the build, bob broke it again"),
        "{frame}"
    );

    app.handle_input(b"\x1b");
    wait_for_render_not_contains(&mut app, "The Late Edition").await;

    // The account's pop for this edition is spent: arming it again on a
    // second device pops nothing.
    app.paper.login_pop_pending = true;
    assert_render_not_contains_for(&mut app, "The Late Edition", Duration::from_millis(400)).await;
}

#[tokio::test]
async fn slash_paper_reopens_the_edition_and_a_non_admin_cannot_run_the_press() {
    let (test_db, mut app) = chat_compose_app("paper-cmd").await;
    seed_lounge_page(&test_db.db, "- the lounge talked about lunch").await;

    app.handle_input(b"/paper\r");
    wait_for_render_contains(&mut app, "the lounge talked about lunch").await;
    app.handle_input(b"q");
    wait_for_render_not_contains(&mut app, "The Late Edition").await;

    app.handle_input(b"i");
    app.handle_input(b"/paper print\r");
    wait_for_render_contains(&mut app, "Only admins can touch the presses").await;
}

#[tokio::test]
async fn a_newcomers_tour_ends_on_the_box_and_the_paper_does_not_pop() {
    use crate::app::arcade::netwalk::state::{self as netwalk, LENT_DIFFICULTY};
    use crate::app::clubhouse::state::Tutorial;
    use crate::app::common::primitives::Screen;

    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "paper-newcomer").await;
    seed_lounge_page(&test_db.db, "- the regulars argued about editors").await;
    {
        let client = test_db.db.get().await.expect("db client");
        let lounge = ChatRoom::ensure_lounge(&client).await.expect("lounge");
        ChatRoomMember::join(&client, lounge.id, user.id)
            .await
            .expect("join lounge");
    }

    let mut app = make_app(test_db.db.clone(), user.id, "paper-newcomer-token");
    app.skip_splash_for_tests();
    wait_for_render_contains(&mut app, "lounge").await;
    // A first-ever session: land in the tavern with the walkthrough pending,
    // and the paper armed like any other login.
    app.set_screen(Screen::Clubhouse);
    app.clubhouse.tutorial = Tutorial::Pending;
    app.paper.login_pop_pending = true;
    assert_render_not_contains_for(&mut app, "The Late Edition", Duration::from_millis(300)).await;
    app.clubhouse
        .enter_screen(crate::app::presence::svc::now_ms());
    assert_eq!(app.clubhouse.tutorial, Tutorial::Welcome);

    // Nothing pops while the tour holds the keys, however long it takes:
    // Enter walks the stops to the board (at the table it strikes the
    // break first, or walks on where the table does not fit), and the
    // board waits on its solve.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while app.clubhouse.tutorial != Tutorial::VisitBoard {
        assert!(
            tokio::time::Instant::now() < deadline,
            "tour did not reach the board: {:?}",
            app.clubhouse.tutorial
        );
        app.handle_input(b"\r");
        let frame = render_plain(&mut app);
        assert!(!frame.contains("The Late Edition"), "{frame}");
    }
    assert_render_not_contains_for(&mut app, "The Late Edition", Duration::from_millis(300)).await;

    // Solved (the board set to its own network), Enter reaches the week
    // stop, still inside the opening; the Enter after it is the last step,
    // and the box that asks what next takes the paper's place that day.
    let solution = netwalk::generate(
        LENT_DIFFICULTY,
        netwalk::daily_seed(chrono::Utc::now().date_naive(), LENT_DIFFICULTY),
    )
    .solution;
    app.netwalk_state
        .set_board_for_test(LENT_DIFFICULTY, solution, 1);
    app.handle_input(b"\r");
    assert_eq!(app.clubhouse.tutorial, Tutorial::VisitWeek);
    let frame = render_plain(&mut app);
    assert!(!frame.contains("The Late Edition"), "{frame}");
    app.handle_input(b"\r");
    assert_eq!(app.clubhouse.tutorial, Tutorial::Done);
    wait_for_render_contains(&mut app, "what next?").await;
    app.handle_input(b"\r");
    assert!(app.clubhouse.whats_next.is_none());
    assert_render_not_contains_for(&mut app, "The Late Edition", Duration::from_millis(300)).await;
}

#[test]
fn the_outside_prompt_carries_the_date_and_the_earlier_editions() {
    let edition = chrono::NaiveDate::from_ymd_opt(2026, 9, 4).unwrap();
    let bare = outside_prompt(edition, &[]);
    assert!(
        bare.starts_with("Today is Friday, September 4 2026."),
        "{bare}"
    );
    assert!(!bare.contains("Already covered"), "{bare}");
    assert!(bare.ends_with("Output ONLY the lines."), "{bare}");

    let covered = vec![
        (
            edition.pred_opt().unwrap(),
            "- a kernel shipped".to_string(),
        ),
        (
            edition - chrono::Duration::days(3),
            "- an outage\n- a ruling".to_string(),
        ),
    ];
    let remembered = outside_prompt(edition, &covered);
    assert!(
        remembered.contains(
            "Already covered in earlier editions, do not repeat:\n[2026-09-03]\n- a kernel shipped\n[2026-09-01]\n- an outage\n- a ruling\n"
        ),
        "{remembered}"
    );
}
