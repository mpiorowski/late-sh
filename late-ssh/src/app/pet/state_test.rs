use chrono::NaiveDate;
use late_core::models::pet::{Fed, Form, PetMood, Pick, Stage, TreatKind, Trick};

use super::{
    DayCounted, Growth, HATCH_DAYS, Need, Practiced, RESTLESS_DAYS, STAY_MINUTES, TRICK_DAYS,
    call_line, fed_today, hatch_wait, need_for, stay_left, stays_since, treat_for_win, treat_title,
    treat_wait, unsettled,
};
use crate::app::activity::event::GameFamily;

fn day(n: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, 1).expect("a date") + chrono::Duration::days(n)
}

fn egg() -> Growth {
    Growth {
        days_together: 0,
        last_day: None,
        form: Form::Egg,
        bond_days: 0,
        last_bond_day: None,
        tricks: Vec::new(),
        learning: None,
        learning_days: 0,
        last_practice: None,
        treats_eaten: 0,
        played_day: 0,
    }
}

/// Count one day together on each of `days`.
fn live(growth: &mut Growth, days: std::ops::Range<i64>) {
    for n in days {
        growth.count_day(day(n));
    }
}

#[test]
fn a_day_counts_once_and_never_backwards() {
    let mut growth = egg();
    assert_eq!(
        growth.count_day(day(0)),
        Some(DayCounted { days_away: 0 }),
        "the first day"
    );
    assert_eq!(growth.count_day(day(0)), None, "once a day");
    assert_eq!(growth.count_day(day(1)), Some(DayCounted { days_away: 0 }));
    assert_eq!(
        growth.count_day(day(6)),
        Some(DayCounted { days_away: 4 }),
        "four whole days with no key"
    );
    assert_eq!(growth.count_day(day(3)), None, "a clock that stepped back");
    assert_eq!((growth.days_together, growth.last_day), (3, Some(day(6))));
}

/// Feed it `treats` treats.
fn feed(growth: &mut Growth, treats: i32) {
    for _ in 0..treats {
        growth.eat();
    }
}

#[test]
fn an_egg_hatches_by_its_days_and_grows_by_its_treats_into_its_owners_picks() {
    let mut growth = egg();
    let (one, two) = (Pick::One, Pick::Two);

    assert_eq!(growth.days_to_hatch(), Some(2), "before its first day");
    assert_eq!(hatch_wait(2), "in 2 days");
    live(&mut growth, 0..1);
    assert!(!growth.ready_to_hatch(), "the arrival day");
    assert!(
        !growth.hatch(day(0)),
        "an egg without its days stays an egg"
    );
    assert_eq!(growth.still_needs(), Some((Stage::Baby, Need::Days(1))));
    assert_eq!(growth.days_to_hatch(), Some(1));
    assert_eq!(hatch_wait(1), "tomorrow");
    live(&mut growth, 1..5);
    assert!(growth.ready_to_hatch());
    assert_eq!(growth.days_to_hatch(), None, "a ready egg waits on a pick");
    assert_eq!(growth.stage(), Stage::Egg, "days never hatch an egg");
    assert_eq!(
        growth.offers(),
        None,
        "an egg is offered animals, not drawings"
    );
    assert_eq!(growth.grow(one), None);
    assert!(growth.hatch(day(4)));
    assert!(!growth.hatch(day(4)), "once");
    assert_eq!(growth.still_needs(), Some((Stage::Young, Need::Treats(5))));
    assert_eq!(
        growth.days_to_hatch(),
        None,
        "a hatched pet waits on treats"
    );

    live(&mut growth, 5..200);
    assert_eq!(growth.offers(), None, "days never grow a hatched pet");
    assert_eq!(growth.grow(two), None);
    feed(&mut growth, 4);
    assert_eq!(growth.still_needs(), Some((Stage::Young, Need::Treats(1))));
    assert_eq!(treat_wait(Stage::Young, 1), "young after 1 more treat");
    assert_eq!(growth.offers(), None, "a baby a treat short");
    feed(&mut growth, 1);
    assert_eq!(growth.stage(), Stage::Baby, "treats never enter a stage");
    assert_eq!(
        growth.offers(),
        Some([Form::Young { top: one }, Form::Young { top: two }]),
        "the top, drawn each way"
    );
    assert_eq!(growth.grow(two), Some(Stage::Young));
    assert_eq!(growth.still_needs(), Some((Stage::Adult, Need::Treats(15))));
    assert_eq!(treat_wait(Stage::Adult, 15), "adult after 15 more treats");

    // Treats given while a pick waits still count: the adult's treats are
    // there already, so the next pick waits at once.
    feed(&mut growth, 15);
    assert_eq!(
        growth.offers(),
        Some([
            Form::Adult {
                top: two,
                feet: one
            },
            Form::Adult {
                top: two,
                feet: two
            }
        ]),
        "the feet, under the top it kept"
    );
    assert_eq!(growth.grow(one), Some(Stage::Adult));
    assert_eq!(growth.offers(), None, "an elder is forty treats off");
    assert_eq!(growth.still_needs(), Some((Stage::Elder, Need::Treats(40))));

    feed(&mut growth, 40);
    assert_eq!(growth.grow(two), Some(Stage::Elder));
    assert_eq!(
        growth,
        Growth {
            days_together: 200,
            last_day: Some(day(199)),
            form: Form::Elder {
                top: two,
                feet: one,
                face: two
            },
            bond_days: 0,
            last_bond_day: None,
            tricks: Vec::new(),
            learning: None,
            learning_days: 0,
            last_practice: None,
            treats_eaten: 60,
            played_day: 5,
        }
    );
    feed(&mut growth, 20);
    assert_eq!(growth.offers(), None, "an elder is fully grown");
    assert_eq!(growth.grow(one), None);
    assert_eq!(growth.still_needs(), None);
}

#[test]
fn the_hatch_asks_for_days_and_every_stage_after_for_treats() {
    assert_eq!(
        [Stage::Baby, Stage::Young, Stage::Adult, Stage::Elder].map(need_for),
        [
            Need::Days(HATCH_DAYS),
            Need::Treats(5),
            Need::Treats(20),
            Need::Treats(60)
        ]
    );
}

#[test]
fn a_reset_starts_over_as_an_egg_on_its_first_day() {
    let mut growth = egg();
    live(&mut growth, 0..10);
    growth.hatch(day(9));
    feed(&mut growth, 5);
    growth.bond(day(9));
    assert_eq!(growth.grow(Pick::Two), Some(Stage::Young));
    for n in 0..TRICK_DAYS as i64 {
        growth.practice(Trick::Spin, day(10 + n));
    }
    growth.practice(Trick::Bow, day(20));
    assert_eq!(growth.tricks, vec![Trick::Spin]);

    growth.reset();
    assert_eq!(growth, egg());
    assert_eq!(
        growth.count_day(day(21)),
        Some(DayCounted { days_away: 0 }),
        "its first day again, and it missed nobody"
    );
}

#[test]
fn days_together_without_play_make_it_restless_and_a_play_settles_it() {
    let mut growth = egg();
    live(&mut growth, 0..9);
    assert_eq!(growth.unplayed_days(), None, "an egg is never restless");
    assert!(growth.hatch(day(8)));
    assert_eq!(growth.played_day, 9, "the clock starts at the hatch");

    live(&mut growth, 9..11);
    assert_eq!(growth.unplayed_days(), None, "two days without play");
    // Calendar days away are not days together.
    live(&mut growth, 40..41);
    assert_eq!(growth.unplayed_days(), Some(RESTLESS_DAYS));

    growth.play(day(40));
    assert_eq!(growth.unplayed_days(), None, "one play settles it");

    live(&mut growth, 41..44);
    assert_eq!(growth.unplayed_days(), Some(3));
    assert_eq!(
        growth.practice(Trick::Hop, day(43)),
        Practiced::Progress { days: 1 }
    );
    assert_eq!(growth.unplayed_days(), None, "a practice is play");
    assert_eq!(
        growth.practice(Trick::Hop, day(43)),
        Practiced::AlreadyToday
    );
    assert_eq!(
        (growth.days_together, growth.played_day),
        (15, 15),
        "a play moves nothing but the clock"
    );
}

/// A play and the day's count are separate commands, so the play can reach
/// the row first: it is that day's play all the same, and the pet has its
/// three days after it.
#[test]
fn a_play_ahead_of_the_days_count_is_still_that_days_play() {
    let mut growth = egg();
    live(&mut growth, 0..9);
    // The hatch lands before day 9 is counted.
    assert!(growth.hatch(day(9)));
    live(&mut growth, 9..10);
    assert_eq!((growth.days_together, growth.played_day), (10, 10));

    live(&mut growth, 10..13);
    assert_eq!(growth.unplayed_days(), Some(3));
    // The practice lands before day 13 is counted.
    assert_eq!(
        growth.practice(Trick::Hop, day(13)),
        Practiced::Progress { days: 1 }
    );
    assert_eq!(growth.unplayed_days(), None);
    live(&mut growth, 13..14);
    assert_eq!((growth.days_together, growth.played_day), (14, 14));
    live(&mut growth, 14..16);
    assert_eq!(growth.unplayed_days(), None, "two days after the play");
    live(&mut growth, 16..17);
    assert_eq!(growth.unplayed_days(), Some(RESTLESS_DAYS));
}

#[test]
fn a_restless_pet_still_shows_what_just_happened_and_never_sleeps() {
    let shown = PetMood::ALL.map(|mood| (unsettled(mood, true), unsettled(mood, false)));
    assert_eq!(
        shown,
        [
            (PetMood::Purring, PetMood::Purring),
            (PetMood::Proud, PetMood::Proud),
            (PetMood::Sulking, PetMood::Sulking),
            (PetMood::Chatty, PetMood::Chatty),
            (PetMood::Restless, PetMood::Idle),
            (PetMood::Restless, PetMood::Asleep),
            (PetMood::Restless, PetMood::Vibing),
            (PetMood::Restless, PetMood::Idle),
        ]
    );
}

#[test]
fn a_stay_lasts_an_hour_and_counts_its_minutes_down() {
    let came = day(3).and_hms_opt(22, 30, 0).expect("a time").and_utc();
    let after = |seconds| came + chrono::Duration::seconds(seconds);
    assert_eq!(stay_left(came, came), Some(STAY_MINUTES));
    assert_eq!(stay_left(came, after(1)), Some(60), "the minute under way");
    assert_eq!(stay_left(came, after(60)), Some(59));
    assert_eq!(stay_left(came, after(59 * 60 + 59)), Some(1));
    assert_eq!(stay_left(came, after(60 * 60)), None, "the hour is up");
    assert_eq!(
        stay_left(came, after(2 * 60 * 60)),
        None,
        "across midnight, long gone"
    );
    // A stay still running at a moment began after this.
    assert_eq!(stay_left(stays_since(came), came), None);
    assert_eq!(
        stay_left(stays_since(came) + chrono::Duration::seconds(1), came),
        Some(1)
    );
}

#[test]
fn a_treat_names_the_pet_for_the_day_it_ate_it() {
    let fed = Some(Fed {
        kind: TreatKind::Arcade,
        on: day(3),
    });
    assert_eq!(fed_today(fed, day(3)), Some(TreatKind::Arcade));
    assert_eq!(fed_today(fed, day(4)), None, "gone at the day's end");
    assert_eq!(fed_today(None, day(3)), None);
    assert_eq!(
        TreatKind::ALL.map(treat_title),
        [
            "the bookish",
            "the quick",
            "the cunning",
            "the lucky",
            "the brave"
        ]
    );
}

#[test]
fn a_bond_day_is_stamped_once_a_day() {
    let mut growth = egg();
    assert!(growth.bond(day(0)));
    assert!(!growth.bond(day(0)));
    assert!(growth.bond(day(1)));
    assert_eq!((growth.bond_days, growth.last_bond_day), (2, Some(day(1))));
}

#[test]
fn a_trick_takes_separate_days_and_switching_starts_over() {
    let mut growth = egg();
    assert_eq!(growth.practice(Trick::Spin, day(0)), Practiced::Egg);
    growth.form = Form::Baby;

    assert_eq!(
        growth.practice(Trick::Spin, day(0)),
        Practiced::Progress { days: 1 }
    );
    assert_eq!(
        growth.practice(Trick::Spin, day(0)),
        Practiced::AlreadyToday
    );
    assert_eq!(
        growth.practice(Trick::Bow, day(1)),
        Practiced::Progress { days: 1 },
        "another trick starts over"
    );
    for n in 2..TRICK_DAYS as i64 {
        assert_eq!(
            growth.practice(Trick::Bow, day(n)),
            Practiced::Progress { days: n as i32 }
        );
    }
    assert_eq!(
        growth.practice(Trick::Bow, day(TRICK_DAYS as i64)),
        Practiced::Learned
    );
    assert_eq!(
        growth.practice(Trick::Bow, day(TRICK_DAYS as i64 + 1)),
        Practiced::Known
    );
    assert_eq!(
        (growth.tricks.clone(), growth.learning, growth.learning_days),
        (vec![Trick::Bow], None, 0)
    );
}

#[test]
fn every_family_but_lateania_earns_its_treat_by_a_win() {
    assert_eq!(
        treat_for_win(GameFamily::ArcadeDaily),
        Some(TreatKind::Puzzle)
    );
    assert_eq!(
        treat_for_win(GameFamily::ArcadeScore),
        Some(TreatKind::Arcade)
    );
    assert_eq!(treat_for_win(GameFamily::Match), Some(TreatKind::Match));
    assert_eq!(treat_for_win(GameFamily::Table), Some(TreatKind::Table));
    assert_eq!(treat_for_win(GameFamily::Door), Some(TreatKind::Door));
    assert_eq!(
        treat_for_win(GameFamily::Lateania),
        None,
        "a mob kill is not a win: its minutes earn the door treat"
    );
}

#[test]
fn a_call_brings_back_a_line_for_what_the_two_share() {
    let door = Some(TreatKind::Door);
    assert_eq!(
        call_line(door, door, Stage::Adult),
        "they went exploring and came back muddy"
    );
    assert_eq!(
        call_line(door, Some(TreatKind::Puzzle), Stage::Adult),
        "it came back with a story"
    );
    assert_eq!(
        call_line(None, None, Stage::Young),
        "they sat in the sun together",
        "two pets that ate nothing today share nothing in particular"
    );
    assert_eq!(call_line(door, door, Stage::Egg), "it kept the egg warm");
}
