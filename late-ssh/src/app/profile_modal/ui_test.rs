//! The profile modal drawn for real: a user with a bio, a ledger, and a
//! gift, rendered into a test terminal at two sizes. One layout, so the
//! same sections must appear at both, in the same order; the narrow one
//! scrolls, and `/chips` lands on the ledger.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use late_core::models::chips::{ChipMove, UserChips};
use late_core::models::showcase::{Showcase, ShowcaseParams};
use late_core::test_utils::create_test_user;
use ratatui::{Terminal, backend::TestBackend};
use tokio::time::{Duration, timeout};
use uuid::Uuid;

use crate::app::profile::svc::ProfileService;
use crate::test_helpers::new_test_db;

use super::state::ProfileModalState;
use super::ui::draw;

struct Fixture {
    _test_db: late_core::test_utils::TestDb,
    state: ProfileModalState,
    user_id: Uuid,
}

/// A user with the stipend, a dozen earned rows, one gift received, and a
/// showcase, with the modal open on them and the snapshot already drained.
async fn fixture(slug: &str) -> Fixture {
    let test_db = new_test_db().await;
    let db = test_db.db.clone();
    let client = db.get().await.expect("db client");
    let user = create_test_user(&db, &format!("{slug}-viewed")).await;
    let friend = create_test_user(&db, &format!("{slug}-friend")).await;

    UserChips::ensure(&client, user.id).await.expect("chips");
    // A dozen earned rows: enough ledger that the chips section is taller
    // than a short terminal, so the `/chips` jump has somewhere to go.
    for index in 0..12 {
        UserChips::apply(
            &**client,
            user.id,
            ChipMove::QuestReward,
            500,
            &format!("assignment-{index}"),
        )
        .await
        .expect("quest")
        .expect("credited");
    }
    Showcase::create_by_user_id(
        &client,
        user.id,
        ShowcaseParams {
            user_id: user.id,
            title: "Terminal garden".to_string(),
            url: "https://example.com/garden".to_string(),
            description: "A project.".to_string(),
            tags: Vec::new(),
        },
    )
    .await
    .expect("showcase");
    drop(client);
    {
        let mut client = db.get().await.expect("db client");
        let tx = client.transaction().await.expect("tx");
        UserChips::transfer_gift(&tx, friend.id, user.id, 300)
            .await
            .expect("gift")
            .expect("affordable");
        tx.commit().await.expect("commit");
    }

    let profile_service = ProfileService::new(db.clone(), Arc::new(Mutex::new(HashMap::new())));
    let mut snapshot_rx = profile_service.subscribe_snapshot(user.id);
    // Somebody else looking: the viewer is never the viewed user here.
    let mut state = ProfileModalState::new(profile_service, Uuid::nil());
    state.open(user.id, user.username.clone());
    timeout(Duration::from_secs(5), async {
        loop {
            snapshot_rx.changed().await.expect("watch open");
            if snapshot_rx.borrow().profile.is_some() {
                break;
            }
        }
    })
    .await
    .expect("profile snapshot");
    assert!(state.tick(), "the open modal drains the snapshot");

    Fixture {
        _test_db: test_db,
        state,
        user_id: user.id,
    }
}

/// The modal drawn for a session whose user is a standing runner, or not.
fn render(
    state: &ProfileModalState,
    viewer_is_runner: bool,
    width: u16,
    height: u16,
) -> Vec<String> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| draw(frame, frame.area(), state, viewer_is_runner, 0))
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

fn row_of(lines: &[String], needle: &str) -> Option<usize> {
    lines.iter().position(|line| line.contains(needle))
}

#[tokio::test]
async fn a_wide_terminal_shows_every_section_in_order() {
    let fixture = fixture("wide").await;
    let lines = render(&fixture.state, true, 130, 60);
    let text = lines.join("\n");

    // late.fetch: a heading over the grid naming the facts.
    let heading = row_of(&lines, "late.fetch ─").expect("late.fetch heading");
    // The name is the modal's title and nothing else: not repeated in the grid.
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("wide-viewed"))
            .count(),
        1,
        "{text}"
    );
    let name = row_of(&lines, "country   ").expect("first grid row");
    assert!(heading < name, "{text}");
    for key in [
        "country", "chips", "created", "member", "ide", "os", "terminal", "theme", "langs",
    ] {
        assert!(
            row_of(&lines, &format!("{key:<10}")).is_some(),
            "{key} missing from the late.fetch grid:\n{text}"
        );
    }
    let chips_fact = &lines[row_of(&lines, "chips     ").unwrap()];
    assert!(
        chips_fact.contains("7,300") && !chips_fact.contains("this month"),
        "the chips fact is the balance alone:\n{text}"
    );

    // Then the sections, in the order the design fixes.
    let bio = row_of(&lines, "bio ─").expect("bio heading");
    let showcases = row_of(&lines, "showcases (1) ─").expect("showcases heading");
    let bonsai = row_of(&lines, "bonsai ─").expect("bonsai heading");
    let chips = row_of(&lines, "chips ─").expect("chips heading");
    assert!(
        name < bio && bio < showcases && showcases < bonsai && bonsai < chips,
        "late.fetch, bio, showcases, bonsai, chips:\n{text}"
    );
    assert!(
        lines[bio + 1].contains("Not set"),
        "an empty bio says so under its heading:\n{text}"
    );

    // The ledger: newest first, the gift naming its sender, the stipend last.
    let gift = row_of(&lines, "gift received").expect("gift row");
    let quest = row_of(&lines, "quest reward").expect("quest row");
    let stipend = row_of(&lines, "starting chips").expect("stipend row");
    assert!(gift < quest && quest < stipend, "newest first:\n{text}");
    assert!(lines[gift].contains("from @wide-friend"), "{}", lines[gift]);
    assert!(lines[gift].contains("+300") && lines[quest].contains("+500"));

    // The summary agrees with the board rule: the quests count, the gift
    // and the stipend do not. 1,000 stipend + 12 x 500 quests + 300 gift,
    // and the net is all of it.
    let summary = row_of(&lines, "balance 7,300").expect("balance");
    assert!(
        lines[summary].contains("this month +6,000  ·  net +7,300"),
        "{}",
        lines[summary]
    );
}

/// The modal open on `user_id` for a session of `viewer`, the runner on
/// the snapshot.
async fn open_runner(db: &late_core::db::Db, user_id: Uuid, viewer: Uuid) -> ProfileModalState {
    let profile_service = ProfileService::new(db.clone(), Arc::new(Mutex::new(HashMap::new())));
    let mut snapshot_rx = profile_service.subscribe_snapshot(user_id);
    let mut state = ProfileModalState::new(profile_service, viewer);
    state.open(user_id, "runner-viewed".to_string());
    timeout(Duration::from_secs(5), async {
        loop {
            snapshot_rx.changed().await.expect("watch open");
            if snapshot_rx.borrow().runner.is_some() {
                break;
            }
        }
    })
    .await
    .expect("runner snapshot");
    assert!(state.tick());
    state
}

/// A standing runner's profile grows a runner column beside the late.fetch
/// grid for any runner looking: its own heading on the grid's heading row
/// carrying the badge, the face at the top left and the poster beside it,
/// no frame anywhere. No poster is the test card, and its owner reads
/// where posters are made. The rest of the sheet stays on the street. A
/// narrow body keeps the column on the right and wraps the grid beside it,
/// each key over its value. A civilian sees nothing of it until a poster
/// with ink hangs, and then the poster alone: no face, no badge.
#[tokio::test]
async fn a_runners_profile_hangs_the_face_and_the_poster() {
    use crate::app::deadchannel::poster::state::blank;
    use crate::app::deadchannel::runner::state::Look;
    use dartboard_core::{Pos, RgbColor};
    use late_core::models::deadchannel_runner::DeadchannelRunner;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    const HINT: &str = "PRINTS, west end, past the tailor.";
    // The test card's cells in a row: the poster's 32 columns, which start
    // past the face and its gap under the column's heading.
    let bars = |lines: &[String], heading: usize, row: usize| {
        let at = &lines[heading][..lines[heading].find("runner ").expect("the heading")];
        let poster = at.chars().count() + 7;
        lines[row]
            .chars()
            .skip(poster)
            .take(32)
            .filter(|ch| "█░▒▓".contains(*ch))
            .count()
    };

    let fixture = fixture("runner").await;
    let lines = render(&fixture.state, true, 130, 60);
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("runner ") && line.contains("1 ─")),
        "no runner column without a runner:\n{}",
        lines.join("\n")
    );

    // The viewed user joins the row: the next open of their profile
    // carries the runner, to any runner.
    let db = fixture._test_db.db.clone();
    let client = db.get().await.expect("db client");
    let mut rng = StdRng::seed_from_u64(7);
    let look = Look::random(1, &mut rng);
    DeadchannelRunner::ensure_for_user(&client, fixture.user_id, &look.to_json())
        .await
        .expect("runner row");
    let state = open_runner(&db, fixture.user_id, Uuid::nil()).await;

    // A viewer who is no runner sees no column, not even the test card:
    // the wire stays a secret from outside the door.
    let lines = render(&state, false, 130, 60);
    assert!(
        row_of(&lines, &format!("runner {}1 ─", look.mark)).is_none()
            && row_of(&lines, "poster ─").is_none(),
        "no column for a civilian viewer:\n{}",
        lines.join("\n")
    );
    assert!(row_of(&lines, "late.fetch ─").is_some());

    // Wide: the runner's heading shares the late.fetch heading's row, the
    // face and the test card run beside the grid, all of it above the bio.
    let lines = render(&state, true, 130, 60);
    let text = lines.join("\n");
    let heading = row_of(&lines, &format!("runner {}1 ─", look.mark)).expect("runner heading");
    assert!(
        lines[heading].contains("late.fetch ─"),
        "one row, two headings:\n{text}"
    );
    assert!(
        lines[heading + 1].contains("country   "),
        "beside the grid:\n{text}"
    );
    let face = look.rows().map(|worn| worn.piece.row);
    for (offset, row) in face.iter().enumerate() {
        assert!(
            lines[heading + 1 + offset].contains(&format!("{row}  ")),
            "the face, row {offset}:\n{text}"
        );
    }
    for offset in 1..=12 {
        assert_eq!(
            bars(&lines, heading, heading + offset),
            32,
            "the test card:\n{text}"
        );
    }
    assert!(
        heading + 12 < row_of(&lines, "bio ─").expect("bio heading"),
        "the runner, then bio:\n{text}"
    );
    for gone in [
        "signal  ", "exp     ", "bits    ", "weapon  ", "armor   ", "glyphs  ",
    ] {
        assert!(
            row_of(&lines, gone).is_none(),
            "{gone} left the profile:\n{text}"
        );
    }
    assert!(
        row_of(&lines, HINT).is_none(),
        "the hint is the owner's:\n{text}"
    );

    // The owner reads where a poster is made, under the card.
    // The modal centers on its height, so each render finds its heading.
    let state = open_runner(&db, fixture.user_id, fixture.user_id).await;
    let lines = render(&state, true, 130, 60);
    let heading = row_of(&lines, &format!("runner {}1 ─", look.mark)).expect("runner heading");
    assert_eq!(
        row_of(&lines, HINT),
        Some(heading + 13),
        "{}",
        lines.join("\n")
    );

    // A poster hangs instead of the card, and the hint goes.
    let mut poster = blank();
    for (x, ch) in "HELLO".chars().enumerate() {
        poster.put_glyph_colored(Pos { x, y: 0 }, ch, RgbColor::new(255, 110, 64));
    }
    DeadchannelRunner::store_poster(
        &client,
        fixture.user_id,
        &serde_json::to_value(&poster).expect("poster json"),
    )
    .await
    .expect("store poster");
    let state = open_runner(&db, fixture.user_id, fixture.user_id).await;
    let lines = render(&state, true, 130, 60);
    let text = lines.join("\n");
    let heading = row_of(&lines, &format!("runner {}1 ─", look.mark)).expect("runner heading");
    assert!(
        lines[heading + 1].contains(&format!("{}  HELLO", face[0])),
        "the poster beside the face:\n{text}"
    );
    assert_eq!(bars(&lines, heading, heading + 5), 0, "bare paper:\n{text}");
    assert!(row_of(&lines, HINT).is_none(), "{text}");

    // A phone: still one row, two headings, the poster whole beside the
    // face. The grid wraps into what is left, each key over its value.
    let lines = render(&state, true, 60, 80);
    let text = lines.join("\n");
    let heading = row_of(&lines, &format!("runner {}1 ─", look.mark)).expect("runner heading");
    assert!(
        lines[heading].contains("late.fetch"),
        "one row, two headings:\n{text}"
    );
    assert!(
        lines[heading + 1].contains(&format!("{}  HELLO", face[0])),
        "the poster beside the face:\n{text}"
    );
    let langs = row_of(&lines, "langs ").expect("last grid key");
    assert!(
        !lines[langs].contains("not set") && lines[langs + 1].contains("not set"),
        "the key over its value:\n{text}"
    );
    assert!(
        langs < row_of(&lines, "bio ─").expect("bio heading"),
        "the grid, then bio:\n{text}"
    );

    // A civilian sees a painted poster, alone under its own heading on the
    // late.fetch row, on a wide terminal and a phone alike. Nothing of the
    // runner comes with it.
    let state = open_runner(&db, fixture.user_id, Uuid::nil()).await;
    for width in [130, 52] {
        let lines = render(&state, false, width, 80);
        let text = lines.join("\n");
        let heading = row_of(&lines, "poster ─").expect("poster heading");
        assert!(
            lines[heading].contains("late.fetch"),
            "one row, two headings:\n{text}"
        );
        assert!(lines[heading + 1].contains("HELLO"), "the poster:\n{text}");
        assert!(
            row_of(&lines, &format!("runner {}1", look.mark)).is_none(),
            "no badge:\n{text}"
        );
        for row in &face {
            assert!(row_of(&lines, row).is_none(), "no face:\n{text}");
        }
    }

    // A poster erased to bare paper still hangs, but it is no poster: a
    // civilian sees nothing, a runner the test card again, and its owner
    // the hint.
    DeadchannelRunner::store_poster(
        &client,
        fixture.user_id,
        &serde_json::to_value(blank()).expect("poster json"),
    )
    .await
    .expect("store poster");
    let state = open_runner(&db, fixture.user_id, Uuid::nil()).await;
    let lines = render(&state, false, 130, 60);
    assert!(
        row_of(&lines, "poster ─").is_none(),
        "bare paper stays off the profile:\n{}",
        lines.join("\n")
    );
    let lines = render(&state, true, 130, 60);
    let text = lines.join("\n");
    let heading = row_of(&lines, &format!("runner {}1 ─", look.mark)).expect("runner heading");
    assert_eq!(
        bars(&lines, heading, heading + 1),
        32,
        "the test card:\n{text}"
    );
    assert!(
        row_of(&lines, HINT).is_none(),
        "the hint is the owner's:\n{text}"
    );
    let state = open_runner(&db, fixture.user_id, fixture.user_id).await;
    let lines = render(&state, true, 130, 60);
    let heading = row_of(&lines, &format!("runner {}1 ─", look.mark)).expect("runner heading");
    assert_eq!(
        row_of(&lines, HINT),
        Some(heading + 13),
        "{}",
        lines.join("\n")
    );
}

/// A profile with a tank and a pet draws them as one row at any width:
/// the reef under its heading, the pet under its own beside it, name and
/// mood on a row each.
#[tokio::test]
async fn a_pet_sits_beside_its_owners_reef() {
    use late_core::models::marketplace::welcome_aquarium_tank_in_tx;
    use late_core::models::pet::PetCompanion;

    let fixture = fixture("reef").await;
    let db = fixture._test_db.db.clone();
    {
        let mut client = db.get().await.expect("db client");
        // The tank arrives with a welcome fry swimming, the pet as the egg
        // every account gets at its first sign in.
        let tx = client.transaction().await.expect("transaction");
        welcome_aquarium_tank_in_tx(&tx, fixture.user_id)
            .await
            .expect("plant the tank");
        tx.commit().await.expect("commit");
        PetCompanion::ensure(&client, fixture.user_id)
            .await
            .expect("the egg");
    }
    let profile_service = ProfileService::new(db.clone(), Arc::new(Mutex::new(HashMap::new())));
    let mut snapshot_rx = profile_service.subscribe_snapshot(fixture.user_id);
    let mut state = ProfileModalState::new(profile_service, Uuid::nil());
    state.open(fixture.user_id, "reef-viewed".to_string());
    timeout(Duration::from_secs(5), async {
        loop {
            snapshot_rx.changed().await.expect("watch open");
            if snapshot_rx.borrow().pet.is_some() {
                break;
            }
        }
    })
    .await
    .expect("pet snapshot");
    assert!(state.tick());
    let (species, mood) = {
        let snapshot = snapshot_rx.borrow();
        let pet = snapshot.pet.as_ref().expect("pet");
        assert!(!snapshot.aquarium_fish.is_empty(), "the welcome fry swims");
        assert_eq!(pet.fed_today, None, "an egg has no title row");
        // An unnamed egg is no animal yet.
        ("egg", pet.mood.as_str())
    };
    let stage = "egg · day 0";
    // Columns, not bytes: the rules are multi-byte.
    let col_of = |line: &str, needle: &str| -> Option<usize> {
        line.find(needle).map(|at| line[..at].chars().count())
    };
    let cells = |line: &str, from: usize, len: usize| -> String {
        line.chars().skip(from).take(len).collect()
    };

    // Wide or a phone, one layout: one heading row for both, the pet's
    // rows inside the band's eleven, and the reef stopping short of the
    // pet's column.
    for width in [130, 52] {
        let lines = render(&state, true, width, 70);
        let text = lines.join("\n");
        let heading = row_of(&lines, "aquarium ─").expect("aquarium heading");
        let pet_col = col_of(&lines[heading], "pet ─").expect("pet heading on the reef's row");
        assert_eq!(
            lines.iter().filter(|line| line.contains("pet ─")).count(),
            1,
            "{text}"
        );
        let band = &lines[heading + 1..heading + 12];
        let name = band
            .iter()
            .position(|line| cells(line, pet_col, species.len() + 1).trim_end() == species)
            .unwrap_or_else(|| panic!("the pet's name under its heading:\n{text}"));
        assert_eq!(
            cells(&band[name + 1], pet_col, stage.len() + 1).trim_end(),
            stage,
            "the stage and its day under the name:\n{text}"
        );
        assert_eq!(
            cells(&band[name + 2], pet_col, mood.len() + 1).trim_end(),
            mood,
            "the mood under the stage:\n{text}"
        );
        assert_eq!(
            cells(&band[name + 3], pet_col, 23),
            "p pet it · v send yours",
            "a visitor's two keys under the mood:\n{text}"
        );
        assert!(name >= 3, "three art rows above the name:\n{text}");
        for row in band {
            assert_eq!(
                cells(row, pet_col - 3, 3),
                "   ",
                "the reef keeps out of the gap:\n{text}"
            );
        }
        assert!(
            !cells(&band[0], pet_col - 10, 7).trim().is_empty(),
            "the reef's surface runs up to the gap:\n{text}"
        );
    }
}

/// A pet that came calling stands beside its host on the host's profile,
/// and the row under them says whose it is.
#[tokio::test]
async fn a_guest_stands_beside_the_pet_on_its_hosts_profile() {
    use late_core::models::pet::{Form, PetCompanion, PetGrowthWrite, PetSpecies, Pick, VisitKind};

    let fixture = fixture("guest").await;
    let db = fixture._test_db.db.clone();
    let caller = create_test_user(&db, "caller").await;
    let today = chrono::Utc::now().date_naive();
    {
        let mut client = db.get().await.expect("db client");
        for (user_id, form) in [
            (fixture.user_id, Form::Young { top: Pick::One }),
            (caller.id, Form::Baby),
        ] {
            PetCompanion::ensure(&client, user_id)
                .await
                .expect("the egg");
            let tx = client.transaction().await.expect("transaction");
            PetCompanion::store(
                &*tx,
                PetGrowthWrite {
                    user_id,
                    days_together: 7,
                    last_day: Some(today),
                    form,
                    bond_days: 0,
                    last_bond_day: None,
                    tricks: Vec::new(),
                    learning: None,
                    learning_days: 0,
                    last_practice: None,
                    treats_eaten: 5,
                    played_day: 7,
                },
            )
            .await
            .expect("grow");
            tx.commit().await.expect("commit");
        }
        PetCompanion::set_species(&**client, caller.id, PetSpecies::Dog)
            .await
            .expect("a dog");
        PetCompanion::set_name(&client, caller.id, Some("Biscuit"))
            .await
            .expect("name");
        assert!(
            PetCompanion::claim_visit(
                &**client,
                fixture.user_id,
                caller.id,
                VisitKind::Call,
                today
            )
            .await
            .expect("call")
        );
    }
    let profile_service = ProfileService::new(db.clone(), Arc::new(Mutex::new(HashMap::new())));
    let mut snapshot_rx = profile_service.subscribe_snapshot(fixture.user_id);
    let mut state = ProfileModalState::new(profile_service, Uuid::nil());
    state.open(fixture.user_id, "guest-viewed".to_string());
    timeout(Duration::from_secs(5), async {
        loop {
            snapshot_rx.changed().await.expect("watch open");
            if snapshot_rx.borrow().pet.is_some() {
                break;
            }
        }
    })
    .await
    .expect("pet snapshot");
    assert!(state.tick());
    assert_eq!(
        snapshot_rx.borrow().pet.as_ref().expect("pet").guests.len(),
        1
    );

    let lines = render(&state, false, 110, 90);
    let text = lines.join("\n");
    let col_of = |line: &str, needle: &str| -> Option<usize> {
        line.find(needle).map(|at| line[..at].chars().count())
    };
    // The host's ears, and on the row under them its face beside the
    // guest's ears: a baby dog, its face one row further down.
    let ears = row_of(&lines, r"/\_/\").unwrap_or_else(|| panic!("the host's ears:\n{text}"));
    let host_col = col_of(&lines[ears], r"/\_/\").expect("the host's column");
    let guest_col = col_of(&lines[ears + 1], "u u")
        .unwrap_or_else(|| panic!("the guest's ears beside the host's face:\n{text}"));
    assert!(guest_col > host_col + 8, "beside it, not on it:\n{text}");
    // The modal draws at wall tick 0, the first tick of a blink.
    assert_eq!(
        col_of(&lines[ears + 2], "(-.-) ~"),
        Some(guest_col - 1),
        "the guest's own face:\n{text}"
    );
    assert!(
        text.contains(&format!("with {}'s Biscuit", caller.username)),
        "whose it is:\n{text}"
    );
}

#[tokio::test]
async fn a_narrow_terminal_scrolls_the_same_column() {
    let fixture = fixture("narrow").await;
    // Too short for the whole column: the top is late.fetch, and the ledger
    // is below the fold.
    let top = render(&fixture.state, true, 70, 18);
    assert!(
        row_of(&top, "narrow-viewed").is_some(),
        "{}",
        top.join("\n")
    );
    assert!(
        row_of(&top, "chips ─").is_none(),
        "the ledger starts below the fold:\n{}",
        top.join("\n")
    );
    assert!(
        row_of(&top, "j/k").is_some(),
        "a scrollable body shows the scroll hint:\n{}",
        top.join("\n")
    );

    // `/chips` lands on the ledger heading as soon as the body is measured.
    fixture.state.jump_to_chips();
    let jumped = render(&fixture.state, true, 70, 18);
    let heading = row_of(&jumped, "chips ─").expect("chips heading in view");
    let border = row_of(&jumped, "profile ·").expect("title border");
    // Border, breathing row, the section's own blank row, then the heading.
    assert_eq!(
        heading,
        border + 3,
        "the chips heading is at the top of the viewport:\n{}",
        jumped.join("\n")
    );
    assert!(
        row_of(&jumped, "gift received").is_some(),
        "{}",
        jumped.join("\n")
    );

    // Scrolling is clamped to the content: the bottom row is the last
    // ledger row, never blank space past it.
    fixture.state.scroll_by(500);
    let bottom = render(&fixture.state, true, 70, 18);
    assert!(
        row_of(&bottom, "starting chips").is_some(),
        "the stipend row closes the column:\n{}",
        bottom.join("\n")
    );
    fixture.state.scroll_to_top();
    let again = render(&fixture.state, true, 70, 18);
    assert_eq!(again, top, "g returns to the same first page");
    let _ = fixture.user_id;
}
