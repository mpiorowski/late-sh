use late_core::models::pet::{Fed, Form, PetVisitor, Pick, TreatKind, VisitKind};
use late_core::models::pet_spar::SparRecord;
use late_core::test_utils::create_test_user;
use ratatui::{Terminal, backend::TestBackend, layout::Rect};

use super::draw;
use crate::app::pet::session::{Ambient, PetState, PetTick};
use crate::app::pet::spar::svc::SparSheet;
use crate::app::pet::state::RESTLESS_DAYS;
use crate::app::pet::svc::PetService;
use crate::app::pet::ui::PetView;
use crate::test_helpers::{new_test_db, pet_grown_to};

/// The care box as `width` by 40 cells of text, one string a row.
fn care_box(state: &PetState, width: u16) -> Vec<String> {
    care_box_with(state, width, None)
}

/// The care box with the owner's spar sheet read, or not yet.
fn care_box_with(state: &PetState, width: u16, spar_sheet: Option<SparSheet>) -> Vec<String> {
    care_box_sized(state, width, 40, spar_sheet)
}

/// The care box on a terminal of `width` by `height` cells.
fn care_box_sized(
    state: &PetState,
    width: u16,
    height: u16,
    spar_sheet: Option<SparSheet>,
) -> Vec<String> {
    let area = Rect::new(0, 0, width, height);
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal
        .draw(|frame| {
            draw(
                frame,
                area,
                &PetView {
                    state,
                    pet_rect_slot: None,
                    frame_slot: None,
                },
                spar_sheet,
            );
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

/// A long name and a crowd of visitors flow onto more rows under their
/// label instead of running past the border, and the box grows to hold
/// them with its key row still showing.
#[tokio::test]
async fn long_care_rows_wrap_inside_the_box() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "pet-modal-wrap").await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let pet = svc.bootstrap(user.id).await.expect("bootstrap");
    let mut state = PetState::new(
        user.id,
        svc,
        Some(pet_grown_to(
            pet,
            Form::Adult {
                top: Pick::One,
                feet: Pick::One,
            },
        )),
    );
    state.name = Some("Sir Reginald Whiskerton".to_string());
    state.care.came_by = ["puddington", "nebuchadnezzar", "marmalade_queen", "x", "y"]
        .into_iter()
        .enumerate()
        .map(|(at, username)| PetVisitor {
            visitor_id: uuid::Uuid::now_v7(),
            username: username.to_string(),
            kind: match at {
                1 => VisitKind::Call,
                _ => VisitKind::Pat,
            },
            at: chrono::Utc::now(),
        })
        .collect();

    for width in [76, 60] {
        let rows = care_box(&state, width);
        let plain = rows.join("\n");
        for shown in [
            "puddington petted it",
            "nebuchadnezzar's pet called",
            "marmalade_queen petted it",
            "and 2 more",
            "/petname <name>",
            "/pet reset",
            "q close",
        ] {
            assert!(
                plain.contains(shown),
                "{width} wide shows {shown:?} whole:\n{plain}"
            );
        }
        // A row that wraps carries on under its own value column.
        let column = |name: &str| {
            rows.iter()
                .find_map(|row| row.find(name).map(|at| row[..at].chars().count()))
                .expect("named")
        };
        assert_eq!(
            column("puddington"),
            column("marmalade_queen"),
            "{width} wide:\n{plain}"
        );
    }
}

/// The care box's text as one line: the border dropped and the wraps
/// closed up.
fn care_text(state: &PetState, width: u16) -> String {
    care_box(state, width)
        .join(" ")
        .replace('│', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A restless pet's play row says why it is restless and how many fetches
/// settle it, and its spar rows what it costs on the rug.
#[tokio::test]
async fn a_restless_pet_is_told_how_many_fetches_settle_it() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "pet-modal-restless").await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let pet = svc.bootstrap(user.id).await.expect("bootstrap");
    // Three days together since the hatch and never played with.
    let mut pet = pet_grown_to(pet, Form::Baby);
    pet.row.played_day = pet.row.days_together;
    pet.row.days_together += RESTLESS_DAYS;

    let state = PetState::new(user.id, svc, Some(pet));
    let text = care_text(&state, 76);
    assert!(
        text.contains("no play in 3 days, 5 more fetches settle it"),
        "{text}"
    );
    let sheet = SparSheet {
        record: SparRecord {
            wins: 0,
            losses: 0,
            draws: 0,
        },
        rug_defenses: None,
    };
    let text = care_box_with(&state, 88, Some(sheet))
        .join(" ")
        .replace('│', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("restless: gives up the first tied beat · 5 fetches or a spar settles it"),
        "{text}"
    );
}

/// The spar rows are the whole of the tactics: every style with what it
/// beats and loses to (the pet's own marked), what gives a pet a boost and
/// how each is come by, and the commands.
#[tokio::test]
async fn the_spar_rows_say_which_style_beats_which_and_what_gives_a_pet_a_boost() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "pet-modal-spar").await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let pet = svc.bootstrap(user.id).await.expect("bootstrap");
    let state = PetState::new(user.id, svc, Some(pet_grown_to(pet, Form::Baby)));
    let sheet = SparSheet {
        record: SparRecord {
            wins: 1,
            losses: 1,
            draws: 0,
        },
        rug_defenses: None,
    };

    let text = care_box_with(&state, 88, Some(sheet))
        .join(" ")
        .replace('│', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    for shown in [
        "spar no style: not fed today · 1W · 1L · 0D",
        "shove lucky (table), brave (door) beats sidestep",
        "brace bookish (puzzle) beats shove",
        "sidestep quick (arcade), cunning (match) beats brace",
        "today's treat is its style · it beats the one it reads 63 bouts in 100",
        "boost not fed: a treat takes the first tied beat · a win in any game gives one",
        "3 days together without play: gives up the first tied beat",
        "bond 0: 0 in 100 to hold on once at the edge · feed, play or spar daily",
        "each backer: +4% on tied beats, up to +20% · bet 1,000 chips, win 2,000",
        "start /spar: the rug's holder (starts ahead), 1,000 chips to win 2,000",
        "/spar @user change /petname <name>",
    ] {
        assert!(text.contains(shown), "shows {shown:?}:\n{text}");
    }
}

/// A pet's style is the treat it ate today: the care box names it by the
/// title the treat gave it and marks the stance it favors. No command
/// changes it.
#[tokio::test]
async fn a_fed_pets_care_box_marks_the_style_its_treat_gave_it() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "pet-modal-style").await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let today = chrono::Utc::now().date_naive();
    let mut pet = pet_grown_to(svc.bootstrap(user.id).await.expect("bootstrap"), Form::Baby);
    pet.fed = Some(Fed {
        kind: TreatKind::Arcade,
        on: today,
    });
    let mut state = PetState::new(user.id, svc, Some(pet));
    let now = std::time::Instant::now();
    state.tick(PetTick {
        wall_tick: 0,
        now,
        ambient: Ambient {
            last_input: now,
            music_playing: false,
        },
        frame: None,
        cursor: None,
        out: true,
        today,
        day_age: std::time::Duration::from_secs(3600),
    });
    let sheet = SparSheet {
        record: SparRecord {
            wins: 0,
            losses: 0,
            draws: 0,
        },
        rug_defenses: None,
    };

    let text = care_box_with(&state, 88, Some(sheet))
        .join(" ")
        .replace('│', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    for shown in [
        "spar the quick: likes to sidestep · 0W · 0L · 0D",
        "shove lucky (table), brave (door) beats sidestep",
        "brace bookish (puzzle) beats shove",
        "▸ sidestep quick (arcade), cunning (match) beats brace",
    ] {
        assert!(text.contains(shown), "shows {shown:?}:\n{text}");
    }
    assert!(!text.contains("/spar style"), "no style to type:\n{text}");
}

/// The pet that holds the rug wears its crown in the care box: by its name
/// in the title, with its defenses on the spar row. No other pet's box
/// shows either.
#[tokio::test]
async fn the_pet_that_holds_the_rug_wears_a_crown_in_its_care_box() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "pet-modal-crown").await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let pet = svc.bootstrap(user.id).await.expect("bootstrap");
    let state = PetState::new(user.id, svc, Some(pet_grown_to(pet, Form::Baby)));
    let sheet = |rug_defenses| SparSheet {
        record: SparRecord {
            wins: 3,
            losses: 1,
            draws: 0,
        },
        rug_defenses,
    };
    let shown = |sheet| {
        care_box_with(&state, 88, Some(sheet))
            .join(" ")
            .replace('│', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let name = state.display_name();

    let holder = shown(sheet(Some(2)));
    assert!(
        holder.contains(&format!("┌ 👑 {name} ")),
        "a crown by its name:\n{holder}"
    );
    assert!(
        holder.contains("spar no style: not fed today · 3W · 1L · 0D · holds the rug, 2 defenses"),
        "its defenses on the spar row:\n{holder}"
    );

    assert!(
        holder
            .contains("start /spar @user: puts the rug up · a challenger seen off pays 250 chips"),
        "how the holder puts it up:\n{holder}"
    );

    let other = shown(sheet(None));
    assert!(
        other.contains(&format!("┌ {name} ")),
        "no crown by its name:\n{other}"
    );
    assert!(!other.contains('👑'), "no crown:\n{other}");
    assert!(!other.contains("holds the rug"), "no rug:\n{other}");
}

/// A terminal too short for the whole box takes rows from the pen, never
/// from the care rows or the key row under them.
#[tokio::test]
async fn a_short_terminal_shrinks_the_pen_before_it_cuts_a_care_row() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "pet-modal-short").await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let pet = svc.bootstrap(user.id).await.expect("bootstrap");
    let state = PetState::new(user.id, svc, Some(pet_grown_to(pet, Form::Baby)));
    let sheet = SparSheet {
        record: SparRecord {
            wins: 1,
            losses: 1,
            draws: 0,
        },
        rug_defenses: None,
    };
    // The box's own rows: its borders and everything between them.
    let boxed = |rows: &[String]| {
        rows.iter()
            .filter(|row| row.contains('│') || row.contains('┌') || row.contains('└'))
            .count() as u16
    };
    let full = boxed(&care_box_sized(&state, 88, 40, Some(sheet)));

    let short = care_box_sized(&state, 88, full - 4, Some(sheet));

    assert_eq!(boxed(&short), full - 4, "the box fills the terminal");
    let text = short
        .join(" ")
        .replace('│', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for shown in ["/spar @user", "/pet reset", "q close", "└"] {
        assert!(text.contains(shown), "shows {shown:?}:\n{text}");
    }
}
