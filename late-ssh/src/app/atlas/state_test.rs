use super::expedition::ShipPoints;
use super::state::Helm;
use super::ui::Draft;

fn draft(fuel: u8, scanner: u8, hold: u8) -> Draft {
    Draft {
        fuel,
        scanner,
        hold,
    }
}

#[test]
fn a_ship_that_changes_size_keeps_the_packing_it_can() {
    let ship = |points| ShipPoints::new(points).expect("a ship");
    let mut helm = Helm::new(ship(10));
    assert_eq!(helm.draft(), draft(8, 1, 1));

    // A new point is the player's to place.
    helm.fit(ship(11));
    assert_eq!(helm.draft(), draft(8, 1, 1));

    // The hold goes first, the fuel last.
    helm.fit(ship(9));
    assert_eq!(helm.draft(), draft(8, 1, 0));
    helm.fit(ship(6));
    assert_eq!(helm.draft(), draft(6, 0, 0));
}
