use super::*;
use crate::app::bonsai::state::{BonsaiGraph, Branch, BranchStatus};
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
