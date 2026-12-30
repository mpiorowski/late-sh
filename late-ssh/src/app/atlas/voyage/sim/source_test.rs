use chrono::TimeDelta;

use super::chronicle::{Dark, Day, Sung, Waits};
use super::house::House;
use super::kit;
use super::roster::house;
use super::source::{Answer, Bouts, Weighed, in_order};
use super::trials::{Cap, Trials};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, OutpostOnMap};
use crate::app::atlas::house::signal;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::unit::{HullPoints, Level};
use crate::app::atlas::voyage::model::{Facing, HelmOrder, SharedFight, Stakes};
use crate::app::atlas::world::{Coord, HOME, WorldSeed};

/// A voice that nothing keeps anybody from.
fn sings(voice: VoiceId) -> Weighed {
    Weighed {
        voice,
        answer: Answer::Settled,
        is_held: false,
        is_urgent: false,
        losses: 0,
        is_given_up: false,
    }
}

/// Nothing is fitted at the source: a voice whose answer lies in the locker is
/// for the next trip, and one whose answer they wait for is for another day.
#[test]
fn nobody_goes_at_a_voice_whose_answer_is_still_to_come() {
    let singing = vec![
        Weighed {
            answer: Answer::LeftBehind,
            ..sings(VoiceId::Click)
        },
        Weighed {
            answer: Answer::Awaited,
            ..sings(VoiceId::Hum)
        },
        sings(VoiceId::Carrier),
    ];
    assert_eq!(in_order(singing), [VoiceId::Carrier]);
}

/// An answer to another voice would take a slot from what the one ahead asks
/// for.
#[test]
fn an_answer_has_to_be_aboard_only_for_its_own_voice() {
    let seats = house("daily:timing").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.join();
    let [salt, knock] = [VoiceId::Hum, VoiceId::Click].map(kit::answer);
    house.players[0].captain.locker.extend([salt, knock]);
    let first = |voice| house.job_at_source(0, Facing::Voice(voice)).first;
    assert_eq!(first(VoiceId::Hum), [salt]);
    assert_eq!(first(VoiceId::Click), [knock]);
    assert!(first(VoiceId::Whisper).is_empty());
}

/// The hardest first, but for one that is about to forget, and for one that beats
/// them every time.
#[test]
fn they_go_for_the_hardest_that_they_are_of_use_against() {
    let singing = vec![
        Weighed {
            losses: 3,
            ..sings(VoiceId::Carrier)
        },
        Weighed {
            losses: 2,
            ..sings(VoiceId::Whisper)
        },
        sings(VoiceId::Click),
        Weighed {
            is_urgent: true,
            ..sings(VoiceId::Hum)
        },
    ];
    let (hum, click) = (VoiceId::Hum, VoiceId::Click);
    let expected = [hum, VoiceId::Whisper, click, VoiceId::Carrier];
    assert_eq!(in_order(singing), expected);
}

#[test]
fn nobody_goes_at_a_voice_that_is_held_back() {
    let singing = vec![
        Weighed {
            is_held: true,
            ..sings(VoiceId::Hum)
        },
        sings(VoiceId::Click),
    ];
    assert_eq!(in_order(singing), [VoiceId::Click]);
}

#[test]
fn nobody_goes_at_a_voice_they_have_given_up() {
    let singing = vec![
        Weighed {
            is_given_up: true,
            is_urgent: true,
            ..sings(VoiceId::Hum)
        },
        sings(VoiceId::Click),
    ];
    assert_eq!(in_order(singing), [VoiceId::Click]);
}

/// Captains of a house of eight, where a voice takes two wins, with a ship for
/// the source each.
fn house_of_eight(captains: &str) -> House {
    let seats = house(captains).expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.join();
    house.map.active = 8;
    house.map.signal = signal::untouched(8);
    for player in &mut house.players {
        player.captain.ship.systems.shields = Level(4);
    }
    house
}

fn beat(house: &mut House, player: usize, voice: VoiceId) {
    house.write(Some(player), vec![Deed::VoiceBeaten { voice }]);
}

/// Every voice is brought to one win short before any gets its last, and then
/// they are finished. One that is back whole holds the others up again.
#[test]
fn the_last_win_waits_for_the_other_voices() {
    let mut house = house_of_eight("2x daily:timing");
    let face = |house: &House| house.to_face(0);
    let [hum, click, whisper, carrier] = VoiceId::ALL;
    assert_eq!(face(&house), Some(Facing::Voice(hum)));
    for voice in [hum, click, whisper] {
        beat(&mut house, 1, voice);
    }
    assert_eq!(face(&house), Some(Facing::Voice(carrier)));
    let today = house.now.date_naive();
    let tried = (today, SharedFight::Voice { voice: carrier });
    house.players[0].captain.today.tried.push(tried);
    assert_eq!(face(&house), None, "the others wait for it");
    house.players[0].captain.today.tried.clear();

    beat(&mut house, 1, carrier);
    assert_eq!(face(&house), Some(Facing::Voice(hum)));
    beat(&mut house, 0, hum);
    assert_eq!(face(&house), Some(Facing::Voice(click)));

    house.now += TimeDelta::days(7);
    let (after, _) = signal::settle(&house.map.signal, 8, house.now);
    house.move_signal(after);
    assert_eq!(face(&house), Some(Facing::Voice(hum)));
    let tried = (house.now.date_naive(), SharedFight::Voice { voice: hum });
    house.players[0].captain.today.tried.push(tried);
    assert_eq!(face(&house), None, "and for one that is back whole");
}

fn try_today(house: &mut House, voices: &[VoiceId]) {
    let today = house.now.date_naive();
    let tried = voices
        .iter()
        .map(|voice| (today, SharedFight::Voice { voice: *voice }));
    house.players[0].captain.today.tried.extend(tried);
}

/// The hardest is two short, so whoever has tried all but the easiest today
/// leaves it at that. It is begun when the hardest is one short.
#[test]
fn nobody_starts_on_the_easiest_early() {
    let mut house = house_of_eight("2x daily:timing");
    let [hum, click, whisper, carrier] = VoiceId::ALL;
    try_today(&mut house, &[hum, click, whisper]);
    assert_eq!(house.to_face(0), None);
    beat(&mut house, 1, hum);
    assert_eq!(house.to_face(0), Some(Facing::Voice(carrier)));
}

/// The easiest is held back for a voice that nobody fights for five days at most, and
/// for one that beats everybody for ten. A win against it makes the plan wait again.
#[test]
fn the_easiest_does_not_wait_for_ever() {
    let mut house = house_of_eight("2x daily:timing");
    let [hum, click, whisper, carrier] = VoiceId::ALL;
    try_today(&mut house, &[hum, click, whisper]);
    house.mind_the_plan();
    house.map.bearings.fix();
    let mut faces = |day: u32| {
        house.day = Day(day);
        house.mind_the_plan();
        house.to_face(0)
    };
    for day in 2..=5 {
        assert_eq!(faces(day), None, "day {day}");
    }
    assert_eq!(faces(6), Some(Facing::Voice(carrier)));

    for voice in [hum, click, whisper] {
        house.judge_the_voice(1, voice, FightEnd::Won);
    }
    house.bouts = Default::default();
    let mut faces = |day: u32| {
        house.day = Day(day);
        house.mind_the_plan();
        let faces = house.to_face(0);
        for voice in [hum, click, whisper] {
            house.judge_the_voice(1, voice, FightEnd::Left);
        }
        faces
    };
    for day in 7..=16 {
        assert_eq!(faces(day), None, "day {day}");
    }
    assert_eq!(faces(17), Some(Facing::Voice(carrier)));
}

/// Its last win is given to a voice when the one before it is ten days old,
/// though the others are two short, and before anything else.
#[test]
fn a_voice_is_finished_before_it_forgets() {
    let mut house = house_of_eight("2x daily:timing");
    let [hum, click, ..] = VoiceId::ALL;
    beat(&mut house, 1, click);
    house.now += TimeDelta::days(9);
    assert_eq!(house.to_face(0), Some(Facing::Voice(hum)));
    house.now += TimeDelta::days(1);
    assert_eq!(house.to_face(0), Some(Facing::Voice(click)));
    beat(&mut house, 0, click);
    let expected = Sung {
        most: 1,
        hurried: 1,
        ..Sung::default()
    };
    assert_eq!(house.told.worlds[0].sung[click as usize], expected);
}

/// The ship was fitted out for the click and its answer stayed at home, so they
/// fight it as they are. On a trip for something else they leave it alone.
#[test]
fn they_face_what_they_were_fitted_out_for() {
    let mut house = house_of_eight("daily:timing");
    let [hum, click, whisper, carrier] = VoiceId::ALL;
    let knock = kit::answer(click);
    house.players[0].captain.locker.push(knock);
    let launched = house.helm(0, HelmOrder::Launch { from: HOME });
    assert!(launched.is_some());
    try_today(&mut house, &[hum, whisper, carrier]);
    // One win is all that a voice takes, so none is held back.
    house.map.active = 6;
    house.map.signal = signal::untouched(6);
    house.players[0].fitted_for = vec![click.foe()];
    assert_eq!(house.to_face(0), Some(Facing::Voice(click)));
    house.players[0].fitted_for = vec![hum.foe()];
    assert_eq!(house.to_face(0), None);
}

/// They wait for an answer that is for sale where they get to and that they can
/// pay for, for four days, and then they go without it.
#[test]
fn nobody_waits_for_an_answer_for_ever() {
    let waited = |bank: Salvage| {
        let mut house = house_of_eight("daily:timing");
        // One win is all that a voice takes, so none is held back.
        house.map.active = 6;
        house.map.signal = signal::untouched(6);
        house.map.bearings.fix();
        let stations: Vec<_> = house.map.world.stations().to_vec();
        for at in Coord::all() {
            house.map.chart.light(at);
        }
        let captain = &mut house.players[0].captain;
        captain.bank = bank;
        for station in stations {
            captain.been.push(station.kind);
            let beside = station.at.neighbours().next();
            house.map.outposts.push(OutpostOnMap {
                at: beside.expect("a sector has neighbours"),
                state: OutpostState::Standing {
                    level: OutpostLevel::Post,
                    toward_next: Salvage(0),
                },
            });
        }
        house.players[0].record.days = 1;
        let counters = house.counters(0);
        let kept = counters.iter().flat_map(|(_, keeps)| keeps.iter());
        let sold: Vec<VoiceId> = kept.filter_map(|kept| kit::answers(kept.item)).collect();
        let is_sold = |voice: &&VoiceId| sold.contains(voice);
        let answers = VoiceId::ALL.iter().filter(is_sold).count();
        assert!(answers > 0, "a station of this world has one");
        for _ in 0..6 {
            house.count_waits(0);
            house.day = Day(house.day.0 + 1);
        }
        assert!(house.to_face(0).is_some());
        (answers, house.told.waits)
    };
    let (answers, waits) = waited(Salvage(1000));
    let expected = Waits {
        begun: answers,
        days: 4 * answers,
        in_vain: answers,
    };
    assert_eq!(waits, expected);
    let (_, waits) = waited(Salvage(0));
    assert_eq!(waits, Waits::default());
}

/// What is hardest is the voice that the fewest have the answer to, and then the
/// one that beats the house most often.
#[test]
fn the_hardest_is_what_the_house_has_the_least_against() {
    let mut house = house_of_eight("2x daily:timing");
    let salt = kit::answer(VoiceId::Hum);
    house.players[1].captain.locker.push(salt);
    assert_eq!(house.to_face(0), Some(Facing::Voice(VoiceId::Click)));
    house.bouts[VoiceId::Whisper as usize] = Bouts { fights: 4, won: 0 };
    assert_eq!(house.to_face(0), Some(Facing::Voice(VoiceId::Whisper)));
    house.bouts = Default::default();
    house.players[1].captain.ship.systems.shields = Level(1);
    assert_eq!(house.to_face(0), Some(Facing::Voice(VoiceId::Hum)));
}

/// A win is kept for two weeks, so a voice that beat them is worth a try every
/// day. After three losses they only take another before it.
#[test]
fn no_loss_keeps_them_from_a_voice() {
    let mut house = house_of_eight("daily:timing");
    let lose = |house: &mut House, voice: VoiceId, times: usize| {
        for _ in 0..times {
            house.take_to_heart(0, HOME, Stakes::Voice { voice });
        }
    };
    lose(&mut house, VoiceId::Hum, 3);
    assert_eq!(house.to_face(0), Some(Facing::Voice(VoiceId::Click)));
    for voice in [VoiceId::Click, VoiceId::Whisper, VoiceId::Carrier] {
        lose(&mut house, voice, 4);
    }
    assert_eq!(house.to_face(0), Some(Facing::Voice(VoiceId::Hum)));
}

/// A ship that is lost to a voice was a bet as much as one that wins: after ten of
/// them the trials have a look at it, cap or no cap.
#[test]
fn a_wreck_at_the_source_is_a_bet_too() {
    let mut house = house_of_eight("daily:timing");
    house.trials = Trials::new(Cap::NOTHING);
    house.map.bearings.fix();
    assert!(house.helm(0, HelmOrder::Launch { from: HOME }).is_some());
    let source = house.source();
    let captain = &mut house.players[0].captain;
    captain.ship.hull = HullPoints(1);
    let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
        panic!("the ship has left");
    };
    voyage.at = source;
    let ready = captain.clone();
    let facing = Facing::Voice(VoiceId::Hum);
    for fights in 1..=10 {
        house.players[0].captain = ready.clone();
        assert!(house.helm(0, HelmOrder::Face(facing)).is_some());
        house.deal(0);
        assert_eq!(house.told.fights.len(), fights);
        let entries = house.trials.tally().entries;
        assert_eq!(entries, usize::from(fights == 10), "after {fights}");
    }
    let is_wreck = |end: FightEnd| match end {
        FightEnd::HullLost | FightEnd::CrewLost => true,
        FightEnd::Won | FightEnd::Left | FightEnd::FoeLeft => false,
    };
    assert!(house.told.fights.iter().all(|one| is_wreck(one.end)));
}

/// The most it held, the wins that nobody added to for two weeks, and the
/// return after a silence, each for its own voice.
#[test]
fn what_becomes_of_the_wins_is_written_down() {
    let mut house = house_of_eight("2x daily:timing");
    let [hum, click, ..] = VoiceId::ALL;
    beat(&mut house, 0, hum);
    beat(&mut house, 0, click);
    beat(&mut house, 1, click);
    for _ in 0..2 {
        house.now += TimeDelta::days(7);
        let (after, _) = signal::settle(&house.map.signal, 8, house.now);
        house.move_signal(after);
    }
    let sung = house.told.worlds[0].sung;
    let expected = |forgotten, returned| Sung {
        most: 1,
        forgotten,
        hurried: 0,
        returned,
    };
    assert_eq!(sung[hum as usize], expected(1, 0));
    assert_eq!(sung[click as usize], expected(0, 1));
    assert_eq!(sung[VoiceId::Whisper as usize], Sung::default());
}
