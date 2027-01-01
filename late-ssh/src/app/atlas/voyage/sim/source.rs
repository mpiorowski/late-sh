//! What captains make of the Old Signal: which voice they go for, what they
//! want aboard for it, and when they have had enough of one. Whoever aims or
//! keeps time does not go at a voice while its answer is there to be bought,
//! and nobody goes a fourth time in a row at one that beat them three times
//! with the same ship, not for some days.

use super::captain::{is_sound, is_strong};
use super::chronicle::{Place, Wrong};
use super::house::{House, Loss};
use super::kit::{self, Job};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::signal::{HEART_FOE, VoiceId};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::model::{OldSignal, Voice};
use crate::app::atlas::house::signal::{self, Stand};
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::voyage::model::{Facing, HelmOrder, SharedFight, Stakes};
use crate::app::atlas::world::Coord;

/// Losses in a row to one voice after which it is somebody else's turn.
const GIVES_UP: i32 = 3;
/// Fights of a house against one voice, with not one of them won, after which
/// something is wrong with it, and again after as many more.
const HOLDS_OUT: usize = 30;

/// Whether they have what a voice is a fair fight with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Owned,
    /// No station they know of has it and can be got to.
    Unheard,
    /// On a counter they have stood at.
    ForSale,
}

/// A voice that sings for a captain and that they have not tried today, as
/// they weigh it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Weighed {
    pub voice: VoiceId,
    pub answer: Answer,
    /// Wins of the house it still takes.
    pub missing: usize,
    /// How often in a row it has beaten them.
    pub losses: i32,
    /// They have lost to it too often for now.
    pub had_enough: bool,
}

/// The voices they go for, the first one first: one they have the answer to
/// before the others, then the one that is nearest to falling, and of two
/// alike the one that has beaten them less.
pub(super) fn in_order(hand: Hand, mut singing: Vec<Weighed>) -> Vec<VoiceId> {
    let waits_for_answer = match hand {
        Hand::Careless | Hand::Autopilot => false,
        Hand::Aim | Hand::Timing => true,
    };
    singing.retain(|one| !one.had_enough && !(waits_for_answer && one.answer == Answer::ForSale));
    singing.sort_by_key(|one| (one.answer != Answer::Owned, one.missing, one.losses));
    singing.into_iter().map(|one| one.voice).collect()
}

impl House {
    /// What of the Old Signal they can fight now and would: the heart, or
    /// the first voice of [`in_order`].
    pub(super) fn to_face(&self, player: Place) -> Option<Facing> {
        if self.sings_for(player, Facing::Heart) && self.is_untried(player, SharedFight::Heart) {
            return Some(Facing::Heart);
        }
        let voice = self.voices(player).into_iter().next()?;
        Some(Facing::Voice(voice))
    }

    fn voices(&self, player: Place) -> Vec<VoiceId> {
        let one = &self.players[player];
        let on_sale: Vec<Item> = self
            .counters(player)
            .into_iter()
            .flat_map(|(_, keeps)| keeps.iter().map(|kept| kept.item))
            .collect();
        let singing = VoiceId::ALL
            .into_iter()
            .filter(|voice| {
                self.sings_for(player, Facing::Voice(*voice))
                    && self.is_untried(player, SharedFight::Voice { voice: *voice })
            })
            .map(|voice| {
                let (lost, answer) = (one.outsung[voice as usize], kit::answer(voice));
                Weighed {
                    voice,
                    answer: if kit::owns(&one.captain, answer) {
                        Answer::Owned
                    } else if on_sale.contains(&answer) {
                        Answer::ForSale
                    } else {
                        Answer::Unheard
                    },
                    missing: missing(&self.map.signal, voice),
                    losses: lost.map_or(0, |lost| lost.times),
                    had_enough: self.has_had_enough(player, lost),
                }
            })
            .collect();
        in_order(self.hand(player), singing)
    }

    fn sings_for(&self, player: Place, what: Facing) -> bool {
        let me = self.players[player].me;
        signal::stands(&self.map.signal, me, what, self.map.active, self.now) == Stand::Sings
    }

    fn is_untried(&self, player: Place, fight: SharedFight) -> bool {
        let today = (self.now.date_naive(), fight);
        !self.players[player].captain.today.tried.contains(&today)
    }

    fn has_had_enough(&self, player: Place, lost: Option<Loss>) -> bool {
        lost.is_some_and(|lost| lost.times >= GIVES_UP) && self.is_shy_of(player, lost)
    }

    /// The answers they want and have not got: to every voice they have still
    /// to win against, once they know where it sings and have a ship for it.
    /// Whoever does not aim does not think of it.
    pub(super) fn after(&self, player: Place) -> Vec<Item> {
        match self.hand(player) {
            Hand::Careless | Hand::Autopilot => return Vec::new(),
            Hand::Aim | Hand::Timing => {}
        }
        let captain = &self.players[player].captain;
        if !self.source_known || !is_strong(&captain.ship) {
            return Vec::new();
        }
        VoiceId::ALL
            .into_iter()
            .filter(|voice| self.sings_for(player, Facing::Voice(*voice)))
            .map(kit::answer)
            .filter(|answer| !kit::owns(captain, *answer))
            .collect()
    }

    /// What the ship is fitted out with for the source: the guns for the first
    /// they go for, and the answers they have to all of them.
    pub(super) fn job_at_source(&self, player: Place, facing: Facing) -> Job {
        let captain = &self.players[player].captain;
        Job {
            foes: vec![foe(facing)],
            first: self
                .voices(player)
                .into_iter()
                .map(kit::answer)
                .filter(|answer| kit::owns(captain, *answer))
                .collect(),
        }
    }

    /// Whether there is something at the source for them to go to, whatever
    /// happened to them on the way there before.
    pub(super) fn goal(&self, player: Place) -> Option<Facing> {
        match self.source_known && is_strong(&self.players[player].captain.ship) {
            true => self.to_face(player),
            false => None,
        }
    }

    pub(super) fn is_goal(&self, player: Place, at: Coord) -> bool {
        self.map.world.is_source(at) && self.goal(player).is_some()
    }

    /// At the source, one fight after another for as long as the ship is
    /// sound and there is one left for them.
    pub(super) fn face_source(&mut self, player: Place) {
        while let Some(at) = self.free_at(player)
            && self.map.world.is_source(at)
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

    /// Whether the whole house gets nowhere against the voice the last fight
    /// was with.
    pub(super) fn judge_the_voice(&mut self, voice: VoiceId) {
        let opened = self.told.worlds.last().expect("a world is played").opened;
        let ends: Vec<FightEnd> = self
            .told
            .fights
            .iter()
            .filter(|one| one.day >= opened && one.stakes == Stakes::Voice { voice })
            .map(|one| one.end)
            .collect();
        let fights = ends.len();
        if !ends.contains(&FightEnd::Won) && fights > HOLDS_OUT && fights % HOLDS_OUT == 1 {
            self.trouble(None, Wrong::VoiceHoldsOut { voice, fights });
        }
    }
}

fn foe(facing: Facing) -> FoeId {
    match facing {
        Facing::Voice(voice) => voice.foe(),
        Facing::Heart => HEART_FOE,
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
