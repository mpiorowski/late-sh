use chrono::{DateTime, TimeZone, Utc};
use late_core::models::pet::{Form, PetSpecies, TreatKind};
use late_core::models::pet_spar::{CornerPick, SparCorner, SparStake};
use uuid::Uuid;

use super::lounge_card_lines;
use crate::app::pet::spar::state::{
    BEAT_SECS, Bill, Bout, Crowd, Fighter, Opening, WEIGH_IN_SECS, simulate,
};
use crate::app::pet::spar::svc::SparCard;

fn posted() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap()
}

/// Mochi, quick today, and Stout, bookish and bonded: the pets of the bout
/// `state_test` pins beat by beat.
fn pets() -> (Fighter, Fighter) {
    let pet = |name: &str, species, treat, bond_days| Fighter {
        user_id: Uuid::now_v7(),
        username: format!("{name}_owner"),
        name: name.to_string(),
        species,
        form: Form::Baby,
        treat,
        bond_days,
        restless: false,
    };
    (
        pet("Mochi", PetSpecies::Cat, Some(TreatKind::Arcade), 0),
        pet("Stout", PetSpecies::Dog, Some(TreatKind::Puzzle), 14),
    )
}

/// Mochi's shot at the rug Stout holds, `bout` on its card and `backers`
/// (a name, a corner) around it.
fn card(bout: Bout, backers: &[(&str, SparCorner)]) -> SparCard {
    let spar_id = Uuid::now_v7();
    let defender_id = bout.fighter(SparCorner::Defender).user_id;
    SparCard {
        id: spar_id,
        room_id: Uuid::now_v7(),
        message_id: Uuid::now_v7(),
        stake: SparStake::Title,
        holder_id: Some(defender_id),
        holder_defenses: 2,
        challenger_stake: 1_000,
        bout,
        corners: backers
            .iter()
            .map(|(username, corner)| CornerPick {
                spar_id,
                user_id: Uuid::now_v7(),
                username: username.to_string(),
                corner: *corner,
                stake: 1_000,
            })
            .collect(),
        created: posted(),
    }
}

/// The bout rolled before one backer each: Mochi takes the rug off Stout in
/// eight beats.
fn title_card() -> SparCard {
    let (mochi, stout) = pets();
    card(
        Bout::Rolled(simulate(
            1875,
            mochi,
            stout,
            Opening::HoldersRug,
            Crowd::of(1, 1),
        )),
        &[
            ("fan", SparCorner::Challenger),
            ("ola", SparCorner::Defender),
        ],
    )
}

/// The same bout posted and not rolled yet.
fn billed_card(backers: &[(&str, SparCorner)]) -> SparCard {
    let (challenger, defender) = pets();
    card(
        Bout::Billed(Bill {
            challenger,
            defender,
            seed: 1875,
        }),
        backers,
    )
}

/// The card's rows as text, `secs` after it was posted, less the blanks
/// each ends on.
fn rows(card: &SparCard, secs: i64) -> Vec<String> {
    rows_in(card, 100, secs)
}

/// The same in `width` columns.
fn rows_in(card: &SparCard, width: usize, secs: i64) -> Vec<String> {
    lounge_card_lines(card, width, posted() + chrono::Duration::seconds(secs))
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
            "🥊 rug bout · Stout (Stout_owner) holds the rug, 2 defenses · weigh-in 20s",
            "",
            // The holder starts a step up: they meet a spot left of the center.
            "                ^ ^       u u",
            "               (-.-) ~   (o.o) ~",
            // The crown is after the holder's name, and the challenger's
            // name starts the row, as every row under it does.
            "Mochi    [        ·    ◆    ·    ·    ·       ] Stout 👑",
            "quick (sidestep) vs bookish (brace) · Mochi's style has the edge · Mochi staked 1,000 chips",
            // The keys first, each with what its corner is worth so far.
            "j/k, then 1 Mochi (+4%) · 2 Stout (+4%) · bet 1,000 to win 2,000 · Mochi: fan · Stout: ola",
        ]
    );
}

/// A pet nobody played with is named restless on its card, so the room
/// knows it gives up the first tied beat.
#[test]
fn a_restless_pet_is_named_restless_on_its_card() {
    let (mochi, mut stout) = pets();
    stout.restless = true;
    let card = card(
        Bout::Billed(Bill {
            challenger: mochi,
            defender: stout,
            seed: 1875,
        }),
        &[],
    );
    let text = &rows(&card, 7)[5];
    assert!(
        text.starts_with(
            "quick (sidestep) vs bookish (brace), restless · Mochi's style has the edge"
        ),
        "{text}"
    );
}

/// The weigh-in is the pitch for picking a side: what a backer is worth
/// while nobody stands anywhere, then what each corner has come to.
#[test]
fn a_card_not_rolled_yet_says_what_a_backer_is_worth_and_what_each_corner_has() {
    let footer = |card: &SparCard, secs: i64| rows(card, secs)[6].clone();
    assert_eq!(
        footer(&billed_card(&[]), 7),
        "j/k, then 1 Mochi · 2 Stout · bet 1,000 to win 2,000 · each backer: +4% on tied beats"
    );

    let full = billed_card(&[
        ("al", SparCorner::Challenger),
        ("bo", SparCorner::Challenger),
        ("cy", SparCorner::Challenger),
        ("di", SparCorner::Challenger),
        ("ed", SparCorner::Challenger),
        // A sixth backer stands there and adds nothing.
        ("fi", SparCorner::Challenger),
    ]);
    assert_eq!(
        footer(&full, 7),
        "j/k, then 1 Mochi (+20%, full) · 2 Stout · bet 1,000 to win 2,000 · Mochi: al, bo, cy, di, ed, fi"
    );

    // Its weigh-in has run out and the roll is not in: no beat is shown.
    let rows = rows(&full, WEIGH_IN_SECS + 2);
    assert_eq!(
        rows[0],
        "🥊 rug bout · Stout (Stout_owner) holds the rug, 2 defenses · the bell!"
    );
    assert_eq!(
        rows[5],
        "quick (sidestep) vs bookish (brace) · Mochi's style has the edge · Mochi staked 1,000 chips"
    );
}

#[test]
fn a_live_card_shows_one_beat_and_never_how_the_bout_ends() {
    let rows = rows(&title_card(), WEIGH_IN_SECS + BEAT_SECS * 2);
    assert_eq!(
        rows,
        [
            "🥊 rug bout · Stout (Stout_owner) holds the rug, 2 defenses · beat 3",
            "",
            // Stout has shoved back from the last spot: they meet one
            // short of it, and the marker points the way the push went.
            "                          ^ ^       u u",
            "                         (T_T) ~   (*.*) /",
            "Mochi    [        ·    ·    ·    ◀    ·       ] Stout 👑",
            "3. Stout catches Mochi mid-sidestep and shoves",
            // What each corner was worth when the bell rang.
            "backing Mochi (+4%): fan · backing Stout (+4%): ola",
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
    let Bout::Rolled(replay) = &card.bout else {
        panic!("a rolled bout");
    };
    assert_eq!(
        rows(&card, WEIGH_IN_SECS + BEAT_SECS * replay.beats.len() as i64),
        [
            "🥊 rug bout · Stout (Stout_owner) holds the rug, 2 defenses · 👑 Mochi takes the rug!",
            "",
            // They meet a step past the last spot: Stout is over its own name.
            "                                    ^ ^       u u",
            "                                   (*.*) ~   (-.-) \\",
            // The crown has changed ends, and the rug has not moved.
            "Mochi 👑 [        ·    ·    ·    ·    ·    ▶  ] Stout",
            "Mochi (Mochi_owner) pushed Stout (Stout_owner) off the rug in 8 beats · Mochi wins 2,000 chips",
            // fan's cheering took Mochi through one tied beat.
            "won 2,000 chips: fan · cheers won Mochi 1 beat · Enter replay",
        ]
    );
}

/// A bout that ended long ago is old news: its first row, then both pets'
/// eyes as the bout left them and how it ended.
#[test]
fn a_bout_settled_ten_minutes_ago_folds_to_its_pets_eyes_and_how_it_ended() {
    let card = title_card();
    // Whole to the last second of its ten minutes.
    assert_eq!(rows(&card, 10 * 60 - 1).len(), 7);
    assert_eq!(
        rows_in(&card, 120, 10 * 60),
        [
            "🥊 rug bout · Stout (Stout_owner) holds the rug, 2 defenses · 👑 Mochi takes the rug!",
            "(*.*) ~  (-.-) \\  Mochi (Mochi_owner) pushed Stout (Stout_owner) off the rug in 8 beats · Mochi wins 2,000 chips",
        ]
    );
    // A narrower card cuts the ending, never the pets.
    assert_eq!(
        rows_in(&card, 40, 10 * 60)[1],
        "(*.*) ~  (-.-) \\  Mochi (Mochi_owner) p…"
    );
}

/// A card not rolled never folds, however long its bell is in coming: there
/// is no ending to fold it to.
#[test]
fn a_card_whose_bell_never_rang_stays_whole() {
    assert_eq!(rows(&billed_card(&[]), 2 * 60 * 60).len(), 7);
}

#[test]
fn a_card_narrower_than_its_rug_takes_shorter_steps_and_keeps_both_pets() {
    let card = title_card();
    let Bout::Rolled(replay) = &card.bout else {
        panic!("a rolled bout");
    };
    // Its last beat, live: Stout goes off the rug.
    let last_beat = WEIGH_IN_SECS + BEAT_SECS * (replay.beats.len() as i64 - 1);
    let rows: Vec<String> =
        lounge_card_lines(&card, 42, posted() + chrono::Duration::seconds(last_beat))
            .into_iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect();
    assert_eq!(rows[3], "               (*.*) ~   (-.-) \\");
    assert_eq!(rows[4], "Mochi    [        ·····▶      ] Stout 👑");
}

/// Backers see what their corner did once it is over: the beats each
/// corner cheered its pet through.
#[test]
fn a_settled_card_credits_each_corner_with_the_beats_it_cheered_through() {
    let (mochi, stout) = pets();
    let replay = simulate(186, mochi, stout, Opening::HoldersRug, Crowd::of(5, 5));
    assert_eq!(
        (
            replay.cheered_beats(SparCorner::Challenger),
            replay.cheered_beats(SparCorner::Defender)
        ),
        (2, 1)
    );
    let settled = replay.settles_after();
    let card = card(
        Bout::Rolled(replay),
        &[
            ("fan", SparCorner::Challenger),
            ("ola", SparCorner::Defender),
        ],
    );
    assert_eq!(
        rows(&card, settled)[6],
        "won 2,000 chips: fan · cheers won Mochi 2 beats and Stout 1 beat · Enter replay"
    );
}
