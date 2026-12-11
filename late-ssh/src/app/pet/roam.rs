//! Free-roaming pet overlay:
//! - In Home's active chat (when no dedicated `TileKind::Pet` tile is placed),
//!   a compact 1-row mini pet strolls directly along the bare `─────` dashes
//!   of the `── Compose ──` rule — zero rows eaten, zero text eaten, zero
//!   flicker — while the full 3-row evolved pet appears in spars, the `p` care
//!   modal, profiles, and Arcade.
//! - On non-Home pages (`Arcade` menu, `Games`, `Profiles`, `Leaderboard`,
//!   `Calendars`), the full 3-row pet wanders in the top-right spare corner
//!   without overwriting content cells.
//!
//! Clicking the roaming pet runs the normal pet click chain (hatch, pat,
//! treat), right-clicking opens the Care Modal, and clicking its
//! subtle `egg! [p]` / `treat! [p]` / `2 came by [p]` badge on the Compose
//! rule opens care or gives the treat. A pet that came calling walks the
//! rule a step behind the owner's for as long as it stays.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use late_core::models::pet::PetMood;

use super::session::{Body, PET_HEIGHT, PET_WIDTH, PetFrameInputs, PetTravel};
use super::ui::{Neighbours, PetArt, PetPose, PetView, draw_pet, mini_line, pet_position};
use crate::app::common::theme;

/// Maximum horizontal stroll width for the 1-row mini pet on the Compose rule.
const CHAT_RULE_ROAM_WIDTH: u16 = 26;
/// Horizontal roaming lane width in the top-right margin of other pages.
const PAGE_ROAM_WIDTH: u16 = 18;
/// Minimum chat/page dimensions before a roaming pet appears.
const MIN_CHAT_WIDTH: u16 = 40;
const MIN_CHAT_HEIGHT: u16 = 8;
const MIN_PAGE_WIDTH: u16 = 50;
const MIN_PAGE_HEIGHT: u16 = 10;

/// Draw a compact 1-row mini pet strolling smoothly along the bare `─────`
/// dashes on the right half of the `── Compose ──` top border rule.
///
/// Never overwrites chat messages, the events ticker, or the composer title.
pub(crate) fn draw_chat_roamer(frame: &mut Frame, chat_area: Rect, view: &PetView<'_>) {
    if chat_area.width < MIN_CHAT_WIDTH || chat_area.height < MIN_CHAT_HEIGHT {
        return;
    }
    let Some(compose_rule_y) = find_compose_rule_y(frame, chat_area) else {
        return;
    };
    let Some((bare_left, bare_right)) = find_bare_rule_span(frame, chat_area, compose_rule_y)
    else {
        return;
    };

    // Leave 2 dashes after the Compose title and 2 dashes before the right edge.
    let usable_left = bare_left.saturating_add(2);
    let usable_right = bare_right.saturating_sub(2);
    if usable_right <= usable_left {
        return;
    }

    let state = view.state;
    let body = state.body();
    let tick = state.animation_ticks();

    // Reserve space on the far right of the bare rule for any active nudge
    // badge if both fit: an egg ready to hatch, a treat waiting, or the
    // pats and calls nobody has looked at yet (the care box marks them
    // seen, and its `came by` row names them).
    let unseen = state.visitors().len();
    let nudge_spec = if state.ready_to_hatch() {
        Some((" egg! [p] ".to_string(), false))
    } else if state.waiting().is_some() {
        Some((" treat! [p] ".to_string(), true))
    } else if unseen > 0 {
        Some((format!(" {unseen} came by [p] "), false))
    } else {
        None
    };

    // Compute a preliminary sprite width to know how much bare rule we need.
    let zero_travel = PetTravel { x: 0, y: 0 };
    let pose = PetPose::for_frame(body, Neighbours::default(), None, tick);
    let sample_art = PetArt::at(body, pose, tick, zero_travel);
    let (_, sprite_w) = mini_line(body, sample_art, tick);

    let total_usable = usable_right.saturating_sub(usable_left);
    if total_usable < sprite_w {
        return;
    }

    let mut nudge_row = None;
    let mut treat_row = None;
    let mut pet_lane_right = usable_right;

    if let Some((text, is_treat)) = nudge_spec {
        let badge_w = text.chars().count() as u16;
        // Need 2 dashes between the mini pet lane and the badge.
        if total_usable >= sprite_w + badge_w + 2 {
            let badge_x = usable_right.saturating_sub(badge_w);
            let badge_rect = Rect::new(badge_x, compose_rule_y, badge_w, 1);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    text,
                    Style::default()
                        .fg(theme::AMBER_GLOW())
                        .add_modifier(Modifier::BOLD),
                ))),
                badge_rect,
            );
            if is_treat {
                treat_row = Some(badge_rect);
            } else {
                nudge_row = Some(badge_rect);
            }
            pet_lane_right = badge_x.saturating_sub(2);
        }
    }

    // A pet staying with this one walks a step behind it: the latest to
    // have come, drawn the way the care box draws a guest. Its cells come
    // off the left of the lane, so the pair never leaves the bare rule; a
    // rule too short for both keeps the owner's pet.
    let guest = state.guests().first().map(|guest| {
        let body = Body {
            species: guest.species,
            form: guest.form,
            mood: PetMood::Idle,
            ready: false,
            carries: None,
            moment: None,
        };
        let pose = PetPose::for_frame(body, Neighbours::default(), None, tick);
        mini_line(body, PetArt::at(body, pose, tick, zero_travel), tick)
    });
    let rule_w = pet_lane_right.saturating_sub(usable_left);
    let guest = match guest {
        Some((line, guest_w)) if rule_w >= sprite_w + guest_w => Some((line, guest_w)),
        Some(_) | None => None,
    };
    let guest_w = match &guest {
        Some((_, guest_w)) => *guest_w,
        None => 0,
    };

    let available_lane_w = rule_w.saturating_sub(guest_w);
    if available_lane_w < sprite_w {
        return;
    }
    let lane_w = available_lane_w.min(CHAT_RULE_ROAM_WIDTH).max(sprite_w);
    let lane_x = pet_lane_right.saturating_sub(lane_w);
    let travel = PetTravel {
        x: usize::from(lane_w.saturating_sub(sprite_w)),
        y: 0,
    };
    let art = PetArt::at(body, pose, tick, travel);
    let home = pet_position(pose, tick, travel);
    let (line, actual_w) = mini_line(body, art, tick);
    let draw_x = lane_x + (art.position.0 as u16).min(lane_w.saturating_sub(actual_w));
    let drawn_rect = Rect::new(draw_x, compose_rule_y, actual_w, 1);
    frame.render_widget(Paragraph::new(line), drawn_rect);
    if let Some((guest_line, guest_w)) = guest {
        frame.render_widget(
            Paragraph::new(guest_line),
            Rect::new(draw_x - guest_w, compose_rule_y, guest_w, 1),
        );
    }

    record_roamer_slots(
        view,
        drawn_rect,
        PetFrameInputs {
            travel,
            zone: drawn_rect,
            neighbours: Neighbours::default(),
            position: art.position,
            home,
            rows: [nudge_row, None],
            treat: treat_row,
        },
    );
}

/// Draw the full 3-row active pet gently wandering in the top-right spare
/// corner of a non-Home page (`Arcade` menu, `Games`, `Profiles`,
/// `Leaderboard`, `Calendars`).
pub(crate) fn draw_page_roamer(frame: &mut Frame, page_area: Rect, view: &PetView<'_>) {
    if page_area.width < MIN_PAGE_WIDTH || page_area.height < MIN_PAGE_HEIGHT {
        return;
    }
    let lane_w = PAGE_ROAM_WIDTH
        .min(page_area.width / 4)
        .max(PET_WIDTH as u16);
    let lane = Rect::new(
        page_area.right().saturating_sub(lane_w + 1),
        page_area.y.saturating_add(1),
        lane_w,
        PET_HEIGHT as u16,
    );
    draw_top_corner_roamer(frame, lane, view);
}

fn draw_top_corner_roamer(frame: &mut Frame, lane: Rect, view: &PetView<'_>) {
    if lane.width < PET_WIDTH as u16 || lane.height < PET_HEIGHT as u16 {
        return;
    }
    let state = view.state;
    let travel = PetTravel {
        x: usize::from(lane.width).saturating_sub(PET_WIDTH),
        y: 0,
    };
    let body = state.body();
    let tick = state.animation_ticks();
    let pose = PetPose::for_frame(body, Neighbours::default(), None, tick);
    let mut art = PetArt::at(body, pose, tick, travel);
    let home = pet_position(pose, tick, travel);

    let desired = pet_rect_at(lane, art.position);
    let chosen = if cells_are_blank(frame, desired) {
        Some((desired, art.position))
    } else {
        let edge_pos = (travel.x, 0);
        let edge_rect = pet_rect_at(lane, edge_pos);
        if cells_are_blank(frame, edge_rect) {
            Some((edge_rect, edge_pos))
        } else {
            None
        }
    };

    let Some((_pet_rect, pos)) = chosen else {
        return;
    };
    art.position = pos;
    let drawn_rect = draw_pet(frame, lane, body, art);

    record_roamer_slots(
        view,
        drawn_rect,
        PetFrameInputs {
            travel,
            zone: drawn_rect,
            neighbours: Neighbours::default(),
            position: pos,
            home,
            rows: [None, None],
            treat: None,
        },
    );
}

fn record_roamer_slots(view: &PetView<'_>, drawn_rect: Rect, inputs: PetFrameInputs) {
    if let Some(slot) = view.pet_rect_slot {
        slot.set(Some(drawn_rect));
    }
    // Keep `zone` tight to the pet's own body so clicks elsewhere in chat pass
    // straight through to chat messages and the composer.
    if let Some(slot) = view.frame_slot {
        slot.set(Some(inputs));
    }
}

/// Locate the top horizontal rule of the chat composer (`── Compose ──`) by
/// scanning upward from the bottom of `chat_area`.
fn find_compose_rule_y(frame: &mut Frame, chat_area: Rect) -> Option<u16> {
    let area = frame.area();
    let buf = frame.buffer_mut();
    // Composer is 3..=7 rows tall (top rule, 1..=5 input lines, bottom rule).
    let start_y = chat_area.bottom().saturating_sub(3);
    let min_y = chat_area
        .bottom()
        .saturating_sub(9)
        .max(chat_area.y.saturating_add(1));
    if start_y < min_y || chat_area.width < 10 {
        return None;
    }
    let check_right = chat_area.right().min(area.right());
    let check_left = check_right.saturating_sub(8).max(chat_area.x);
    for y in (min_y..=start_y).rev() {
        if y >= area.bottom() {
            continue;
        }
        let mut rule_cells = 0usize;
        let total = usize::from(check_right.saturating_sub(check_left));
        for x in check_left..check_right {
            let sym = buf[(x, y)].symbol();
            if matches!(sym, "─" | "━" | "═" | "┐" | "╮") {
                rule_cells += 1;
            }
        }
        if total >= 6 && rule_cells == total {
            return Some(y);
        }
    }
    None
}

/// Scan leftward from the right side of `compose_rule_y` while cells are bare
/// horizontal rule dashes (`─`, `━`, `═`), returning `(left_inclusive,
/// right_exclusive)` of the uninterrupted dash run.
fn find_bare_rule_span(frame: &mut Frame, chat_area: Rect, y: u16) -> Option<(u16, u16)> {
    let area = frame.area();
    if y >= area.bottom() {
        return None;
    }
    let buf = frame.buffer_mut();
    let mut right = chat_area.right().min(area.right());
    // Step inside a boxed right corner (`┐` / `╮`) if present.
    if right > chat_area.x && matches!(buf[(right - 1, y)].symbol(), "┐" | "╮") {
        right -= 1;
    }
    let mut left = right;
    while left > chat_area.x {
        let sym = buf[(left - 1, y)].symbol();
        if matches!(sym, "─" | "━" | "═") {
            left -= 1;
        } else {
            break;
        }
    }
    (right > left).then_some((left, right))
}

fn pet_rect_at(lane: Rect, (x, y): (usize, usize)) -> Rect {
    Rect::new(
        lane.x + x as u16,
        lane.y + y as u16,
        PET_WIDTH as u16,
        PET_HEIGHT as u16,
    )
}

fn cells_are_blank(frame: &mut Frame, rect: Rect) -> bool {
    let area = frame.area();
    if rect.x < area.x
        || rect.y < area.y
        || rect.right() > area.right()
        || rect.bottom() > area.bottom()
    {
        return false;
    }
    let buf = frame.buffer_mut();
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            let sym = buf[(x, y)].symbol();
            if !sym.is_empty() && sym != " " {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod roam_test {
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
        // A baby dog's mini is its ears either side of its eyes, a blank
        // each side: seven cells ending where the host's begin.
        let guest: String = cells[usize::from(pet.x) - 7..usize::from(pet.x)]
            .iter()
            .collect();
        assert!(
            guest.starts_with(" u") && guest.ends_with("u "),
            "the guest right behind the host: {guest:?} in {row}"
        );
        assert!(row.contains("Compose (press i)"), "{row}");
        assert_eq!(badge, None, "a guest alone raises no badge: {row}");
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
}
