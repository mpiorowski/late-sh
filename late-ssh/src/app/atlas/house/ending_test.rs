use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::ending::{carry_over, tallies};
use super::model::{Deed, LogLine, Tally};
use crate::app::atlas::base::dock;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::unit::{CaptainId, SiegeId};
use crate::app::atlas::world::{Coord, HOME, SiteSlot, World, WorldSeed};

#[test]
fn a_captain_keeps_their_designs_and_a_mark_and_nothing_else() {
    let (old, new) = (World::new(WorldSeed(1)), World::new(WorldSeed(2)));
    let me = CaptainId(Uuid::from_u128(5));
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let designs = HullId::ALL.to_vec();
    let mut captain = dock::new_captain(&old, me, today);
    captain.bank = Salvage(900);
    captain.ship.systems.shields =
        dock::level_cap(crate::app::atlas::ship::blueprint::System::Shields);
    captain.designs = designs.clone();
    captain.marks = 2;
    assert_eq!(
        carry_over(&captain, &new, me, today),
        Captain {
            designs,
            marks: 3,
            ..dock::new_captain(&new, me, today)
        }
    );
}

#[test]
fn the_last_page_counts_what_each_captain_did() {
    let [ada, bo, cy] = [1, 2, 3].map(|n| CaptainId(Uuid::from_u128(n)));
    let line = |captain, deed| LogLine {
        at: DateTime::<Utc>::UNIX_EPOCH,
        captain,
        deed,
    };
    let at = Coord::new(33, 16).expect("on the map");
    let log = [
        line(Some(ada), Deed::Lit { at }),
        line(Some(ada), Deed::Held { at }),
        line(Some(ada), Deed::TakenBack { at }),
        line(
            Some(bo),
            Deed::OutpostGiven {
                at,
                salvage: Salvage(30),
            },
        ),
        line(Some(bo), Deed::Lit { at }),
        line(Some(bo), Deed::Lit { at: HOME }),
        line(
            Some(bo),
            Deed::OutpostGiven {
                at,
                salvage: Salvage(12),
            },
        ),
        line(
            Some(ada),
            Deed::Named {
                at,
                slot: SiteSlot::Main,
            },
        ),
        line(
            Some(ada),
            Deed::WaveBeaten {
                siege: SiegeId(Uuid::from_u128(9)),
                at,
            },
        ),
        line(Some(cy), Deed::Scouted { at }),
        line(None, Deed::Lit { at }),
        line(None, Deed::HeartFell),
    ];
    let tally = |captain, lit, named, given, defended| Tally {
        captain,
        lit,
        named,
        given: Salvage(given),
        defended,
    };
    assert_eq!(
        tallies(&log),
        [
            tally(bo, 2, 0, 42, 0),
            tally(ada, 1, 1, 0, 3),
            tally(cy, 0, 0, 0, 0)
        ]
    );
}
