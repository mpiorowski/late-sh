//! What a ship does against a foe at the source, by flying it: real fights in a
//! finished ship, by a hand that keeps time, in the calm air of the source. One
//! table for the whole run and everybody in it, each entry flown the first time
//! somebody asks for it. It takes no luck from the world, and as there is a cap
//! on what is flown and none on the time it takes, the same world is played the
//! same way twice.
//!
//! What a captain asks about is the short list of `kit.rs`.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::iter;
use std::time::{Duration, Instant};

use super::chronicle::Day;
use super::kit::{self, Rig};
use crate::app::atlas::base::{dock, stowage};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{RollSeed, ShipPoints};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, FightEnd, FightSetup};
use crate::app::atlas::fight::pilots::{self, Hand};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{Item, Practice, Ship, Skill, SystemLevels};
use crate::app::atlas::world::{Dice, Stream};

/// Fights of one look at a ship. An entry takes one look, and a second one if a
/// choice hangs on it.
pub(super) const A_LOOK: u32 = 20;
/// Fights in a hundred between the best two of a list that so few do not tell
/// apart.
const CLOSE: u32 = 15;
/// Fights of the house in one world with a ship that has no entry, after which
/// it gets one whatever the cap says: it is what the house is betting on.
const A_BET: u32 = 10;

/// Looks there are to be had, first and second ones alike: it is they that take
/// the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cap {
    pub a_day: u32,
    pub in_all: u32,
}

impl Cap {
    /// A fight was measured at some 4 thousandths of a second, so all of them
    /// take about 100 seconds. No day takes more than ten: the first to get ready
    /// do not use up what the others need.
    pub(super) const OF_A_RUN: Cap = Cap {
        a_day: 120,
        in_all: 1200,
    };
    /// Nothing is flown, and captains go by the estimate.
    pub(super) const NOTHING: Cap = Cap {
        a_day: 0,
        in_all: 0,
    };
}

/// One ship against one foe, and what came of it so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tried {
    pub foe: FoeId,
    pub design: HullId,
    /// As [`plain`] has it.
    pub rig: Rig,
    /// The same but for a part that the estimate makes little of. What holds for
    /// the one is taken to hold for these, and they are never flown.
    pub like: Vec<Rig>,
    pub fights: u32,
    pub won: u32,
    /// What was gone of the foe's hull at the end of each, in percent, summed
    /// up.
    pub worn: u32,
}

/// Fights won in a hundred, and then how much of the foe's hull was gone, which
/// tells ships apart that never win.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Figure {
    pub won: u32,
    pub worn: u32,
}

impl Tried {
    fn figure(&self) -> Figure {
        Figure {
            won: self.won * 100 / self.fights,
            worn: self.worn / self.fights,
        }
    }
}

/// A ship and what it goes at.
type Key = (FoeId, HullId, Rig);

/// What somebody of the house has won with.
struct Beaten {
    foe: FoeId,
    rig: Rig,
    times: u32,
}

/// What the table cost, for the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tally {
    pub entries: usize,
    pub fights: u32,
    pub took: Duration,
    /// Different ships that somebody asked about and that have no entry.
    pub unflown: usize,
    /// Choices that the estimate had to make, because nothing of them was known.
    pub by_estimate: u32,
    /// Lists with two that were close, for which there was no second look.
    pub not_twice: u32,
}

pub(super) struct Trials {
    cap: Cap,
    pub tried: Vec<Tried>,
    beaten: Vec<Beaten>,
    /// The last day something was flown on, and the looks of it.
    today: (Day, u32),
    looks: u32,
    took: Duration,
    /// All that somebody asked about and the cap left unflown at first.
    missed: HashSet<Key>,
    /// Fights of the house in this world with what has no entry.
    bets: HashMap<Key, u32>,
    by_estimate: u32,
    not_twice: u32,
}

impl Trials {
    pub(super) fn new(cap: Cap) -> Trials {
        Trials {
            cap,
            tried: Vec::new(),
            beaten: Vec::new(),
            today: (Day(0), 0),
            looks: 0,
            took: Duration::ZERO,
            missed: HashSet::new(),
            bets: HashMap::new(),
            by_estimate: 0,
            not_twice: 0,
        }
    }

    pub(super) fn tally(&self) -> Tally {
        let missed = self.missed.iter();
        let missed = missed.filter(|(foe, design, rig)| self.find(*foe, *design, rig).is_none());
        Tally {
            entries: self.tried.len(),
            fights: self.tried.iter().map(|one| one.fights).sum(),
            took: self.took,
            unflown: missed.count(),
            by_estimate: self.by_estimate,
            not_twice: self.not_twice,
        }
    }

    /// The place of the one in the list that does best, and how well. Whatever
    /// of it has no entry yet is flown first, as far as the cap goes, and the
    /// best two once more if they are close. What the cap leaves unflown is
    /// passed over: the house goes by what it knows. `None` when it knows nothing
    /// of the list. `stands` is the estimate.
    pub(super) fn pick(
        &mut self,
        day: Day,
        foe: FoeId,
        design: HullId,
        list: &[Rig],
        stands: impl Fn(&Rig) -> u32,
    ) -> Option<(usize, Figure)> {
        // Places in the list, and in the table.
        let mut known: Vec<(usize, usize)> = Vec::new();
        for (at, rig) in list.iter().enumerate() {
            let rig = plain(rig);
            let found = self
                .find(foe, design, &rig)
                .or_else(|| self.liken(foe, design, &rig, &stands));
            let entry = match found {
                Some(entry) => entry,
                None if self.may_look(day) => self.enter(foe, design, rig),
                None => {
                    self.missed.insert((foe, design, rig));
                    continue;
                }
            };
            if known.iter().all(|(_, other)| *other != entry) {
                known.push((at, entry));
            }
        }
        self.sort(&mut known);
        if let [(_, first), (_, second), ..] = known[..]
            && self.is_close(first, second)
        {
            let mut is_cut = false;
            for entry in [first, second] {
                if self.tried[entry].fights > A_LOOK {
                    continue;
                }
                match self.may_look(day) {
                    true => self.look(entry),
                    false => is_cut = true,
                }
            }
            self.not_twice += u32::from(is_cut);
            self.sort(&mut known);
        }
        let (at, entry) = known.first()?;
        Some((*at, self.tried[*entry].figure()))
    }

    /// A choice went to the estimate, whole.
    pub(super) fn leave_to_estimate(&mut self) {
        self.by_estimate += 1;
    }

    /// Every ship of this hull that has an entry for a foe.
    pub(super) fn measured(&self, foe: FoeId, design: HullId) -> Vec<Rig> {
        let theirs = |one: &&Tried| one.foe == foe && one.design == design;
        let tried = self.tried.iter().filter(theirs);
        tried.map(|one| one.rig.clone()).collect()
    }

    /// The house has fought with this in the world it is in.
    pub(super) fn note_flown(&mut self, foe: FoeId, design: HullId, rig: &Rig) {
        let rig = plain(rig);
        if self.find(foe, design, &rig).is_some() {
            return;
        }
        let bets = self.bets.entry((foe, design, rig.clone())).or_default();
        *bets += 1;
        if *bets >= A_BET {
            self.enter(foe, design, rig);
        }
    }

    pub(super) fn begin_world(&mut self) {
        self.bets.clear();
    }

    /// Fly one for the first time.
    fn enter(&mut self, foe: FoeId, design: HullId, rig: Rig) -> usize {
        self.tried.push(Tried {
            foe,
            design,
            rig,
            like: Vec::new(),
            fights: 0,
            won: 0,
            worn: 0,
        });
        let entry = self.tried.len() - 1;
        self.look(entry);
        entry
    }

    /// The entry of a ship with the same guns that is as good as this one by the
    /// estimate but for a part, if there is one. It stands for this one as well
    /// from then on.
    fn liken(
        &mut self,
        foe: FoeId,
        design: HullId,
        rig: &Rig,
        stands: impl Fn(&Rig) -> u32,
    ) -> Option<usize> {
        let entry = self.tried.iter().position(|one| {
            one.foe == foe
                && one.design == design
                && one.rig.guns == rig.guns
                && is_a_part_apart(&one.rig.parts, &rig.parts)
                && is_alike(stands(&one.rig), stands(rig))
        })?;
        self.tried[entry].like.push(rig.clone());
        Some(entry)
    }

    /// What the table has on a ship, if it has it.
    pub(super) fn figure(&self, foe: FoeId, design: HullId, rig: &Rig) -> Option<Figure> {
        let entry = self.find(foe, design, &plain(rig))?;
        Some(self.tried[entry].figure())
    }

    /// Somebody has won with this, for all to see.
    pub(super) fn note_win(&mut self, foe: FoeId, rig: &Rig) {
        let rig = plain(rig);
        let known = self
            .beaten
            .iter_mut()
            .find(|one| one.foe == foe && one.rig == rig);
        match known {
            Some(one) => one.times += 1,
            None => self.beaten.push(Beaten { foe, rig, times: 1 }),
        }
    }

    /// What the house has won with against a foe, the one that did it most
    /// often first.
    pub(super) fn winners(&self, foe: FoeId) -> Vec<Rig> {
        let mut won: Vec<&Beaten> = self.beaten.iter().filter(|one| one.foe == foe).collect();
        won.sort_by_key(|one| Reverse(one.times));
        won.into_iter().map(|one| one.rig.clone()).collect()
    }

    fn find(&self, foe: FoeId, design: HullId, rig: &Rig) -> Option<usize> {
        self.tried.iter().position(|one| {
            one.foe == foe && one.design == design && (one.rig == *rig || one.like.contains(rig))
        })
    }

    /// The best first, and of two as good the one that was asked about first.
    fn sort(&self, known: &mut [(usize, usize)]) {
        known.sort_by_key(|(at, entry)| (Reverse(self.tried[*entry].figure()), *at));
    }

    fn is_close(&self, one: usize, other: usize) -> bool {
        let won = |entry: usize| self.tried[entry].figure().won;
        won(one).abs_diff(won(other)) <= CLOSE
    }

    /// Whether the cap has one more look, which is taken then.
    fn may_look(&mut self, day: Day) -> bool {
        if self.today.0 != day {
            self.today = (day, 0);
        }
        let is_left = self.today.1 < self.cap.a_day && self.looks < self.cap.in_all;
        if is_left {
            self.today.1 += 1;
            self.looks += 1;
        }
        is_left
    }

    fn look(&mut self, entry: usize) {
        let since = Instant::now();
        let one = &mut self.tried[entry];
        let ship = finished(one.design, &one.rig);
        let mut dice = luck(one);
        let lucks = iter::repeat_with(|| RollSeed(dice.next()))
            .skip(one.fights as usize)
            .take(A_LOOK as usize);
        for luck in lucks {
            let fight = fly(&ship, one.foe, luck);
            one.fights += 1;
            one.won += u32::from(fight.end == Some(FightEnd::Won));
            let [left, whole] = [fight.foe.hull, fight.foe.hull_max].map(|hull| u32::from(hull.0));
            one.worn += 100 - left * 100 / whole;
        }
        self.took += since.elapsed();
    }
}

/// A rig as the table has it, so that two that fight alike are one entry: the
/// guns in one order, and no part that only earns.
fn plain(rig: &Rig) -> Rig {
    let mut rig = rig.clone();
    kit::in_order(&mut rig.guns);
    rig.parts.retain(|part| kit::fights(*part));
    rig.parts.sort_by_key(|part| *part as usize);
    rig
}

/// Whether one of these has no more than one part that the other has not, and the
/// other way round. The answer to a voice is never a part like any other: the
/// estimate does not see what some of them do.
fn is_a_part_apart(one: &[PartId], other: &[PartId]) -> bool {
    let only = |of: &[PartId], not: &[PartId]| -> Vec<PartId> {
        of.iter()
            .copied()
            .filter(|part| !not.contains(part))
            .collect()
    };
    let is_little = |parts: &[PartId]| match parts {
        [] => true,
        [part] => kit::answers(Item::Part(*part)).is_none(),
        [_, _, ..] => false,
    };
    is_little(&only(one, other)) && is_little(&only(other, one))
}

fn is_alike(one: u32, other: u32) -> bool {
    !kit::is_clearly_better(one, other) && !kit::is_clearly_better(other, one)
}

/// The luck of an entry's fights, by what the entry is and nothing else.
fn luck(one: &Tried) -> Dice {
    let guns = one.rig.guns.iter().map(|gun| *gun as u64);
    let parts = one.rig.parts.iter().map(|part| *part as u64);
    let seed = [one.foe as u64, one.design as u64, guns.len() as u64]
        .into_iter()
        .chain(guns)
        .chain(parts)
        .fold(0, |seed, one| Dice::new(seed ^ one, Stream::Fight).next());
    Dice::new(seed, Stream::Fight)
}

/// The ship of a captain with nothing left to build, whole, with a veteran in
/// every berth.
pub(super) fn finished(design: HullId, rig: &Rig) -> Ship {
    const TRADES: [Skill; 6] = [
        Skill::Helm,
        Skill::Guns,
        Skill::Shields,
        Skill::Repair,
        Skill::Engines,
        Skill::Fighting,
    ];
    let spec = design.spec();
    let mut ship = Ship {
        design,
        hull: spec.hull,
        reactor: ShipPoints::CAP,
        systems: SystemLevels {
            guns: dock::level_cap(System::Guns),
            shields: dock::level_cap(System::Shields),
            engines: dock::level_cap(System::Engines),
            scanner: dock::level_cap(System::Scanner),
            medbay: dock::level_cap(System::Medbay),
        },
        guns: rig.guns.clone(),
        parts: rig.parts.clone(),
        crew: Vec::new(),
        tank: spec.tank,
        spikes: spec.spikes,
    };
    let mut dice = Dice::new(1, Stream::Muster);
    for skill in TRADES.into_iter().take(usize::from(spec.crew_limit)) {
        let hand = stowage::recruit(skill, Practice::VETERAN, &mut dice);
        stowage::take_aboard(&mut ship, hand);
    }
    ship
}

/// One fight in calm air, by a hand that keeps time.
pub(super) fn fly(ship: &Ship, foe: FoeId, luck: RollSeed) -> Fight {
    let fight = engine::start(&FightSetup {
        ship: ship.clone(),
        foe,
        condition: None,
        luck,
    });
    pilots::fly(fight, Hand::Timing)
}
