use super::*;

fn state_for_graph(graph: BonsaiGraph, selected_branch_id: Option<i32>) -> BonsaiState {
    let today = BonsaiService::today();
    BonsaiState {
        user_id: Uuid::nil(),
        seed: 42,
        planted_at: Utc::now(),
        last_watered: None,
        is_alive: true,
        vigor: 70,
        water_stress: 0,
        last_simulated_date: today,
        age_days: 0,
        graph,
        selected_branch_id,
        mode: BonsaiMode::Inspect,
        message: None,
        revision: 0,
        decay_protection: None,
    }
}

fn graph_with_two_editable_tips() -> BonsaiGraph {
    let mut graph = seeded_graph(42);
    graph
        .add_branch(ROOT_BRANCH_ID, -1, 1, 1, 1, 65)
        .expect("left tip");
    graph
        .add_branch(ROOT_BRANCH_ID, 1, 1, 1, 1, 65)
        .expect("right tip");
    graph
}

fn graph_with_two_isolated_tips() -> BonsaiGraph {
    let mut graph = seeded_graph(42);
    let left_1 = graph
        .add_branch(ROOT_BRANCH_ID, -1, 1, 1, 1, 65)
        .expect("left child");
    let left_2 = graph.add_branch(left_1, -1, 1, 1, 1, 65).expect("left mid");
    graph.add_branch(left_2, -1, 1, 1, 1, 65).expect("left tip");
    let right_1 = graph
        .add_branch(ROOT_BRANCH_ID, 1, 1, 1, 1, 65)
        .expect("right child");
    let right_2 = graph
        .add_branch(right_1, 1, 1, 1, 1, 65)
        .expect("right mid");
    graph
        .add_branch(right_2, 1, 1, 1, 1, 65)
        .expect("right tip");
    graph
}

fn first_editable_tip(graph: &BonsaiGraph) -> i32 {
    graph
        .branches
        .iter()
        .find(|branch| branch.id != ROOT_BRANCH_ID && graph.is_tip(branch.id))
        .expect("editable tip")
        .id
}

fn test_branch(id: i32, parent_id: Option<i32>, start: (i16, i16), end: (i16, i16)) -> Branch {
    Branch {
        id,
        parent_id,
        start_x: start.0,
        start_y: start.1,
        end_x: end.0,
        end_y: end.1,
        thickness: 1,
        age: 0,
        vigor: 70,
        status: BranchStatus::Growing,
        bend_x: 0,
        bend_y: 0,
        last_pruned_day: None,
        ramification: 0,
        last_pinched_age: None,
    }
}

#[test]
fn badge_score_ladder_uses_doubled_thresholds() {
    assert_eq!(badge_glyph_for_score(16), "·");
    assert_eq!(badge_glyph_for_score(17), "⚘");
    assert_eq!(badge_glyph_for_score(40), "⚘");
    assert_eq!(badge_glyph_for_score(41), "🌱");
    assert_eq!(badge_glyph_for_score(80), "🌱");
    assert_eq!(badge_glyph_for_score(81), "🌲");
    assert_eq!(badge_glyph_for_score(150), "🌲");
    assert_eq!(badge_glyph_for_score(151), "🌳");
    assert_eq!(badge_glyph_for_score(240), "🌳");
    assert_eq!(badge_glyph_for_score(241), "🌸");
    assert_eq!(badge_glyph_for_score(360), "🌸");
    assert_eq!(badge_glyph_for_score(361), "🌼");
}

#[test]
fn growth_target_allows_adjacent_unrelated_branch() {
    let mut graph = BonsaiGraph {
        version: 1,
        next_id: 4,
        branches: vec![
            test_branch(ROOT_BRANCH_ID, None, (0, 0), (0, 0)),
            test_branch(2, Some(ROOT_BRANCH_ID), (0, 0), (0, 1)),
            test_branch(3, Some(ROOT_BRANCH_ID), (2, 2), (1, 2)),
        ],
    };

    let grown = grow_tip_once(&mut graph, 2, 42, 75, 0, GrowthCause::Water);

    assert!(grown.is_some());
    assert_eq!(graph.branches.len(), 4);
}

#[test]
fn growth_target_blocks_crossing_branch() {
    let mut crossing_tip = test_branch(2, Some(ROOT_BRANCH_ID), (0, 0), (0, 1));
    crossing_tip.bend_x = 1;
    crossing_tip.bend_y = 1;
    let mut graph = BonsaiGraph {
        version: 1,
        next_id: 4,
        branches: vec![
            test_branch(ROOT_BRANCH_ID, None, (0, 0), (0, 0)),
            crossing_tip,
            test_branch(3, Some(ROOT_BRANCH_ID), (0, 2), (1, 1)),
        ],
    };

    let grown = grow_tip_once(&mut graph, 2, 42, 75, 0, GrowthCause::Water);

    // The wired step (0,1) -> (1,2) would cross branch 3, so it is refused;
    // the tip may still take one of its natural fallbacks instead.
    let crossing_taken = graph
        .branches
        .iter()
        .any(|branch| (branch.end_x, branch.end_y) == (1, 2));
    assert!(!crossing_taken);
    if let Some(new_id) = grown {
        let new_branch = graph.branch(new_id).expect("grown branch");
        assert_ne!((new_branch.end_x, new_branch.end_y), (1, 2));
    }
}

#[test]
fn same_source_forks_can_grow_adjacent_cells() {
    let mut graph = seeded_graph(42);
    let vertical = graph
        .add_branch(ROOT_BRANCH_ID, 0, 1, 1, 1, 65)
        .expect("vertical child");
    let side = graph
        .add_branch(ROOT_BRANCH_ID, -1, 1, 1, 1, 65)
        .expect("same-source side child");

    assert_eq!(graph.branch(vertical).map(|branch| branch.end_x), Some(0));
    assert_eq!(graph.branch(side).map(|branch| branch.end_x), Some(-1));
}

#[test]
fn pruning_finds_descendants_for_clean_removal() {
    let graph = graph_with_two_isolated_tips();
    let selected = graph
        .branches
        .iter()
        .find(|branch| branch.id != ROOT_BRANCH_ID)
        .unwrap()
        .id;
    let before = graph.branches.len();
    let child_ids = descendant_ids(&graph, selected);

    assert!(before > 0);
    assert!(child_ids.iter().all(|id| *id != selected));
    assert_eq!(
        graph.branch(selected).map(|branch| branch.is_alive()),
        Some(true)
    );
}

#[test]
fn seeded_graph_starts_as_one_locked_root_segment() {
    let graph = seeded_graph(42);
    assert_eq!(graph.branches.len(), 1);
    assert_eq!(graph.next_id, 2);
    let trunk = graph.branch(ROOT_BRANCH_ID).expect("trunk");
    assert_eq!((trunk.start_x, trunk.start_y), (0, 0));
    assert_eq!((trunk.end_x, trunk.end_y), (0, 0));
    assert_eq!(trunk.status, BranchStatus::Growing);

    let mut state = state_for_graph(graph, Some(ROOT_BRANCH_ID));
    let rendered = crate::app::bonsai::render::render_ascii(&state, 9, 4, false);
    assert_eq!(rendered.occupied_cells, 1);

    state.prune_selected();
    assert_eq!(state.graph.branches.len(), 1);
    assert_eq!(
        state.message.as_deref(),
        Some("Hard trunk cuts are disabled")
    );
    state.split_selected();
    assert_eq!(
        state
            .graph
            .branch(ROOT_BRANCH_ID)
            .and_then(|branch| branch.last_pruned_day),
        None
    );
    assert_eq!(state.message.as_deref(), Some("The trunk will not split"));
    state.pinch_selected();
    let trunk = state.graph.branch(ROOT_BRANCH_ID).expect("trunk");
    assert_eq!(trunk.status, BranchStatus::Growing);
    assert_eq!(trunk.ramification, 0);
    assert_eq!(state.message.as_deref(), Some("The trunk will not pinch"));
}

/// `w` on a dead tree replants instead of watering: a fresh seed and age,
/// and the day's watering is still open.
#[test]
fn watering_a_dead_tree_replants_it() {
    let old_planted_at = Utc::now() - chrono::Duration::days(12);
    let mut state = state_for_graph(graph_with_two_isolated_tips(), None);
    state.planted_at = old_planted_at;
    state.age_days = 12;
    state.is_alive = false;
    let old_seed = state.seed;
    let today = BonsaiService::today();

    let applied = state.apply(BonsaiCommand::Water, today);

    assert_eq!(applied, Applied::Changed);
    assert!(state.is_alive);
    assert_eq!(state.age_days, 0);
    assert!(state.planted_at > old_planted_at);
    assert_ne!(state.seed, old_seed);
    assert_eq!(state.last_watered, None);
    assert_eq!(state.message.as_deref(), Some("New bonsai planted"));
}

#[test]
fn root_growth_ignores_split_marker_and_creates_one_branch() {
    let mut graph = seeded_graph(42);
    graph.branch_mut(ROOT_BRANCH_ID).unwrap().last_pruned_day = Some(0);

    let new_id = grow_tip_once(&mut graph, ROOT_BRANCH_ID, 42, 75, 0, GrowthCause::Water)
        .expect("root growth");

    assert_eq!(graph.child_ids(ROOT_BRANCH_ID), vec![new_id]);
    let child = graph.branch(new_id).expect("first branch");
    assert_eq!((child.start_x, child.start_y), (0, 0));
    assert_eq!((child.end_x, child.end_y), (0, 1));
    assert_eq!(
        graph
            .branch(ROOT_BRANCH_ID)
            .and_then(|branch| branch.last_pruned_day),
        None
    );
}

#[test]
fn pinched_tip_waits_then_needs_pinching() {
    let mut graph = graph_with_two_editable_tips();
    let tip_id = first_editable_tip(&graph);
    graph.branch_mut(tip_id).unwrap().status = BranchStatus::Pinched;

    let grown = grow_graph_once(&mut graph, 42, 0, 75, 0, GrowthCause::Water, Some(tip_id));

    assert!(grown.iter().all(|(source_id, _)| *source_id != tip_id));
    assert_eq!(
        graph.branch(tip_id).map(|branch| branch.status),
        Some(BranchStatus::NeedsPinch)
    );
}

#[test]
fn grown_graphs_use_one_cell_segments() {
    let mut graph = seeded_graph(42);
    for age_days in 0..12 {
        let _ = grow_graph_once(&mut graph, 42, age_days, 90, 0, GrowthCause::Water, None);
    }

    assert!(graph.branches.len() > 1);
    assert!(graph.branches.iter().all(|branch| branch.length() <= 1));
}

#[test]
fn growth_adds_child_segment_without_extending_source() {
    let mut graph = graph_with_two_editable_tips();
    let tip_id = first_editable_tip(&graph);
    let before = graph.branch(tip_id).unwrap().clone();

    let new_id = grow_tip_once(&mut graph, tip_id, 42, 75, 0, GrowthCause::Water).unwrap();

    assert_eq!(graph.branch(tip_id).unwrap().end_x, before.end_x);
    assert_eq!(graph.branch(tip_id).unwrap().end_y, before.end_y);
    assert_eq!(graph.branch(new_id).unwrap().parent_id, Some(tip_id));
    assert_eq!(graph.branch(new_id).unwrap().length(), 1);
}

#[test]
fn downward_wire_grows_a_drooping_segment() {
    let mut graph = graph_with_two_isolated_tips();
    let tip_id = first_editable_tip(&graph);
    let tip_before = graph.branch(tip_id).unwrap().clone();
    graph.branch_mut(tip_id).unwrap().bend_y = -1;

    let new_id = grow_tip_once(&mut graph, tip_id, 42, 75, 0, GrowthCause::Water).unwrap();
    let child = graph.branch(new_id).unwrap();

    assert_eq!(child.end_y, tip_before.end_y - 1);
    assert!(child.end_y >= 1);
}

fn steer_and_grow(graph: BonsaiGraph, tip_id: i32, dx: i8, dy: i8) -> (Branch, Branch) {
    let tip_before = graph.branch(tip_id).unwrap().clone();
    let mut state = state_for_graph(graph, Some(tip_id));
    let applied = state.apply(
        BonsaiCommand::Branch {
            branch_id: tip_id,
            action: BranchAction::Bend { dx, dy },
        },
        BonsaiService::today(),
    );
    assert_eq!(applied, Applied::Changed);

    let new_id = grow_tip_once(&mut state.graph, tip_id, 42, 75, 0, GrowthCause::Water).unwrap();
    (tip_before, state.graph.branch(new_id).unwrap().clone())
}

/// Steering up means up, whichever way the tip already leans.
#[test]
fn steering_a_diagonal_tip_up_grows_straight_up() {
    let graph = graph_with_two_isolated_tips();
    let tip_id = first_editable_tip(&graph);

    let (tip, child) = steer_and_grow(graph, tip_id, 0, 1);

    assert_eq!((child.end_x, child.end_y), (tip.end_x, tip.end_y + 1));
}

/// The diagonal keys mean their direction, whichever way the tip already
/// leans: toward its lean or against it.
#[test]
fn steering_a_diagonal_grows_that_diagonal() {
    for (dx, dy) in [(-1, 1), (1, 1)] {
        let graph = graph_with_two_isolated_tips();
        let tip_id = first_editable_tip(&graph);

        let (tip, child) = steer_and_grow(graph, tip_id, dx, dy);

        assert_eq!(
            (child.end_x, child.end_y),
            (tip.end_x + i16::from(dx), tip.end_y + i16::from(dy))
        );
    }
}

/// A tip grown off a wire inherits its lean; a new steer replaces that
/// lean instead of adding to it.
#[test]
fn a_steer_replaces_the_inherited_lean() {
    let mut graph = graph_with_two_isolated_tips();
    let tip_id = first_editable_tip(&graph);
    graph.branch_mut(tip_id).unwrap().bend_x = -1;

    let (tip, child) = steer_and_grow(graph, tip_id, 0, 1);

    assert_eq!((child.end_x, child.end_y), (tip.end_x, tip.end_y + 1));
}

#[test]
fn growth_wave_advances_multiple_tips() {
    let mut graph = graph_with_two_editable_tips();
    let before = graph.branches.len();

    let grown = grow_graph_once(&mut graph, 42, 0, 75, 0, GrowthCause::Water, None);

    assert!(grown.len() >= 2);
    assert!(graph.branches.len() >= before + grown.len());
}

#[test]
fn growth_wave_prioritizes_pending_split_tips() {
    let mut graph = graph_with_two_isolated_tips();
    let extra_tip_id = first_editable_tip(&graph);
    let preferred_tip_id = graph
        .branches
        .iter()
        .find(|branch| {
            branch.id != extra_tip_id && branch.id != ROOT_BRANCH_ID && graph.is_tip(branch.id)
        })
        .unwrap()
        .id;
    graph.branch_mut(extra_tip_id).unwrap().last_pruned_day = Some(0);

    let grown = grow_graph_once(
        &mut graph,
        42,
        0,
        20,
        20,
        GrowthCause::Daily,
        Some(preferred_tip_id),
    );

    assert!(
        grown
            .iter()
            .any(|(source_id, _)| *source_id == extra_tip_id)
    );
    assert!(
        graph
            .child_ids(extra_tip_id)
            .iter()
            .filter(|id| graph.branch(**id).is_some_and(Branch::is_tip_candidate))
            .count()
            >= 2
    );
}

#[test]
fn marked_tip_splits_on_next_growth() {
    let mut graph = graph_with_two_isolated_tips();
    let tip_id = first_editable_tip(&graph);
    graph.branch_mut(tip_id).unwrap().last_pruned_day = Some(0);

    grow_tip_once(&mut graph, tip_id, 42, 75, 0, GrowthCause::Water).unwrap();

    assert_eq!(graph.child_ids(tip_id).len(), 2);
    assert_eq!(graph.branch(tip_id).unwrap().last_pruned_day, None);
}

#[test]
fn growth_keeps_ramification_on_cutback_spot() {
    let mut graph = graph_with_two_editable_tips();
    let tip_id = first_editable_tip(&graph);
    graph.branch_mut(tip_id).unwrap().ramification = 2;

    let new_id = grow_tip_once(&mut graph, tip_id, 42, 75, 0, GrowthCause::Water).unwrap();

    assert_eq!(graph.branch(tip_id).unwrap().ramification, 2);
    assert_eq!(graph.branch(new_id).unwrap().ramification, 0);
}

#[test]
fn stress_raises_side_shoot_chance() {
    let graph = graph_with_two_editable_tips();
    let tip_id = first_editable_tip(&graph);
    let tip = graph.branch(tip_id).unwrap().clone();
    let plain = side_shoot_threshold(GrowthCause::Water, &tip, 70, 0);
    let stressed = side_shoot_threshold(GrowthCause::DryDay, &tip, 35, 80);

    assert!(stressed > plain);
}

#[test]
fn simulate_day_holds_stress_and_vigor_steady_on_a_protected_day() {
    let mut state = state_for_graph(seeded_graph(42), None);
    state.water_stress = 50;
    state.vigor = 50;
    state.last_watered = None; // would otherwise count as a dry day
    let today = BonsaiService::today();
    state.decay_protection = Some(BonsaiDecayProtection {
        starts_at: Utc::now() - chrono::Duration::days(1),
        ends_at: Utc::now() + chrono::Duration::days(13),
    });

    state.simulate_day(today);

    assert_eq!(state.water_stress, 50);
    assert_eq!(state.vigor, 50);
    assert!(state.is_alive);
}

#[test]
fn simulate_day_applies_dry_day_penalty_without_protection() {
    let mut state = state_for_graph(seeded_graph(42), None);
    state.water_stress = 50;
    state.vigor = 50;
    state.last_watered = None;
    state.decay_protection = None;

    state.simulate_day(BonsaiService::today());

    assert_eq!(state.water_stress, 61);
    assert_eq!(state.vigor, 43);
}

#[test]
fn simulate_day_protection_does_not_extend_past_its_window() {
    let mut state = state_for_graph(seeded_graph(42), None);
    state.water_stress = 50;
    state.vigor = 50;
    state.last_watered = None;
    state.decay_protection = Some(BonsaiDecayProtection {
        starts_at: Utc::now() - chrono::Duration::days(20),
        ends_at: Utc::now() - chrono::Duration::days(1),
    });

    state.simulate_day(BonsaiService::today());

    // The window already lapsed, so today gets the normal dry-day penalty.
    assert_eq!(state.water_stress, 61);
    assert_eq!(state.vigor, 43);
}

#[test]
fn simulate_day_still_recovers_on_a_watered_day_under_protection() {
    let today = BonsaiService::today();
    let mut state = state_for_graph(seeded_graph(42), None);
    state.water_stress = 50;
    state.vigor = 50;
    state.last_watered = Some(today);
    state.decay_protection = Some(BonsaiDecayProtection {
        starts_at: Utc::now() - chrono::Duration::days(1),
        ends_at: Utc::now() + chrono::Duration::days(13),
    });

    state.simulate_day(today);

    // The shield neutralizes dry days; it must never cancel the recovery a
    // watered day earns, or buying it would leave a tended tree worse off.
    assert_eq!(state.water_stress, 46);
    assert_eq!(state.vigor, 52);
}

#[test]
fn simulate_day_protection_keeps_an_already_spent_tree_alive() {
    let mut state = state_for_graph(seeded_graph(42), None);
    state.water_stress = 100;
    state.vigor = 0;
    state.last_watered = None;
    state.decay_protection = Some(BonsaiDecayProtection {
        starts_at: Utc::now() - chrono::Duration::days(1),
        ends_at: Utc::now() + chrono::Duration::days(13),
    });

    state.simulate_day(BonsaiService::today());

    assert!(state.is_alive);
}

/// One watering a day, for everyone: the second press the same day is
/// refused and leaves the tree exactly as the first left it.
#[test]
fn a_second_watering_the_same_day_is_refused() {
    let mut state = state_for_graph(seeded_graph(42), None);
    state.vigor = 50;
    state.water_stress = 40;
    let today = BonsaiService::today();
    let water = BonsaiCommand::Water;

    assert_eq!(state.apply(water, today), Applied::Watered);
    assert_eq!(state.last_watered, Some(today));
    assert_eq!(state.vigor, 68);
    assert_eq!(state.water_stress, 5);
    let after_first = state.to_write();

    assert_eq!(state.apply(water, today), Applied::Unchanged);
    assert_eq!(state.message.as_deref(), Some("Already watered today"));
    let after_second = state.to_write();
    assert_eq!(after_second.branch_graph, after_first.branch_graph);
    assert_eq!(after_second.vigor, after_first.vigor);
    assert_eq!(after_second.water_stress, after_first.water_stress);
    assert_eq!(after_second.last_watered, after_first.last_watered);
}

/// An action works on the branch the acting session had under its cursor,
/// not on the cursor stored with the row by whoever acted last.
#[test]
fn an_action_lands_on_the_branch_the_command_names() {
    let graph = graph_with_two_editable_tips();
    let tips: Vec<i32> = graph
        .branches
        .iter()
        .filter(|branch| branch.id != ROOT_BRANCH_ID && graph.is_tip(branch.id))
        .map(|branch| branch.id)
        .collect();
    let (stored_cursor, session_cursor) = (tips[0], tips[1]);
    let mut state = state_for_graph(graph, Some(stored_cursor));

    let applied = state.apply(
        BonsaiCommand::Branch {
            branch_id: session_cursor,
            action: BranchAction::Prune,
        },
        BonsaiService::today(),
    );

    assert_eq!(applied, Applied::Changed);
    assert!(state.graph.branch(session_cursor).is_none());
    assert!(state.graph.branch(stored_cursor).is_some());
}

/// Another session pruned the branch this one still shows under its
/// cursor. The action is refused outright: it never falls through to the
/// cursor stored with the row, which this session never picked.
#[test]
fn an_action_on_a_vanished_branch_changes_nothing() {
    let graph = graph_with_two_editable_tips();
    let stored_cursor = first_editable_tip(&graph);
    let mut state = state_for_graph(graph, Some(stored_cursor));
    let before = state.to_write();
    let vanished = 9_999;
    assert!(state.graph.branch(vanished).is_none());

    let applied = state.apply(
        BonsaiCommand::Branch {
            branch_id: vanished,
            action: BranchAction::Prune,
        },
        BonsaiService::today(),
    );

    assert_eq!(applied, Applied::Unchanged);
    assert_eq!(state.message.as_deref(), Some("Selected branch vanished"));
    let after = state.to_write();
    assert_eq!(after.branch_graph, before.branch_graph);
    assert_eq!(after.selected_branch_id, before.selected_branch_id);
    assert_eq!(after.vigor, before.vigor);
}

/// A tip at its length budget forks instead of extending, so the tree
/// gains density rather than height.
#[test]
fn a_tip_at_its_run_budget_forks_instead_of_extending() {
    let mut graph = graph_with_two_isolated_tips();
    let tip_id = first_editable_tip(&graph);
    assert_eq!(order_and_run(&graph, tip_id), (1, 3));
    let extended = grow_tip_once(&mut graph, tip_id, 42, 75, 0, GrowthCause::Water)
        .expect("one more cell under budget");
    assert_eq!(order_and_run(&graph, extended), (1, 4));

    grow_tip_once(&mut graph, extended, 42, 75, 0, GrowthCause::Water).expect("fork");

    assert_eq!(graph.child_ids(extended).len(), 2);
}

/// Nothing grows past the canvas edge, whichever path adds the branch.
#[test]
fn growth_never_leaves_the_canvas() {
    let mut graph = seeded_graph(42);
    for age_days in 0..60 {
        let _ = grow_graph_once(&mut graph, 42, age_days, 90, 0, GrowthCause::Water, None);
    }

    assert!(graph.branches.len() > 10);
    assert!(
        graph
            .branches
            .iter()
            .all(|branch| { branch.end_x.abs() <= TIP_MAX_ABS_X && branch.end_y <= TIP_MAX_Y })
    );
}

/// A tree planted before the fixed canvas is cut back to the pot at load,
/// downstream branches included, and the trunk is never touched.
#[test]
fn repot_cuts_everything_outside_the_canvas() {
    let mut graph = seeded_graph(42);
    let inside = graph
        .add_branch(ROOT_BRANCH_ID, 1, 1, 1, 1, 65)
        .expect("inside");
    let outside_x = TIP_MAX_ABS_X + 7;
    graph
        .branches
        .push(test_branch(50, Some(inside), (1, 1), (outside_x, 3)));
    graph
        .branches
        .push(test_branch(51, Some(50), (outside_x, 3), (outside_x, 4)));
    graph.next_id = 52;

    let removed = repot_into_canvas(&mut graph);

    assert_eq!(removed, 2);
    assert!(graph.branch(ROOT_BRANCH_ID).is_some());
    assert!(graph.branch(inside).is_some());
    assert!(graph.branch(50).is_none());
    assert!(graph.branch(51).is_none());
}

/// A full tree still cycles its pinches: the wave's bookkeeping runs at
/// the cap even though nothing new can be added.
#[test]
fn a_pinch_still_sets_on_a_full_tree() {
    let mut graph = graph_with_two_editable_tips();
    let tip_id = first_editable_tip(&graph);
    graph.branch_mut(tip_id).unwrap().status = BranchStatus::Pinched;
    while graph.branches.len() < MAX_BRANCHES {
        let filler = graph.branches.len() as i32 + 100;
        graph
            .branches
            .push(test_branch(filler, None, (30, 20), (30, 20)));
    }

    let grown = grow_graph_once(&mut graph, 42, 0, 75, 0, GrowthCause::Water, None);

    assert!(grown.is_empty());
    assert_eq!(graph.branches.len(), MAX_BRANCHES);
    assert_eq!(
        graph.branch(tip_id).map(|branch| branch.status),
        Some(BranchStatus::NeedsPinch)
    );
}

/// Snipping a shoot from the last couple of growth waves is upkeep: it
/// costs no vigor, so a finished shape can be held while the tree heals.
#[test]
fn trimming_fresh_growth_costs_no_vigor() {
    let mut graph = seeded_graph(42);
    let arm = graph
        .add_branch(ROOT_BRANCH_ID, -1, 1, 1, 1, 65)
        .expect("arm");
    let shoot = graph.add_branch(arm, -1, 1, 1, 1, 65).expect("shoot");
    graph.branch_mut(arm).unwrap().age = 40;
    graph.branch_mut(shoot).unwrap().age = FRESH_SHOOT_MAX_AGE;
    let mut state = state_for_graph(graph, Some(shoot));

    assert!(state.prune_selected());

    assert!(state.graph.branch(shoot).is_none());
    assert_eq!(state.vigor, 70);
    assert_eq!(state.message.as_deref(), Some("Trimmed fresh growth"));
}

/// Cutting into established wood takes the shoots it carries with it and
/// still costs vigor, however young those shoots are.
#[test]
fn cutting_established_wood_costs_vigor() {
    let mut graph = seeded_graph(42);
    let arm = graph
        .add_branch(ROOT_BRANCH_ID, -1, 1, 1, 1, 65)
        .expect("arm");
    graph.add_branch(arm, -1, 1, 1, 1, 65).expect("shoot");
    graph.branch_mut(arm).unwrap().age = FRESH_SHOOT_MAX_AGE + 1;
    let mut state = state_for_graph(graph, Some(arm));

    assert!(state.prune_selected());

    assert_eq!(state.graph.branches.len(), 1);
    assert_eq!(state.vigor, 66);
    assert_eq!(
        state.message.as_deref(),
        Some("Clean cut: removed 2 branch glyphs")
    );
}

/// A young shoot the player has already pinched is tended foliage, not
/// stray growth: cutting it costs vigor.
#[test]
fn cutting_a_pinched_shoot_costs_vigor() {
    let mut graph = seeded_graph(42);
    let shoot = graph
        .add_branch(ROOT_BRANCH_ID, -1, 1, 1, 1, 65)
        .expect("shoot");
    graph.branch_mut(shoot).unwrap().status = BranchStatus::NeedsPinch;
    let mut state = state_for_graph(graph, Some(shoot));

    assert!(state.prune_selected());

    assert_eq!(state.vigor, 66);
    assert_eq!(state.message.as_deref(), Some("Clean cut: tip removed"));
}

/// A click can hold the cursor mid-branch, where a cut takes everything past
/// it. Tab from there steps onto a tip that branch leads to, not onto
/// whichever tip is first on the tree.
#[test]
fn tab_from_mid_branch_lands_on_a_tip_past_it() {
    let graph = graph_with_two_isolated_tips();
    let right_1 = graph.child_ids(ROOT_BRANCH_ID)[1];
    let right_2 = graph.child_ids(right_1)[0];
    let right_tip = graph.child_ids(right_2)[0];
    let mut state = state_for_graph(graph, None);

    state.pick_branch(right_1);
    assert_eq!(state.selected_branch_id, Some(right_1));
    assert_eq!(
        state.selected_cut(),
        BTreeSet::from([right_1, right_2, right_tip])
    );

    state.cycle_selection(1);
    assert_eq!(state.selected_branch_id, Some(right_tip));
}

/// A newer copy of the tree keeps a mid-branch pick, but a cursor that stood
/// on a tip does not stay behind when that tip grew: the next cut would
/// take more than was picked.
#[test]
fn a_cursor_stays_mid_branch_only_when_it_was_picked_there() {
    let graph = graph_with_two_isolated_tips();
    let grown = graph.child_ids(ROOT_BRANCH_ID)[1];
    let tip = first_editable_tip(&graph);
    let land = |spot| {
        let mut state = state_for_graph(graph.clone(), Some(tip));
        state.select_or_keep(Some(grown), spot);
        state.selected_branch_id
    };

    assert_eq!(
        (land(CursorSpot::MidBranch), land(CursorSpot::Tip)),
        (Some(grown), Some(tip))
    );
}
