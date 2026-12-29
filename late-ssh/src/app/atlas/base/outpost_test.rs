use std::time::Duration;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::dock;
use super::model::{OutpostLevel, OutpostRefusal, OutpostState};
use super::outpost::{
    FIRST_STONE, Given, bases, give, next_cost, reaches, shelter, start, to_go, under_beacon,
};
use crate::app::atlas::expedition::{BadGround, RollSeed, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, HouseMap, OutpostOnMap};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{Clock, HelmOrder};
use crate::app::atlas::world::{Coord, HOME, World, WorldSeed};

fn on(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

/// A house with a lit road from home to `to` along the middle row.
fn house(to: i32) -> HouseMap {
    let mut map = ending::open(World::new(WorldSeed(1)), 8);
    for x in 32..=to {
        map.chart.light(on(x, 16));
    }
    map
}

fn rich(bank: u32) -> Captain {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let me = CaptainId(Uuid::from_u128(1));
    Captain {
        bank: Salvage(bank),
        ..dock::new_captain(&World::new(WorldSeed(1)), me, today)
    }
}

/// With the ship at `at` on a trip, and nothing going on.
fn there(mut captain: Captain, at: Coord) -> Captain {
    let clock = Clock {
        now: DateTime::<Utc>::UNIX_EPOCH,
        hour: Duration::from_secs(3600),
    };
    let me = CaptainId(Uuid::from_u128(1));
    let launch = HelmOrder::Launch { from: HOME };
    flight::act(&mut captain, me, &house(32), launch, clock, RollSeed(1)).expect("it flies");
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        panic!("not out: {:?}", captain.whereabouts);
    };
    voyage.at = at;
    captain
}

#[test]
fn an_outpost_is_built_step_by_step_and_takes_no_more_than_it_needs() {
    let at = on(38, 16);
    let mut map = house(38);
    let mut captain = there(rich(100_000), at);
    let cost = |state| next_cost(&map, at, state).expect("it has a step to go").0;
    let nothing = Salvage(0);
    let post = cost(OutpostState::Rising { paid: nothing });
    let [yard, beacon] = [OutpostLevel::Post, OutpostLevel::Yard].map(|level| {
        cost(OutpostState::Standing {
            level,
            toward_next: nothing,
        })
    });
    assert!(post <= yard && yard < beacon);
    let first = start(&mut captain, &map, at, FIRST_STONE).expect("good ground");
    assert_eq!(
        first,
        Given {
            taken: FIRST_STONE,
            state: OutpostState::Rising { paid: FIRST_STONE },
            deeds: vec![
                Deed::OutpostStarted { at },
                Deed::OutpostGiven {
                    at,
                    salvage: FIRST_STONE
                }
            ],
        }
    );
    map.outposts.push(OutpostOnMap {
        at,
        state: first.state,
    });
    assert_eq!(bases(&map).outposts(), [], "not a base while it rises");

    let mut spent = FIRST_STONE.0;
    let steps = [
        (
            Salvage(post - FIRST_STONE.0),
            Deed::OutpostStood { at },
            OutpostLevel::Post,
        ),
        (
            Salvage(yard),
            Deed::OutpostRaised {
                at,
                to: OutpostLevel::Yard,
            },
            OutpostLevel::Yard,
        ),
        (
            Salvage(beacon),
            Deed::OutpostRaised {
                at,
                to: OutpostLevel::Beacon,
            },
            OutpostLevel::Beacon,
        ),
    ];
    for (needs, deed, level) in steps {
        let given = give(&mut captain, &map, at, Salvage(50_000)).expect("it takes more");
        spent += needs.0;
        assert_eq!(given.taken, needs);
        assert_eq!(
            given.deeds,
            [Deed::OutpostGiven { at, salvage: needs }, deed]
        );
        assert_eq!(
            given.state,
            OutpostState::Standing {
                level,
                toward_next: Salvage(0)
            }
        );
        map.outposts[0].state = given.state;
    }
    assert_eq!(captain.bank, Salvage(100_000 - spent));
    assert_eq!(next_cost(&map, at, map.outposts[0].state), None);
    assert_eq!(
        give(&mut captain, &map, at, Salvage(1)),
        Err(OutpostRefusal::FullSize)
    );
    assert!(under_beacon(&map, on(41, 16)) && !under_beacon(&map, on(46, 16)));
}

#[test]
fn salvage_is_refused_and_kept() {
    let mut map = house(40);
    map.outposts.push(OutpostOnMap {
        at: on(38, 16),
        state: OutpostState::Fallen { paid: Salvage(0) },
    });
    let mut captain = there(rich(20), on(38, 16));
    let before = captain.clone();
    let too_close = BadGround::TooClose { to: on(38, 16) };
    for (at, salvage, why) in [
        (on(50, 16), 15, OutpostRefusal::BadGround(BadGround::Dark)),
        // A fallen one holds its ground.
        (on(40, 16), 15, OutpostRefusal::BadGround(too_close)),
    ] {
        assert_eq!(
            start(&mut captain, &map, at, Salvage(salvage)),
            Err(why),
            "{at:?}"
        );
    }
    let short = |cost, have| {
        Err(OutpostRefusal::NotEnoughSalvage {
            cost: Salvage(cost),
            have: Salvage(have),
        })
    };
    map.outposts.clear();
    for mut elsewhere in [rich(20), there(rich(20), on(37, 16))] {
        assert_eq!(
            start(&mut elsewhere, &map, on(38, 16), Salvage(15)),
            Err(OutpostRefusal::NotThere)
        );
    }
    assert_eq!(
        start(&mut captain, &map, on(38, 16), Salvage(3)),
        short(FIRST_STONE.0, 3)
    );
    assert_eq!(
        start(&mut captain, &map, on(38, 16), Salvage(25)),
        short(25, 20)
    );
    assert_eq!(
        give(&mut captain, &map, on(38, 16), Salvage(5)),
        Err(OutpostRefusal::NoOutpost)
    );
    map.phase = ending::close(DateTime::<Utc>::UNIX_EPOCH);
    assert_eq!(
        start(&mut captain, &map, on(38, 16), Salvage(15)),
        Err(OutpostRefusal::WorldClosed)
    );
    assert_eq!(captain, before);
}

#[test]
fn a_fallen_outpost_stands_again_as_a_post() {
    let at = on(38, 16);
    let mut map = house(38);
    map.outposts.push(OutpostOnMap {
        at,
        state: OutpostState::Fallen { paid: Salvage(0) },
    });
    assert_eq!(shelter(&map, at), HOME);
    let post = next_cost(&map, at, map.outposts[0].state).expect("it wants its post back");
    let given = give(&mut rich(10_000), &map, at, Salvage(10_000)).expect("and takes it");
    assert_eq!(given.taken, post);
    map.outposts[0].state = given.state;
    assert_eq!(shelter(&map, at), at);
}

/// The next base is always worth saving for: it costs more where there is
/// more to find.
#[test]
fn a_post_is_dearer_the_farther_out_it_is() {
    let costs = [36, 40, 45, 50].map(|x| {
        next_cost(
            &house(50),
            on(x, 16),
            OutpostState::Rising { paid: Salvage(0) },
        )
    });
    assert!(costs.is_sorted_by(|near, far| near < far), "{costs:?}");
}

/// A small house pays less, each of its captains too, and one that shrinks
/// while it is saving has what it paid already.
#[test]
fn what_a_post_costs_follows_the_size_of_the_house() {
    let at = on(38, 16);
    let sized = |active| HouseMap {
        active,
        ..house(38)
    };
    let rising = |paid| OutpostState::Rising {
        paid: Salvage(paid),
    };
    let cost = |active| next_cost(&sized(active), at, rising(0)).expect("a post").0;
    let costs = [1, 8, 15, 30, 60].map(cost);
    assert!(costs.is_sorted(), "{costs:?}");
    assert!(costs[0] > FIRST_STONE.0 && cost(8) * 30 < cost(30) * 8);
    assert_eq!(cost(60), cost(600));

    let paid = cost(30) - 1;
    assert_eq!(to_go(&sized(30), at, rising(paid)), Some(Salvage(1)));
    let mut map = sized(8);
    map.outposts.push(OutpostOnMap {
        at,
        state: rising(paid),
    });
    assert_eq!(to_go(&map, at, rising(paid)), Some(Salvage(1)));
    let given = give(&mut rich(50), &map, at, Salvage(50)).expect("it takes one more");
    assert_eq!(given.taken, Salvage(1));
    assert_eq!(
        given.state,
        OutpostState::Standing {
            level: OutpostLevel::Post,
            toward_next: Salvage(0)
        }
    );
}

#[test]
fn ships_move_through_lit_space_and_can_always_come_home() {
    let mut map = house(38);
    let (joined, island) = (on(38, 16), on(50, 20));
    map.chart.light(island);
    assert!(reaches(&map, HOME, joined) && reaches(&map, joined, HOME));
    assert!(!reaches(&map, HOME, island));
    assert!(reaches(&map, island, HOME));
}
