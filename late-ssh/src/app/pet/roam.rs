//! Free-roaming pet overlay: lets the active pet stroll along the bottom-right
//! ledge of chat (feet resting on top of the `── Compose ──` rule, eating the
//! right tail of the events ticker row so it never flickers in and out as
//! messages scroll) and in the top-right spare corner of other pages (`Arcade`
//! menu, `Games`, `Profiles`, `Leaderboard`, `Calendars`).
//!
//! Clicking the roaming pet runs the normal pet click chain (hatch, pat,
//! treat, trick), right-clicking opens the Care Modal, and clicking its
//! subtle `egg ready! [p]` / `treat waiting! [p]` / `guest here! [p]` badge on
//! the Compose rule opens care or gives the treat.

use late_core::models::pet::Form;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::session::{PET_HEIGHT, PET_WIDTH, PetFrameInputs, PetTravel};
use super::ui::{Neighbours, PetArt, PetPose, PetView, art_lines, draw_pet, pet_position};
use crate::app::common::theme;

/// Horizontal roaming lane width along the bottom-right ledge of chat.
const CHAT_ROAM_WIDTH: u16 = 22;
/// Horizontal roaming lane width in the top-right margin of other pages.
const PAGE_ROAM_WIDTH: u16 = 18;
/// Minimum chat/page dimensions before a roaming pet appears.
const MIN_CHAT_WIDTH: u16 = 46;
const MIN_CHAT_HEIGHT: u16 = 10;
const MIN_PAGE_WIDTH: u16 = 50;
const MIN_PAGE_HEIGHT: u16 = 10;

/// Draw the active pet perched in the bottom-right of the active chat pane,
/// feet resting directly on top of the `── Compose ──` rule (eating the right
/// tail of the activity ticker row).
///
/// If chat messages reach into the pet's stroll column on the 2 rows above the
/// events ticker, the pet politely sidesteps right; if even the far-right 8
/// columns have message text, it ducks down to peek 1-row high on the events
/// row instead of vanishing.
pub(crate) fn draw_chat_roamer(frame: &mut Frame, chat_area: Rect, view: &PetView<'_>) {
    if chat_area.width < MIN_CHAT_WIDTH || chat_area.height < MIN_CHAT_HEIGHT {
        return;
    }
    let Some(compose_rule_y) = find_compose_rule_y(frame, chat_area) else {
        return;
    };
    if compose_rule_y < chat_area.y.saturating_add(PET_HEIGHT as u16) {
        return;
    }
    let lane_w = CHAT_ROAM_WIDTH
        .min(chat_area.width / 3)
        .max(PET_WIDTH as u16);
    let lane = Rect::new(
        chat_area.right().saturating_sub(lane_w + 1),
        compose_rule_y.saturating_sub(PET_HEIGHT as u16),
        lane_w,
        PET_HEIGHT as u16,
    );
    draw_chat_ledge_roamer(frame, chat_area, lane, compose_rule_y, view);
}

/// Draw the active pet gently wandering in the top-right spare corner of a
/// non-Home page (`Arcade` menu, `Games`, `Profiles`, `Leaderboard`,
/// `Calendars`).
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

fn draw_chat_ledge_roamer(
    frame: &mut Frame,
    chat_area: Rect,
    lane: Rect,
    compose_rule_y: u16,
    view: &PetView<'_>,
) {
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

    // Only the top 2 rows of the pet overlap the message area; the bottom row
    // sits on the events/activity ticker row, which we freely clear behind the
    // pet so it feels solidly grounded on the Compose rule.
    let upper_clear = |frame: &mut Frame, x: usize| {
        let rect = Rect::new(
            lane.x + x as u16,
            lane.y,
            PET_WIDTH as u16,
            (PET_HEIGHT as u16).saturating_sub(1),
        );
        cells_are_blank(frame, rect)
    };

    let mut chosen_x = None;
    for x in art.position.0..=travel.x {
        if upper_clear(frame, x) {
            chosen_x = Some(x);
            break;
        }
    }

    let events_y = compose_rule_y.saturating_sub(1);
    let (drawn_rect, pos) = if let Some(x) = chosen_x {
        let pos = (x, 0);
        art.position = pos;
        let footprint_x = lane.x + x as u16;
        clear_events_strip(frame, chat_area, footprint_x, PET_WIDTH as u16, events_y);
        let drawn = draw_pet(frame, lane, body, art);
        (drawn, pos)
    } else {
        // Rare case: a full-width message reaches the rightmost 8 columns of
        // the bottom 2 chat rows. Duck down onto the events row so the pet
        // peeks over the Compose rule instead of vanishing.
        let pos = (travel.x, 0);
        art.position = pos;
        let peek_x = lane.x + travel.x as u16;
        clear_events_strip(frame, chat_area, peek_x, PET_WIDTH as u16, events_y);
        let lines = art_lines(body, art, 0);
        let peek_idx = match body.form {
            Form::Baby => 2,
            _ => 1,
        };
        let peek_rect = Rect::new(peek_x, events_y, PET_WIDTH as u16, 1);
        if let Some(line) = lines.into_iter().nth(peek_idx) {
            frame.render_widget(Paragraph::new(line), peek_rect);
        }
        (peek_rect, pos)
    };

    // Embed any subtle action nudge directly into the right side of the
    // `── Compose ──` rule (only over bare `─` dashes so it never covers the
    // composer title).
    let (nudge_row, treat_row) = draw_compose_rule_nudge(frame, chat_area, compose_rule_y, state);

    record_roamer_slots(
        view,
        drawn_rect,
        PetFrameInputs {
            travel,
            zone: drawn_rect,
            neighbours: Neighbours::default(),
            position: pos,
            home,
            rows: [nudge_row, None],
            treat: treat_row,
        },
    );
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
    // straight through to chat messages instead of throwing a ball.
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
    // Start above the bottom rule (`bottom - 3`) and scan upward up to 7 rows.
    let start_y = chat_area.bottom().saturating_sub(3);
    let min_y = chat_area
        .bottom()
        .saturating_sub(9)
        .max(chat_area.y.saturating_add(PET_HEIGHT as u16));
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

/// Blank out the pet's footprint (plus a 1-cell breathing space to its left)
/// on the events ticker row so ticker text never collides with the pet's feet.
fn clear_events_strip(frame: &mut Frame, chat_area: Rect, x: u16, width: u16, y: u16) {
    let area = frame.area();
    if y < area.y || y >= area.bottom() {
        return;
    }
    let left = x.saturating_sub(1).max(chat_area.x).max(area.x);
    let right = x
        .saturating_add(width)
        .min(chat_area.right())
        .min(area.right());
    let buf = frame.buffer_mut();
    for cx in left..right {
        buf[(cx, y)].reset();
    }
}

/// Draw a subtle `egg ready! [p]` / `treat waiting! [p]` / `guest here! [p]`
/// badge embedded in the right side of the `── Compose ──` rule.
fn draw_compose_rule_nudge(
    frame: &mut Frame,
    chat_area: Rect,
    compose_rule_y: u16,
    state: &super::session::PetState,
) -> (Option<Rect>, Option<Rect>) {
    let nudge = if state.ready_to_hatch() {
        Some((" egg ready! [p] ", false))
    } else if state.waiting().is_some() {
        Some((" treat waiting! [p] ", true))
    } else if !state.guests().is_empty() {
        Some((" guest here! [p] ", false))
    } else {
        None
    };
    let Some((text, is_treat)) = nudge else {
        return (None, None);
    };
    let text_w = text.len() as u16;
    // Leave 2 `─` rule cells to the right so the badge looks tucked into the bar.
    let nx = chat_area.right().saturating_sub(text_w + 2);
    let area = frame.area();
    if compose_rule_y >= area.bottom()
        || nx < chat_area.x.saturating_add(2)
        || nx + text_w > area.right()
    {
        return (None, None);
    }
    let rect = Rect::new(nx, compose_rule_y, text_w, 1);
    if !cells_are_rule(frame, rect) {
        return (None, None);
    }
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            text,
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        ))),
        rect,
    );
    if is_treat {
        (None, Some(rect))
    } else {
        (Some(rect), None)
    }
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

fn cells_are_rule(frame: &mut Frame, rect: Rect) -> bool {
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
            if !matches!(sym, "─" | "━" | "═") {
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
    async fn chat_roamer_perches_on_compose_rule_and_eats_events_ticker() {
        let state = test_pet_state("roam-ledge", true, 5).await;
        let rect_slot = Cell::new(None);
        let frame_slot = Cell::new(None);
        let view = PetView {
            state: &state,
            pet_rect_slot: Some(&rect_slot),
            frame_slot: Some(&frame_slot),
        };
        let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
        let chat_area = Rect::new(0, 0, 80, 16);
        let long_ticker = "· PaddlingSpoke joined (13m) · bartender joined (1h) · minefield board 1 is open in the Arcade (1h)";
        terminal
            .draw(|frame| {
                draw_mock_chat(frame, chat_area, "  qwe", long_ticker);
                draw_chat_roamer(frame, chat_area, &view);
            })
            .unwrap();

        let drawn = rect_slot.get().expect("pet should draw on compose ledge");
        // Compose rule is at y = 13, so feet sit on events row y = 12 (bottom = 13).
        assert_eq!(drawn.bottom(), 13);
        assert_eq!(drawn.height, PET_HEIGHT as u16);
        assert!(frame_slot.get().is_some());
    }

    #[tokio::test]
    async fn chat_roamer_ducks_to_peek_on_events_row_when_bottom_message_is_full_width() {
        let state = test_pet_state("roam-duck", true, 5).await;
        let rect_slot = Cell::new(None);
        let frame_slot = Cell::new(None);
        let view = PetView {
            state: &state,
            pet_rect_slot: Some(&rect_slot),
            frame_slot: Some(&frame_slot),
        };
        let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
        let chat_area = Rect::new(0, 0, 80, 16);
        let full_width_msg = "x".repeat(80);
        terminal
            .draw(|frame| {
                draw_mock_chat(frame, chat_area, &full_width_msg, "· events ticker");
                draw_chat_roamer(frame, chat_area, &view);
            })
            .unwrap();

        // Pet never vanishes — it ducks to a 1-row peek on the events row (y = 12),
        // leaving the full-width message on y = 11 completely untouched.
        let drawn = rect_slot
            .get()
            .expect("pet should peek instead of vanishing");
        assert_eq!(drawn.y, 12);
        assert_eq!(drawn.height, 1);
        let buf = terminal.backend().buffer();
        assert_eq!(buf[(79, 11)].symbol(), "x");
    }

    #[tokio::test]
    async fn chat_roamer_embeds_egg_ready_nudge_into_compose_rule() {
        let state = test_pet_state("roam-egg", false, 2).await;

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

        let inputs = frame_slot.get().expect("frame inputs recorded");
        let nudge = inputs.rows[0].expect("egg ready nudge on compose rule");
        assert_eq!(nudge.y, 13);
        let buf = terminal.backend().buffer();
        let row_text: String = (0..80).map(|x| buf[(x, 13)].symbol()).collect();
        assert!(row_text.contains("egg ready! [p]"), "row was: {row_text}");
        assert!(row_text.contains("Compose (press i)"));
    }
}
