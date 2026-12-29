//! What the web is given: written only when it says something new, and
//! always the open world's.

use chrono::{DateTime, Duration, TimeZone, Utc};

use super::atlas::{AtlasRest, AtlasWorld, AtlasWorldState};
use super::atlas_public::{
    AtlasPublic, AtlasPublicCell, AtlasPublicPhase, AtlasPublicShips, AtlasPublicSignal,
    AtlasPublicSnapshot,
};
use crate::db::PooledClient;
use crate::test_utils::test_db;

fn dark(opened_at: DateTime<Utc>) -> AtlasPublicSnapshot {
    AtlasPublicSnapshot {
        opened_at,
        phase: AtlasPublicPhase::Open,
        rows: vec![vec![AtlasPublicCell::Dark, AtlasPublicCell::Deep]],
        finds: Vec::new(),
        unnamed: 0,
        outposts: Vec::new(),
        sieges: Vec::new(),
        signal: AtlasPublicSignal::Unfound,
        ships: AtlasPublicShips::default(),
        log: Vec::new(),
    }
}

async fn open_world(client: &mut PooledClient, now: DateTime<Utc>) -> AtlasWorld {
    let tx = client.transaction().await.expect("tx");
    let world = AtlasWorld::raise_in_tx(&tx, 7, now).await.expect("open");
    tx.commit().await.expect("commit");
    world
}

async fn close_world(client: &mut PooledClient, world: &AtlasWorld, now: DateTime<Utc>) {
    let tx = client.transaction().await.expect("tx");
    let rest = AtlasRest {
        finished_at: now,
        next_at: now,
    };
    let finished = AtlasWorldState::finish_in_tx(&tx, world.id, rest).await;
    assert!(finished.expect("finish"));
    let retired = AtlasWorldState::retire_in_tx(&tx, world.id, now).await;
    assert!(retired.expect("retire"));
    tx.commit().await.expect("commit");
}

#[tokio::test]
async fn it_is_written_when_it_changed_and_kept_as_it_is_when_it_did_not() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let start = Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap();
    let world = open_world(&mut client, start).await;
    assert_eq!(AtlasPublic::find_open(&**client).await.expect("find"), None);

    let mut snapshot = dark(start);
    let store = async |snapshot: &AtlasPublicSnapshot, minutes: i64| {
        AtlasPublic::store_if_changed(
            &**client,
            world.id,
            snapshot,
            start + Duration::minutes(minutes),
        )
        .await
        .expect("store")
    };
    assert!(store(&snapshot, 1).await);
    assert!(!store(&snapshot, 2).await);
    snapshot.ships.by_hand = 1;
    assert!(store(&snapshot, 3).await);

    assert_eq!(
        AtlasPublic::find_open(&**client).await.expect("find"),
        Some(AtlasPublic {
            world_id: world.id,
            number: 1,
            snapshot,
            written_at: start + Duration::minutes(3),
        })
    );
}

#[tokio::test]
async fn the_next_world_has_a_number_of_its_own_and_starts_with_nothing() {
    let test_db = test_db().await;
    let mut client = test_db.db.get().await.expect("db client");
    let start = Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap();
    let later = start + Duration::days(90);
    let first = open_world(&mut client, start).await;
    AtlasPublic::store_if_changed(&**client, first.id, &dark(start), start)
        .await
        .expect("store");
    close_world(&mut client, &first, later).await;

    let second = open_world(&mut client, later).await;
    assert_eq!(AtlasPublic::find_open(&**client).await.expect("find"), None);
    AtlasPublic::store_if_changed(&**client, second.id, &dark(later), later)
        .await
        .expect("store");
    let found = AtlasPublic::find_open(&**client)
        .await
        .expect("find")
        .expect("a map");
    assert_eq!((found.world_id, found.number), (second.id, 2));
}
