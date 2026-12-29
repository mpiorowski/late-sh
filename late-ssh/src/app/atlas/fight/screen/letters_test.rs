use super::letters;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::fight::view::{PartSight, PartState};
use crate::app::atlas::ship::blueprint::RoomId;

/// Every ship and foe there is: a letter a room, none twice, none of the
/// fight's own keys and none of the page's.
#[test]
fn every_room_of_every_vessel_has_a_letter_of_its_own() {
    for hull in HullId::ALL {
        let spec = hull.spec();
        let mut dealt = letters::ours(spec.blueprint.rooms);
        assert!(
            dealt
                .iter()
                .all(|ch| ch.is_ascii_lowercase() && !"afjrmvq".contains(*ch)),
            "{}: {dealt:?}",
            spec.name
        );
        dealt.sort_unstable();
        dealt.dedup();
        assert_eq!(dealt.len(), spec.blueprint.rooms.len(), "{}", spec.name);
    }
    for foe in FoeId::ALL {
        let spec = foe.spec();
        let parts: Vec<PartSight> = (0..)
            .zip(spec.body.rooms)
            .map(|(at, room)| PartSight {
                room: RoomId(at),
                name: room.name,
                floor: room.floor,
                state: PartState::Whole,
                noisy: false,
            })
            .collect();
        let mut dealt = letters::theirs(&parts);
        assert!(
            dealt
                .iter()
                .all(|ch| ch.is_ascii_uppercase() && *ch != letters::BODY),
            "{}: {dealt:?}",
            spec.name
        );
        dealt.sort_unstable();
        dealt.dedup();
        assert_eq!(dealt.len(), parts.len(), "{}", spec.name);
    }
}

/// The letter says the name wherever it can.
#[test]
fn a_room_answers_to_the_letter_it_starts_with() {
    let rooms = HullId::Skiff.spec().blueprint.rooms;
    let named: Vec<(char, &str)> = letters::ours(rooms)
        .into_iter()
        .zip(rooms.iter().map(|room| room.name))
        .collect();
    for (letter, name) in [
        ('e', "engines"),
        ('s', "shields"),
        ('g', "guns"),
        ('h', "helm"),
    ] {
        assert!(named.contains(&(letter, name)), "{named:?}");
    }
}
