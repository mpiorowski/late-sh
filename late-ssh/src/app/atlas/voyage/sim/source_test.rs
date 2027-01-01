use chrono::TimeDelta;

use super::chronicle::{Dark, Day};
use super::house::House;
use super::kit;
use super::roster::house;
use super::source::{Answer, Weighed, in_order};
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::unit::Level;
use crate::app::atlas::voyage::model::{Facing, Stakes};
use crate::app::atlas::world::{Coord, WorldSeed};

/// A voice nobody has fought and whose answer nobody has heard of.
fn sings(voice: VoiceId) -> Weighed {
    Weighed {
        voice,
        answer: Answer::Unheard,
        missing: 2,
        losses: 0,
        had_enough: false,
    }
}

/// What is to be bought is waited for by whoever aims or keeps time.
#[test]
fn the_voice_they_have_the_answer_to_comes_first() {
    let singing = vec![
        Weighed {
            answer: Answer::ForSale,
            ..sings(VoiceId::Hum)
        },
        Weighed {
            missing: 1,
            ..sings(VoiceId::Click)
        },
        Weighed {
            answer: Answer::Owned,
            ..sings(VoiceId::Whisper)
        },
    ];
    let (hum, click, whisper) = (VoiceId::Hum, VoiceId::Click, VoiceId::Whisper);
    assert_eq!(in_order(Hand::Timing, singing.clone()), [whisper, click]);
    assert_eq!(in_order(Hand::Careless, singing), [whisper, click, hum]);
}

#[test]
fn of_two_alike_they_take_the_one_that_has_beaten_them_less() {
    let singing = vec![
        Weighed {
            losses: 2,
            ..sings(VoiceId::Hum)
        },
        sings(VoiceId::Click),
        Weighed {
            losses: 3,
            had_enough: true,
            ..sings(VoiceId::Carrier)
        },
    ];
    let order = in_order(Hand::Aim, singing);
    assert_eq!(order, [VoiceId::Click, VoiceId::Hum]);
}

/// Three losses in a row are enough of a voice for some days, or until they
/// have what answers it.
#[test]
fn nobody_goes_a_fourth_time_at_what_beat_them_three_times() {
    let seats = house("daily:timing").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.join();
    house.source_known = true;
    house.players[0].captain.ship.systems.shields = Level(4);
    let source = Coord::all()
        .find(|at| house.map.world.is_source(*at))
        .expect("a world has a source");
    let first = Facing::Voice(VoiceId::Hum);
    assert_eq!(house.goal(0), Some(first));

    let lose = |house: &mut House, voice: VoiceId, times: usize| {
        for _ in 0..times {
            house.take_to_heart(0, source, Stakes::Voice { voice });
        }
    };
    lose(&mut house, VoiceId::Hum, 3);
    assert_eq!(house.goal(0), Some(Facing::Voice(VoiceId::Click)));
    for voice in [VoiceId::Click, VoiceId::Whisper, VoiceId::Carrier] {
        assert!(house.goal(0).is_some());
        lose(&mut house, voice, 3);
    }
    assert_eq!(house.goal(0), None);

    let salt = kit::answer(VoiceId::Hum);
    house.players[0].captain.locker.push(salt);
    house.note_bought(0, salt);
    assert_eq!(house.goal(0), Some(first));

    lose(&mut house, VoiceId::Hum, 3);
    assert_eq!(house.goal(0), None);
    house.now += TimeDelta::days(7);
    assert_eq!(house.goal(0), Some(first));
}
