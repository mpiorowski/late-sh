use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use super::house::model::{Deed, LogLine, Sectors};
use super::records::{Keeper, Kept, keepers};
use super::unit::CaptainId;
use super::world::{Coord, HOME};

#[test]
fn a_card_has_everybody_who_kept_its_sector() {
    let [one, two] = [(40, 16), (41, 16)].map(|(x, y)| Coord::new(x, y).expect("on the map"));
    let ada = Some(CaptainId(Uuid::from_u128(1)));
    let hour = |n| DateTime::<Utc>::UNIX_EPOCH + TimeDelta::hours(n);
    let line = |n, captain, deed| LogLine {
        at: hour(n),
        captain,
        deed,
    };
    let sectors = Sectors::try_from(vec![one, two]).expect("two of them");
    let log = [
        line(5, None, Deed::TakenBack { at: one }),
        line(4, ada, Deed::Lit { at: two }),
        line(
            3,
            None,
            Deed::Lost {
                past: HOME,
                sectors,
            },
        ),
        line(2, ada, Deed::Held { at: one }),
        line(1, ada, Deed::Held { at: two }),
    ];
    let kept = |n, captain, how| Keeper {
        how,
        captain,
        at: hour(n),
    };
    assert_eq!(
        keepers(&log),
        HashMap::from([
            (
                one,
                vec![kept(5, None, Kept::TookBack), kept(2, ada, Kept::Held)]
            ),
            (two, vec![kept(1, ada, Kept::Held)]),
        ])
    );
}
