use super::chronicle::Day;
use super::kit::Rig;
use super::trials::{
    A_GLANCE, A_LOOK, A_PROOF, Asks, Cap, Case, Flier, Score, Share, Trials, Tried, finished,
};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::ship::model::{Practice, Ship};
use crate::app::atlas::unit::{HullPoints, Spikes};

const CLICK: Case = Case {
    flier: Flier::Times,
    foe: FoeId::Click,
    design: HullId::Barge,
};
/// More than any test here asks for.
const PLENTY: Cap = as_many_of_both(1000, 1000);

const fn as_many_of_both(a_day: u32, in_all: u32) -> Cap {
    let share = Share { a_day, in_all };
    Cap {
        looks: share,
        proofs: share,
    }
}

/// For a list of things that are all theirs.
fn free(_: &Rig) -> u32 {
    0
}

fn rig(guns: &[GunId], parts: &[PartId]) -> Rig {
    Rig {
        guns: guns.to_vec(),
        parts: parts.to_vec(),
    }
}

/// Somebody's ship, with a crew that has practised as much as this.
fn boat(design: HullId, spikes: u8, practice: Practice) -> Ship {
    finished(design, &rig(&[], &[]), Spikes(spikes), practice)
}

fn barge() -> Ship {
    boat(HullId::Barge, 12, Practice::ABLE)
}

/// Somebody who keeps time asks about the click.
fn asks(day: u32, boat: &Ship) -> Asks<'_> {
    Asks {
        day: Day(day),
        flier: CLICK.flier,
        foe: CLICK.foe,
        boat,
    }
}

fn score(won: u32) -> Score {
    Score {
        fights: 100,
        won,
        worn: 5000,
    }
}

fn tried(rig: &Rig, won: u32) -> Tried {
    Tried {
        case: CLICK,
        rig: rig.clone(),
        spikes: Spikes(0),
        score: score(won),
    }
}

/// What is asked about before it and in what order its guns are makes no
/// difference to an entry, nor does a part that only earns.
#[test]
fn the_same_ship_always_does_as_well() {
    let pair = rig(
        &[GunId::Stutter, GunId::Torch],
        &[PartId::LongEar, PartId::DiggingClaw],
    );
    let turned = rig(&[GunId::Torch, GunId::Stutter], &[PartId::LongEar]);
    let other = rig(&[GunId::LightPulse], &[]);
    let boat = barge();
    let mut one = Trials::new(PLENTY);
    let mut two = Trials::new(PLENTY);
    let first = one.pick(&asks(1, &boat), std::slice::from_ref(&pair), free);
    two.pick(&asks(1, &boat), &[other], free);
    let second = two.pick(&asks(2, &boat), std::slice::from_ref(&turned), free);
    assert!(first.is_some());
    assert_eq!(first, second);

    // Nothing is flown twice, and nobody knows of another hull, foe or hand.
    let again = one.pick(&asks(3, &boat), &[turned, pair], free);
    assert_eq!(again, first);
    assert_eq!(one.tally().fights, A_LOOK);
    assert_eq!(one.measured(&asks(3, &boat)).len(), 1);
    let bell = finished(HullId::Bell, &rig(&[], &[]), Spikes(12), Practice::ABLE);
    let others = [
        asks(3, &bell),
        Asks {
            foe: FoeId::Hum,
            ..asks(3, &boat)
        },
        Asks {
            flier: Flier::Aims,
            ..asks(3, &boat)
        },
    ];
    for other in &others {
        assert!(one.measured(other).is_empty());
    }
}

#[test]
fn the_ship_that_wins_more_is_picked() {
    let list = [GunId::Hammer, GunId::HeavyPulse, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let boat = barge();
    let mut trials = Trials::new(Cap::NOTHING);
    let known = list.iter().zip([10, 60, 50]);
    trials.tried = known.map(|(rig, won)| tried(rig, won)).collect();
    let mut picks = |list: &[Rig]| {
        let picked = trials.pick(&asks(1, &boat), list, free);
        picked.map(|pick| (pick.place, pick.look.won))
    };
    assert_eq!(picks(&list), Some((1, 60)));
    assert_eq!(picks(&[list[0].clone(), list[2].clone()]), Some((1, 50)));
    assert_eq!(trials.tally().unflown, 0);
}

/// Three new ones of a list have a glance at a time, and the best three of all that
/// are known a whole look, once.
#[test]
fn the_best_of_a_list_are_looked_at_for_longer() {
    let guns = [
        GunId::LightPulse,
        GunId::TarPulse,
        GunId::TwinPulse,
        GunId::HeavyPulse,
    ];
    let list = guns.map(|gun| rig(&[gun], &[]));
    let boat = barge();
    let mut trials = Trials::new(PLENTY);
    let mut looks = |day: u32| {
        trials.pick(&asks(day, &boat), &list, free);
        let told = trials.tally();
        assert_eq!((told.unflown, told.unsure), (0, 0));
        (told.entries, told.fights)
    };
    assert_eq!(looks(1), (3, 3 * A_LOOK));
    let (entries, fights) = looks(1);
    assert_eq!(entries, 4);
    let least = 3 * A_LOOK + A_GLANCE;
    let most = 4 * A_LOOK;
    assert!(fights == least || fights == most, "{fights}");
    assert_eq!(looks(2), (entries, fights));
}

/// One glance a day and two in all. Somebody who gets less than they asked for
/// goes by what is known of the list, and nothing is said if none of it is. What
/// was never flown is counted once, however often it is asked for.
#[test]
fn nobody_looks_further_than_the_cap() {
    let [one, two, three] = [GunId::Hammer, GunId::Hail, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let boat = barge();
    let mut trials = Trials::new(as_many_of_both(A_GLANCE, 2 * A_GLANCE));
    let mut picks = |day: u32, list: &[&Rig]| {
        let list: Vec<Rig> = list.iter().map(|rig| (*rig).clone()).collect();
        let picked = trials.pick(&asks(day, &boat), &list, free);
        let told = trials.tally();
        (picked.map(|pick| pick.place), told.entries, told.unflown)
    };
    assert_eq!(picks(1, &[&one, &two]), (Some(0), 1, 1));
    assert_eq!(picks(1, &[&two]), (None, 1, 1));
    assert_eq!(picks(2, &[&two]), (Some(0), 2, 0));
    assert_eq!(picks(3, &[&three]), (None, 2, 1));
    assert_eq!(picks(4, &[&three, &two]), (Some(1), 2, 1));
    let told = trials.tally();
    assert_eq!((told.fights, told.unsure), (2 * A_GLANCE, 2));
}

/// The day's share is for what is new. The best of a list have their whole look all
/// the same, as nobody should go by a glance.
#[test]
fn a_whole_look_does_not_wait_for_the_next_day() {
    let list = [GunId::Hammer, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let boat = barge();
    let mut trials = Trials::new(as_many_of_both(A_GLANCE, 1000));
    trials.pick(&asks(1, &boat), &list, free);
    let told = trials.tally();
    assert_eq!((told.entries, told.fights, told.unflown), (1, A_LOOK, 1));
}

/// A look by one hand is none by the other, and each flies its own way: with the
/// same luck, two that flew alike would come to the same. One hand does not use
/// up the looks of the other either.
#[test]
fn a_ship_is_tried_by_each_hand() {
    let knock = [rig(&[GunId::Needle, GunId::PatientKnock], &[])];
    let boat = barge();
    let mut trials = Trials::new(as_many_of_both(A_LOOK, 2 * A_LOOK));
    let mut looks = |flier: Flier| {
        let asks = Asks {
            flier,
            ..asks(1, &boat)
        };
        let picked = trials.pick(&asks, &knock, free);
        picked.expect("each hand has a look").look
    };
    assert_ne!(looks(Flier::Aims), looks(Flier::Times));
    let told = trials.tally();
    assert_eq!((told.entries, told.fights), (2, 2 * A_LOOK));
}

/// However alike two ships are, what is known of the one says nothing of the
/// other.
#[test]
fn a_part_more_is_another_ship() {
    let guns = [GunId::Stutter, GunId::Torch];
    let [other, bare] = [&[PartId::HotStart][..], &[]].map(|parts| rig(&guns, parts));
    let boat = barge();
    let mut trials = Trials::new(Cap::NOTHING);
    trials.tried = vec![tried(&bare, 50)];
    assert!(trials.pick(&asks(1, &boat), &[bare], free).is_some());
    assert_eq!(trials.pick(&asks(1, &boat), &[other], free), None);
}

/// No storm bends a fight at the source, so with a storm sail it is the same ship,
/// and of the two the one that costs less is picked, wherever it is on the list.
#[test]
fn nobody_pays_for_what_does_nothing_there() {
    let guns = [GunId::Stutter, GunId::Torch];
    let [sail, bare] = [&[PartId::StormSail][..], &[]].map(|parts| rig(&guns, parts));
    let boat = barge();
    let mut trials = Trials::new(PLENTY);
    let mut picks = |list: [&Rig; 2]| {
        let list = list.map(Rig::clone);
        let costs = |rig: &Rig| 28 * rig.parts.len() as u32;
        let picked = trials.pick(&asks(1, &boat), &list, costs);
        (picked.map(|pick| pick.place), trials.tally().entries)
    };
    assert_eq!(picks([&sail, &bare]), (Some(1), 1));
    assert_eq!(picks([&bare, &sail]), (Some(0), 1));
}

/// A proof is of one ship: its crew, and its spikes if there is a gun that takes
/// them. Wear, names, who is listed first and what somebody has learned beside the
/// post they hold make no other ship of it, so whoever flies one like it is served.
#[test]
fn a_ship_is_proven_as_it_is_brought() {
    let spiked = rig(&[GunId::Hammer, GunId::Needle], &[]);
    let steady = rig(&[GunId::Hammer, GunId::Stutter], &[]);
    let full = barge();
    let mut worn = full.clone();
    worn.hull = HullPoints(1);
    worn.crew.reverse();
    let dry = boat(HullId::Barge, 0, Practice::ABLE);
    let green = boat(HullId::Barge, 12, Practice(0));
    let mut trials = Trials::new(PLENTY);
    let mut proves = |boat: &Ship, rig: &Rig| {
        let figure = trials.prove(&asks(1, boat), rig).expect("there is plenty");
        (figure, trials.tally().proven)
    };
    let (first, _) = proves(&full, &spiked);
    assert_eq!(proves(&worn, &spiked), (first, 1));
    let mut learned = full.clone();
    for hand in &mut learned.crew {
        hand.skills.fighting = Practice::ABLE;
    }
    assert_eq!(proves(&learned, &spiked), (first, 1));
    let (without, ships) = proves(&dry, &spiked);
    assert_eq!(ships, 2);
    assert_ne!(first, without);
    assert_eq!(proves(&green, &spiked).1, 3);
    let (first, _) = proves(&full, &steady);
    assert_eq!(proves(&dry, &steady), (first, 4));
    let told = trials.tally();
    assert_eq!((told.proofs, told.known), (4 * A_PROOF, 3));

    // It is known again by whoever flies it.
    let mut flown = full;
    flown.guns = steady.guns;
    let known = trials.proof(CLICK.flier, CLICK.foe, &flown);
    assert_eq!(known, Some(first));
    assert_eq!(trials.proof(Flier::Aims, CLICK.foe, &flown), None);
}

/// Looks do not use up what proofs need.
#[test]
fn proofs_have_a_cap_of_their_own() {
    let [one, two] = [GunId::Hammer, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let boat = barge();
    let mut trials = Trials::new(as_many_of_both(A_PROOF, A_PROOF));
    let list = [one.clone(), two.clone()];
    trials.pick(&asks(1, &boat), &list, free);
    assert_eq!(trials.tally().fights, A_PROOF);
    assert!(trials.prove(&asks(1, &boat), &one).is_some());
    assert_eq!(trials.prove(&asks(1, &boat), &two), None);
    let told = trials.tally();
    assert_eq!((told.proven, told.unproven), (1, 1));
}

/// Ten fights with one ship in a world are a bet, and it is looked at with no cap
/// left as well.
#[test]
fn what_the_house_bets_on_is_flown_in_the_end() {
    let bet = rig(&[GunId::Hammer], &[]);
    let mut trials = Trials::new(Cap::NOTHING);
    let mut fight = |times: usize| {
        for _ in 0..times {
            trials.note_flown(CLICK, &bet, Spikes(0));
        }
        trials.tally().entries
    };
    assert_eq!(fight(9), 0);
    assert_eq!(fight(1), 1);
    assert_eq!(fight(10), 1);

    let mut trials = Trials::new(Cap::NOTHING);
    for _ in 0..2 {
        for _ in 0..9 {
            trials.note_flown(CLICK, &bet, Spikes(0));
        }
        trials.begin_world();
    }
    assert_eq!(trials.tally().entries, 0);
}

/// What a hand like theirs has won with comes first, then what was won with most
/// often, once each and for that foe only.
#[test]
fn the_house_remembers_what_it_won_with() {
    let [one, two, three] = [GunId::Hammer, GunId::Hail, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let mut trials = Trials::new(Cap::NOTHING);
    let (aims, times) = (Some(Flier::Aims), Some(Flier::Times));
    trials.note_win(times, CLICK.foe, &one);
    for _ in 0..2 {
        trials.note_win(aims, CLICK.foe, &one);
        trials.note_win(aims, CLICK.foe, &two);
        trials.note_win(aims, CLICK.foe, &two);
    }
    trials.note_win(None, CLICK.foe, &three);
    let winners = |flier: Flier| trials.winners(flier, CLICK.foe);
    assert_eq!(winners(Flier::Times), [&one, &two, &three].map(Rig::clone));
    assert_eq!(winners(Flier::Aims), [&two, &one, &three].map(Rig::clone));
    assert!(trials.winners(Flier::Times, FoeId::Hum).is_empty());
}

/// It has its look with no cap left, and in any hull and with any parts. What
/// another hand has won with waits like anything else.
#[test]
fn what_a_hand_like_theirs_won_with_is_never_unknown() {
    let guns = [GunId::Stutter, GunId::Torch];
    let list = [rig(&[GunId::Hammer], &[]), rig(&guns, &[PartId::HotStart])];
    let bell = boat(HullId::Bell, 12, Practice::ABLE);
    let picks = |by: Flier| {
        let mut trials = Trials::new(Cap::NOTHING);
        trials.note_win(Some(by), CLICK.foe, &rig(&guns, &[]));
        let picked = trials.pick(&asks(1, &bell), &list, free);
        picked.map(|pick| pick.place)
    };
    assert_eq!(picks(Flier::Times), Some(1));
    assert_eq!(picks(Flier::Aims), None);
}
