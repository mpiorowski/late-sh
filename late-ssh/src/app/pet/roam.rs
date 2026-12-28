//! Free-roaming pet overlay:
//! - In Home's active chat (when no dedicated `TileKind::Pet` tile is placed),
//!   a compact 1-row mini pet strolls directly along the bare `─────` dashes
//!   of the `── Compose ──` rule (zero rows eaten, zero text eaten, zero
//!   flicker), while the full 3-row evolved pet appears in spars, the `p` care
//!   modal, profiles, and Arcade.
//! - On non-Home pages (`Arcade` menu, `Games`, `Profiles`, `Leaderboard`,
//!   `Calendars`), the full 3-row pet wanders in the top-right spare corner
//!   without overwriting content cells.
//!
//! Clicking the roaming pet runs the normal pet click chain (hatch, pat,
//! treat), right-clicking opens the Care Modal, and clicking its
//! `egg! [p]` / `treat! [p]` / `2 came by [p]` badge on the Compose rule
//! opens care or gives the treat; with nothing waiting the badge is a quiet
//! `[p]`, the care box's key. A pet that came calling walks the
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

    // Reserve space on the far right of the bare rule for the badge, if
    // both fit: an egg ready to hatch, a treat waiting, or the pats and
    // calls nobody has looked at yet (the care box marks them seen, and its
    // `came by` row names them). With nothing waiting it is the care box's
    // key alone, drawn as a key, so the pet always says how it is opened.
    let unseen = state.visitors().len();
    let loud = Style::default()
        .fg(theme::AMBER_GLOW())
        .add_modifier(Modifier::BOLD);
    let (text, badge_style, is_treat) = if state.ready_to_hatch() {
        (" egg! [p] ".to_string(), loud, false)
    } else if state.waiting().is_some() {
        (" treat! [p] ".to_string(), loud, true)
    } else if unseen > 0 {
        (format!(" {unseen} came by [p] "), loud, false)
    } else {
        (
            " [p] ".to_string(),
            // The care box's own key colour.
            Style::default()
                .fg(theme::AMBER_DIM())
                .add_modifier(Modifier::BOLD),
            false,
        )
    };

    // Compute a preliminary sprite width to know how much bare rule we need.
    let zero_travel = PetTravel { x: 0, y: 0 };
    let pose = PetPose::for_frame(body, Neighbours::default(), None, tick);
    let sample_art = PetArt::at(body, pose, tick, zero_travel);
    let (_, sprite_w) = mini_line(body, sample_art);

    let total_usable = usable_right.saturating_sub(usable_left);
    if total_usable < sprite_w {
        return;
    }

    let mut nudge_row = None;
    let mut treat_row = None;
    let mut pet_lane_right = usable_right;

    let badge_w = text.chars().count() as u16;
    // Need 2 dashes between the mini pet lane and the badge.
    if total_usable >= sprite_w + badge_w + 2 {
        let badge_x = usable_right.saturating_sub(badge_w);
        let badge_rect = Rect::new(badge_x, compose_rule_y, badge_w, 1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(text, badge_style))),
            badge_rect,
        );
        if is_treat {
            treat_row = Some(badge_rect);
        } else {
            nudge_row = Some(badge_rect);
        }
        pet_lane_right = badge_x.saturating_sub(2);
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
        mini_line(body, PetArt::at(body, pose, tick, zero_travel))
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
    let (line, actual_w) = mini_line(body, art);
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
    // At least a pet wide and exactly a pet tall, so the pet always fits.
    let lane = Rect::new(
        page_area.right().saturating_sub(lane_w + 1),
        page_area.y.saturating_add(1),
        lane_w,
        PET_HEIGHT as u16,
    );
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

    // Where its walk has it, else the lane's right end, else nowhere: the
    // pet never covers a drawn cell.
    let edge = (travel.x, 0);
    art.position = if cells_are_blank(frame, pet_rect_at(lane, art.position)) {
        art.position
    } else if cells_are_blank(frame, pet_rect_at(lane, edge)) {
        edge
    } else {
        return;
    };
    let drawn_rect = draw_pet(frame, lane, body, art);

    record_roamer_slots(
        view,
        PetFrameInputs {
            travel,
            zone: drawn_rect,
            neighbours: Neighbours::default(),
            position: art.position,
            home,
            rows: [None, None],
            treat: None,
        },
    );
}

fn record_roamer_slots(view: &PetView<'_>, inputs: PetFrameInputs) {
    if let Some(slot) = view.pet_rect_slot {
        slot.set(Some(inputs.zone));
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
#[path = "roam_test.rs"]
mod roam_test;
