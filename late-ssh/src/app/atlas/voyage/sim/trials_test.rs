use super::chronicle::Day;
use super::kit::Rig;
use super::trials::{A_LOOK, Cap, Trials, Tried};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;

const FOE: FoeId = FoeId::Click;
const HULL: HullId = HullId::Barge;
/// More than any test here asks for.
const PLENTY: Cap = Cap {
    a_day: 9,
    in_all: 9,
};

/// An estimate that knows no better.
fn even(_: &Rig) -> u32 {
    500
}

fn rig(guns: &[GunId], parts: &[PartId]) -> Rig {
    Rig {
        guns: guns.to_vec(),
        parts: parts.to_vec(),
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
    let mut one = Trials::new(PLENTY);
    let mut two = Trials::new(PLENTY);
    let first = one.pick(Day(1), FOE, HULL, std::slice::from_ref(&pair), even);
    two.pick(Day(1), FOE, HULL, &[other], even);
    let second = two.pick(Day(2), FOE, HULL, std::slice::from_ref(&turned), even);
    assert!(first.is_some());
    assert_eq!(first, second);

    // Nothing is flown twice, and nobody knows of another hull or foe.
    let again = one.pick(Day(3), FOE, HULL, &[turned, pair.clone()], even);
    assert_eq!(again, first);
    assert_eq!(one.tally().fights, A_LOOK);
    assert_eq!(one.figure(FOE, HULL, &pair), first.map(|(_, is)| is));
    assert_eq!(one.figure(FOE, HullId::Bell, &pair), None);
    assert_eq!(one.figure(FoeId::Hum, HULL, &pair), None);
}

#[test]
fn the_ship_that_wins_more_is_picked() {
    let list = [GunId::Hammer, GunId::Needle, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let mut trials = Trials::new(Cap::NOTHING);
    trials.tried = list
        .iter()
        .zip([10, 60, 50])
        .map(|(rig, won)| Tried {
            foe: FOE,
            design: HULL,
            rig: rig.clone(),
            like: Vec::new(),
            fights: 100,
            won,
            worn: 5000,
        })
        .collect();
    let mut picks = |list: &[Rig]| {
        let picked = trials.pick(Day(1), FOE, HULL, list, even);
        picked.map(|(place, figure)| (place, figure.won))
    };
    assert_eq!(picks(&list), Some((1, 60)));
    assert_eq!(picks(&[list[0].clone(), list[2].clone()]), Some((1, 50)));
    assert_eq!(trials.tally().unflown, 0);
}

/// Two that a look does not tell apart are flown once more each, and then no
/// more. A small gun alone is next to nothing against the click.
#[test]
fn two_that_are_close_have_a_second_look() {
    let list = [GunId::LightPulse, GunId::TarPulse].map(|gun| rig(&[gun], &[]));
    let mut trials = Trials::new(PLENTY);
    for day in 1..=2 {
        trials.pick(Day(day), FOE, HULL, &list, even);
        let told = trials.tally();
        assert_eq!((told.entries, told.fights), (2, 4 * A_LOOK));
    }
}

/// One look a day and two in all. Somebody who gets less than they asked for
/// goes by what is known of the list, and nothing is said if none of it is. What
/// was never flown is counted once, however often it is asked for.
#[test]
fn nobody_looks_further_than_the_cap() {
    let [one, two, three] = [GunId::Hammer, GunId::Hail, GunId::Torch].map(|gun| rig(&[gun], &[]));
    let mut trials = Trials::new(Cap {
        a_day: 1,
        in_all: 2,
    });
    let mut asks = |day: u32, list: &[&Rig]| {
        let list: Vec<Rig> = list.iter().map(|rig| (*rig).clone()).collect();
        let picked = trials.pick(Day(day), FOE, HULL, &list, even);
        let told = trials.tally();
        (picked.map(|(place, _)| place), told.entries, told.unflown)
    };
    assert_eq!(asks(1, &[&one, &two]), (Some(0), 1, 1));
    assert_eq!(asks(1, &[&two]), (None, 1, 1));
    assert_eq!(asks(2, &[&two]), (Some(0), 2, 0));
    assert_eq!(asks(3, &[&three]), (None, 2, 1));
    assert_eq!(asks(4, &[&three, &two]), (Some(1), 2, 1));
    assert_eq!(trials.tally().fights, 2 * A_LOOK);
}

/// A part that the estimate makes little of is no reason to fly the same guns
/// again. One that it makes much of is, and so is the answer to a voice, whatever
/// it says.
#[test]
fn a_part_worth_little_is_not_flown_again() {
    let guns = [GunId::Stutter, GunId::Torch];
    let [bare, eared, salted] =
        [&[][..], &[PartId::LongEar], &[PartId::SaltLine]].map(|parts| rig(&guns, parts));
    let entries = |other: &Rig, stands: fn(&Rig) -> u32| {
        let mut trials = Trials::new(PLENTY);
        let first = trials.pick(Day(1), FOE, HULL, std::slice::from_ref(&bare), stands);
        trials.pick(Day(1), FOE, HULL, std::slice::from_ref(other), stands);
        let is_same = trials.figure(FOE, HULL, other) == first.map(|(_, figure)| figure);
        (trials.tally().entries, is_same)
    };
    assert_eq!(entries(&eared, even), (1, true));
    assert_eq!(
        entries(&eared, |rig| 500 + 100 * rig.parts.len() as u32).0,
        2
    );
    assert_eq!(entries(&salted, even).0, 2);
}

/// Ten fights with one ship in a world are a bet, and it is looked at with no cap
/// left as well.
#[test]
fn what_the_house_bets_on_is_flown_in_the_end() {
    let bet = rig(&[GunId::Hammer], &[]);
    let mut trials = Trials::new(Cap::NOTHING);
    let mut fight = |times: usize| {
        for _ in 0..times {
            trials.note_flown(FOE, HULL, &bet);
        }
        trials.tally().entries
    };
    assert_eq!(fight(9), 0);
    assert_eq!(fight(1), 1);
    assert_eq!(fight(10), 1);

    let mut trials = Trials::new(Cap::NOTHING);
    for _ in 0..2 {
        for _ in 0..9 {
            trials.note_flown(FOE, HULL, &bet);
        }
        trials.begin_world();
    }
    assert_eq!(trials.tally().entries, 0);
}

/// What was won with most often comes first, whoever it was, and for that foe
/// only.
#[test]
fn the_house_remembers_what_it_won_with() {
    let [one, two] = [GunId::Hammer, GunId::Hail].map(|gun| rig(&[gun], &[]));
    let mut trials = Trials::new(Cap::NOTHING);
    trials.note_win(FOE, &one);
    trials.note_win(FOE, &two);
    trials.note_win(FOE, &two);
    assert_eq!(trials.winners(FOE), [two, one]);
    assert!(trials.winners(FoeId::Hum).is_empty());
}
