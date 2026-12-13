use std::cell::Cell;

use late_core::models::pet::{Form, Pick};
use late_core::test_utils::create_test_user;
use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};

use super::*;
use crate::app::pet::session::PetState;
use crate::app::pet::svc::PetService;
use crate::test_helpers::{new_test_db, pet_grown_to};

async fn test_pet_state(username: &str, hatched: bool, days_together: i32) -> PetState {
    test_pet_state_with(username, hatched, days_together, |_| {}).await
}

/// A pet's state from its snapshot, after `visited` has had its say on
/// who came by and who is staying.
async fn test_pet_state_with(
    username: &str,
    hatched: bool,
    days_together: i32,
    visited: impl FnOnce(&mut crate::app::pet::svc::PetSnapshot),
) -> PetState {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, username).await;
    let svc = PetService::new(
        test_db.db.clone(),
        tokio::sync::broadcast::channel::<crate::app::activity::event::ActivityEvent>(16).0,
    );
    let mut snap = svc.bootstrap(user.id).await.expect("bootstrap");
    snap.row.days_together = days_together;
    if hatched {
        snap = pet_grown_to(snap, Form::Young { top: Pick::One });
    }
    visited(&mut snap);
    PetState::new(user.id, svc, Some(snap))
}

fn draw_mock_chat(frame: &mut Frame, area: Rect, bottom_msg: &str, ticker: &str) {
    let compose_y = area.bottom() - 3;
    let ticker_y = compose_y - 1;
    let msg_y = compose_y - 2;
    frame.render_widget(
        Paragraph::new(bottom_msg),
        Rect::new(area.x, msg_y, area.width, 1),
    );
    frame.render_widget(
        Paragraph::new(ticker),
        Rect::new(area.x, ticker_y, area.width, 1),
    );
    let rule = format!(
        "── Compose (press i) {}",
        "─".repeat(usize::from(area.width).saturating_sub(21))
    );
    frame.render_widget(
        Paragraph::new(rule),
        Rect::new(area.x, compose_y, area.width, 1),
    );
    frame.render_widget(
        Paragraph::new(" Type a message"),
        Rect::new(area.x, compose_y + 1, area.width, 1),
    );
    frame.render_widget(
        Paragraph::new("─".repeat(usize::from(area.width))),
        Rect::new(area.x, compose_y + 2, area.width, 1),
    );
}

#[tokio::test]
async fn chat_roamer_walks_on_compose_rule_without_touching_events_or_messages() {
    let state = test_pet_state("roam-rule", true, 5).await;
    let rect_slot = Cell::new(None);
    let frame_slot = Cell::new(None);
    let view = PetView {
        state: &state,
        pet_rect_slot: Some(&rect_slot),
        frame_slot: Some(&frame_slot),
    };
    let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
    let chat_area = Rect::new(0, 0, 80, 16);
    let full_msg = "x".repeat(80);
    let full_ticker = "e".repeat(80);
    terminal
        .draw(|frame| {
            draw_mock_chat(frame, chat_area, &full_msg, &full_ticker);
            draw_chat_roamer(frame, chat_area, &view);
        })
        .unwrap();

    let drawn = rect_slot.get().expect("mini pet draws on compose rule");
    // Compose rule is at y = 13; mini pet is strictly 1 row tall right on it.
    assert_eq!(drawn.y, 13);
    assert_eq!(drawn.height, 1);

    let buf = terminal.backend().buffer();
    // Neither the bottom message row (y = 11) nor the events row (y = 12) is touched.
    assert_eq!(buf[(79, 11)].symbol(), "x");
    assert_eq!(buf[(79, 12)].symbol(), "e");
    let compose_row: String = (0..80).map(|x| buf[(x, 13)].symbol()).collect();
    assert!(compose_row.contains("Compose (press i)"));
    assert!(
        compose_row.contains("o.o") || compose_row.contains("-.-"),
        "expected mini pet face on compose row, got: {compose_row}"
    );
}

#[tokio::test]
async fn chat_roamer_shows_egg_nudge_beside_mini_egg_on_compose_rule() {
    let state = test_pet_state("roam-rule-egg", false, 2).await;
    let rect_slot = Cell::new(None);
    let frame_slot = Cell::new(None);
    let view = PetView {
        state: &state,
        pet_rect_slot: Some(&rect_slot),
        frame_slot: Some(&frame_slot),
    };
    let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
    let chat_area = Rect::new(0, 0, 80, 16);
    terminal
        .draw(|frame| {
            draw_mock_chat(frame, chat_area, "  hi", "· events");
            draw_chat_roamer(frame, chat_area, &view);
        })
        .unwrap();

    let drawn = rect_slot.get().expect("mini egg draws on compose rule");
    assert_eq!(drawn.y, 13);
    assert_eq!(drawn.height, 1);

    let inputs = frame_slot.get().expect("frame inputs recorded");
    let nudge = inputs.rows[0].expect("egg nudge on compose rule");
    assert_eq!(nudge.y, 13);
    assert!(nudge.x >= drawn.right(), "nudge must not overlap mini egg");

    let buf = terminal.backend().buffer();
    let row_text: String = (0..80).map(|x| buf[(x, 13)].symbol()).collect();
    assert!(row_text.contains("egg! [p]"), "row was: {row_text}");
    assert!(row_text.contains("Compose (press i)"));
}

/// The compose row of a chat with `state`'s pet roaming on it, and
/// where the pet and its badge were drawn.
fn compose_row(state: &PetState) -> (String, Rect, Option<Rect>) {
    let rect_slot = Cell::new(None);
    let frame_slot = Cell::new(None);
    let view = PetView {
        state,
        pet_rect_slot: Some(&rect_slot),
        frame_slot: Some(&frame_slot),
    };
    let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
    let chat_area = Rect::new(0, 0, 80, 16);
    terminal
        .draw(|frame| {
            draw_mock_chat(frame, chat_area, "  hi", "· events");
            draw_chat_roamer(frame, chat_area, &view);
        })
        .unwrap();
    let buf = terminal.backend().buffer();
    let row: String = (0..80).map(|x| buf[(x, 13)].symbol()).collect();
    let pet = rect_slot.get().expect("the pet on the compose rule");
    let badge = frame_slot.get().expect("frame inputs").rows[0];
    (row, pet, badge)
}

#[tokio::test]
async fn a_pet_that_came_calling_walks_the_rule_a_step_behind_its_host() {
    use late_core::models::pet::{PetGuest, PetSpecies};

    let state = test_pet_state_with("roam-guest", true, 5, |snap| {
        snap.guests = vec![PetGuest {
            visitor_id: uuid::Uuid::now_v7(),
            username: "mat".to_string(),
            species: PetSpecies::Dog,
            form: Form::Baby,
            name: Some("Biscuit".to_string()),
            since: chrono::Utc::now(),
        }];
    })
    .await;

    let (row, pet, badge) = compose_row(&state);
    let cells: Vec<char> = row.chars().collect();
    // A baby dog's mini is the eye row of its drawing and its tail, a
    // blank each side: nine cells ending where the host's begin.
    let guest: String = cells[usize::from(pet.x) - 9..usize::from(pet.x)]
        .iter()
        .collect();
    assert!(
        guest.starts_with(" (") && guest.contains(") ") && guest.ends_with(' '),
        "the guest right behind the host: {guest:?} in {row}"
    );
    assert!(row.contains("Compose (press i)"), "{row}");
    // Nothing waits, so the badge is the care box's key alone.
    assert!(
        row.contains(" [p] ") && !row.contains('!') && !row.contains("came by"),
        "a guest alone leaves the badge quiet: {row}"
    );
    let badge = badge.expect("the quiet badge is a click on the care box");
    assert!(badge.x >= pet.right(), "the badge clear of the pet: {row}");
}

#[tokio::test]
async fn visits_nobody_has_looked_at_are_counted_on_the_rule_until_the_care_box_opens() {
    use late_core::models::pet::{PetVisitor, VisitKind};

    let state = test_pet_state_with("roam-came-by", true, 5, |snap| {
        snap.visitors = ["ada", "bo"]
            .into_iter()
            .map(|username| PetVisitor {
                visitor_id: uuid::Uuid::now_v7(),
                username: username.to_string(),
                kind: VisitKind::Pat,
                at: chrono::Utc::now(),
            })
            .collect();
    })
    .await;

    let (row, pet, badge) = compose_row(&state);
    assert!(row.contains("2 came by [p]"), "{row}");
    let badge = badge.expect("the badge is a click on the care box");
    assert!(badge.x >= pet.right(), "the badge clear of the pet: {row}");
}
