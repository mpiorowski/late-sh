use late_core::models::spider::{DailyWin, Game, GameParams};

use crate::test_helpers::new_test_db;
use late_core::test_utils::create_test_user;

#[tokio::test]
async fn saves_and_loads_spider_slots() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "spider-slots-it").await;
    let client = test_db.db.get().await.expect("db client");

    Game::upsert(
        &client,
        GameParams {
            user_id: user.id,
            mode: "daily".to_string(),
            difficulty_key: "2-suit".to_string(),
            puzzle_date: Some(chrono::Utc::now().date_naive()),
            puzzle_seed: 123,
            stock: serde_json::json!([{ "suit": "Hearts", "rank": 1 }]),
            foundations: serde_json::json!([[], [], [], [], [], [], [], []]),
            tableau: serde_json::json!([
                [{ "card": { "suit": "Spades", "rank": 7 }, "face_up": true }],
                [],
                [],
                [],
                [],
                [],
                [],
                [],
                [],
                []
            ]),
            is_game_over: false,
            score: 13,
        },
    )
    .await
    .expect("save spider game");

    let games = Game::list_by_user_id(&client, user.id)
        .await
        .expect("load games");

    assert_eq!(games.len(), 1);
    assert_eq!(games[0].mode, "daily");
    assert_eq!(games[0].difficulty_key, "2-suit");
    assert_eq!(games[0].puzzle_seed, 123);
    assert_eq!(games[0].score, 13);
}

/// The two suit counts are separate boards: one slot each, per mode.
#[tokio::test]
async fn the_two_boards_save_side_by_side() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "spider-two-boards-it").await;
    let client = test_db.db.get().await.expect("db client");

    for difficulty_key in ["2-suit", "4-suit"] {
        Game::upsert(
            &client,
            GameParams {
                user_id: user.id,
                mode: "daily".to_string(),
                difficulty_key: difficulty_key.to_string(),
                puzzle_date: Some(chrono::Utc::now().date_naive()),
                puzzle_seed: 7,
                stock: serde_json::json!([]),
                foundations: serde_json::json!([[], [], [], [], [], [], [], []]),
                tableau: serde_json::json!([[], [], [], [], [], [], [], [], [], []]),
                is_game_over: false,
                score: 0,
            },
        )
        .await
        .expect("save spider game");
    }

    let games = Game::list_by_user_id(&client, user.id)
        .await
        .expect("load games");
    assert_eq!(games.len(), 2);
}

#[tokio::test]
async fn spider_daily_wins_keep_best_score() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "spider-win-it").await;
    let client = test_db.db.get().await.expect("db client");
    let today = chrono::Utc::now().date_naive();

    DailyWin::record_win(&client, user.id, "4-suit".to_string(), today, 104)
        .await
        .expect("initial win");
    DailyWin::record_win(&client, user.id, "4-suit".to_string(), today, 13)
        .await
        .expect("lower score should not replace");

    let wins = DailyWin::list_by_user_id(&client, user.id)
        .await
        .expect("load wins");

    assert_eq!(wins.len(), 1);
    assert_eq!(wins[0].difficulty_key, "4-suit");
    assert_eq!(wins[0].score, 104);
    assert!(
        DailyWin::has_won_today(&client, user.id, "4-suit", today)
            .await
            .expect("won today")
    );
}

#[tokio::test]
async fn a_daily_won_again_after_an_undo_publishes_one_win() {
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "spider-rewin-it").await;
    let (feed, mut wins) = tokio::sync::broadcast::channel(8);
    let svc = super::svc::SpiderService::new(test_db.db.clone(), feed);
    let today = chrono::Utc::now().date_naive();

    svc.record_win_and_publish(user.id, "2-suit".to_string(), today, 104)
        .await
        .expect("first win");
    svc.record_win_and_publish(user.id, "2-suit".to_string(), today, 104)
        .await
        .expect("the same deal won again");

    let first = wins.try_recv().expect("the first win is published");
    assert_eq!(first.action, "won Spider (2-suit)");
    assert!(
        wins.try_recv().is_err(),
        "a repeat of a banked daily is not a second win"
    );
}
