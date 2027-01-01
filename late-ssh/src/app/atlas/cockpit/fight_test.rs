use std::time::Duration;

use chrono::NaiveDate;
use ratatui::{Terminal, backend::TestBackend};
use uuid::Uuid;

use super::fight::FightRun;
use crate::app::atlas::base::dock;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{FightEnd, FightSetup, Side};
use crate::app::atlas::fight::screen::state::Alarms;
use crate::app::atlas::fight::screen::ui::{Drawn, draw};
use crate::app::atlas::unit::{BEAT, Beats, CaptainId};
use crate::app::atlas::world::{World, WorldSeed};
use crate::app::input::ParsedInput;
use crate::app::tick::HOT_TICK;

const QUIET: Alarms = Alarms {
    system_down: false,
    boarders: false,
    crew_hurt: false,
    rhythm: false,
};

fn run() -> FightRun {
    let today = NaiveDate::from_ymd_opt(2026, 5, 4).expect("a day");
    let captain = dock::new_captain(&World::new(WorldSeed(7)), CaptainId(Uuid::nil()), today);
    let fight = engine::start(&FightSetup {
        ship: captain.ship,
        foe: FoeId::Lurk,
        condition: None,
        luck: RollSeed(7),
    });
    FightRun::new(fight, QUIET)
}

fn press_space(run: &mut FightRun) {
    assert!(run.press(&Drawn::default(), &ParsedInput::Byte(b' ')));
}

#[test]
fn a_fight_moves_only_while_its_clock_runs_and_a_beat_at_a_time() {
    let mut run = run();
    run.tick(BEAT * 10);
    assert_eq!(run.fight.beat, Beats(0));
    assert_eq!(run.wakes_in(), None);

    press_space(&mut run);
    assert_eq!(run.wakes_in(), Some(HOT_TICK));
    for _ in 0..3 {
        run.tick(BEAT / 4);
    }
    assert_eq!(run.fight.beat, Beats(0));
    run.tick(BEAT / 4);
    assert_eq!(run.fight.beat, Beats(1));

    // The session stood still for a minute, and is not a minute further.
    run.tick(Duration::from_secs(60));
    assert_eq!(run.fight.beat, Beats(2));
    press_space(&mut run);
    run.tick(BEAT);
    assert_eq!(run.fight.beat, Beats(2));
}

#[test]
fn a_running_fight_is_stored_every_few_beats_and_on_a_stopped_clock() {
    let mut run = run();
    assert!(run.to_store().is_none() && run.unstored().is_none());
    press_space(&mut run);
    for _ in 0..4 {
        run.tick(BEAT);
        assert!(run.to_store().is_none());
    }
    run.tick(BEAT);
    assert_eq!(run.to_store().map(|fight| fight.beat), Some(Beats(5)));
    run.stored();
    assert!(run.to_store().is_none());

    run.tick(BEAT);
    assert!(run.to_store().is_none() && run.unstored().is_some());
    press_space(&mut run);
    assert_eq!(run.to_store().map(|fight| fight.beat), Some(Beats(6)));
}

/// Taking the helm from another session must not undo a bad beat.
#[test]
fn a_beat_that_hurt_the_ship_or_the_crew_is_stored_at_once() {
    let mut run = run();
    press_space(&mut run);
    let whole = |run: &FightRun| {
        let ship = &run.fight.captain;
        let crew = ship.people.iter().filter(|one| one.side == Side::Captain);
        let health: u32 = crew.map(|one| u32::from(one.health.0)).sum();
        (ship.hull, health)
    };
    for _ in 0..500 {
        run.stored();
        let before = whole(&run);
        run.tick(BEAT);
        let after = whole(&run);
        if after.0 < before.0 || after.1 < before.1 {
            assert!(run.to_store().is_some());
            run.stored();
            assert!(run.to_store().is_none());
            return;
        }
        assert!(run.to_store().is_none());
    }
    panic!("nothing hit the ship");
}

#[test]
fn a_fight_that_is_over_is_sent_and_not_stored_until_it_is_settled() {
    let mut run = run();
    press_space(&mut run);
    for _ in 0..5 {
        run.tick(BEAT);
    }
    run.fight.end = Some(FightEnd::Won);
    assert!(run.to_store().is_none());
    assert_eq!(
        run.to_finish().and_then(|fight| fight.end),
        Some(FightEnd::Won)
    );
    assert!(!run.on().is_settled);

    run.settle();
    assert!(run.to_finish().is_none() && run.unstored().is_none());
    assert!(run.on().is_settled);
}

#[test]
fn a_slow_tick_leaves_nothing_over_for_the_beat_after_it() {
    let mut run = run();
    press_space(&mut run);
    run.tick(BEAT * 7 / 8);
    run.tick(BEAT * 3);
    assert_eq!(run.fight.beat, Beats(1));
    run.tick(BEAT * 7 / 8);
    assert_eq!(run.fight.beat, Beats(1));
    // And the next tick comes when the beat is due.
    assert_eq!(run.wakes_in(), Some(BEAT / 8));
    run.tick(BEAT / 8);
    assert_eq!(run.fight.beat, Beats(2));
}

#[test]
fn a_fight_found_over_is_shown_as_over() {
    let mut fight = run().fight;
    fight.end = Some(FightEnd::Won);
    let run = FightRun::new(fight, QUIET);
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("terminal");
    let frame = terminal
        .draw(|frame| {
            let on = run.on();
            draw(frame, frame.area(), on.desk, &on.view);
        })
        .expect("draw");
    let words: String = frame.buffer.content().iter().map(|c| c.symbol()).collect();
    assert!(
        words.contains(" OVER ") && !words.contains("PAUSED"),
        "{words}"
    );
}
