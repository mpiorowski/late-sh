use super::*;
use crate::app::bonsai::render::branch_at;
use crate::app::bonsai::state::{BonsaiGraph, Branch, BranchStatus};
use ratatui::{Terminal, backend::TestBackend};
use uuid::Uuid;

fn state_with_branch_count(count: usize) -> BonsaiState {
    let mut state = BonsaiState::fallback(Uuid::nil(), 42);
    let branches: Vec<Branch> = (1..=count as i32)
        .map(|id| Branch {
            id,
            parent_id: (id > 1).then_some(1),
            start_x: 0,
            start_y: 0,
            end_x: 0,
            end_y: 1,
            thickness: 1,
            age: 0,
            vigor: 70,
            status: BranchStatus::Growing,
            bend_x: 0,
            bend_y: 0,
            last_pruned_day: None,
            ramification: 0,
            last_pinched_age: None,
        })
        .collect();
    state.graph = BonsaiGraph {
        version: 1,
        next_id: count as i32 + 1,
        branches,
    };
    state
}

fn summary_text(state: &BonsaiState) -> String {
    summary_line(state, theme::SUCCESS(), status_label(state))
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// The status row counts branches against the cap, and at the cap the
/// count tells the player to cut (user feedback: a tree that stopped
/// growing read as a bug).
#[test]
fn the_summary_counts_branches_against_the_cap() {
    let growing = state_with_branch_count(42);
    let full = state_with_branch_count(MAX_BRANCHES);
    assert_eq!(
        (summary_text(&growing), summary_text(&full)),
        (
            format!(
                "Day {} · vigor {} · stress {} · {} · 42/{MAX_BRANCHES} branches",
                growing.age_days,
                growing.vigor,
                growing.water_stress,
                status_label(&growing)
            ),
            format!(
                "Day {} · vigor {} · stress {} · {} · {MAX_BRANCHES}/{MAX_BRANCHES} full: cut to make room",
                full.age_days,
                full.vigor,
                full.water_stress,
                status_label(&full)
            ),
        )
    );
}

/// The tree sways under the pointer, so a click is read back through the
/// sway of the frame it was aimed at: the crown's glyph picks the crown at
/// every phase.
#[test]
fn a_click_lands_on_the_glyph_it_was_aimed_at_at_every_sway() {
    let mut state = state_with_branch_count(2);
    state.graph.branches[1].end_x = 3;
    state.graph.branches[1].start_x = 3;
    state.graph.branches[1].start_y = 22;
    state.graph.branches[1].end_y = 23;
    let area = Rect::new(4, 2, CANVAS_WIDTH as u16 + 10, CANVAS_HEIGHT as u16 + 1);
    let mut columns = std::collections::BTreeSet::new();

    for wall_tick in 0..48 {
        let mut terminal =
            Terminal::new(TestBackend::new(area.right() + 2, area.bottom() + 2)).expect("terminal");
        let mut hit = None;
        terminal
            .draw(|frame| hit = Some(draw_tree(frame, area, &state, wall_tick)))
            .expect("draw");
        let hit = hit.expect("the tree drew");
        let buffer = terminal.backend().buffer();
        let row = area.y + CANVAS_HEIGHT as u16 - 2 - 23;
        let column = (area.x..area.right())
            .find(|x| buffer[(*x, row)].symbol() != " ")
            .expect("the crown is on its row");
        columns.insert(column);

        let (x, y) = hit.canvas_cell(column, row).expect("inside the tree");
        assert_eq!(
            (x, y),
            (CANVAS_WIDTH as isize / 2 + 3, CANVAS_HEIGHT as isize - 25)
        );
        assert_eq!(branch_at(&state, x, y), Some(2));
    }
    assert_eq!(columns.len(), 3, "the crown swayed both ways");
}
