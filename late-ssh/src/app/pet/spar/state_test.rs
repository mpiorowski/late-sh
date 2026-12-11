use chrono::Utc;
use late_core::models::pet::{Form, PetSpecies, Pick, SparStyle, TreatKind};
use late_core::models::pet_spar::SparCorner;
use uuid::Uuid;

use super::{
    BEAT_SECS, BeatResult, Fighter, Finish, MAX_BEATS, Opening, Phase, RUG_EDGE, SparReplay,
    Stance, WEIGH_IN_SECS, counter_of, favored, read_by, simulate,
};

/// How many bouts the tests that count outcomes run: enough that a rule
/// which moves the odds shows, and still a few milliseconds.
const BOUTS: u64 = 4000;

fn fighter(name: &str, style: SparStyle) -> Fighter {
    Fighter {
        user_id: Uuid::nil(),
        username: format!("{name}_owner"),
        name: name.to_string(),
        species: PetSpecies::Cat,
        form: Form::Baby,
        treat: None,
        bond_days: 0,
        style,
    }
}

fn fed(mut fighter: Fighter) -> Fighter {
    fighter.treat = Some(TreatKind::Puzzle);
    fighter
}

fn bonded(mut fighter: Fighter, bond_days: i32) -> Fighter {
    fighter.bond_days = bond_days;
    fighter
}

/// (challenger wins, defender wins) over `BOUTS` seeds.
fn wins(challenger: &Fighter, defender: &Fighter, opening: Opening) -> (u64, u64) {
    let mut wins = (0, 0);
    for seed in 1..=BOUTS {
        match simulate(seed, challenger.clone(), defender.clone(), opening)
            .finish
            .winner()
        {
            Some(SparCorner::Challenger) => wins.0 += 1,
            Some(SparCorner::Defender) => wins.1 += 1,
            None => {}
        }
    }
    wins
}

/// A bout as rows of text: every beat whole, then how it ended.
fn transcript(replay: &SparReplay) -> Vec<String> {
    let mut rows: Vec<String> = replay
        .beats
        .iter()
        .map(|beat| {
            format!(
                "{}. {} v {} -> {:?} @ {} | {}",
                beat.turn,
                beat.challenger.label(),
                beat.defender.label(),
                beat.result,
                beat.rug,
                beat.line
            )
        })
        .collect();
    rows.push(format!("{:?} | {}", replay.finish, replay.summary));
    rows
}

#[test]
fn a_bout_from_a_seed_is_the_same_bout_every_time() {
    let mochi = fed(fighter("Mochi", SparStyle::Sly));
    let stout = Fighter {
        species: PetSpecies::Dog,
        form: Form::Young { top: Pick::One },
        ..bonded(fighter("Stout", SparStyle::Stubborn), 14)
    };
    let replay = simulate(113, mochi.clone(), stout.clone(), Opening::HoldersRug);
    assert_eq!(
        replay,
        simulate(113, mochi, stout, Opening::HoldersRug),
        "the same seed and pets replay the same bout"
    );
    assert_eq!(replay.opening, -1, "the holder starts one step up");
    // Every rule in one bout: a roll of two beats pushing two steps, the
    // fed pet taking the first tie, the bonded pet holding on once, later
    // ties locked, and a second trip to the edge that ends it.
    assert_eq!(
        transcript(&replay),
        vec![
            "1. sidestep v brace -> Push { by: Challenger, steps: 1 } @ 0 | Mochi slips around Stout's brace",
            "2. sidestep v brace -> Push { by: Challenger, steps: 2 } @ 2 | Mochi slips around Stout's brace, on a roll: 2 steps",
            "3. shove v shove -> Saved { by: Challenger } @ 2 | both shove: Mochi, fed today, wins it: Stout scrabbles back at the edge!",
            "4. sidestep v shove -> Push { by: Defender, steps: 1 } @ 1 | Stout catches Mochi mid-sidestep and shoves",
            "5. brace v brace -> Locked @ 1 | both brace: a long stare",
            "6. sidestep v brace -> Push { by: Challenger, steps: 1 } @ 2 | Mochi slips around Stout's brace",
            "7. sidestep v sidestep -> Locked @ 2 | both sidestep: they circle",
            "8. sidestep v brace -> Off { by: Challenger } @ 3 | Mochi slips around Stout's brace: Stout tumbles off the rug!",
            "Off(Challenger) | Mochi (Mochi_owner) pushed Stout (Stout_owner) off the rug in 8 beats",
        ]
    );
}

#[test]
fn every_stance_beats_one_and_loses_to_one() {
    for stance in Stance::ALL {
        assert_ne!(stance.beats(), stance);
        assert_ne!(
            stance.beats().beats(),
            stance,
            "{stance:?} and the stance it beats cannot beat each other"
        );
        assert_eq!(stance.beats().beats().beats(), stance);
    }
    // A style's counter favors the stance that beats the style's own.
    for style in SparStyle::ALL {
        assert_eq!(favored(counter_of(style)).beats(), favored(style));
        assert_eq!(counter_of(read_by(style)), style);
    }
}

#[test]
fn every_bout_stays_on_the_rug_until_one_pet_is_off_it() {
    let a = fighter("a", SparStyle::Scrappy);
    let d = bonded(fighter("d", SparStyle::Sly), 30);
    for seed in 1..=BOUTS {
        let replay = simulate(seed, a.clone(), d.clone(), Opening::Center);
        assert!((1..=MAX_BEATS).contains(&replay.beats.len()));
        let (last, earlier) = replay.beats.split_last().expect("a bout has a beat");
        for beat in earlier {
            assert!(
                beat.rug.abs() < RUG_EDGE,
                "seed {seed}: on the rug until the end"
            );
            assert!(!matches!(beat.result, BeatResult::Off { .. }));
        }
        match replay.finish {
            Finish::Off(by) => {
                assert_eq!(last.result, BeatResult::Off { by });
                assert_eq!(last.rug.abs(), RUG_EDGE);
            }
            Finish::Footing(by) => {
                assert_eq!(replay.beats.len(), MAX_BEATS);
                let ahead = match by {
                    SparCorner::Challenger => last.rug > 0,
                    SparCorner::Defender => last.rug < 0,
                };
                assert!(ahead, "seed {seed}: the pet holding more rug has it");
            }
            Finish::Draw => {
                assert_eq!(replay.beats.len(), MAX_BEATS);
                assert_eq!(last.rug, 0);
            }
        }
    }
}

#[test]
fn a_style_is_even_against_itself_and_loses_to_its_counter() {
    let sly = fighter("sly", SparStyle::Sly);
    let (a, d) = wins(&sly, &sly, Opening::Center);
    assert!(
        a.abs_diff(d) * 20 < BOUTS,
        "a mirror is even within 5% of the bouts ({a} v {d})"
    );

    for style in SparStyle::ALL {
        let reader = fighter("reader", counter_of(style));
        let read = fighter("read", style);
        let (reader_wins, read_wins) = wins(&reader, &read, Opening::Center);
        assert!(
            reader_wins * 10 > read_wins * 12,
            "{style:?} is read by its counter ({reader_wins} v {read_wins})"
        );
        assert!(
            read_wins * 10 > BOUTS * 3,
            "and a read pet still wins three in ten ({read_wins} of {BOUTS})"
        );
    }
}

#[test]
fn a_pet_goes_off_the_rug_only_from_its_edge_so_no_bout_is_over_in_two_beats() {
    let (a, d) = (
        fighter("a", SparStyle::Scrappy),
        fed(fighter("d", SparStyle::Sly)),
    );
    for seed in 1..=BOUTS {
        let replay = simulate(seed, a.clone(), d.clone(), Opening::Center);
        let mut before = replay.opening;
        for beat in &replay.beats {
            match beat.result {
                BeatResult::Off { .. } => assert_eq!(
                    before.abs(),
                    RUG_EDGE - 1,
                    "seed {seed}, beat {}: pushed off from {before}",
                    beat.turn
                ),
                BeatResult::Locked | BeatResult::Push { .. } | BeatResult::Saved { .. } => {}
            }
            before = beat.rug;
        }
        assert!(replay.beats.len() >= 3, "seed {seed}: {:?}", replay.beats);
    }
}

#[test]
fn growing_up_wins_nothing() {
    let baby = bonded(fighter("baby", SparStyle::Scrappy), 30);
    let elder = Fighter {
        form: Form::Elder {
            top: Pick::One,
            feet: Pick::Two,
            face: Pick::One,
        },
        ..bonded(fighter("elder", SparStyle::Scrappy), 30)
    };
    assert_eq!(
        wins(&baby, &elder, Opening::Center),
        wins(&baby, &baby, Opening::Center),
        "a stage changes no bout"
    );
}

#[test]
fn the_fed_pet_takes_the_first_tied_beat_and_only_that_one() {
    let hungry = fighter("hungry", SparStyle::Stubborn);
    let full = fed(fighter("full", SparStyle::Stubborn));
    for seed in 1..=BOUTS {
        let replay = simulate(seed, hungry.clone(), full.clone(), Opening::Center);
        let mut ties = replay
            .beats
            .iter()
            .filter(|beat| beat.challenger == beat.defender);
        if let Some(first) = ties.next() {
            assert!(
                matches!(
                    first.result,
                    BeatResult::Push {
                        by: SparCorner::Defender,
                        ..
                    } | BeatResult::Off {
                        by: SparCorner::Defender
                    }
                ),
                "seed {seed}: the fed pet takes the first tie, got {:?}",
                first.result
            );
        }
        assert!(
            ties.all(|beat| beat.result == BeatResult::Locked),
            "seed {seed}: every later tie is a stand-off"
        );
    }
    // Two fed pets, like two hungry ones, tie as equals.
    let replay = simulate(7, full.clone(), full, Opening::Center);
    assert!(
        replay
            .beats
            .iter()
            .filter(|beat| beat.challenger == beat.defender)
            .all(|beat| beat.result == BeatResult::Locked)
    );
}

#[test]
fn a_bonded_pet_holds_on_at_its_edge_at_most_once_a_bout() {
    let stranger = fighter("stranger", SparStyle::Scrappy);
    for seed in 1..=BOUTS {
        let replay = simulate(seed, stranger.clone(), stranger.clone(), Opening::Center);
        assert!(
            replay
                .beats
                .iter()
                .all(|beat| !matches!(beat.result, BeatResult::Saved { .. })),
            "seed {seed}: a pet with no bond never holds on"
        );
    }

    let friend = bonded(fighter("friend", SparStyle::Scrappy), 30);
    let mut saves = 0;
    for seed in 1..=BOUTS {
        let replay = simulate(seed, stranger.clone(), friend.clone(), Opening::Center);
        let held: Vec<_> = replay
            .beats
            .iter()
            .filter(|beat| matches!(beat.result, BeatResult::Saved { .. }))
            .collect();
        assert!(held.len() <= 1, "seed {seed}: one hold a bout");
        for beat in held {
            assert_eq!(
                beat.result,
                BeatResult::Saved {
                    by: SparCorner::Challenger
                },
                "only the bonded pet holds on"
            );
            assert_eq!(beat.rug, RUG_EDGE - 1, "and it holds at its own edge");
            saves += 1;
        }
    }
    assert!(saves > 0, "a bonded pet holds on now and then");
}

#[test]
fn the_holder_of_a_rug_is_harder_to_push_off_it() {
    let a = fighter("a", SparStyle::Sly);
    let (_, center) = wins(&a, &a, Opening::Center);
    let (_, holders) = wins(&a, &a, Opening::HoldersRug);
    assert!(
        holders * 10 > center * 11,
        "a step up is worth a tenth more wins ({holders} v {center})"
    );
}

#[test]
fn a_card_weighs_in_then_shows_a_beat_at_a_time_then_settles() {
    let a = fighter("a", SparStyle::Sly);
    let replay = simulate(7, a.clone(), a, Opening::Center);
    let beats = replay.beats.len();
    let posted = Utc::now();
    let at = |secs: i64| replay.phase(posted, posted + chrono::Duration::seconds(secs));

    assert_eq!(
        at(0),
        Phase::WeighIn {
            secs_left: WEIGH_IN_SECS
        }
    );
    assert_eq!(at(WEIGH_IN_SECS - 1), Phase::WeighIn { secs_left: 1 });
    assert_eq!(at(WEIGH_IN_SECS), Phase::Live { shown: 1 });
    assert_eq!(at(WEIGH_IN_SECS + BEAT_SECS), Phase::Live { shown: 2 });
    // The last beat stays up as long as any other before the result does.
    let end = WEIGH_IN_SECS + BEAT_SECS * beats as i64;
    assert_eq!(at(end - 1), Phase::Live { shown: beats });
    assert_eq!(at(end), Phase::Settled);

    assert_eq!(replay.rug_at(0), replay.opening);
    assert_eq!(replay.rug_at(beats), replay.beats[beats - 1].rug);

    // A chat card counts the weigh-in down in fives.
    assert_eq!(
        Phase::WeighIn { secs_left: 13 }.coarse(),
        Phase::WeighIn { secs_left: 15 }
    );
    assert_eq!(
        Phase::WeighIn { secs_left: 15 }.coarse(),
        Phase::WeighIn { secs_left: 15 }
    );
}
