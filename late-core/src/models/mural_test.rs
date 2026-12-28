use chrono::Utc;

use crate::{
    models::{
        field::{FieldBoard, FieldBoardParams, FieldGame, FieldGameParams, FieldSetup},
        mural::MuralPicture,
    },
    mural::Picture,
    test_utils::test_db,
};

/// One panel with its top row filled.
fn bar() -> Picture {
    Picture::parse(15, 15, &format!("{}{}", "1".repeat(15), "0".repeat(210))).expect("a picture")
}

/// The pool hands out pictures no board has been, until there are none, and
/// loading the same titles again adds nothing.
#[tokio::test]
async fn a_picture_is_drawn_until_a_board_is_played_on_it() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let insert = MuralPicture::insert_sql("the cat's moon", &bar());
    client.batch_execute(&insert).await.expect("insert");
    client.batch_execute(&insert).await.expect("insert again");
    assert_eq!(
        MuralPicture::count_unplayed(&**client)
            .await
            .expect("count"),
        1
    );

    let tx = client.transaction().await.expect("tx");
    let drawn = MuralPicture::draw_unplayed_in_tx(&tx)
        .await
        .expect("draw")
        .expect("a picture in the pool");
    assert_eq!(
        (drawn.title.as_str(), &drawn.picture),
        ("the cat's moon", &bar())
    );
    let board = FieldBoard::raise_in_tx(
        &tx,
        FieldBoardParams {
            rows: 15,
            cols: 15,
            game: FieldGameParams::Mural {
                picture_id: drawn.id,
            },
        },
        Utc::now(),
    )
    .await
    .expect("raise");
    assert_eq!(board.game(), FieldGame::Mural);
    assert_eq!(
        board.setup,
        FieldSetup::Mural {
            picture_id: drawn.id
        }
    );
    assert_eq!(
        MuralPicture::draw_unplayed_in_tx(&tx).await.expect("draw"),
        None,
        "a picture is played once"
    );
    tx.commit().await.expect("commit");
    assert_eq!(
        MuralPicture::get(&**client, drawn.id).await.expect("get"),
        drawn
    );
}

/// The table refuses a picture a board could not be played on, so whatever
/// is in the pool can be raised without looking.
#[tokio::test]
async fn the_pool_refuses_a_picture_nobody_could_play() {
    let test_db = test_db().await;
    let client = test_db.db.get().await.expect("db client");
    let insert = |rows: i16, cols: i16, cells: String| {
        let client = &client;
        async move {
            client
                .execute(
                    "INSERT INTO mural_pictures (title, rows, cols, cells)
                     VALUES ('a picture', $1, $2, $3)",
                    &[&rows, &cols, &cells],
                )
                .await
        }
    };
    assert!(insert(15, 15, "0".repeat(225)).await.is_err(), "blank");
    assert!(insert(15, 15, "1".repeat(224)).await.is_err(), "short");
    assert!(insert(15, 15, "x".repeat(225)).await.is_err(), "not cells");
    assert!(
        insert(14, 15, "1".repeat(210)).await.is_err(),
        "half a panel"
    );
    assert!(
        insert(15, 405, "1".repeat(6_075)).await.is_err(),
        "more panels than letters"
    );
    assert!(insert(15, 15, "1".repeat(225)).await.is_ok());
}
