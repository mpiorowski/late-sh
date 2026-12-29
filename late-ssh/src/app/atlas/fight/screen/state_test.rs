use super::scenes_test::*;
use super::state::{Alarms, Clock, Desk, Why};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{Guard, Phase};
use crate::app::atlas::fight::model::{FightEnd, Moment, OrderRefusal, PersonId, Side};
use crate::app::atlas::fight::sight;
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::unit::{BEAT, HullPoints, Power};
use crate::app::tick::HOT_TICK;

const SHIELDS_DOWN: Moment = Moment::Down {
    on: Side::Captain,
    system: System::Shields,
};

/// A desk whose clock runs.
fn running(alarms: Alarms) -> Desk {
    let mut desk = Desk::new(alarms);
    desk.turn_clock();
    assert!(!desk.is_paused());
    desk
}

#[test]
fn each_alarm_stops_the_clock_unless_it_is_off() {
    let fight = fight();
    let view = sight::view(&fight);
    let boarded = Moment::Boarded {
        on: Side::Captain,
        room: room(&fight, "medbay"),
        motes: 2,
    };
    let hurt = Moment::BadlyHurt {
        person: PersonId(0),
    };
    let off = Alarms {
        system_down: false,
        boarders: false,
        crew_hurt: false,
        rhythm: false,
    };
    for (moment, only) in [
        (
            SHIELDS_DOWN,
            Alarms {
                system_down: true,
                ..off
            },
        ),
        (
            boarded,
            Alarms {
                boarders: true,
                ..off
            },
        ),
        (
            hurt,
            Alarms {
                crew_hurt: true,
                ..off
            },
        ),
    ] {
        let mut desk = running(only);
        desk.hear(&view, std::slice::from_ref(&moment));
        assert_eq!(desk.clock(), Clock::Stopped(Why::Alarm), "{moment:?}");
        let mut desk = running(off);
        desk.hear(&view, std::slice::from_ref(&moment));
        assert!(!desk.is_paused(), "{moment:?} is switched off");
    }
}

/// The foe's troubles are no alarm, and neither is a hurt mote.
#[test]
fn what_is_not_the_captains_trouble_stops_nothing() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    desk.hear(
        &sight::view(&fight),
        &[
            Moment::Down {
                on: Side::Foe,
                system: System::Shields,
            },
            Moment::BadlyHurt {
                person: PersonId(100),
            },
        ],
    );
    assert!(!desk.is_paused());
}

#[test]
fn an_alarm_says_what_it_is_about() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    // The hit is as bad and comes later, and is not what the alarm is for.
    let hit = Moment::Hit {
        at: Side::Captain,
        room: None,
        hull: HullPoints(1),
    };
    desk.hear(&sight::view(&fight), &[SHIELDS_DOWN, hit]);
    let frame = read(SMALL, &desk, &fight);
    let clock = frame.lines().next().expect("a row");
    assert!(clock.contains("PAUSED"), "{frame}");
    assert!(clock.contains("Your shields are down."), "{frame}");
}

/// A view is of the beat after its moments: what lands on the last beat of a
/// shut shell glances, and the next one does not.
#[test]
fn a_shot_glances_off_a_shell_that_was_shut_when_it_landed() {
    let shut = |phase: &Phase| phase.guard == Guard::Shut;
    let lasts = FoeId::Howler.spec().rhythm[1].lasts.0;
    let mut fight = phase(FoeId::Howler, lasts - 1, shut);
    let stopped = [Moment::Stopped { at: Side::Foe }];
    let mut desk = running(Alarms::AT_FIRST);
    desk.hear(&sight::view(&fight), &[]);
    fight.beat.0 += 1;
    let newest = |desk: &Desk| {
        let line = desk.log().next_back().expect("a line");
        line.said.words.clone()
    };
    desk.hear(&sight::view(&fight), &stopped);
    assert_eq!(newest(&desk), "Your shot glances off its shut shell.");
    fight.beat.0 += 1;
    desk.hear(&sight::view(&fight), &stopped);
    assert_eq!(newest(&desk), "Its shield takes the shot.");
}

/// Timing a volley is no matter of reflexes: the clock stops before the first
/// beat of a new phase, for whoever wants it to.
#[test]
fn a_new_phase_stops_the_clock_with_its_alarm_on() {
    let open = |phase: &Phase| phase.guard == Guard::Open;
    let lasts = FoeId::Howler.spec().rhythm[0].lasts.0;
    let on = Alarms {
        rhythm: true,
        ..Alarms::AT_FIRST
    };
    for (alarms, stops) in [(on, true), (Alarms::AT_FIRST, false)] {
        let mut fight = phase(FoeId::Howler, lasts - 2, open);
        let mut desk = running(alarms);
        // Come to in the middle, and one more beat of the same.
        for _ in 0..2 {
            desk.hear(&sight::view(&fight), &[]);
            assert!(!desk.is_paused());
            fight.beat.0 += 1;
        }
        desk.hear(&sight::view(&fight), &[]);
        assert_eq!(desk.is_paused(), stops);
        let frame = read(SMALL, &desk, &fight);
        let clock = frame.lines().next().expect("a row");
        let told = clock.contains("PAUSED   Its shell shuts. It starts to pour.");
        assert_eq!(told, stops, "{frame}");
    }
    let mut desk = running(on);
    let mut steady = fight();
    for _ in 0..200 {
        desk.hear(&sight::view(&steady), &[]);
        steady.beat.0 += 1;
    }
    assert!(!desk.is_paused(), "a steady foe has no phases");
}

#[test]
fn trouble_on_the_beat_of_a_new_phase_is_what_the_pause_is_about() {
    let shut = |phase: &Phase| phase.guard == Guard::Shut;
    let mut fight = phase(FoeId::Howler, 0, shut);
    let mut desk = running(Alarms {
        rhythm: true,
        ..Alarms::AT_FIRST
    });
    fight.beat.0 -= 1;
    desk.hear(&sight::view(&fight), &[]);
    fight.beat.0 += 1;
    desk.hear(&sight::view(&fight), &[SHIELDS_DOWN]);
    let frame = read(SMALL, &desk, &fight);
    assert!(frame.contains("PAUSED   Your shields are down."), "{frame}");
}

#[test]
fn a_refusal_is_said_and_goes_away() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    desk.refused(OrderRefusal::NotEnoughPower { free: Power(0) });
    let says = |desk: &Desk| read(SMALL, desk, &fight).contains("No power is free.");
    assert!(says(&desk));
    for _ in 0..100 {
        desk.tick();
    }
    assert!(!says(&desk));
}

/// Three shots stopped on one beat are one line, not three.
#[test]
fn the_same_thing_twice_on_a_beat_is_one_line() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    let stopped = Moment::Stopped { at: Side::Foe };
    desk.hear(
        &sight::view(&fight),
        &[stopped.clone(), stopped.clone(), stopped],
    );
    let frame = read(LARGE, &desk, &fight);
    assert!(frame.contains("Its shield takes the shot. x3"), "{frame}");
}

#[test]
fn nothing_moves_on_a_stopped_clock() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    for _ in 0..40 {
        assert!(desk.tick());
    }
    desk.turn_clock();
    let before = read(LARGE, &desk, &fight);
    for _ in 0..40 {
        assert!(!desk.tick(), "and no frame is asked for");
    }
    assert_eq!(read(LARGE, &desk, &fight), before);
}

/// A flash started on the beat the clock stopped still burns out.
#[test]
fn a_flash_burns_out_on_a_stopped_clock() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    desk.hear(
        &sight::view(&fight),
        &[
            Moment::Hit {
                at: Side::Captain,
                room: Some(room(&fight, "guns")),
                hull: HullPoints(3),
            },
            SHIELDS_DOWN,
        ],
    );
    assert!(desk.is_paused());
    assert!(read(LARGE, &desk, &fight).contains("-3"));
    let mut drawn = 0;
    while desk.tick() {
        drawn += 1;
        assert!(drawn < 100, "it ends");
    }
    assert!(!read(LARGE, &desk, &fight).contains("-3"));
}

#[test]
fn what_moves_between_two_beats_never_runs_past_the_next() {
    let fight = fight();
    let mut desk = running(Alarms::AT_FIRST);
    desk.hear(&sight::view(&fight), &[]);
    assert_eq!(desk.between(), 0.0);
    desk.tick();
    let step = HOT_TICK.as_secs_f32() / BEAT.as_secs_f32();
    assert!((desk.between() - step).abs() < 0.001);
    for _ in 0..50 {
        desk.tick();
    }
    assert_eq!(desk.between(), 1.0);
}

#[test]
fn the_end_stops_the_clock_with_every_alarm_off() {
    let mut fight = fight();
    fight.end = Some(FightEnd::FoeLeft);
    let mut desk = running(Alarms {
        system_down: false,
        boarders: false,
        crew_hurt: false,
        rhythm: false,
    });
    desk.hear(&sight::view(&fight), &[Moment::Ended(FightEnd::FoeLeft)]);
    assert_eq!(desk.clock(), Clock::Stopped(Why::Over));
    assert!(read(SMALL, &desk, &fight).contains("The lurk got away."));
}
