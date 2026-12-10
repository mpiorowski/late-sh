//! Free-roaming pet overlay: lets the active pet wander in the top-right
//! spare corner of chat (when no dedicated `TileKind::Pet` box is on Home)
//! and on other pages (`Games`, `Profiles`, `Leaderboard`, `Calendars`),
//! never overwriting a single cell of real content.
//!
//! Clicking the roaming pet runs the normal pet click chain (hatch, pat,
//! treat, trick), right-clicking opens the Care Modal, and clicking its
//! subtle `egg ready! p` / `treat! p` nudge opens care or gives the treat.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use super::session::{PET_HEIGHT, PET_WIDTH, PetFrameInputs, PetTravel};
use super::ui::{Neighbours, PetArt, PetPose, PetView, draw_pet, pet_position};
use crate::app::common::theme;

/// Horizontal roaming lane width in the top-right of chat.
const CHAT_ROAM_WIDTH: u16 = 22;
/// Horizontal roaming lane width in the top-right margin of other pages.
const PAGE_ROAM_WIDTH: u16 = 18;
/// Minimum chat/page dimensions before a roaming pet appears.
const MIN_CHAT_WIDTH: u16 = 46;
const MIN_CHAT_HEIGHT: u16 = 10;
const MIN_PAGE_WIDTH: u16 = 50;
const MIN_PAGE_HEIGHT: u16 = 10;

/// Draw the active pet roaming in the top-right corner of the active chat
/// pane (just below the room title rule, leaving all chat messages intact).
pub(crate) fn draw_chat_roamer(frame: &mut Frame, chat_area: Rect, view: &PetView<'_>) {
    if chat_area.width < MIN_CHAT_WIDTH || chat_area.height < MIN_CHAT_HEIGHT {
        return;
    }
    let lane_w = CHAT_ROAM_WIDTH
        .min(chat_area.width / 3)
        .max(PET_WIDTH as u16);
    // Start 1 row below the top border/title and 1 column inside the right edge.
    let lane = Rect::new(
        chat_area.right().saturating_sub(lane_w + 1),
        chat_area.y.saturating_add(1),
        lane_w,
        PET_HEIGHT as u16,
    );
    draw_roamer_in_lane(frame, lane, view, true);
}

/// Draw the active pet gently wandering in the top-right spare corner of a
/// non-Home page (`Games`, `Profiles`, `Leaderboard`, `Calendars`).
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
    draw_roamer_in_lane(frame, lane, view, false);
}

fn draw_roamer_in_lane(frame: &mut Frame, lane: Rect, view: &PetView<'_>, allow_nudge: bool) {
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

    // Check whether the pet's target 8x3 cells are completely blank. If long
    // chat text extends into its current stroll column, politely step to the
    // far right of the lane; if that's occupied too, skip this frame so we
    // never overwrite a single character of chat or page UI.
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

    // Subtle 1-row nudge right under the roaming pet when the egg is ready to
    // hatch (fixing the 50% unhatched-egg leak!) or a treat is waiting, or
    // when friends' pets are visiting! Only drawn if those cells are blank.
    let mut nudge_row = None;
    let mut treat_row = None;
    if allow_nudge {
        let nudge = if state.ready_to_hatch() {
            Some(("egg ready! [p]", false))
        } else if state.waiting().is_some() {
            Some(("treat waiting! [p]", true))
        } else if !state.guests().is_empty() {
            Some(("guest here! [p]", false))
        } else {
            None
        };
        if let Some((text, is_treat)) = nudge {
            let text_w = text.len() as u16;
            let nx = lane.right().saturating_sub(text_w);
            let ny = lane.bottom();
            let area = frame.area();
            if ny < area.bottom() && nx >= area.x && nx + text_w <= area.right() {
                let rect = Rect::new(nx, ny, text_w, 1);
                if cells_are_blank(frame, rect) {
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
                        treat_row = Some(rect);
                    } else {
                        nudge_row = Some(rect);
                    }
                }
            }
        }
    }

    if let Some(slot) = view.pet_rect_slot {
        slot.set(Some(drawn_rect));
    }
    // Keep `zone` tight to the pet's own body so clicks elsewhere in chat pass
    // straight through to chat messages instead of throwing a ball!
    let inputs = PetFrameInputs {
        travel,
        zone: drawn_rect,
        neighbours: Neighbours::default(),
        position: pos,
        home: pet_position(
            PetPose::for_frame(body, Neighbours::default(), None, tick),
            tick,
            travel,
        ),
        rows: [nudge_row, None],
        treat: treat_row,
    };
    if let Some(slot) = view.frame_slot {
        slot.set(Some(inputs));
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
