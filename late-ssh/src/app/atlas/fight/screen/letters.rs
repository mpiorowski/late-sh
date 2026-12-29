//! The letter each room and each part of the foe answers to: small ones for
//! the captain's own ship, capitals for the foe. A room takes the first
//! letter of its name that is free, so `s` is the shields in every ship
//! that has them.

use crate::app::atlas::fight::view::PartSight;
use crate::app::atlas::ship::blueprint::{RoomId, RoomPlan};

/// Anywhere on the foe.
pub(super) const BODY: char = 'B';

/// The fight's own verbs (`input.rs`), then the keys every page of the app
/// shares and leaving a page.
const NOT_ROOMS: &str = "afjrmvq";
const NOT_PARTS: &str = "B";

/// By [`RoomId`].
pub(super) fn ours(rooms: &[RoomPlan]) -> Vec<char> {
    deal(rooms.iter().map(|room| room.name), 'a'..='z', NOT_ROOMS)
}

/// In the order of `parts`.
pub(super) fn theirs(parts: &[PartSight]) -> Vec<char> {
    deal(parts.iter().map(|part| part.name), 'A'..='Z', NOT_PARTS)
}

pub(super) fn our_room(rooms: &[RoomPlan], letter: char) -> Option<RoomId> {
    ours(rooms)
        .iter()
        .position(|dealt| *dealt == letter)
        .and_then(|at| u8::try_from(at).ok())
        .map(RoomId)
}

pub(super) fn their_part(parts: &[PartSight], letter: char) -> Option<RoomId> {
    theirs(parts)
        .iter()
        .zip(parts)
        .find(|(dealt, _)| **dealt == letter)
        .map(|(_, part)| part.room)
}

fn deal<'a>(
    names: impl Iterator<Item = &'a str>,
    alphabet: std::ops::RangeInclusive<char>,
    kept: &str,
) -> Vec<char> {
    let mut dealt: Vec<char> = Vec::new();
    for name in names {
        let capitals = alphabet.contains(&'A');
        let own = name.chars().map(|ch| match capitals {
            true => ch.to_ascii_uppercase(),
            false => ch.to_ascii_lowercase(),
        });
        let letter = own
            .chain(alphabet.clone())
            .find(|ch| alphabet.contains(ch) && !kept.contains(*ch) && !dealt.contains(ch))
            .expect("a vessel has fewer rooms than there are letters");
        dealt.push(letter);
    }
    dealt
}
