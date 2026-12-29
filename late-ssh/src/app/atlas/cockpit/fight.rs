//! The fight the player flies: the beats while the desk's clock runs, the
//! orders the keys come to, and when the fight is worth storing. Pure: the
//! time that passed is handed in, and what is due is the session's to send
//! (`session.rs`).

use std::time::Duration;

use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, Side};
use crate::app::atlas::fight::screen::input::{self, Reply};
use crate::app::atlas::fight::screen::state::{Alarms, Desk};
use crate::app::atlas::fight::screen::ui::Drawn;
use crate::app::atlas::fight::sight;
use crate::app::atlas::fight::view::FightView;
use crate::app::atlas::unit::{BEAT, Beats, HullPoints};
use crate::app::input::ParsedInput;
use crate::app::tick::HOT_TICK;

/// Beats a session may lose of a fight if it is gone from one moment to the
/// next: two seconds, and none that hurt the ship or its crew.
const STORED_EVERY: Beats = Beats(5);

/// The running fight as its screen draws it.
pub struct FightOn<'a> {
    pub desk: &'a Desk,
    pub view: FightView<'a>,
    /// It is over and what came of it is on the captain: the next key may
    /// put it away.
    pub is_settled: bool,
}

pub(super) struct FightRun {
    pub(super) fight: Fight,
    desk: Desk,
    /// Of the running clock, since the last beat.
    waited: Duration,
    /// Beats played that are not stored.
    unstored: Beats,
    /// One of them hurt the ship or its crew.
    is_hurt: bool,
    /// An order was given that is not stored.
    is_touched: bool,
    /// The end is on the captain.
    is_settled: bool,
    /// Something moved on the desk on the last tick.
    is_moving: bool,
}

impl FightRun {
    /// A fight just come to, or found where it was left: its clock is
    /// stopped.
    pub(super) fn new(fight: Fight, alarms: Alarms) -> FightRun {
        let mut desk = Desk::new(alarms);
        // One that is over already, and whose end is still to be sent, says so.
        desk.hear(&sight::view(&fight), &[]);
        FightRun {
            fight,
            desk,
            waited: Duration::ZERO,
            unstored: Beats(0),
            is_hurt: false,
            is_touched: false,
            is_settled: false,
            is_moving: false,
        }
    }

    pub(super) fn on(&self) -> FightOn<'_> {
        FightOn {
            desk: &self.desk,
            view: sight::view(&self.fight),
            is_settled: self.is_settled,
        }
    }

    pub(super) fn alarms(&self) -> Alarms {
        self.desk.alarms()
    }

    /// One tick of the app, `passed` after the last one: at most one beat,
    /// and none sooner than a beat after the one before it, so a session
    /// that stood still does not wake up to a lost fight. Whether there is
    /// something new to draw.
    pub(super) fn tick(&mut self, passed: Duration) -> bool {
        self.is_moving = self.desk.tick();
        if self.fight.end.is_some() || self.desk.is_paused() {
            return self.is_moving;
        }
        self.waited += passed;
        if self.waited < BEAT {
            return self.is_moving;
        }
        self.waited = Duration::ZERO;
        let before = condition(&self.fight);
        let moments = engine::beat(&mut self.fight);
        let after = condition(&self.fight);
        self.is_hurt |= after.0 < before.0 || after.1 < before.1;
        self.unstored.0 += 1;
        self.desk.hear(&sight::view(&self.fight), &moments);
        true
    }

    /// A key or a click. `false` leaves it to the page.
    pub(super) fn press(&mut self, drawn: &Drawn, event: &ParsedInput) -> bool {
        let was_paused = self.desk.is_paused();
        let is_taken = self.take(drawn, event);
        if was_paused && !self.desk.is_paused() {
            self.waited = Duration::ZERO;
        }
        is_taken
    }

    fn take(&mut self, drawn: &Drawn, event: &ParsedInput) -> bool {
        let view = sight::view(&self.fight);
        match input::handle(&mut self.desk, &view, drawn, event) {
            Reply::Orders(orders) => {
                for order in orders {
                    match engine::order(&mut self.fight, order) {
                        Ok(()) => self.is_touched = true,
                        Err(refusal) => self.desk.refused(refusal),
                    }
                }
                true
            }
            Reply::Taken => true,
            Reply::Pass => false,
        }
    }

    /// Nobody can see it: its clock stops, until the player starts it again.
    pub(super) fn hold(&mut self) {
        self.desk.hold();
    }

    pub(super) fn is_paused(&self) -> bool {
        self.desk.is_paused()
    }

    /// The fight, when it is time to store it: every few beats, after one
    /// that hurt the captain's side, so that the next session cannot play it
    /// again, and on a stopped clock whatever is not stored yet. An end is
    /// never due: it is sent, and that is [`Self::to_finish`].
    pub(super) fn to_store(&self) -> Option<&Fight> {
        let is_due = self.unstored >= STORED_EVERY
            || self.is_hurt
            || (self.unstored > Beats(0) && self.desk.is_paused());
        (is_due && self.fight.end.is_none()).then_some(&self.fight)
    }

    /// The fight, if it is not stored as it is, to go with a heartbeat or
    /// with the helm. That may be one that is over: stored without its end
    /// it would be there to be fought again.
    pub(super) fn unstored(&self) -> Option<&Fight> {
        let is_new = self.unstored > Beats(0) || self.is_touched;
        (is_new && !self.is_settled).then_some(&self.fight)
    }

    /// It was sent off to be stored as it is now.
    pub(super) fn stored(&mut self) {
        self.unstored = Beats(0);
        self.is_hurt = false;
        self.is_touched = false;
    }

    /// The fight, once it is over and until its end is on the captain.
    pub(super) fn to_finish(&self) -> Option<&Fight> {
        (self.fight.end.is_some() && !self.is_settled).then_some(&self.fight)
    }

    pub(super) fn settle(&mut self) {
        self.is_settled = true;
    }

    pub(super) fn is_settled(&self) -> bool {
        self.is_settled
    }

    /// How soon it wants the next tick: on time for the next beat, and often
    /// enough for what moves on the screen. `None` while nothing does.
    pub(super) fn wakes_in(&self) -> Option<Duration> {
        match (self.desk.is_paused(), self.is_moving) {
            (false, _) => Some(BEAT.saturating_sub(self.waited).min(HOT_TICK)),
            (true, true) => Some(HOT_TICK),
            (true, false) => None,
        }
    }
}

/// The captain's hull, and the health of the crew aboard taken together.
fn condition(fight: &Fight) -> (HullPoints, u32) {
    let crew = fight
        .captain
        .people
        .iter()
        .filter(|person| person.side == Side::Captain);
    let health = crew.map(|person| u32::from(person.health.0)).sum();
    (fight.captain.hull, health)
}
