use chrono::Utc;
use late_core::models::pet::{Form, PetSpecies, Pick, TreatKind};
use late_core::models::pet_spar::SparCorner;
use uuid::Uuid;

use super::{
    BEAT_SECS, BeatResult, Bill, Bout, CHEER_PERCENT, CHEER_PERCENT_CAP, Crowd, Fighter, Finish,
    MAX_BEATS, Opening, Phase, RUG_EDGE, STAKE_CHIPS, Scene, SparReplay, Stance, TitlePay,
    WEIGH_IN_SECS, pays, simulate, style_of, title_pays,
};

/// How many bouts the tests that count outcomes run: enough that a rule
/// which moves the odds shows, and still a few milliseconds.
const BOUTS: u64 = 4000;

/// A pet whose style is `style` today: fed a treat that gives it.
fn fighter(name: &str, style: Stance) -> Fighter {
    Fighter {
        user_id: Uuid::nil(),
        username: format!("{name}_owner"),
        name: name.to_string(),
        species: PetSpecies::Cat,
        form: Form::Baby,
        treat: Some(match style {
            Stance::Shove => TreatKind::Door,
            Stance::Brace => TreatKind::Puzzle,
            Stance::Sidestep => TreatKind::Arcade,
        }),
        bond_days: 0,
        restless: false,
    }
}

/// The same pet not fed today: it has no style.
fn unfed(mut fighter: Fighter) -> Fighter {
    fighter.treat = None;
    fighter
}

/// The same pet with no play in `RESTLESS_DAYS` days together.
fn restless(mut fighter: Fighter) -> Fighter {
    fighter.restless = true;
    fighter
}

fn bonded(mut fighter: Fighter, bond_days: i32) -> Fighter {
    fighter.bond_days = bond_days;
    fighter
}

/// (challenger wins, defender wins) over `BOUTS` seeds, nobody backing
/// either.
fn wins(challenger: &Fighter, defender: &Fighter, opening: Opening) -> (u64, u64) {
    wins_before(challenger, defender, opening, Crowd::default())
}

/// (challenger wins, defender wins) over `BOUTS` seeds, before `crowd`.
fn wins_before(
    challenger: &Fighter,
    defender: &Fighter,
    opening: Opening,
    crowd: Crowd,
) -> (u64, u64) {
    let mut wins = (0, 0);
    for seed in 1..=BOUTS {
        match simulate(seed, challenger.clone(), defender.clone(), opening, crowd)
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
    let mochi = fighter("Mochi", Stance::Sidestep);
    let stout = Fighter {
        species: PetSpecies::Dog,
        form: Form::Young { top: Pick::One },
        ..bonded(fighter("Stout", Stance::Brace), 14)
    };
    let replay = simulate(
        1875,
        mochi.clone(),
        stout.clone(),
        Opening::HoldersRug,
        Crowd::default(),
    );
    assert_eq!(
        replay,
        simulate(1875, mochi, stout, Opening::HoldersRug, Crowd::default()),
        "the same seed and pets replay the same bout"
    );
    assert_eq!(replay.opening, -1, "the holder starts one step up");
    // Most rules in one bout: the quick pet reading the bookish one's
    // brace, a roll of two beats pushing two steps, ties locked, the
    // bonded pet holding on once, and a second trip to the edge that ends
    // it.
    assert_eq!(
        transcript(&replay),
        vec![
            "1. sidestep v brace -> Push { by: Challenger, steps: 1 } @ 0 | Mochi slips around Stout's brace",
            "2. sidestep v brace -> Push { by: Challenger, steps: 2 } @ 2 | Mochi slips around Stout's brace, on a roll: 2 steps",
            "3. sidestep v shove -> Push { by: Defender, steps: 1 } @ 1 | Stout catches Mochi mid-sidestep and shoves",
            "4. sidestep v sidestep -> Locked @ 1 | both sidestep: they circle",
            "5. sidestep v brace -> Push { by: Challenger, steps: 1 } @ 2 | Mochi slips around Stout's brace",
            "6. brace v brace -> Locked @ 2 | both brace: a long stare",
            "7. sidestep v sidestep -> Locked @ 2 | both sidestep: they circle",
            "8. sidestep v brace -> Saved { by: Challenger } @ 2 | Mochi slips around Stout's brace: Stout plants its feet at the edge!",
            "9. sidestep v brace -> Off { by: Challenger } @ 3 | Mochi slips around Stout's brace: Stout tumbles off the rug!",
            "Off(Challenger) | Mochi (Mochi_owner) pushed Stout (Stout_owner) off the rug in 9 beats",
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
}

#[test]
fn every_bout_stays_on_the_rug_until_one_pet_is_off_it() {
    let a = fighter("a", Stance::Shove);
    let d = bonded(fighter("d", Stance::Sidestep), 30);
    for seed in 1..=BOUTS {
        let replay = simulate(
            seed,
            a.clone(),
            d.clone(),
            Opening::Center,
            Crowd::default(),
        );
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
    let sly = fighter("sly", Stance::Sidestep);
    let (a, d) = wins(&sly, &sly, Opening::Center);
    assert!(
        a.abs_diff(d) * 20 < BOUTS,
        "a mirror is even within 5% of the bouts ({a} v {d})"
    );

    for style in Stance::ALL {
        // The stance that beats this one: two steps round the triangle.
        let reader = fighter("reader", style.beats().beats());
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
        unfed(fighter("a", Stance::Shove)),
        fighter("d", Stance::Sidestep),
    );
    for seed in 1..=BOUTS {
        let replay = simulate(
            seed,
            a.clone(),
            d.clone(),
            Opening::Center,
            Crowd::default(),
        );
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
    let baby = bonded(fighter("baby", Stance::Shove), 30);
    let elder = Fighter {
        form: Form::Elder {
            top: Pick::One,
            feet: Pick::Two,
            face: Pick::One,
        },
        ..bonded(fighter("elder", Stance::Shove), 30)
    };
    assert_eq!(
        wins(&baby, &elder, Opening::Center),
        wins(&baby, &baby, Opening::Center),
        "a stage changes no bout"
    );
}

#[test]
fn the_fed_pet_takes_the_first_tied_beat_and_only_that_one() {
    let hungry = unfed(fighter("hungry", Stance::Brace));
    let full = fighter("full", Stance::Brace);
    for seed in 1..=BOUTS {
        let replay = simulate(
            seed,
            hungry.clone(),
            full.clone(),
            Opening::Center,
            Crowd::default(),
        );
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
    let replay = simulate(7, full.clone(), full, Opening::Center, Crowd::default());
    assert!(
        replay
            .beats
            .iter()
            .filter(|beat| beat.challenger == beat.defender)
            .all(|beat| beat.result == BeatResult::Locked)
    );
}

/// The pet's tied beat a bout opens on, over `BOUTS` seeds: who took it.
fn first_ties(challenger: &Fighter, defender: &Fighter) -> Vec<BeatResult> {
    (1..=BOUTS)
        .filter_map(|seed| {
            simulate(
                seed,
                challenger.clone(),
                defender.clone(),
                Opening::Center,
                Crowd::default(),
            )
            .beats
            .into_iter()
            .find(|beat| beat.challenger == beat.defender)
            .map(|beat| beat.result)
        })
        .collect()
}

#[test]
fn a_restless_pet_gives_up_the_first_tied_beat_to_a_settled_one() {
    let settled = unfed(fighter("settled", Stance::Brace));
    let sad = restless(unfed(fighter("sad", Stance::Brace)));
    let ties = first_ties(&settled, &sad);
    assert!(!ties.is_empty());
    assert!(
        ties.iter()
            .all(|result| result.by() == Some(SparCorner::Challenger)),
        "the settled pet takes every first tie, got {ties:?}"
    );
    let replay = simulate(
        7,
        sad.clone(),
        settled.clone(),
        Opening::Center,
        Crowd::default(),
    );
    let tie = replay
        .beats
        .iter()
        .find(|beat| beat.challenger == beat.defender)
        .expect("seed 7 has a tie");
    assert!(
        tie.line.contains("sad is restless, settled wins it"),
        "the card says why: {}",
        tie.line
    );
    // As much as a treat is worth against a pet that had none.
    let (won, lost) = wins(&settled, &sad, Opening::Center);
    let (fed_won, fed_lost) = wins(
        &fighter("full", Stance::Brace),
        &unfed(fighter("hungry", Stance::Brace)),
        Opening::Center,
    );
    assert!(won > lost * 3 / 2, "settled {won} against restless {lost}");
    assert!(
        won.abs_diff(fed_won) < BOUTS / 20 && lost.abs_diff(fed_lost) < BOUTS / 20,
        "restless {won}/{lost} against fed {fed_won}/{fed_lost}"
    );
}

#[test]
fn a_treat_and_restlessness_cancel_out() {
    // Fed but restless meets hungry and settled as an equal.
    let fed_sad = restless(fighter("fed_sad", Stance::Brace));
    let hungry = unfed(fighter("hungry", Stance::Brace));
    for result in first_ties(&fed_sad, &hungry) {
        assert_eq!(result, BeatResult::Locked);
    }
    // Two restless pets are equals too.
    let sad = restless(hungry.clone());
    for result in first_ties(&sad, &sad) {
        assert_eq!(result, BeatResult::Locked);
    }
    // A fed restless pet still takes it from a hungry restless one, for
    // its treat.
    let ties = first_ties(&fed_sad, &sad);
    assert!(
        ties.iter()
            .all(|result| result.by() == Some(SparCorner::Challenger))
    );
    let replay = (1..=BOUTS)
        .map(|seed| {
            simulate(
                seed,
                fed_sad.clone(),
                sad.clone(),
                Opening::Center,
                Crowd::default(),
            )
        })
        .find(|replay| {
            replay
                .beats
                .iter()
                .any(|beat| beat.challenger == beat.defender)
        })
        .expect("a bout with a tie");
    let tie = replay
        .beats
        .iter()
        .find(|beat| beat.challenger == beat.defender)
        .expect("a tie");
    assert!(
        tie.line.contains("fed_sad, fed today, wins it"),
        "{}",
        tie.line
    );
}

#[test]
fn a_bonded_pet_holds_on_at_its_edge_at_most_once_a_bout() {
    let stranger = fighter("stranger", Stance::Shove);
    for seed in 1..=BOUTS {
        let replay = simulate(
            seed,
            stranger.clone(),
            stranger.clone(),
            Opening::Center,
            Crowd::default(),
        );
        assert!(
            replay
                .beats
                .iter()
                .all(|beat| !matches!(beat.result, BeatResult::Saved { .. })),
            "seed {seed}: a pet with no bond never holds on"
        );
    }

    let friend = bonded(fighter("friend", Stance::Shove), 30);
    let mut saves = 0;
    for seed in 1..=BOUTS {
        let replay = simulate(
            seed,
            stranger.clone(),
            friend.clone(),
            Opening::Center,
            Crowd::default(),
        );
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
    let a = fighter("a", Stance::Sidestep);
    let (_, center) = wins(&a, &a, Opening::Center);
    let (_, holders) = wins(&a, &a, Opening::HoldersRug);
    assert!(
        holders * 10 > center * 11,
        "a step up is worth a tenth more wins ({holders} v {center})"
    );
}

#[test]
fn a_card_weighs_in_then_shows_a_beat_at_a_time_then_settles() {
    let a = fighter("a", Stance::Sidestep);
    let replay = simulate(7, a.clone(), a, Opening::Center, Crowd::default());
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

    // A chat card counts the weigh-in down in fives.
    assert_eq!(
        Scene::WeighIn { secs_left: 13 }.coarse(),
        Scene::WeighIn { secs_left: 15 }
    );
    assert_eq!(
        Scene::WeighIn { secs_left: 15 }.coarse(),
        Scene::WeighIn { secs_left: 15 }
    );
}

/// A bout is rolled at its bell. Until the roll is in, its card has no
/// beat to show, whatever the clock says.
#[test]
fn a_bout_not_rolled_yet_stays_at_its_weigh_in_and_a_rolled_one_shows_its_beats() {
    let a = fighter("a", Stance::Sidestep);
    let posted = Utc::now();
    let after = |secs: i64| posted + chrono::Duration::seconds(secs);

    let billed = Bout::Billed(Bill {
        challenger: a.clone(),
        defender: a.clone(),
        seed: 7,
    });
    assert_eq!(
        billed.scene(posted, after(5)),
        Scene::WeighIn {
            secs_left: WEIGH_IN_SECS - 5
        }
    );
    assert_eq!(
        billed.scene(posted, after(WEIGH_IN_SECS + 2)),
        Scene::WeighIn { secs_left: 0 },
        "the bell is due and the roll is not in"
    );

    let replay = simulate(7, a.clone(), a, Opening::Center, Crowd::default());
    let rolled = Bout::Rolled(replay.clone());
    let live = rolled.scene(posted, after(WEIGH_IN_SECS + BEAT_SECS));
    assert_eq!(
        live,
        Scene::Live {
            replay: &replay,
            shown: 2
        }
    );
    assert_eq!((live.shown(), live.beat()), (2, Some(&replay.beats[1])));
    let settled = rolled.scene(posted, after(replay.settles_after()));
    assert_eq!(settled, Scene::Settled { replay: &replay });
    assert_eq!(
        (settled.shown(), settled.beat()),
        (replay.beats.len(), replay.beats.last())
    );
    assert_eq!(rolled.scene(posted, posted).beat(), None);
}

#[test]
fn a_corner_cheers_its_pet_through_tied_beats_and_wins_it_more_bouts() {
    assert_eq!(
        Crowd::of(1, 2),
        Crowd {
            challenger: CHEER_PERCENT,
            defender: 2 * CHEER_PERCENT
        }
    );
    let full = Crowd::of(40, 0);
    assert_eq!(
        full,
        Crowd {
            challenger: CHEER_PERCENT_CAP,
            defender: 0
        },
        "a corner is worth so much and no more"
    );

    let a = fighter("a", Stance::Sidestep);
    let mut cheered = 0;
    for seed in 1..=BOUTS {
        let replay = simulate(seed, a.clone(), a.clone(), Opening::Center, full);
        assert_eq!(
            replay.cheered_beats(SparCorner::Defender),
            0,
            "seed {seed}: an empty corner cheers nobody through"
        );
        let counted = replay.cheered_beats(SparCorner::Challenger);
        for beat in &replay.beats {
            assert_eq!(
                beat.cheered,
                beat.line.contains("cheered on"),
                "seed {seed}: the card says so on the beat, and only there"
            );
            if !beat.cheered {
                continue;
            }
            cheered += 1;
            assert_eq!(
                beat.challenger, beat.defender,
                "seed {seed}: a corner carries its pet through a tied beat only"
            );
            assert_eq!(
                beat.result.by(),
                Some(SparCorner::Challenger),
                "seed {seed}: and only the pet it backs, got {:?}",
                beat.result
            );
        }
        assert_eq!(
            counted,
            replay.beats.iter().filter(|beat| beat.cheered).count(),
            "seed {seed}: every beat it cheered through is its own"
        );
    }
    assert!(cheered > 0, "a full corner is heard now and then");

    // What a full corner is worth: seven to twelve bouts in a hundred. The
    // least is for a pet whose style already reads the other's, which
    // ties less often and has fewer bouts left to win. It never makes a
    // bout a sure thing.
    for other in Stance::ALL {
        let d = fighter("d", other);
        let (alone, _) = wins(&a, &d, Opening::Center);
        let (backed, _) = wins_before(&a, &d, Opening::Center, full);
        let more = (backed - alone) * 100 / BOUTS;
        assert!(
            (7..=12).contains(&more),
            "sly v {other:?}: a full corner wins {more} more bouts in a hundred ({backed} v {alone})"
        );
    }
    let (backed, against) = wins_before(&a, &a, Opening::Center, full);
    assert!(
        against * 2 > backed,
        "and the pet nobody backs still wins its share ({against} v {backed})"
    );
}

#[test]
fn a_stake_pays_double_on_the_winner_comes_back_on_a_draw_and_is_gone_on_the_loser() {
    let (ours, theirs) = (SparCorner::Challenger, SparCorner::Defender);
    assert_eq!(pays(STAKE_CHIPS, ours, Some(ours)), 2_000);
    assert_eq!(pays(STAKE_CHIPS, ours, Some(theirs)), 0);
    assert_eq!(pays(STAKE_CHIPS, ours, None), 1_000);
    assert_eq!(pays(STAKE_CHIPS, theirs, Some(theirs)), 2_000);
}

#[test]
fn a_shot_at_the_rug_pays_its_challenger_double_or_the_holder_a_cut_for_the_defense() {
    let (challenger, holder) = (SparCorner::Challenger, SparCorner::Defender);
    assert_eq!(
        title_pays(STAKE_CHIPS, Some(challenger)),
        TitlePay::Challenger(2_000)
    );
    assert_eq!(title_pays(STAKE_CHIPS, Some(holder)), TitlePay::Holder(250));
    // A draw is a defense: the stake does not come back.
    assert_eq!(title_pays(STAKE_CHIPS, None), TitlePay::Holder(250));
}

/// The day's treat is the pet's style. The three treats most often earned
/// each give a stance of their own, so every style is one of them away, and
/// a pet not fed has none: no style reads it, and it reads none.
#[test]
fn the_days_treat_is_the_style_and_an_unfed_pet_has_none() {
    let common = [TreatKind::Door, TreatKind::Puzzle, TreatKind::Arcade];
    assert_eq!(common.map(style_of), Stance::ALL);
    assert_eq!(style_of(TreatKind::Table), style_of(TreatKind::Door));
    assert_eq!(style_of(TreatKind::Match), style_of(TreatKind::Arcade));
    for kind in TreatKind::ALL {
        let fed = Fighter {
            treat: Some(kind),
            ..fighter("fed", Stance::Sidestep)
        };
        assert_eq!(fed.style(), Some(style_of(kind)));
    }
    let hungry = unfed(fighter("hungry", Stance::Sidestep));
    assert_eq!(hungry.style(), None);

    // Whatever the fed pet's style, it does as well against a pet with
    // none: the first tied beat is all it has over it.
    let against: Vec<u64> = Stance::ALL
        .into_iter()
        .map(|style| wins(&fighter("fed", style), &hungry, Opening::Center).0)
        .collect();
    let (most, least) = (
        against.iter().max().expect("three styles"),
        against.iter().min().expect("three styles"),
    );
    assert!(
        (most - least) * 20 < BOUTS,
        "no style reads a pet with none ({against:?})"
    );
}
