use late_core::models::bonsai::Tree;
use late_core::test_utils::create_test_user;
use tokio::sync::broadcast;

use crate::app::bonsai::state::{
    BonsaiCommand, BonsaiState, BranchStatus, CANVAS_HEIGHT, CANVAS_WIDTH,
};
use crate::app::bonsai::svc::BonsaiService;
use crate::app::state::App;
use crate::test_helpers::{make_app, new_test_db, render_plain, wait_for_app};

fn selected_tip_bend(app: &App) -> Option<(BranchStatus, i8, i8)> {
    let id = app.bonsai.tree.selected_branch_id?;
    let branch = app.bonsai.tree.graph.branch(id)?;
    Some((branch.status, branch.bend_x, branch.bend_y))
}

async fn press_and_wait_for_wire(app: &mut App, key: &[u8], direction: &str) {
    let message = format!("Wire set: future growth will lean {direction}");
    app.handle_input(key);
    wait_for_app(app, &message, |app| {
        app.bonsai.tree.message.as_deref() == Some(message.as_str())
    })
    .await;
}

// The two upward diagonals have their own keys, through the real input path
// and the service, and the wire lands on the stored tree.
#[tokio::test]
async fn y_and_u_wire_the_selected_tip_up_left_and_up_right() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "bonsai-diagonal-steer").await;
    let mut app = make_app(test_db.db.clone(), user.id, "bonsai-diagonal-steer-flow");
    app.show_bonsai_modal = true;

    // A fresh tree is only the trunk, which will not wire: water grows a tip.
    app.handle_input(b"w");
    wait_for_app(&mut app, "the first watering", |app| {
        app.bonsai
            .tree
            .message
            .as_deref()
            .is_some_and(|message| message.starts_with("Watered (+"))
    })
    .await;
    app.bonsai.tree.cycle_selection(1);

    press_and_wait_for_wire(&mut app, b"y", "up-left").await;
    assert_eq!(selected_tip_bend(&app), Some((BranchStatus::Wired, -1, 1)));

    press_and_wait_for_wire(&mut app, b"u", "up-right").await;
    assert_eq!(selected_tip_bend(&app), Some((BranchStatus::Wired, 1, 1)));
}

// A click through the real input path picks the branch the modal drew there,
// mid-branch included, and changes nothing on the tree; `x` then cuts from
// the picked branch up.
#[tokio::test]
async fn a_click_picks_mid_branch_and_x_cuts_from_there() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "bonsai-click-pick").await;
    let mut app = make_app(test_db.db.clone(), user.id, "bonsai-click-pick-flow");

    // A trunk a few waterings tall, stored and mirrored.
    let (activity_tx, _) = broadcast::channel(16);
    let planted = BonsaiService::new(test_db.db.clone(), activity_tx)
        .ensure_tree(user.id)
        .await
        .expect("plant");
    let mut grown = BonsaiState::from_tree(planted, None);
    for _ in 0..3 {
        grown.last_watered = None;
        grown.apply(BonsaiCommand::Water, BonsaiService::today());
    }
    let client = test_db.db.get().await.expect("client");
    let stored = Tree::store(&**client, grown.to_write())
        .await
        .expect("store");
    app.bonsai.tree = BonsaiState::view_only(stored, None);

    app.resize(120, 40).expect("resize test terminal");
    app.show_bonsai_modal = true;
    render_plain(&mut app);

    let graph = app.bonsai.tree.graph.clone();
    let mid = graph
        .branches
        .iter()
        .find(|branch| branch.parent_id.is_some() && !graph.is_tip(branch.id))
        .expect("a segment behind a tip");
    let cell = (
        CANVAS_WIDTH as isize / 2 + mid.end_x as isize,
        CANVAS_HEIGHT as isize - 2 - mid.end_y as isize,
    );
    let hit = app.bonsai.canvas_hit.get().expect("the modal drew");
    let (column, row) = (0..40)
        .flat_map(|row| (0..120).map(move |column| (column, row)))
        .find(|(column, row)| hit.canvas_cell(*column, *row) == Some(cell))
        .expect("the segment is on screen");
    let revision = app.bonsai.tree.revision;

    app.handle_input(format!("\x1b[<0;{};{}M", column + 1, row + 1).as_bytes());
    assert_eq!(app.bonsai.tree.selected_branch_id, Some(mid.id));
    let lit = app.bonsai.tree.selected_cut();
    assert!(lit.len() > 1, "the pick carries what grows out of it");
    assert!(
        render_plain(&mut app).contains(&format!("x cuts all {} lit segments", lit.len())),
        "the status row says how much a cut takes"
    );

    app.handle_input(b"x");
    wait_for_app(&mut app, "the cut's answer", |app| {
        app.bonsai.tree.revision > revision
    })
    .await;
    let mut kept = graph.branches.iter().map(|b| b.id).collect::<Vec<_>>();
    kept.retain(|id| !lit.contains(id));
    let left = app.bonsai.tree.graph.branches.iter();
    assert_eq!(left.map(|b| b.id).collect::<Vec<_>>(), kept);
}
