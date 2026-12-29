use super::walk::{Way, post};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::ship::blueprint::{Blueprint, RoomId, Tile, WALK_COLUMNS};

/// Every drawing somebody walks in.
fn drawn() -> Vec<&'static Blueprint> {
    let hulls = HullId::ALL.into_iter().map(|id| &id.spec().blueprint);
    let foes = FoeId::ALL.into_iter().map(|id| &id.spec().body);
    hulls.chain(foes).collect()
}

fn walkable(drawn: &Blueprint, at: Tile) -> bool {
    drawn.rooms.iter().any(|room| room.floor.contains(at))
        || drawn.doors.iter().any(|door| door.at == at)
}

#[test]
fn everybody_gets_everywhere_a_step_a_beat_and_never_through_a_wall() {
    for drawn in drawn() {
        for (place, room) in drawn.rooms.iter().enumerate() {
            let to = post(room.floor, |_| false);
            let way = Way::new(drawn, RoomId(place as u8), to);
            let floors = drawn.rooms.iter().flat_map(|room| room.floor.tiles());
            for from in floors.chain(drawn.doors.iter().map(|door| door.at)) {
                let expected = way.beats(from);
                let mut at = from;
                let mut beats = 0;
                while at != to {
                    let next = way.step(at);
                    let (across, down) = (at.x.abs_diff(next.x), at.y.abs_diff(next.y));
                    assert!(
                        (down == 1 && across == 0)
                            || (down == 0 && (1..=WALK_COLUMNS).contains(&across)),
                        "{at:?} to {next:?} is not a step"
                    );
                    assert!(walkable(drawn, next), "{next:?} is a wall");
                    at = next;
                    beats += 1;
                    assert!(beats <= expected + 3, "{from:?} to {to:?} goes astray");
                }
            }
        }
    }
}

#[test]
fn two_do_not_stand_on_one_tile_while_there_is_room() {
    let floor = HullId::Skiff.spec().blueprint.rooms[0].floor;
    let mut standing: Vec<Tile> = Vec::new();
    for _ in floor.tiles() {
        let at = post(floor, |tile| standing.contains(&tile));
        assert!(!standing.contains(&at));
        standing.push(at);
    }
}
