use chrono::Utc;
use late_core::models::pet::{Form, PetSpecies, SparStyle};
use late_core::models::pet_spar::{CornerOutcome, CornerPick, SparCorner, SparStake};
use uuid::Uuid;

use super::side_banner;
use crate::app::pet::spar::state::{Bill, Bout, Fighter};
use crate::app::pet::spar::svc::{SparCard, SparCornerResult};

fn pet(name: &str) -> Fighter {
    Fighter {
        user_id: Uuid::now_v7(),
        username: format!("{name}_owner"),
        name: name.to_string(),
        species: PetSpecies::Cat,
        form: Form::Baby,
        treat: None,
        bond_days: 0,
        style: SparStyle::Sly,
    }
}

/// Mochi against Stout at the weigh-in, with `backers` (who, where) as the
/// card has heard of them.
fn card(backers: &[(Uuid, SparCorner)]) -> SparCard {
    let spar_id = Uuid::now_v7();
    let (challenger, defender) = (pet("Mochi"), pet("Stout"));
    SparCard {
        id: spar_id,
        room_id: Uuid::now_v7(),
        message_id: Uuid::now_v7(),
        challenger_id: challenger.user_id,
        defender_id: defender.user_id,
        stake: SparStake::Friendly,
        holder_id: None,
        holder_defenses: 0,
        challenger_stake: 0,
        bout: Bout::Billed(Bill {
            challenger,
            defender,
            seed: 1,
        }),
        corners: backers
            .iter()
            .map(|(user_id, corner)| CornerPick {
                spar_id,
                user_id: *user_id,
                username: "fan".to_string(),
                corner: *corner,
                stake: 1_000,
            })
            .collect(),
        created: Utc::now(),
    }
}

/// What `viewer` is told when their pick of `corner` landed.
fn picked(card: &SparCard, viewer: Uuid, corner: SparCorner) -> String {
    side_banner(
        Some(card),
        viewer,
        SparCornerResult::Settled {
            corner,
            outcome: CornerOutcome::Picked,
        },
    )
    .message
}

#[test]
fn a_pick_that_landed_says_what_the_corner_is_worth_with_the_picker_in_it() {
    let me = Uuid::now_v7();
    let fan = || Uuid::now_v7();

    // The card has not heard of the pick yet: the picker counts all the same.
    assert_eq!(
        picked(&card(&[]), me, SparCorner::Challenger),
        "You are backing Mochi for 1,000 chips! Its corner is at +4%."
    );
    // It has: the picker counts once, and the other corner not at all.
    let heard = card(&[
        (fan(), SparCorner::Challenger),
        (me, SparCorner::Challenger),
        (fan(), SparCorner::Defender),
    ]);
    assert_eq!(
        picked(&heard, me, SparCorner::Challenger),
        "You are backing Mochi for 1,000 chips! Its corner is at +8%."
    );
    // The fifth backer fills a corner.
    let crowded = card(&[
        (fan(), SparCorner::Defender),
        (fan(), SparCorner::Defender),
        (fan(), SparCorner::Defender),
        (fan(), SparCorner::Defender),
    ]);
    assert_eq!(
        picked(&crowded, me, SparCorner::Defender),
        "You are backing Stout for 1,000 chips! Its corner is full: +20%."
    );
}
