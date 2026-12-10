use chrono::Utc;
use late_core::models::pet::{Form, PetSpecies, Pick, TreatKind, Trick};
use uuid::Uuid;

use super::{
    BEAT_SECS, CLUTCH_MIN_BOND, Corner, Fighter, MAX_BEATS, MAX_SPIRIT, TypeEdge, simulate,
    type_edge,
};

fn fighter(
    name: &str,
    species: PetSpecies,
    form: Form,
    treat: Option<TreatKind>,
    tricks: Vec<Trick>,
    bond_days: i32,
) -> Fighter {
    Fighter {
        user_id: Uuid::now_v7(),
        username: format!("{name}_owner"),
        name: name.to_string(),
        species,
        form,
        treat,
        tricks,
        bond_days,
        tipsy: false,
    }
}

#[test]
fn type_wheel_is_antisymmetric_and_plain_is_neutral() {
    for a in TreatKind::ALL {
        assert_eq!(type_edge(Some(a), None), TypeEdge::Neutral);
        assert_eq!(type_edge(None, Some(a)), TypeEdge::Neutral);
        assert_eq!(type_edge(Some(a), Some(a)), TypeEdge::Neutral);
        let mut wins = 0;
        let mut losses = 0;
        for b in TreatKind::ALL {
            match type_edge(Some(a), Some(b)) {
                TypeEdge::Super => {
                    wins += 1;
                    assert_eq!(type_edge(Some(b), Some(a)), TypeEdge::Resisted);
                }
                TypeEdge::Resisted => {
                    losses += 1;
                    assert_eq!(type_edge(Some(b), Some(a)), TypeEdge::Super);
                }
                TypeEdge::Neutral => {}
            }
        }
        assert_eq!(
            (wins, losses),
            (1, 1),
            "each type beats one and loses to one"
        );
    }
}

#[test]
fn simulation_is_deterministic_and_bounded() {
    let a = fighter(
        "haker",
        PetSpecies::Dog,
        Form::Young { top: Pick::One },
        Some(TreatKind::Door),
        vec![Trick::Hop, Trick::Bow],
        10,
    );
    let b = fighter(
        "pip",
        PetSpecies::Bird,
        Form::Baby,
        Some(TreatKind::Puzzle),
        vec![],
        1,
    );
    let r1 = simulate(42, a.clone(), b.clone());
    let r2 = simulate(42, a, b);
    assert_eq!(r1, r2);
    assert!(!r1.beats.is_empty());
    assert!(r1.beats.len() <= MAX_BEATS);
    let (sa, sb) = r1.spirit_at(0);
    assert_eq!((sa, sb), (MAX_SPIRIT, MAX_SPIRIT));
}

#[test]
fn baby_can_beat_elder_with_no_stat_wall() {
    let baby = fighter(
        "mochi",
        PetSpecies::Cat,
        Form::Baby,
        Some(TreatKind::Puzzle),
        vec![],
        0,
    );
    let elder = fighter(
        "stout",
        PetSpecies::Dog,
        Form::Elder {
            top: Pick::One,
            feet: Pick::Two,
            face: Pick::One,
        },
        Some(TreatKind::Match),
        vec![Trick::Spin, Trick::Hop],
        30,
    );
    let mut baby_wins = 0;
    let mut elder_wins = 0;
    for seed in 1..=200 {
        match simulate(seed, baby.clone(), elder.clone()).winner {
            Some(Corner::Challenger) => baby_wins += 1,
            Some(Corner::Defender) => elder_wins += 1,
            None => {}
        }
    }
    assert!(
        baby_wins >= 40,
        "baby should have a real shot ({baby_wins}/200)"
    );
    assert!(
        elder_wins >= 40,
        "elder should also win plenty ({elder_wins}/200)"
    );
}

#[test]
fn bond_clutch_triggers_only_for_bonded_pets() {
    let unbonded_a = fighter("a", PetSpecies::Cat, Form::Baby, None, vec![], 0);
    let unbonded_b = fighter("b", PetSpecies::Dog, Form::Baby, None, vec![], 0);
    for seed in 1..=100 {
        let r = simulate(seed, unbonded_a.clone(), unbonded_b.clone());
        assert!(r.beats.iter().all(|b| !b.clutch));
    }

    let bonded_a = fighter(
        "a",
        PetSpecies::Cat,
        Form::Baby,
        None,
        vec![],
        CLUTCH_MIN_BOND + 10,
    );
    let bonded_b = fighter(
        "b",
        PetSpecies::Dog,
        Form::Baby,
        None,
        vec![],
        CLUTCH_MIN_BOND + 10,
    );
    let any_clutch = (1..=150).any(|seed| {
        simulate(seed, bonded_a.clone(), bonded_b.clone())
            .beats
            .iter()
            .any(|b| b.clutch)
    });
    assert!(
        any_clutch,
        "bonded pets should occasionally clutch at 1 spirit"
    );
}

#[test]
fn live_beat_clock_advances_from_zero_to_settled() {
    let a = fighter("a", PetSpecies::Cat, Form::Baby, None, vec![], 0);
    let b = fighter("b", PetSpecies::Bird, Form::Baby, None, vec![], 0);
    let r = simulate(7, a, b);
    let t0 = Utc::now();
    assert_eq!(r.shown_beats(t0, t0), 0);
    assert!(r.is_live(t0, t0));
    let t1 = t0 + chrono::Duration::seconds(BEAT_SECS);
    assert_eq!(r.shown_beats(t0, t1), 1);
    let end = t0 + chrono::Duration::seconds(BEAT_SECS * (r.beats.len() as i64 + 1));
    assert_eq!(r.shown_beats(t0, end), r.beats.len());
    assert!(!r.is_live(t0, end));
}
