use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use super::ending;
use super::model::{Deed, HouseMap, OutpostOnMap, Siege};
use super::siege::{MOMENT, Verdict, due, goes_on, verdict};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::expedition::{RollSeed, Salvage};
use crate::app::atlas::unit::{CaptainId, SiegeId, Wins};
use crate::app::atlas::world::{Coord, HOME, World, WorldSeed};

const ID: SiegeId = SiegeId(Uuid::from_u128(1));
const YARD: OutpostState = OutpostState::Standing {
    level: OutpostLevel::Yard,
    toward_next: Salvage(7),
};

fn on(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

fn house_with(outposts: Vec<(Coord, OutpostState)>) -> HouseMap {
    let mut map = ending::open(World::new(WorldSeed(1)), 30);
    for (at, _) in &outposts {
        map.chart.light(*at);
    }
    map.outposts = outposts
        .into_iter()
        .map(|(at, state)| OutpostOnMap { at, state })
        .collect();
    map
}

/// Every siege that would open in the first `days`, asked once a minute.
fn sieges(map: &HouseMap, days: i64) -> Vec<Siege> {
    let mut opened = Vec::new();
    let mut now = DateTime::<Utc>::UNIX_EPOCH;
    let end = now + Duration::days(days);
    while now < end {
        match due(map, ID, 30, now, RollSeed(opened.len() as u64)) {
            Some((siege, deed)) => {
                assert_eq!(
                    deed,
                    Deed::SiegeOpened {
                        siege: ID,
                        at: siege.at,
                        needs: siege.needs,
                        closes_at: siege.closes_at,
                    }
                );
                opened.push(siege);
                now += MOMENT;
            }
            None => now += Duration::minutes(1),
        }
    }
    opened
}

#[test]
fn sieges_come_now_and_then_and_only_to_the_edge_of_the_light() {
    let (edge, inner) = (on(40, 16), on(26, 16));
    let mut map = house_with(vec![
        (edge, YARD),
        (inner, YARD),
        (on(20, 16), OutpostState::Rising { paid: Salvage(3) }),
    ]);
    for at in Coord::all().filter(|at| at.distance(inner).0 <= 3) {
        map.chart.light(at);
    }
    let opened = sieges(&map, 60);
    assert!(
        (12..=28).contains(&opened.len()),
        "{} in 60 days",
        opened.len()
    );
    assert!(opened.iter().all(|siege| siege.at == edge));
    assert!(opened.iter().all(|siege| siege.needs == Wins(4)));

    let first = opened[0].clone();
    map.sieges = vec![first.clone()];
    assert_eq!(
        due(&map, ID, 30, first.opened_at, RollSeed(0)),
        None,
        "never two at once"
    );
    assert_eq!(sieges(&house_with(vec![]), 60), [], "nothing to besiege");
}

#[test]
fn a_siege_is_held_by_enough_captains_or_lost_to_the_clock() {
    let opened_at = DateTime::<Utc>::UNIX_EPOCH;
    let closes_at = opened_at + Duration::hours(48);
    let mut siege = Siege {
        id: ID,
        at: HOME,
        foe: crate::app::atlas::content::foes::FoeId::ALL[0],
        needs: Wins(2),
        won_by: vec![CaptainId(Uuid::from_u128(1))],
        opened_at,
        closes_at,
    };
    let last_minute = closes_at - Duration::minutes(1);
    assert_eq!(verdict(&siege, YARD, last_minute), None);
    assert!(goes_on(&siege, last_minute));
    assert_eq!(
        verdict(&siege, YARD, closes_at),
        Some(Verdict {
            deed: Deed::SiegeLost {
                siege: ID,
                at: siege.at
            },
            pay: Salvage(0),
            outpost: OutpostState::Fallen { paid: Salvage(0) },
        })
    );

    siege.won_by.push(CaptainId(Uuid::from_u128(2)));
    let held = verdict(&siege, YARD, last_minute).expect("held at once");
    assert_eq!(held.outpost, YARD, "it stands as it stood");
    assert!(held.pay > Salvage(0));
    assert!(!goes_on(&siege, last_minute));
}
