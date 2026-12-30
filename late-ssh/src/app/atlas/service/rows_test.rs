//! Rows that do not read back, as after a deploy that changed the shape of
//! what is stored: whose they are goes on, and so does everybody else. And
//! the shapes themselves, held by `stored.json`.

use chrono::Duration;
use late_core::models::atlas::{AtlasCaptain, AtlasSiege, AtlasSiegeParams, AtlasWorld};
use serde::de::DeserializeOwned;
use serde_json::Value;
use uuid::Uuid;

use super::fixture::{House, a_nest, ended, house, voyage};
use super::rows;
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::content::stations::StationId;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, OldSignal};
use crate::app::atlas::records::spot;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::{ExpeditionId, SiegeId};
use crate::app::atlas::voyage::model::{Cargo, ExpeditionReport, HelmOrder, Situation};
use crate::app::atlas::world::{Coord, HOME};

const FIGHT_BEAT: &str = "'{whereabouts,voyage,now,fight,fight,beat}'";

fn outpost_ground() -> Coord {
    Coord::new(HOME.x().into(), i32::from(HOME.y()) + 6).expect("on the map")
}

async fn besiege(house: &House, at: Coord, needs: i16, foe: Value) -> SiegeId {
    let id = SiegeId(Uuid::now_v7());
    let mut client = house.test_db.db.get().await.expect("db client");
    let tx = client.transaction().await.expect("tx");
    let world = AtlasWorld::lock_open(&tx).await.expect("lock");
    let params = AtlasSiegeParams {
        id: id.0,
        world_id: world.expect("a world").id,
        at: spot(at),
        foe,
        needs,
        opened_at: house.start,
        closes_at: house.start + Duration::hours(48),
    };
    let opened = AtlasSiege::open_in_tx(&tx, &params, house.start).await;
    assert!(opened.expect("open a siege"));
    tx.commit().await.expect("commit");
    id
}

/// What is stored for them, whatever it is.
async fn stored_state(house: &House, user_id: Uuid) -> AtlasCaptain {
    let client = house.test_db.db.get().await.expect("db client");
    let world = AtlasWorld::find_open(&**client).await.expect("read");
    let world = world.expect("a world");
    let row = AtlasCaptain::find_by_user(&**client, world.id, user_id).await;
    row.expect("read").expect("a captain")
}

/// Fifty and no fix is a fix nobody was told of.
#[tokio::test]
async fn bearings_there_cannot_be_are_an_error() {
    let house = house().await;
    house
        .spoil("UPDATE atlas_worlds SET bearings = 50, bearing_day = '2026-05-04'")
        .await;
    let read = house.svc.refresh_house_at(house.start).await;
    let error = format!("{:?}", read.err().expect("refused loudly"));
    assert!(error.contains("no fix"), "{error}");
}

#[tokio::test]
async fn a_report_that_does_not_read_back_is_in_nobodys_way() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    let mut lands_at = now;
    let mut ids = Vec::new();
    for _ in 0..2 {
        let id = ExpeditionId(Uuid::now_v7());
        let send = HelmOrder::SendOut {
            id,
            target: a_nest(),
        };
        house.order(kira, lease, send, lands_at).await.expect("out");
        lands_at += Duration::days(1);
        house.captain(kira, lands_at).await;
        ids.push(id);
    }
    let spoil = format!(
        "UPDATE atlas_reports SET report = report - 'end' WHERE id = '{}'",
        ids[0].0
    );
    house.spoil(&spoil).await;
    let state = house.captain(kira, lands_at).await;
    let left: Vec<_> = state.reports.iter().map(|report| report.flown.id).collect();
    assert_eq!(left, [ids[1]]);

    // The next session to take the helm puts it away for good.
    house.helm(kira, lands_at).await;
    let client = house.test_db.db.get().await.expect("db client");
    let unread: i64 = client
        .query_one(
            "SELECT count(*) FROM atlas_reports WHERE read_at IS NULL",
            &[],
        )
        .await
        .expect("count")
        .get(0);
    assert_eq!(unread, 1);
}

#[tokio::test]
async fn a_wreck_and_a_line_of_the_log_that_do_not_read_back_are_left_out_of_the_map() {
    let house = house().await;
    let (kira, ola, now, nest) = (&house.kira, &house.ola, house.start, a_nest());
    let lease = house.helm(kira, now).await;
    let captain = house.into_fight(kira, lease, nest, Salvage(20), now).await;
    house
        .ask(kira, lease, ended(&captain, FightEnd::HullLost), now)
        .await
        .expect("lost");
    let before = house.house(now).await;
    assert_eq!(before.map.wrecks.len(), 1);
    house
        .spoil(
            "UPDATE atlas_wrecks SET cargo = '\"a hold full of nothing\"';
             UPDATE atlas_deeds SET deed = '{\"sang\": {}}' WHERE deed ? 'wrecked'",
        )
        .await;

    let after = house.house(now).await;
    assert!(after.map.wrecks.is_empty());
    let is_wreck = |deed: &Deed| matches!(deed, Deed::Wrecked { .. });
    assert_eq!(after.log.len(), before.log.len() - 1);
    assert!(!after.log.iter().any(|line| is_wreck(&line.deed)));
    let theirs = house.helm(ola, now).await;
    let launch = HelmOrder::Launch { from: HOME };
    house.order(ola, theirs, launch, now).await.expect("launch");
}

/// A win of the whole house, with one captain among the winners who cannot
/// be read and one whose fight cannot.
#[tokio::test]
async fn a_captain_who_does_not_read_back_holds_up_no_siege() {
    let house = house().await;
    let (kira, ola, now, at) = (&house.kira, &house.ola, house.start, outpost_ground());
    house.build(kira, at, now).await;
    house.crowd(1, now).await;
    let siege = besiege(&house, at, 3, rows::stored(&FoeId::Lurk).expect("a foe")).await;
    let lease = house.helm(ola, now).await;
    house
        .into_fight(ola, lease, a_nest(), Salvage(0), now)
        .await;
    let banks = (
        stored_state(&house, kira.id).await.bank,
        stored_state(&house, ola.id).await.bank,
    );
    let spoil = format!(
        "UPDATE atlas_captains SET state = state - 'ship' WHERE user_id = '{}';
         UPDATE atlas_captains SET state = state #- {FIGHT_BEAT} WHERE user_id = '{}';
         INSERT INTO atlas_siege_wins (siege_id, user_id, won_at)
             SELECT '{}', user_id, '{now}' FROM atlas_captains",
        kira.id, ola.id, siege.0
    );
    house.spoil(&spoil).await;
    let spoiled = stored_state(&house, ola.id).await.state;

    let closed = now + Duration::hours(48);
    house.svc.settle_house_at(closed).await.expect("settle");
    let held = house.house(closed).await;
    assert!(held.map.sieges.is_empty());
    assert_eq!(held.log[0].deed, Deed::SiegeHeld { siege, at });
    assert_eq!(stored_state(&house, kira.id).await.bank, banks.0);
    let paid = stored_state(&house, ola.id).await;
    assert!(paid.bank > banks.1, "paid");
    // Told and counted when they open the atlas, and not before.
    assert_eq!(paid.state, spoiled);
}

/// Nobody can fight what nobody can read, so it takes nothing either.
#[tokio::test]
async fn a_siege_by_a_foe_there_is_none_of_ends_by_the_clock_and_is_held() {
    let house = house().await;
    let (at, now) = (outpost_ground(), house.start);
    house.build(&house.kira, at, now).await;
    besiege(&house, at, 1, Value::from("a_foe_that_was_renamed")).await;
    assert!(house.house(now).await.map.sieges.is_empty());

    let closed = now + Duration::hours(48);
    house.svc.settle_house_at(closed).await.expect("settle");
    let client = house.test_db.db.get().await.expect("db client");
    let world = AtlasWorld::find_open(&**client).await.expect("read");
    let open = AtlasSiege::list_open(&**client, world.expect("a world").id).await;
    assert_eq!(open.expect("read").len(), 0);
}

/// Back where it came from with an empty tank, a ship is adrift: nothing
/// else would come for it.
#[tokio::test]
async fn a_ship_that_slipped_away_with_an_empty_tank_is_towed() {
    let house = house().await;
    let (kira, now) = (&house.kira, house.start);
    let lease = house.helm(kira, now).await;
    house
        .into_fight(kira, lease, a_nest(), Salvage(10), now)
        .await;
    house
        .edit(kira, now, |captain| captain.ship.tank = Fuel(0))
        .await;
    let spoil = format!("UPDATE atlas_captains SET state = state #- {FIGHT_BEAT}");
    house.spoil(&spoil).await;
    let near = voyage(&house.captain(kira, now).await.captain).came_from;

    house.helm(kira, now).await;
    let Whereabouts::Adrift(adrift) = house.captain(kira, now).await.captain.whereabouts else {
        panic!("expected her adrift");
    };
    assert_eq!(adrift.voyage.at, near);
    assert_eq!(adrift.voyage.cargo.salvage, Salvage(10));
    assert_eq!(house.house(now).await.map.adrift.len(), 1);
}

fn every<T: DeserializeOwned>(stored: &Value, what: &str) -> Vec<T> {
    let all = stored[what].as_array().expect("a list");
    assert!(!all.is_empty(), "{what}");
    all.iter()
        .map(|one| rows::parsed(one).unwrap_or_else(|error| panic!("{what}: {error:#}\n{one:#}")))
        .collect()
}

/// Rows as a version of the game before this one stored them. Red means the
/// next deploy cuts players off from what they have: give the new field a
/// serde default, or migrate the rows. Nothing in the file is ever changed
/// to turn this green; a new shape is added to it.
#[test]
fn what_was_stored_before_reads_back() {
    let stored: Value = serde_json::from_str(include_str!("stored.json")).expect("json");
    let captains = stored["captains"].as_array().expect("a list");
    let mut situations = [0; 3];
    for state in captains {
        let read = rows::captain(AtlasCaptain {
            user_id: Uuid::nil(),
            bank: 40,
            state: state.clone(),
            lease: None,
        })
        .unwrap_or_else(|error| panic!("{error:#}\n{state:#}"));
        if let Some(cut_off) = read.cut_off {
            panic!(
                "{:#}
{state:#}",
                cut_off.error
            );
        }
        assert_eq!(read.captain.bank, Salvage(40));
        if let Whereabouts::Voyage(voyage) = read.captain.whereabouts {
            situations[match voyage.now {
                Situation::Clear => 0,
                Situation::Event { .. } => 1,
                Situation::Fight { .. } => 2,
            }] += 1;
        }
    }
    assert!(situations.iter().all(|count| *count > 0), "{situations:?}");
    every::<ExpeditionReport>(&stored, "reports");
    every::<Cargo>(&stored, "cargoes");
    every::<OldSignal>(&stored, "signals");
    every::<Deed>(&stored, "deeds");
    // What the rows call things of the content tables by.
    every::<FoeId>(&stored, "foes");
    every::<EventId>(&stored, "events");
    every::<GunId>(&stored, "guns");
    every::<PartId>(&stored, "parts");
    every::<LockId>(&stored, "locks");
    every::<HullId>(&stored, "hulls");
    every::<ConditionId>(&stored, "conditions");
    every::<VoiceId>(&stored, "voices");
    every::<StationId>(&stored, "stations");
}
