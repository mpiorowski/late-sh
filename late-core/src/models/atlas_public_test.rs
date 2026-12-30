//! What the web is given: written only when it says something new, and
//! always the open world's.

use chrono::{DateTime, Duration, TimeZone, Utc};

use super::atlas::{AtlasRest, AtlasWorld, AtlasWorldState};
use super::atlas_public::{
    AtlasPublic, AtlasPublicBearings, AtlasPublicCell, AtlasPublicFront, AtlasPublicPhase,
    AtlasPublicPlace, AtlasPublicShips, AtlasPublicSignal, AtlasPublicSite, AtlasPublicSnapshot,
};
use crate::db::PooledClient;
use crate::test_utils::test_db;

fn dark(opened_at: DateTime<Utc>) -> AtlasPublicSnapshot {
    AtlasPublicSnapshot {
        opened_at,
        phase: AtlasPublicPhase::Open,
        rows: vec![vec![AtlasPublicCell::Dark, AtlasPublicCell::Deep]],
        front: AtlasPublicFront::default(),
        bearings: None,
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
    for (world, number) in [(first, 1), (second, 2)] {
        let of = AtlasPublic::number_of(&**client, world.id).await;
        assert_eq!(of.expect("number"), number);
    }
}

/// A row from before the dark took ground back and there were bearings.
#[test]
fn a_map_stored_without_a_front_or_bearings_has_none() {
    let start = Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap();
    let map = AtlasPublicSnapshot {
        bearings: Some(AtlasPublicBearings::Fix),
        ..dark(start)
    };
    let mut stored = serde_json::to_value(map).expect("a map can be stored");
    let fields = stored.as_object_mut().expect("a map is an object");
    for field in ["front", "bearings"] {
        fields.remove(field).expect("it is stored");
    }
    let read: AtlasPublicSnapshot = serde_json::from_value(stored).expect("and read back");
    assert_eq!(read, dark(start));
}

#[test]
fn the_path_of_a_find_is_read_back() {
    let site = AtlasPublicSite {
        at: AtlasPublicPlace { x: 41, y: 12 },
        slot: 2,
    };
    assert_eq!(site.path(3), "/atlas/3/41-12-2");
    assert_eq!(AtlasPublicSite::parse("41-12-2"), Some(site));
    for bad in ["", "41-12", "41-12-2-9", "41-12-x", "400-12-0", "-1-12-0"] {
        assert_eq!(AtlasPublicSite::parse(bad), None, "{bad}");
    }
}
