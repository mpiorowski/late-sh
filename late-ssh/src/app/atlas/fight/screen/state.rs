//! The hand on a fight: whether the clock is stopped, which gun, system or
//! crew member is picked, which alarms stop the clock, and the last lines of
//! what happened. Pure, and owned by the session for as long as the fight is
//! on show. It holds no part of the fight itself.
//!
//! What the rest of the atlas calls: [`Desk::new`], [`Desk::is_paused`],
//! [`Desk::hear`] after every beat (one that brought nothing too: what moves
//! between two beats is counted from it), [`Desk::refused`], [`Desk::tick`]
//! once a tick of the app, and [`Desk::alarms`] to keep the player's choice.

use std::collections::VecDeque;
use std::time::Duration;

use super::words::{self, Advice, Said, Tone};
use crate::app::atlas::content::model::{Guard, Phase};
use crate::app::atlas::fight::model::{
    Dial, Fed, GunSlot, Moment, OrderRefusal, PersonId, Side, Systems, Vessel,
};
use crate::app::atlas::fight::view::{FightView, RhythmSight};
use crate::app::atlas::ship::blueprint::RoomId;
use crate::app::atlas::unit::{BEAT, HullPoints, Level};
use crate::app::tick::HOT_TICK;

/// Which moments stop the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alarms {
    pub system_down: bool,
    pub boarders: bool,
    pub crew_hurt: bool,
    /// The foe goes on to the next phase of its rhythm.
    pub rhythm: bool,
}

impl Alarms {
    /// What a captain starts with: every trouble, and not the rhythm, which
    /// is for whoever wants to time it.
    pub const AT_FIRST: Alarms = Alarms {
        system_down: true,
        boarders: true,
        crew_hurt: true,
        rhythm: false,
    };

    pub(super) fn is_on(self, alarm: Alarm) -> bool {
        match alarm {
            Alarm::SystemDown => self.system_down,
            Alarm::Boarders => self.boarders,
            Alarm::CrewHurt => self.crew_hurt,
            Alarm::Rhythm => self.rhythm,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Alarm {
    SystemDown,
    Boarders,
    CrewHurt,
    Rhythm,
}

impl Alarm {
    pub(super) const ALL: [Alarm; 4] = [
        Alarm::SystemDown,
        Alarm::Boarders,
        Alarm::CrewHurt,
        Alarm::Rhythm,
    ];

    pub(super) fn words(self) -> &'static str {
        match self {
            Alarm::SystemDown => "system down",
            Alarm::Boarders => "boarders",
            Alarm::CrewHurt => "crew hurt",
            Alarm::Rhythm => "rhythm",
        }
    }

    /// The alarm a moment sets off, if it is one of the captain's troubles.
    fn of(view: &FightView<'_>, moment: &Moment) -> Option<Alarm> {
        match moment {
            Moment::Down {
                on: Side::Captain,
                system: _,
            } => Some(Alarm::SystemDown),
            Moment::Boarded {
                on: Side::Captain,
                room: _,
                motes: _,
            } => Some(Alarm::Boarders),
            Moment::BadlyHurt { person } => {
                words::crew_name(view.ours, *person).map(|_| Alarm::CrewHurt)
            }
            Moment::Died { .. } => Some(Alarm::CrewHurt),
            // The rhythm turns without a moment of its own: `Desk::hear`.
            Moment::Down { on: Side::Foe, .. }
            | Moment::Boarded { on: Side::Foe, .. }
            | Moment::Fired { .. }
            | Moment::Dodged { .. }
            | Moment::Stopped { .. }
            | Moment::Hit { .. }
            | Moment::Up { .. }
            | Moment::Jammed { .. }
            | Moment::StaticTook { .. }
            | Moment::StaticCrawled { .. }
            | Moment::StaticGone { .. }
            | Moment::BoardersGone { .. }
            | Moment::Learned { .. }
            | Moment::DriveReady { .. }
            | Moment::Waits { .. }
            | Moment::Turned { .. }
            | Moment::Burned { .. }
            | Moment::LayerKept { .. }
            | Moment::LayerForCrew { .. }
            | Moment::LineStopped { .. }
            | Moment::StaticKeptOut { .. }
            | Moment::Ended(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Clock {
    Running,
    Stopped(Why),
}

/// Why the clock is stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// The fight was just opened.
    Opened,
    /// The player stopped it.
    Asked,
    /// An alarm did ([`Desk::trouble`] says over what).
    Alarm,
    /// The ship jumps on the next beat, and this is the time to think again.
    Leaving,
    Over,
}

/// A row of the board, which the arrows walk and feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Dial(Dial),
    Gun(GunSlot),
}

/// What the next letter or digit is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Picked {
    Nothing,
    /// The next room is where they go.
    Crew(PersonId),
    /// A cutter's line starts here; the next part is where it ends.
    LineFrom(RoomId),
    /// The list of alarms is open.
    Alarms,
}

/// A line of what happened, and how often in a row on one beat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LogLine {
    pub said: Said,
    pub times: u16,
    /// It came with the last beat that brought anything.
    pub fresh: bool,
}

/// What an alarm was about, and what can be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Trouble {
    pub said: Said,
    pub advice: Option<Advice>,
}

/// Something that flares up on a vessel and is gone again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spark {
    pub on: Side,
    /// `None` where the scanner does not say.
    pub room: Option<RoomId>,
    pub what: Flare,
    /// Ticks left of [`Spark::TICKS`].
    pub left: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flare {
    Hit(HullPoints),
    Missed,
    /// By a layer.
    Stopped,
    /// By a shut shell.
    Glanced,
    /// Back the way it came.
    Turned,
    Jammed,
    Noise,
}

impl Spark {
    /// About three quarters of a second.
    pub(super) const TICKS: u8 = 11;

    /// 1 when it starts, falling to 0.
    pub(super) fn heat(self) -> f32 {
        f32::from(self.left) / f32::from(Spark::TICKS)
    }
}

/// Lines kept, more than any terminal shows.
const LOG: usize = 12;
/// How long a refusal stays up, in ticks: about four seconds.
const NOTICE_TICKS: u8 = 60;

pub struct Desk {
    alarms: Alarms,
    clock: Clock,
    row: Row,
    /// The gun capitals aim.
    hand: GunSlot,
    picked: Picked,
    log: VecDeque<LogLine>,
    /// What the last alarm was about.
    trouble: Option<Trouble>,
    notice: Option<(String, u8)>,
    /// What the foe is at on the beat to come, as last seen. A view shows the
    /// beat after the one its moments are of, and a shot that lands on the
    /// last beat of a shut shell glances off.
    phase: Option<&'static Phase>,
    sparks: Vec<Spark>,
    /// Ticks of a running clock, for what moves by itself.
    drift: u64,
    /// Since the last beat.
    waited: Duration,
}

impl Desk {
    /// A fight just opened, new or resumed: the clock is stopped.
    pub fn new(alarms: Alarms) -> Desk {
        Desk {
            alarms,
            clock: Clock::Stopped(Why::Opened),
            row: Row::Dial(Dial::Shields),
            hand: GunSlot(0),
            picked: Picked::Nothing,
            log: VecDeque::new(),
            trouble: None,
            notice: None,
            phase: None,
            sparks: Vec::new(),
            drift: 0,
            waited: Duration::ZERO,
        }
    }

    /// Whether the session holds back the beats (`unit::BEAT` apart).
    pub fn is_paused(&self) -> bool {
        match self.clock {
            Clock::Running => false,
            Clock::Stopped(_) => true,
        }
    }

    /// Stop a running clock as the player would.
    pub fn hold(&mut self) {
        if !self.is_paused() {
            self.stop(Why::Asked);
        }
    }

    /// The alarms as the player has them now.
    pub fn alarms(&self) -> Alarms {
        self.alarms
    }

    /// Take in what a beat brought: lines, flashes, and a stopped clock
    /// when an alarm the player has on went off. `view` is the fight after
    /// the beat.
    pub fn hear(&mut self, view: &FightView<'_>, moments: &[Moment]) {
        self.waited = Duration::ZERO;
        let mut lines: Vec<LogLine> = Vec::new();
        let mut trouble = None;
        let guard = guard_of(self.phase);
        for moment in moments {
            self.flare(moment);
            let Some(said) = words::moment(view, guard, moment) else {
                continue;
            };
            if let Some(alarm) = Alarm::of(view, moment)
                && self.alarms.is_on(alarm)
            {
                trouble = Some(Trouble {
                    said: said.clone(),
                    advice: Advice::on(view, moment),
                });
            }
            match lines.iter_mut().find(|line| line.said == said) {
                Some(line) => line.times += 1,
                None => lines.push(LogLine {
                    said,
                    times: 1,
                    fresh: true,
                }),
            }
        }
        let phase = view.phase.map(RhythmSight::now);
        // Trouble goes first where both are on one beat.
        if let (None, Some(before), Some(now)) = (&trouble, self.phase, phase)
            && before != now
            && self.alarms.is_on(Alarm::Rhythm)
        {
            trouble = Some(Trouble {
                said: Said {
                    words: words::turned(before, now),
                    tone: Tone::Plain,
                },
                advice: None,
            });
        }
        self.phase = phase;
        if trouble.is_some() {
            self.trouble = trouble;
            self.stop(Why::Alarm);
        }
        if !lines.is_empty() {
            for line in &mut self.log {
                line.fresh = false;
            }
            self.log.extend(lines);
            let over = self.log.len().saturating_sub(LOG);
            self.log.drain(..over);
        }
        if let Picked::Crew(person) = self.picked
            && words::crew_name(view.ours, person).is_none()
        {
            self.picked = Picked::Nothing;
        }
        if view.end.is_some() {
            self.stop(Why::Over);
            self.picked = Picked::Nothing;
        }
    }

    /// An order the rules did not take, to be said in words.
    pub fn refused(&mut self, refusal: OrderRefusal) {
        self.notice(words::refusal(refusal));
        // The jump that stopped the clock is not coming.
        if self.clock == Clock::Stopped(Why::Leaving) {
            self.stop(Why::Asked);
        }
    }

    /// One tick of the app. Whether the fight has to be drawn again for it.
    pub fn tick(&mut self) -> bool {
        let mut moved = !self.sparks.is_empty();
        for spark in &mut self.sparks {
            spark.left -= 1;
        }
        self.sparks.retain(|spark| spark.left > 0);
        self.notice = match self.notice.take() {
            Some((_, 0)) => {
                moved = true;
                None
            }
            Some((words, left)) => Some((words, left - 1)),
            None => None,
        };
        match self.clock {
            Clock::Running => {
                self.drift += 1;
                self.waited = (self.waited + HOT_TICK).min(BEAT);
                true
            }
            Clock::Stopped(_) => moved,
        }
    }

    fn flare(&mut self, moment: &Moment) {
        let (on, room, what) = match moment {
            Moment::Hit { at, room, hull } => (*at, *room, Flare::Hit(*hull)),
            Moment::Dodged { at } => (*at, None, Flare::Missed),
            Moment::Stopped { at } => (
                *at,
                None,
                match (at, guard_of(self.phase)) {
                    (Side::Foe, Guard::Shut) => Flare::Glanced,
                    (Side::Foe, Guard::Sound | Guard::Open) | (Side::Captain, _) => Flare::Stopped,
                },
            ),
            Moment::Burned { on, room, hull } => (*on, *room, Flare::Hit(*hull)),
            Moment::Turned { by, shot: _ } => (*by, None, Flare::Turned),
            // The wall that changed.
            Moment::LayerKept { by: on } | Moment::LayerForCrew { on } => {
                (*on, None, Flare::Stopped)
            }
            Moment::Jammed { on, room } => (*on, *room, Flare::Jammed),
            Moment::StaticTook { on, room } => (*on, *room, Flare::Noise),
            Moment::StaticCrawled { on, from: _, to } => (*on, Some(*to), Flare::Noise),
            Moment::Fired { .. }
            | Moment::Down { .. }
            | Moment::Up { .. }
            | Moment::StaticGone { .. }
            | Moment::Boarded { .. }
            | Moment::BoardersGone { .. }
            | Moment::BadlyHurt { .. }
            | Moment::Died { .. }
            | Moment::Learned { .. }
            | Moment::DriveReady { .. }
            | Moment::Waits { .. }
            | Moment::LineStopped { .. }
            | Moment::StaticKeptOut { .. }
            | Moment::Ended(_) => return,
        };
        // Two shots into one room on one beat are one number.
        let same = self
            .sparks
            .iter_mut()
            .find(|spark| spark.left == Spark::TICKS && spark.on == on && spark.room == room);
        if let (Flare::Hit(more), Some(spark)) = (what, same)
            && let Flare::Hit(hull) = &mut spark.what
        {
            hull.0 += more.0;
            return;
        }
        self.sparks.push(Spark {
            on,
            room,
            what,
            left: Spark::TICKS,
        });
    }
}

// For the keys

impl Desk {
    pub(super) fn picked(&self) -> Picked {
        self.picked
    }

    pub(super) fn pick(&mut self, picked: Picked) {
        self.picked = picked;
    }

    pub(super) fn stop(&mut self, why: Why) {
        self.clock = Clock::Stopped(why);
    }

    pub(super) fn turn_clock(&mut self) {
        self.clock = match self.clock {
            Clock::Running => Clock::Stopped(Why::Asked),
            Clock::Stopped(_) => Clock::Running,
        };
    }

    pub(super) fn notice(&mut self, words: impl Into<String>) {
        self.notice = Some((words.into(), NOTICE_TICKS));
    }

    pub(super) fn clear_notice(&mut self) {
        self.notice = None;
    }

    pub(super) fn turn_alarm(&mut self, alarm: Alarm) {
        let switch = match alarm {
            Alarm::SystemDown => &mut self.alarms.system_down,
            Alarm::Boarders => &mut self.alarms.boarders,
            Alarm::CrewHurt => &mut self.alarms.crew_hurt,
            Alarm::Rhythm => &mut self.alarms.rhythm,
        };
        *switch = !*switch;
    }

    /// Go to a row. A gun's is also the gun in hand.
    pub(super) fn go_to(&mut self, row: Row) {
        match row {
            Row::Dial(_) => {}
            Row::Gun(slot) => {
                if slot != self.hand
                    && let Picked::LineFrom(_) = self.picked
                {
                    self.picked = Picked::Nothing;
                }
                self.hand = slot;
            }
        }
        self.row = row;
    }

    pub(super) fn row(&self) -> Row {
        self.row
    }

    pub(super) fn hand(&self) -> GunSlot {
        self.hand
    }
}

// For the drawing

impl Desk {
    pub(super) fn clock(&self) -> Clock {
        self.clock
    }

    pub(super) fn said(&self) -> Option<&str> {
        self.notice.as_ref().map(|(words, _)| words.as_str())
    }

    /// Oldest first.
    pub(super) fn log(&self) -> impl DoubleEndedIterator<Item = &LogLine> {
        self.log.iter()
    }

    /// What the alarm that stopped the clock was about.
    pub(super) fn trouble(&self) -> Option<&Trouble> {
        match self.clock {
            Clock::Stopped(Why::Alarm) => self.trouble.as_ref(),
            Clock::Running
            | Clock::Stopped(Why::Opened | Why::Asked | Why::Leaving | Why::Over) => None,
        }
    }

    pub(super) fn sparks(&self) -> &[Spark] {
        &self.sparks
    }

    pub(super) fn drift(&self) -> u64 {
        self.drift
    }

    /// How much of the way to the next beat has passed, 0 to 1.
    pub(super) fn between(&self) -> f32 {
        self.waited.as_secs_f32() / BEAT.as_secs_f32()
    }
}

/// How the foe's shell is, for one with a rhythm; as ever for a steady one.
pub(super) fn guard(view: &FightView<'_>) -> Guard {
    guard_of(view.phase.map(RhythmSight::now))
}

fn guard_of(phase: Option<&Phase>) -> Guard {
    phase.map_or(Guard::Sound, |phase| phase.guard)
}

// The rows of the board

impl Row {
    /// The rows of a ship, in the order the arrows walk them: the systems it
    /// has, then its guns.
    pub(super) fn all(ours: &Vessel) -> Vec<Row> {
        let guns = (0..ours.guns.len()).filter_map(|at| u8::try_from(at).ok());
        dials(&ours.systems)
            .into_iter()
            .map(Row::Dial)
            .chain(guns.map(|slot| Row::Gun(GunSlot(slot))))
            .collect()
    }
}

/// The dials of the systems a ship has.
pub(super) fn dials(systems: &Systems) -> Vec<Dial> {
    [Dial::Shields, Dial::Engines, Dial::Scanner, Dial::Medbay]
        .into_iter()
        .filter(|dial| fed(systems, *dial).level > Level(0))
        .collect()
}

pub(super) fn fed(systems: &Systems, dial: Dial) -> Fed {
    match dial {
        Dial::Shields => systems.shields,
        Dial::Engines => systems.engines,
        Dial::Scanner => systems.scanner,
        Dial::Medbay => systems.medbay,
    }
}
