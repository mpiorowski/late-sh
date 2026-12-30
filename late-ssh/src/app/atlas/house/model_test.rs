use serde_json::{Value, json};

use super::model::{Deed, Sectors};
use crate::app::atlas::world::{Coord, HOME};

/// The dark never comes for nothing, in a new deed or in a stored one. The
/// row is a plain list, as it always was.
#[test]
fn a_night_is_told_with_the_sectors_it_was_at() {
    let at = Coord::new(40, 16).expect("on the map");
    let sectors = Sectors::try_from(vec![at]).expect("one is some");
    let row = |sectors: Value| json!({ "went_dim": { "past": [32, 16], "sectors": sectors } });
    let deed = Deed::WentDim {
        past: HOME,
        sectors,
    };
    let stored = row(json!([[40, 16]]));
    assert_eq!(serde_json::to_value(&deed).expect("a row"), stored);
    assert_eq!(
        serde_json::from_value::<Deed>(stored).expect("a deed"),
        deed
    );

    assert!(Sectors::try_from(Vec::new()).is_err());
    assert!(serde_json::from_value::<Deed>(row(json!([]))).is_err());
}
