//! One session at the helm: everything between the pages and the service.
//! A page asks for something ([`Cockpit::ask`], [`Cockpit::press_fight`]) and
//! is drawn from what is held here; [`Cockpit::tick`] takes what the service
//! said, plays the fight, sends what is due and says what is new. Nothing
//! waits: what is sent is answered on a later tick.
//!
//! **One thing at a time.** Whatever is answered with the captain (a read, a
//! command, reaching for the helm) goes out one after the other, so the
//! answers cannot cross and the last one holds. A checkpoint and the
//! heartbeat are not answered and do not wait.
//!
//! **The helm** is taken when the page opens, if it is free, and asked for
//! again every few seconds while another session of the player has it.
//! Dropping the cockpit gives it up, with the fight as it stands: a page
//! that is closed and a session that is gone are the same thing.
//!
//! A session that has not been heard for the length of the lease does not
//! count on the helm any more: another one may have it. The fight stands
//! still until the captain, once read, shows who has.
//!
//! **The fight** is played here from the moment the captain is in one, and
//! ahead of the stored one until its end is on the captain. The end is sent
//! until a captain comes back who is in no fight; the service counts it
//! once.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::sync::{broadcast, watch as channel};
use uuid::Uuid;

use super::fight::{FightOn, FightRun};
use super::watch;
use crate::app::atlas::fight::model::Fight;
use crate::app::atlas::fight::screen::state::Alarms;
use crate::app::atlas::fight::screen::ui::Drawn;
use crate::app::atlas::service::command::{
    AskId, CaptainAnswer, CaptainCommand, CaptainEvent, CaptainRefusal, CaptainState,
};
use crate::app::atlas::service::lease::{HEARTBEAT, LEASE, LeaseId, TakeOver};
use crate::app::atlas::service::queue::{PATIENCE, Queue};
use crate::app::atlas::service::rows::HouseSnapshot;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::svc::AtlasService;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::model::{Clock, Situation};
use crate::app::atlas::world::Coord;
use crate::app::input::ParsedInput;

/// Between a failure and the next try nobody asked for.
const BREATH: Duration = Duration::from_secs(3);
/// Between two looks at whether the other session has left the helm.
const REACH_AGAIN: Duration = Duration::from_secs(5);

pub struct Cockpit {
    svc: AtlasService,
    /// What is sent waits in it, behind what the cockpit before this one sent.
    queue: Queue,
    user_id: Uuid,
    username: String,
    house_rx: channel::Receiver<Option<Arc<HouseSnapshot>>>,
    event_rx: broadcast::Receiver<CaptainEvent>,
    house: Option<Arc<HouseSnapshot>>,
    captain: OwnCaptain,
    helm: Helm,
    /// The lease this session has, or last asked for.
    lease: Option<LeaseId>,
    /// When the session last said it is at the helm.
    last_word: DateTime<Utc>,
    /// The last such word that is known to have come through.
    kept_at: DateTime<Utc>,
    /// The one thing that is out.
    sent: Option<Sent>,
    /// Asked for by a page while something of the cockpit's own was out.
    next: Option<CaptainCommand>,
    reach: Option<Reach>,
    /// The captain has changed since they were read.
    is_stale: bool,
    /// Nothing the player did not ask for goes out before this.
    quiet_until: DateTime<Utc>,
    pub(super) fight: Option<FightRun>,
    alarms: Alarms,
    ticked_at: DateTime<Utc>,
    /// The step of the clock the map was last drawn at.
    step: Option<i64>,
}

/// The player's own captain, as far as this session knows them.
pub enum OwnCaptain {
    /// Asked for, not here yet.
    Waiting,
    /// Could not be read. It is tried again.
    Unread,
    Known(Box<CaptainState>),
}

/// Who flies the player's ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helm {
    /// This session asked, and has not heard.
    Reaching,
    Ours,
    /// Another session of theirs ([`Cockpit::take_over`]).
    Elsewhere,
}

/// The next try for the helm.
#[derive(Clone, Copy)]
struct Reach {
    take_over: TakeOver,
    not_before: DateTime<Utc>,
}

#[derive(Clone, Copy)]
struct Sent {
    what: Request,
    at: DateTime<Utc>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Read(AskId),
    Helm(LeaseId),
    /// A page's.
    Order(AskId),
    FightEnd(AskId),
}

/// What became of something a page asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Asked {
    /// On its way, or as good as. The answer is a [`News::Answer`].
    Taken,
    /// The answer to the last thing is not here, or a fight is on.
    Busy,
    /// It takes the helm, and this session has not got it.
    NotAtTheHelm,
}

/// Something the player should hear of, once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// To what a page asked, and to a fight that ended.
    Answer(CaptainAnswer),
    /// No answer came. It may have been done or not: the captain is read
    /// again and shows it.
    NoAnswer,
    /// The ship came in by the clock: an expedition, the autopilot, a tow.
    ShipIn { at: Coord },
    /// Somebody's fuel found the ship adrift.
    Refuelled,
    /// Another session of theirs took the helm.
    HelmLost,
    /// What the ship was in the middle of was stored by another version of
    /// the game and does not read back: it has slipped away from it.
    CutOff,
}

/// What a tick came to.
#[derive(Debug, Default)]
pub struct Tick {
    pub news: Vec<News>,
    /// The captain as they were, when they were read anew in this tick: what
    /// the news is measured against.
    pub before: Option<Box<CaptainState>>,
    /// There is something new to draw.
    pub is_changed: bool,
}

impl Cockpit {
    /// The page is on show. `alarms` are the player's, from
    /// [`Self::alarms`] of the cockpit before.
    pub fn open(
        svc: AtlasService,
        queue: Queue,
        user_id: Uuid,
        username: String,
        alarms: Alarms,
        now: DateTime<Utc>,
    ) -> Cockpit {
        let mut cockpit = Cockpit {
            house_rx: svc.subscribe_house(),
            event_rx: svc.subscribe_captain_events(),
            svc,
            queue,
            user_id,
            username,
            house: None,
            captain: OwnCaptain::Waiting,
            helm: Helm::Reaching,
            lease: None,
            last_word: now,
            kept_at: now,
            sent: None,
            next: None,
            reach: Some(Reach {
                take_over: TakeOver::IfFree,
                not_before: now,
            }),
            is_stale: false,
            quiet_until: now,
            fight: None,
            alarms,
            ticked_at: now,
            step: None,
        };
        cockpit.send_next(now);
        cockpit
    }

    pub fn tick(&mut self, now: DateTime<Utc>) -> Tick {
        let passed = (now - self.ticked_at).to_std().unwrap_or(Duration::ZERO);
        self.ticked_at = now;
        let mut tick = Tick::default();
        // The events first: the map is read again before an answer is sent,
        // so the map read after them holds what they are about.
        self.hear(now, &mut tick);
        self.doubt_the_helm(now, &mut tick);
        self.look(&mut tick);
        self.sit_down(&mut tick);
        if self.helm != Helm::Ours {
            self.hold_fight();
        }
        if let Some(run) = &mut self.fight {
            tick.is_changed |= run.tick(passed);
        }
        self.speak(now);
        self.send_next(now);
        let step = self
            .house
            .as_deref()
            .and_then(|house| watch::step(house, now));
        tick.is_changed |= step != self.step;
        self.step = step;
        tick
    }

    /// Ask for something. At most one thing is out for a page at a time.
    pub fn ask(&mut self, command: CaptainCommand, now: DateTime<Utc>) -> Asked {
        if self.fight.is_some() || self.is_busy() {
            return Asked::Busy;
        }
        if command.takes_the_helm() && self.helm != Helm::Ours {
            return Asked::NotAtTheHelm;
        }
        self.next = Some(command);
        self.send_next(now);
        Asked::Taken
    }

    /// Take the helm from whichever session has it.
    pub fn take_over(&mut self, now: DateTime<Utc>) {
        match self.helm {
            Helm::Elsewhere => {}
            Helm::Reaching | Helm::Ours => return,
        }
        self.reach = Some(Reach {
            take_over: TakeOver::Always,
            not_before: now,
        });
        self.quiet_until = now;
        self.send_next(now);
    }

    /// A key or a click on the fight's screen, `drawn` as its last frame
    /// was. `false` leaves it to the page, as every key is once the fight is
    /// over.
    pub fn press_fight(&mut self, drawn: &Drawn, event: &ParsedInput, now: DateTime<Utc>) -> bool {
        let Some(run) = &mut self.fight else {
            return false;
        };
        let was_paused = run.is_paused();
        let is_taken = run.press(drawn, event);
        // The clock runs from here, and not from the tick before.
        if was_paused && !run.is_paused() {
            self.ticked_at = now;
        }
        is_taken
    }

    /// The fight cannot be seen: something is over it, or there is no room
    /// to draw it. Called before the tick, it plays no beat.
    pub fn hold_fight(&mut self) {
        if let Some(run) = &mut self.fight {
            run.hold();
        }
    }

    /// Leave the board of a fight that is over and settled.
    pub fn put_fight_away(&mut self) {
        if self.fight.as_ref().is_some_and(FightRun::is_settled) {
            self.drop_fight();
        }
    }
}

// What the pages are drawn from

impl Cockpit {
    pub fn me(&self) -> CaptainId {
        CaptainId(self.user_id)
    }

    /// `None` until this replica has read the map.
    pub fn house(&self) -> Option<&HouseSnapshot> {
        self.house.as_deref()
    }

    /// As stored: while [`Self::fight`] is on, the fight in here is behind.
    pub fn captain(&self) -> &OwnCaptain {
        &self.captain
    }

    pub fn helm(&self) -> Helm {
        self.helm
    }

    /// Something a page asked for has not been answered.
    pub fn is_busy(&self) -> bool {
        let is_out = match self.sent.map(|sent| sent.what) {
            Some(Request::Order(_) | Request::FightEnd(_)) => true,
            Some(Request::Read(_) | Request::Helm(_)) | None => false,
        };
        is_out || self.next.is_some()
    }

    /// The fight on show, from the first look at it until it is put away.
    pub fn fight(&self) -> Option<FightOn<'_>> {
        self.fight.as_ref().map(FightRun::on)
    }

    pub fn alarms(&self) -> Alarms {
        match &self.fight {
            Some(run) => run.alarms(),
            None => self.alarms,
        }
    }

    /// The clock the rules go by.
    pub fn clock(&self, now: DateTime<Utc>) -> Clock {
        self.svc.clock(now)
    }

    /// How soon the app should tick again: a fight's clock runs, or a hit is
    /// still flashing. Everything slower is `Tick::is_changed` on whatever
    /// tick comes.
    pub fn wakes_in(&self) -> Option<Duration> {
        self.fight.as_ref().and_then(FightRun::wakes_in)
    }
}

// What comes in

impl Cockpit {
    fn hear(&mut self, now: DateTime<Utc>, tick: &mut Tick) {
        use broadcast::error::TryRecvError;
        loop {
            match self.event_rx.try_recv() {
                Ok(event) if event.user_id() == self.user_id => {
                    tick.is_changed = true;
                    self.take_event(event, now, tick);
                }
                Ok(_) => {}
                // The answer may have been among them.
                Err(TryRecvError::Lagged(_)) => self.give_up_waiting(now, tick),
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        let is_late = |sent: Sent| (now - sent.at).to_std().is_ok_and(|for_| for_ >= PATIENCE);
        if self.sent.is_some_and(is_late) {
            tick.is_changed = true;
            self.give_up_waiting(now, tick);
        }
    }

    fn take_event(&mut self, event: CaptainEvent, now: DateTime<Utc>, tick: &mut Tick) {
        match event {
            CaptainEvent::Captain { ask, state, .. } => {
                if self.is_answered(Request::Read(ask)) {
                    self.take_captain(state, now, Read::ByItself, tick);
                }
            }
            CaptainEvent::Answer {
                ask, answer, state, ..
            } => {
                if self.is_answered(Request::Order(ask)) {
                    self.take_captain(state, now, Read::AfterAnOrder, tick);
                    self.take_answer(answer, now, tick);
                } else if self.is_answered(Request::FightEnd(ask)) {
                    self.take_captain(state, now, Read::AfterAnOrder, tick);
                    self.take_fight_end(answer, now, tick);
                } else {
                    // Another session of theirs did something.
                    self.is_stale = true;
                }
            }
            CaptainEvent::HelmTaken {
                lease,
                state,
                was_cut_off,
                ..
            } => {
                if self.is_answered(Request::Helm(lease)) {
                    if was_cut_off {
                        tick.news.push(News::CutOff);
                    }
                    self.have_the_helm(now);
                    self.take_captain(state, now, Read::ByItself, tick);
                }
            }
            CaptainEvent::HelmHeld { lease, state, .. } => {
                if self.is_answered(Request::Helm(lease)) {
                    self.wait_for_the_helm(now);
                    self.take_captain(state, now, Read::ByItself, tick);
                }
            }
            // The captain, once read, shows whether it was taken after all.
            CaptainEvent::HelmUnreached { lease, .. } => {
                if self.is_answered(Request::Helm(lease)) {
                    self.take_captain(None, now, Read::ByItself, tick);
                }
            }
            CaptainEvent::HelmKept { lease, since, .. } => {
                if self.lease == Some(lease) {
                    self.kept_at = self.kept_at.max(since);
                }
            }
            CaptainEvent::HelmLost { lease, .. } => {
                if self.lease == Some(lease) {
                    self.lose_the_helm(now, tick);
                }
            }
            CaptainEvent::Changed { .. } => self.is_stale = true,
        }
    }

    /// Whether this is what is out; if so it is out no more.
    fn is_answered(&mut self, what: Request) -> bool {
        match self.sent {
            Some(sent) if sent.what == what => {
                self.sent = None;
                true
            }
            Some(_) | None => false,
        }
    }

    fn take_answer(&mut self, answer: CaptainAnswer, now: DateTime<Utc>, tick: &mut Tick) {
        if answer == CaptainAnswer::Refused(CaptainRefusal::NotAtTheHelm) {
            self.lose_the_helm(now, tick);
        }
        tick.news.push(News::Answer(answer));
    }

    /// Whether the end counted is read off the captain who came with it
    /// ([`Self::sort_out_fight`]); an end that did not is sent again.
    fn take_fight_end(&mut self, answer: CaptainAnswer, now: DateTime<Utc>, tick: &mut Tick) {
        match answer {
            CaptainAnswer::Done(done) => tick.news.push(News::Answer(CaptainAnswer::Done(done))),
            CaptainAnswer::Refused(CaptainRefusal::NotAtTheHelm) => self.lose_the_helm(now, tick),
            CaptainAnswer::Refused(_) | CaptainAnswer::Failed => self.quiet_until = now + BREATH,
        }
    }

    /// What is out will not be answered: read the captain, who shows what
    /// became of it.
    fn give_up_waiting(&mut self, now: DateTime<Utc>, tick: &mut Tick) {
        self.is_stale = true;
        let Some(sent) = self.sent.take() else {
            return;
        };
        self.quiet_until = now + BREATH;
        match sent.what {
            Request::Order(_) => tick.news.push(News::NoAnswer),
            Request::Read(_) | Request::Helm(_) | Request::FightEnd(_) => {}
        }
    }

    /// The captain as they are now. `None` when that could not be read.
    fn take_captain(
        &mut self,
        state: Option<Box<CaptainState>>,
        now: DateTime<Utc>,
        read: Read,
        tick: &mut Tick,
    ) {
        let Some(state) = state else {
            self.is_stale = true;
            self.quiet_until = now + BREATH;
            match self.captain {
                OwnCaptain::Waiting => self.captain = OwnCaptain::Unread,
                OwnCaptain::Unread | OwnCaptain::Known(_) => {}
            }
            return;
        };
        match (read, &self.captain) {
            (Read::ByItself, OwnCaptain::Known(old)) => {
                tick.news.extend(came_in(
                    &old.captain.whereabouts,
                    &state.captain.whereabouts,
                ));
            }
            (Read::ByItself, OwnCaptain::Waiting | OwnCaptain::Unread)
            | (Read::AfterAnOrder, _) => {}
        }
        self.sort_out_helm(&state, now, tick);
        self.sort_out_fight(&state.captain);
        match std::mem::replace(&mut self.captain, OwnCaptain::Known(state)) {
            OwnCaptain::Known(old) => {
                tick.before.get_or_insert(old);
            }
            OwnCaptain::Waiting | OwnCaptain::Unread => {}
        }
    }

    fn sort_out_helm(&mut self, state: &CaptainState, now: DateTime<Utc>, tick: &mut Tick) {
        match state.helm {
            Some(helm) if Some(helm.lease) == self.lease => {
                if self.helm != Helm::Ours {
                    self.have_the_helm(now);
                }
            }
            Some(_) => match self.helm {
                Helm::Ours => self.lose_the_helm(now, tick),
                Helm::Reaching | Helm::Elsewhere => {
                    self.give_up_fight();
                    self.wait_for_the_helm(now);
                }
            },
            // The other session has left, or this is a new world.
            None => {
                if self.helm == Helm::Ours {
                    self.helm = Helm::Reaching;
                }
                self.give_up_fight();
                self.reach_if_free(now);
            }
        }
    }

    /// A stored captain in no fight has had the end of this one, or is a
    /// new world's. One in a fight is behind the fight that is played here.
    fn sort_out_fight(&mut self, captain: &Captain) {
        if fight_of(captain).is_some() {
            return;
        }
        match &mut self.fight {
            Some(run) if run.fight.end.is_some() => run.settle(),
            Some(_) => self.drop_fight(),
            None => {}
        }
    }

    fn lose_the_helm(&mut self, now: DateTime<Utc>, tick: &mut Tick) {
        if self.helm == Helm::Ours {
            tick.news.push(News::HelmLost);
        }
        self.give_up_fight();
        // What needs no helm, like a name, still goes out.
        let dropped = self.next.take_if(|command| command.takes_the_helm());
        if dropped.is_some() {
            let refusal = CaptainAnswer::Refused(CaptainRefusal::NotAtTheHelm);
            tick.news.push(News::Answer(refusal));
        }
        self.is_stale = true;
        self.wait_for_the_helm(now);
    }

    /// Nothing this session said has come through for so long that the helm
    /// is free for the taking.
    fn doubt_the_helm(&mut self, now: DateTime<Utc>, tick: &mut Tick) {
        let is_free = (now - self.kept_at)
            .to_std()
            .is_ok_and(|since| since >= LEASE);
        if self.helm == Helm::Ours && is_free {
            self.helm = Helm::Reaching;
            self.is_stale = true;
            tick.is_changed = true;
        }
    }

    fn have_the_helm(&mut self, now: DateTime<Utc>) {
        self.helm = Helm::Ours;
        self.last_word = now;
        self.kept_at = now;
        self.reach = None;
    }

    fn wait_for_the_helm(&mut self, now: DateTime<Utc>) {
        self.helm = Helm::Elsewhere;
        self.lease = None;
        self.reach_if_free(now + REACH_AGAIN);
    }

    /// Unless the player has asked for more than that already.
    fn reach_if_free(&mut self, not_before: DateTime<Utc>) {
        match self.reach.map(|reach| reach.take_over) {
            Some(TakeOver::Always) => {}
            Some(TakeOver::IfFree) | None => {
                self.reach = Some(Reach {
                    take_over: TakeOver::IfFree,
                    not_before,
                });
            }
        }
    }

    /// The next beat of it is another session's to play, or was.
    fn give_up_fight(&mut self) {
        if self.fight.as_ref().is_some_and(|run| !run.is_settled()) {
            self.drop_fight();
        }
    }

    fn drop_fight(&mut self) {
        self.alarms = self.alarms();
        self.fight = None;
    }

    /// Take a newer map, and see whether it knows something of the ship that
    /// the captain here does not. While an answer is on its way that waits:
    /// the map is often a moment ahead of the captain who comes with it.
    fn look(&mut self, tick: &mut Tick) {
        if self.sent.is_some() && self.house.is_some() {
            return;
        }
        if !self.house_rx.has_changed().unwrap_or(false) {
            return;
        }
        let Some(new) = self.house_rx.borrow_and_update().clone() else {
            return;
        };
        if let OwnCaptain::Known(state) = &self.captain {
            self.is_stale |= watch::is_behind(
                &state.captain.whereabouts,
                self.house.as_deref(),
                &new,
                CaptainId(self.user_id),
            );
        }
        self.house = Some(new);
        tick.is_changed = true;
    }

    /// At the helm of a ship in a fight, with nothing on its way that may
    /// say otherwise: play it.
    fn sit_down(&mut self, tick: &mut Tick) {
        let is_sure = self.sent.is_none() && !self.is_stale && self.helm == Helm::Ours;
        if !is_sure || self.fight.is_some() {
            return;
        }
        let OwnCaptain::Known(state) = &self.captain else {
            return;
        };
        if let Some(fight) = fight_of(&state.captain) {
            self.fight = Some(FightRun::new(fight.clone(), self.alarms));
            tick.is_changed = true;
        }
    }
}

// What goes out

impl Cockpit {
    /// The checkpoint that is due, or the heartbeat.
    fn speak(&mut self, now: DateTime<Utc>) {
        let (Helm::Ours, Some(lease)) = (self.helm, self.lease) else {
            return;
        };
        let is_due = (now - self.last_word)
            .to_std()
            .is_ok_and(|since| since >= HEARTBEAT);
        let fight = self.fight.as_mut().and_then(|run| {
            let fight = match is_due {
                true => run.unstored(),
                false => run.to_store(),
            }?;
            let fight = Box::new(fight.clone());
            run.stored();
            Some(fight)
        });
        match fight {
            Some(fight) => self.svc.checkpoint_task(self.user_id, lease, fight, now),
            None if is_due => self.svc.keep_helm_task(self.user_id, lease, now),
            None => return,
        }
        self.last_word = now;
    }

    /// Send the next thing there is to send, if nothing is out: the end of a
    /// fight, what a page asked, a try for the helm, a read.
    fn send_next(&mut self, now: DateTime<Utc>) {
        if self.sent.is_some() {
            return;
        }
        let name = || self.username.clone();
        let is_quiet = now < self.quiet_until;
        let over = self.fight.as_ref().and_then(FightRun::to_finish);
        let what = if let (Some(fight), false, Helm::Ours) = (over, is_quiet, self.helm) {
            let command = CaptainCommand::FinishFight {
                fight: Box::new(fight.clone()),
            };
            Request::FightEnd(self.svc.command_task(
                &self.queue,
                self.user_id,
                name(),
                self.lease,
                command,
            ))
        } else if let Some(command) = self.next.take() {
            Request::Order(self.send_order(command))
        } else if is_quiet {
            return;
        } else if let Some(reach) = self.reach.filter(|reach| reach.not_before <= now) {
            let lease = self
                .svc
                .take_helm_task(&self.queue, self.user_id, name(), reach.take_over);
            self.lease = Some(lease);
            self.reach = None;
            Request::Helm(lease)
        } else if self.is_stale {
            Request::Read(self.svc.load_captain_task(self.user_id, name()))
        } else {
            return;
        };
        // Each of them is answered with the captain, read after this.
        self.is_stale = false;
        self.sent = Some(Sent { what, at: now });
    }

    fn send_order(&self, command: CaptainCommand) -> AskId {
        let lease = match command.takes_the_helm() {
            true => self.lease,
            false => None,
        };
        let name = self.username.clone();
        self.svc
            .command_task(&self.queue, self.user_id, name, lease, command)
    }
}

impl Drop for Cockpit {
    fn drop(&mut self) {
        // The page was told it is on its way.
        if let Some(command) = self.next.take() {
            self.send_order(command);
        }
        // A lease that was asked for and not heard of may be theirs by now,
        // and an end that was sent may not have counted. Leaving waits
        // for both.
        if let Some(lease) = self.lease {
            let running = self
                .fight
                .as_ref()
                .filter(|run| !run.is_settled())
                .map(|run| Box::new(run.fight.clone()));
            self.svc
                .leave_helm_task(&self.queue, self.user_id, lease, running);
        }
    }
}

/// What a captain was read for.
#[derive(Clone, Copy)]
enum Read {
    /// To see how they are. What is different is news.
    ByItself,
    /// To go with an answer, which says what is different.
    AfterAnOrder,
}

fn fight_of(captain: &Captain) -> Option<&Fight> {
    match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => match &voyage.now {
            Situation::Fight { fight, .. } => Some(fight),
            Situation::Clear | Situation::Event { .. } => None,
        },
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => None,
    }
}

/// What became of a ship nobody was flying.
fn came_in(old: &Whereabouts, new: &Whereabouts) -> Option<News> {
    match (old, new) {
        (
            Whereabouts::Expedition(_) | Whereabouts::Homeward(_) | Whereabouts::Adrift(_),
            Whereabouts::Docked { at },
        ) => Some(News::ShipIn { at: *at }),
        (Whereabouts::Adrift(_), Whereabouts::Voyage(_)) => Some(News::Refuelled),
        (
            Whereabouts::Docked { .. }
            | Whereabouts::Voyage(_)
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_),
            _,
        ) => None,
    }
}
