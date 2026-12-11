use chrono::{DateTime, TimeZone, Utc};
use late_core::models::pet::{Form, PetSpecies, SparStyle, TreatKind};
use late_core::models::pet_spar::{CornerPick, SparCorner, SparStake};
use uuid::Uuid;

use super::lounge_card_lines;
use crate::app::pet::spar::state::{BEAT_SECS, Fighter, Opening, WEIGH_IN_SECS, simulate};
use crate::app::pet::spar::svc::SparCard;

fn posted() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap()
}

/// The bout `state_test` pins beat by beat: Mochi, sly and fed, takes the
/// rug off Stout in eight beats.
fn title_card() -> SparCard {
    let pet = |name: &str, species, style, treat, bond_days| Fighter {
        user_id: Uuid::now_v7(),
        username: format!("{name}_owner"),
        name: name.to_string(),
        species,
        form: Form::Baby,
        treat,
        bond_days,
        style,
    };
    let mochi = pet(
        "Mochi",
        PetSpecies::Cat,
        SparStyle::Sly,
        Some(TreatKind::Puzzle),
        0,
    );
    let stout = pet("Stout", PetSpecies::Dog, SparStyle::Stubborn, None, 14);
    let spar_id = Uuid::now_v7();
    let pick = |username: &str, corner| CornerPick {
        spar_id,
        user_id: Uuid::now_v7(),
        username: username.to_string(),
        corner,
    };
    SparCard {
        id: spar_id,
        room_id: Uuid::now_v7(),
        message_id: Uuid::now_v7(),
        challenger_id: mochi.user_id,
        defender_id: stout.user_id,
        stake: SparStake::Title,
        holder_id: Some(stout.user_id),
        holder_defenses: 2,
        replay: simulate(113, mochi, stout, Opening::HoldersRug),
        corners: vec![
            pick("fan", SparCorner::Challenger),
            pick("ola", SparCorner::Defender),
        ],
        created: posted(),
    }
}

/// The card's rows as text, `secs` after it was posted, less the blanks
/// each ends on.
fn rows(card: &SparCard, secs: i64) -> Vec<String> {
    lounge_card_lines(card, 100, posted() + chrono::Duration::seconds(secs))
        .into_iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn a_card_in_its_weigh_in_says_what_is_at_stake_and_how_each_pet_fights() {
    assert_eq!(
        rows(&title_card(), 7),
        [
            "⚔ rug bout · Stout (Stout_owner) holds the rug, 2 defenses · weigh-in 15s",
            "",
            // The holder starts a step up: they meet a spot left of the center.
            "                  ^ ^       u u",
            "                 (-.-) ~   (o.o) ~",
            // The crown is by the holder's name.
            "     Mochi [        ·    ◆    ·    ·    ·       ] Stout 👑",
            "  sly, fed today vs stubborn · Mochi's style has the edge",
            "  backing Mochi: fan · backing Stout: ola · j/k to select, then 1 backs Mochi · 2 backs Stout",
        ]
    );
}

#[test]
fn a_live_card_shows_one_beat_and_never_how_the_bout_ends() {
    let rows = rows(&title_card(), WEIGH_IN_SECS + BEAT_SECS * 2);
    assert_eq!(
        rows,
        [
            "⚔ rug bout · Stout (Stout_owner) holds the rug, 2 defenses · beat 3",
            "",
            // They meet on the last spot: Stout's back is at its end of the rug.
            "                                 ^ ^       u u",
            "                                (*.*) ~   (o.O) /",
            "     Mochi [        ·    ·    ·    ·    ▶       ] Stout 👑",
            "  3. both shove: Mochi, fed today, wins it: Stout scrabbles back at the edge!",
            "  backing Mochi: fan · backing Stout: ola",
        ]
    );
    assert!(
        rows.iter().all(|row| !row.contains("off the rug")),
        "the result waits for its beat: {rows:?}"
    );
}

#[test]
fn a_settled_card_says_where_the_rug_went_and_who_picked_the_winner() {
    let card = title_card();
    assert_eq!(
        rows(
            &card,
            WEIGH_IN_SECS + BEAT_SECS * card.replay.beats.len() as i64,
        ),
        [
            "⚔ rug bout · Stout (Stout_owner) holds the rug, 2 defenses · 👑 Mochi takes the rug!",
            "",
            // They meet a step past the last spot: Stout is over its own name.
            "                                      ^ ^       u u",
            "                                     (*.*) ~   (-.-) \\",
            // The crown has changed ends, and the rug has not moved.
            "  👑 Mochi [        ·    ·    ·    ·    ·    ▶  ] Stout",
            "  Mochi (Mochi_owner) pushed Stout (Stout_owner) off the rug in 8 beats",
            "  picked the winner: fan · Enter replay",
        ]
    );
}

#[test]
fn a_card_narrower_than_its_rug_takes_shorter_steps_and_keeps_both_pets() {
    let card = title_card();
    let rows: Vec<String> = lounge_card_lines(
        &card,
        44,
        posted() + chrono::Duration::seconds(WEIGH_IN_SECS + BEAT_SECS * 7),
    )
    .into_iter()
    .map(|line| {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>()
    })
    .collect();
    assert_eq!(rows[3], "                 (*.*) ~   (-.-) \\");
    assert_eq!(rows[4], "     Mochi [        ·····▶      ] Stout 👑");
}
