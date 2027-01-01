//! What captains make of the Old Signal: which voice they go for, what they
//! want aboard for it, and what the house holds back. They go for the voice that
//! is hardest for the house first, once a day each and however often they lose
//! ([`in_order`]), and the house keeps to a plan ([`is_held`]). Whoever aims or
//! keeps time stays away from a voice for a few days while its answer is there
//! to be bought, and for a week at a time from one that the best they have is
//! proven to win next to nothing against ([`NEXT_TO_NOTHING`]). What they fly with is for the fitting to say,
//! and they face what they were fitted out for.

use chrono::{DateTime, TimeDelta, Utc};

use super::captain::{is_sound, is_strong};
use super::chronicle::{Day, Place, Wrong};
use super::house::{House, Player};
use super::kit::{self, Job};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::signal::{HEART_FOE, VoiceId};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::model::{OldSignal, Voice};
use crate::app::atlas::house::signal::{self, Stand};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::voyage::model::{Facing, HelmOrder, SharedFight};
use crate::app::atlas::world::Coord;

/// Fights of a house against one voice, with not one of them won, after which
/// something is wrong with it, and again after as many more.
const HOLDS_OUT: usize = 30;
/// How old the last win against a voice may be for its wins to be safe. It
/// forgets them after 14 days (`house::signal`), so the house has the days that
/// are left to win once more.
const SAFE_FOR: TimeDelta = TimeDelta::days(10);
/// Days that somebody stays away from a voice for its answer, and in which they
/// have to earn what they are short of. No more than a voice has left once its
/// wins are not safe.
const LONGEST_WAIT: u32 = 4;
/// Losses in a row to one voice after which somebody is of more help against
/// another.
const NO_HELP: u32 = 3;

/// Days for which nobody goes back to a voice that they win next to nothing
/// against, unless they have something better before.
const TRY_AGAIN: u32 = 7;

/// Fights in a hundred under which nobody goes at a voice, if the best they have is
/// proven to be that bad. They fight it once a day and it forgets its wins after 14
/// (`house::signal`), so for whoever wins fewer than one in 14 the last win is
/// gone before the next. Of ships that win 15 in a hundred, about one in twenty
/// is proven to be this bad.
pub(super) const NEXT_TO_NOTHING: u32 = 7;

/// The fights of the house against one voice, and how many it won.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bouts {
    pub fights: usize,
    pub won: usize,
}

/// Whether somebody stays away from a voice for its answer: once in a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wait {
    NotYet,
    Since(Day),
    /// They have waited for as long as they do.
    Over,
}

/// Whether somebody leaves a voice alone because they win next to nothing against
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Away {
    No,
    Since(Day),
    /// They have been away for long enough, and go at it once whatever is proven.
    TriesAgain,
}

/// How long the plan of the house has waited for a voice. It does not wait for
/// ever: for one that nobody has fought for longer than anybody waits for its answer
/// ([`LONGEST_WAIT`]), or won against for as long as a win is safe ([`SAFE_FOR`]),
/// it is over until somebody wins against it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Patience {
    /// The day of the last fight with it, and of the last one won; the day on which
    /// the wait began if there was none since.
    fought: Day,
    won: Day,
    is_over: bool,
}

impl Patience {
    pub(super) fn since(day: Day) -> Patience {
        Patience {
            fought: day,
            won: day,
            is_over: false,
        }
    }
}

/// How somebody stands with the answer to a voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// It keeps them from nothing: they have it, or go without it.
    Settled,
    /// Theirs, and the ship went out without it and for something else.
    LeftBehind,
    /// For sale, and they wait until they have it.
    Awaited,
}

/// A voice that sings for a captain and that they have not tried today, as
/// they weigh it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Weighed {
    pub voice: VoiceId,
    pub answer: Answer,
    /// The plan of the house leaves it alone for now.
    pub is_held: bool,
    /// It takes one more win, and the ones it has taken are about to go.
    pub is_urgent: bool,
    /// How often in a row it has beaten them.
    pub losses: u32,
    /// They win next to nothing against it.
    pub is_given_up: bool,
}

/// The voices they go for, the first one first, of what is `singing` from the
/// hardest for the house to the easiest: the hardest, but after one that is to be
/// finished before it forgets, and before those that beat them so often in a row
/// that they are no help there. None that the house holds back or they have given
/// up, none whose answer they wait for, and none whose answer they left behind,
/// which is for the next trip.
pub(super) fn in_order(mut singing: Vec<Weighed>) -> Vec<VoiceId> {
    singing.retain(|one| {
        let is_for_now = match one.answer {
            Answer::Settled => true,
            Answer::LeftBehind | Answer::Awaited => false,
        };
        is_for_now && !one.is_held && !one.is_given_up
    });
    singing.sort_by_key(|one| (!one.is_urgent, one.losses >= NO_HELP));
    singing.into_iter().map(|one| one.voice).collect()
}

/// The plan of the house. Holding a voice at one win short has an end, as only
/// a win makes its wins last longer and the next one silences it. So:
///
/// - The last win waits: while any voice is more than one win short of silence,
///   none is given its last one, and when every voice is one short or silent they
///   are finished one after the other.
/// - It waits only while it is safe: once the last win against a voice is
///   [`SAFE_FOR`] old it is finished, whatever the others are at. It is silent
///   for a week then, which is what they have left.
/// - The easiest comes last: while the hardest is more than one win short, nobody
///   starts on the easiest. Whoever is of no use against the hardest goes for the
///   next hardest. Once the house has lost its [`Patience`] with the hardest it is
///   the next hardest that the easiest waits for, and after the third nothing.
///
/// A voice that takes a single win, as in a house of six or fewer, is never held
/// back.
fn is_held(
    signal: &OldSignal,
    voice: VoiceId,
    hardest_first: &[VoiceId; 4],
    patience: &[Patience; 4],
    now: DateTime<Utc>,
) -> bool {
    let [harder @ .., easiest] = hardest_first;
    let mut harder = harder.iter();
    let waited_for = harder.find(|voice| !patience[**voice as usize].is_over);
    let is_last_win = missing(signal, voice) == 1
        && !is_time_to_finish(signal)
        && !is_about_to_go(signal, voice, now);
    let is_early = voice == *easiest
        && held(signal, voice) == Some(0)
        && waited_for.is_some_and(|hardest| missing(signal, *hardest) > 1);
    is_last_win || is_early
}

fn is_time_to_finish(signal: &OldSignal) -> bool {
    VoiceId::ALL
        .into_iter()
        .all(|voice| missing(signal, voice) <= 1)
}

/// Whether a voice is one win short, and has been for as long as its wins are
/// safe.
fn is_about_to_go(signal: &OldSignal, voice: VoiceId, now: DateTime<Utc>) -> bool {
    let voices = match signal {
        OldSignal::Singing { voices } => voices,
        OldSignal::Open { .. } | OldSignal::Fallen { .. } => return false,
    };
    let is_old = match &voices[voice as usize] {
        Voice::Sings { last_win, .. } => last_win.is_some_and(|last| last + SAFE_FOR <= now),
        Voice::Silent { .. } => false,
    };
    is_old && missing(signal, voice) == 1
}

impl House {
    /// What of the Old Signal they can fight now and would: the heart, or
    /// the first voice of [`in_order`].
    pub(super) fn to_face(&self, player: Place) -> Option<Facing> {
        if self.sings_for(player, Facing::Heart) && self.is_untried(player, SharedFight::Heart) {
            return Some(Facing::Heart);
        }
        let voice = in_order(self.weigh(player)).into_iter().next()?;
        Some(Facing::Voice(voice))
    }

    fn weigh(&self, player: Place) -> Vec<Weighed> {
        let one = &self.players[player];
        let signal = &self.map.signal;
        let hardest_first = self.hardest_first();
        let awaited = self.awaited(player);
        hardest_first
            .into_iter()
            .filter(|voice| {
                self.sings_for(player, Facing::Voice(*voice))
                    && self.is_untried(player, SharedFight::Voice { voice: *voice })
            })
            .map(|voice| {
                let is_urgent = is_about_to_go(signal, voice, self.now);
                Weighed {
                    voice,
                    answer: if is_left_behind(one, voice) {
                        Answer::LeftBehind
                    } else if awaited.contains(&voice) && !is_urgent {
                        Answer::Awaited
                    } else {
                        Answer::Settled
                    },
                    is_held: is_held(signal, voice, &hardest_first, &self.patience, self.now),
                    is_urgent,
                    losses: one.outsung[voice as usize],
                    is_given_up: match one.given_up[voice as usize] {
                        Away::Since(_) => true,
                        Away::No | Away::TriesAgain => false,
                    },
                }
            })
            .collect()
    }

    /// The voices as the house has them, the hardest first: the one that the
    /// fewest captains with a ship for the source have the answer to, and of two
    /// alike the one it wins less often against.
    fn hardest_first(&self) -> [VoiceId; 4] {
        let could: Vec<&Player> = (0..self.players.len())
            .filter(|player| self.is_at_helm(*player))
            .map(|player| &self.players[player])
            .filter(|one| is_strong(&one.captain.ship))
            .collect();
        let mut voices = VoiceId::ALL;
        voices.sort_by_cached_key(|voice| {
            let answer = kit::answer(*voice);
            let owners = could.iter().filter(|one| kit::owns(&one.captain, answer));
            let Bouts { fights, won } = self.bouts[*voice as usize];
            // As if one more was won and one more lost: a first fight says little.
            (owners.count(), (won + 1) * 1000 / (fights + 2))
        });
        voices
    }

    /// The voices whose answer they mean to have before they go: it is on a
    /// counter they can get to, and at what they earn they can pay for it before
    /// the wait is over.
    fn awaited(&self, player: Place) -> Vec<VoiceId> {
        let after = self.after(player);
        if after.is_empty() {
            return Vec::new();
        }
        let one = &self.players[player];
        let counters = self.counters(player);
        counters
            .iter()
            .flat_map(|(_, keeps)| keeps.iter())
            .filter(|kept| after.contains(&kept.item))
            .filter(|kept| {
                let short = kept.price.0.saturating_sub(one.captain.bank.0);
                short * one.record.days <= one.record.banked * LONGEST_WAIT
            })
            .filter_map(|kept| kit::answers(kept.item))
            .filter(|voice| match one.waits[*voice as usize] {
                Wait::NotYet | Wait::Since(_) => true,
                Wait::Over => false,
            })
            .collect()
    }

    /// One more day that they stay away from a voice for its answer, or the end of
    /// that. One that the house holds back is not waited for.
    pub(super) fn count_waits(&mut self, player: Place) {
        for one in self.weigh(player) {
            match one.answer {
                Answer::Awaited if !one.is_held => {}
                Answer::Settled | Answer::LeftBehind | Answer::Awaited => continue,
            }
            let wait = &mut self.players[player].waits[one.voice as usize];
            let told = &mut self.told.waits;
            match *wait {
                Wait::NotYet => {
                    *wait = Wait::Since(self.day);
                    told.begun += 1;
                    told.days += 1;
                }
                Wait::Since(day) if self.day.0 - day.0 < LONGEST_WAIT => told.days += 1,
                Wait::Since(_) => {
                    *wait = Wait::Over;
                    told.in_vain += 1;
                }
                Wait::Over => unreachable!("nobody waits any more"),
            }
        }
    }

    /// Every morning, how long the plan has waited for each voice. Before the fix,
    /// and while a voice is silent, nobody waits for it.
    pub(super) fn mind_the_plan(&mut self) {
        let (today, is_known) = (self.day, self.knows_source());
        for voice in VoiceId::ALL {
            let sings = held(&self.map.signal, voice).is_some();
            let one = &mut self.patience[voice as usize];
            if !is_known || !sings {
                *one = Patience::since(today);
                continue;
            }
            let [fought, won] = [one.fought, one.won].map(|day| today.0 - day.0);
            let is_over = fought > LONGEST_WAIT || i64::from(won) > SAFE_FOR.num_days();
            if is_over && !one.is_over {
                one.is_over = true;
                self.told.moved_on.push((today, voice));
            }
        }
    }

    /// Which voices they leave alone until they have something better, or for a
    /// week. One that nothing is proven of for them is worth a try. What would have
    /// kept them away in any case is not written down.
    pub(super) fn give_up(&mut self, player: Place) {
        let design = self.players[player].captain.ship.design;
        let boat = self.by_tonight(player, design);
        for voice in VoiceId::ALL {
            let facing = Facing::Voice(voice);
            let since = match self.players[player].given_up[voice as usize] {
                Away::No => None,
                Away::Since(day) => Some(day),
                Away::TriesAgain => continue,
            };
            let is_hopeless = self.sings_for(player, facing) && {
                let job = self.job_at_source(player, facing);
                self.is_hopeless(player, &boat, &job)
            };
            let away = match (is_hopeless, since) {
                (false, _) => Away::No,
                (true, None) => Away::Since(self.day),
                (true, Some(day)) if self.day.0 - day.0 < TRY_AGAIN => Away::Since(day),
                (true, Some(_)) => Away::TriesAgain,
            };
            self.players[player].given_up[voice as usize] = away;
        }
        if !self.knows_source() {
            return;
        }
        for one in self.weigh(player) {
            let is_for_that = match one.answer {
                Answer::Settled => one.is_given_up && !one.is_held,
                Answer::LeftBehind | Answer::Awaited => false,
            };
            if is_for_that {
                self.told.given_up.push((self.day, player, one.voice));
            }
        }
    }

    fn sings_for(&self, player: Place, what: Facing) -> bool {
        let me = self.players[player].me;
        signal::stands(&self.map.signal, me, what, self.map.active, self.now) == Stand::Sings
    }

    fn is_untried(&self, player: Place, fight: SharedFight) -> bool {
        let today = (self.now.date_naive(), fight);
        !self.players[player].captain.today.tried.contains(&today)
    }

    /// The signal is as it is `after` a fight or some time, and what that did to
    /// the wins against each voice is written down: forgetting them is no deed.
    pub(super) fn move_signal(&mut self, after: OldSignal) {
        let before = std::mem::replace(&mut self.map.signal, after);
        let world = self.told.worlds.last_mut().expect("a world is played");
        for (voice, sung) in VoiceId::ALL.into_iter().zip(&mut world.sung) {
            let was = held(&before, voice);
            let Some(is) = held(&self.map.signal, voice) else {
                let is_early = !is_time_to_finish(&before);
                sung.hurried += usize::from(is_early && is_about_to_go(&before, voice, self.now));
                continue;
            };
            match was {
                None => sung.returned += 1,
                Some(was) => sung.forgotten += usize::from(is < was),
            }
            sung.most = sung.most.max(is);
        }
    }

    /// The answers they want and can still buy: to every voice they have still
    /// to win against, once they know where it sings and have a ship for it.
    /// Whoever does not aim does not think of it.
    pub(super) fn after(&self, player: Place) -> Vec<Item> {
        match self.hand(player) {
            Hand::Careless | Hand::Autopilot => return Vec::new(),
            Hand::Aim | Hand::Timing => {}
        }
        let captain = &self.players[player].captain;
        if !self.knows_source() || !is_strong(&captain.ship) {
            return Vec::new();
        }
        VoiceId::ALL
            .into_iter()
            .filter(|voice| self.sings_for(player, Facing::Voice(*voice)))
            .map(kit::answer)
            .filter(|answer| !kit::owns(captain, *answer) && !self.went_down(player, *answer))
            .collect()
    }

    /// What the ship is fitted out for at the source: the one they go for, with
    /// its answer if they have it. An answer to another voice is a part like any
    /// other, and goes into a slot that nothing better is there for.
    pub(super) fn job_at_source(&self, player: Place, facing: Facing) -> Job {
        let captain = &self.players[player].captain;
        let answer = match facing {
            Facing::Voice(voice) => Some(kit::answer(voice)),
            Facing::Heart => None,
        };
        Job {
            foes: vec![foe(facing)],
            first: answer
                .into_iter()
                .filter(|answer| kit::owns(captain, *answer))
                .collect(),
        }
    }

    /// What is ahead of them at the source, whatever they have tried today and
    /// whether the way there is known yet: every voice they have still to win
    /// against, and the heart when there is none.
    pub(super) fn ahead(&self, player: Place) -> Vec<Job> {
        let voices: Vec<Facing> = VoiceId::ALL
            .into_iter()
            .map(Facing::Voice)
            .filter(|voice| self.sings_for(player, *voice))
            .collect();
        let ahead = match voices.is_empty() {
            true => vec![Facing::Heart],
            false => voices,
        };
        ahead
            .into_iter()
            .map(|facing| self.job_at_source(player, facing))
            .collect()
    }

    /// Whether there is something at the source for them to go to, whatever
    /// happened to them on the way there before.
    pub(super) fn goal(&self, player: Place) -> Option<Facing> {
        match self.knows_source() && is_strong(&self.players[player].captain.ship) {
            true => self.to_face(player),
            false => None,
        }
    }

    pub(super) fn is_goal(&self, player: Place, at: Coord) -> bool {
        self.map.world.is_source(at) && self.goal(player).is_some()
    }

    /// At the source, one fight after another for as long as the ship is
    /// sound and there is one left for them. Before the fix there is none.
    pub(super) fn face_source(&mut self, player: Place) {
        while let Some(at) = self.free_at(player)
            && self.map.world.is_source(at)
            && self.knows_source()
        {
            self.source_reached = true;
            if !is_sound(&self.players[player].captain.ship) {
                return;
            }
            let Some(facing) = self.to_face(player) else {
                return;
            };
            if self.helm(player, HelmOrder::Face(facing)).is_none() {
                return;
            }
            self.deal(player);
        }
    }

    /// How somebody's fight with a voice ended, and whether the whole house gets
    /// nowhere against it.
    pub(super) fn judge_the_voice(&mut self, player: Place, voice: VoiceId, end: FightEnd) {
        self.players[player].given_up[voice as usize] = Away::No;
        let patience = &mut self.patience[voice as usize];
        patience.fought = self.day;
        if end == FightEnd::Won {
            *patience = Patience::since(self.day);
        }
        let bouts = &mut self.bouts[voice as usize];
        bouts.fights += 1;
        bouts.won += usize::from(end == FightEnd::Won);
        let Bouts { fights, won } = *bouts;
        if won == 0 && fights > HOLDS_OUT && fights % HOLDS_OUT == 1 {
            self.trouble(None, Wrong::VoiceHoldsOut { voice, fights });
        }
    }
}

/// Whether the answer to a voice is theirs and not aboard, on a trip that was not
/// for it: nothing is fitted out there. The ship that was fitted out for it went
/// without because that is better.
fn is_left_behind(one: &Player, voice: VoiceId) -> bool {
    let is_out = match &one.captain.whereabouts {
        Whereabouts::Voyage(_) => true,
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => false,
    };
    let answer = kit::answer(voice);
    is_out
        && one.fitted_for != [voice.foe()]
        && kit::owns(&one.captain, answer)
        && !kit::is_fitted(&one.captain.ship, answer)
}

fn foe(facing: Facing) -> FoeId {
    match facing {
        Facing::Voice(voice) => voice.foe(),
        Facing::Heart => HEART_FOE,
    }
}

/// The wins of the house against a voice that sings; `None` while it is silent
/// or the heart is open.
fn held(signal: &OldSignal, voice: VoiceId) -> Option<usize> {
    match signal {
        OldSignal::Singing { voices } => match &voices[voice as usize] {
            Voice::Sings { won_by, .. } => Some(won_by.len()),
            Voice::Silent { .. } => None,
        },
        OldSignal::Open { .. } | OldSignal::Fallen { .. } => None,
    }
}

/// Wins the house needs still for a voice to fall silent.
fn missing(signal: &OldSignal, voice: VoiceId) -> usize {
    let voices = match signal {
        OldSignal::Singing { voices } => voices,
        OldSignal::Open { .. } | OldSignal::Fallen { .. } => return 0,
    };
    match &voices[voice as usize] {
        Voice::Sings { needs, won_by, .. } => usize::from(needs.0).saturating_sub(won_by.len()),
        Voice::Silent { .. } => 0,
    }
}
