//! What a ship does against a foe at the source, by flying it: real fights, by
//! the hand of whoever asks, in the calm air of the source. There are two kinds
//! ([`Trial`]). A look is at the guns and the parts, in a ship like any of the
//! house's, and one table of them serves everybody. Guns and parts are picked and
//! bought by it. The best of many looks is as much luck as it is ship, so what
//! costs a lot to be wrong about, a new hull and leaving a voice alone, is proven
//! in fights of its own, in the ship they will bring themselves, with their crew,
//! their levels and the spikes they have. A proof is of that ship and not of whose
//! it is ([`Build`]).
//!
//! It takes no luck from the world, and as there is a cap on what is flown and
//! none on the time it takes, the same world is played the same way twice.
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
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{RollSeed, ShipPoints};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, FightEnd, FightSetup};
use crate::app::atlas::fight::pilots::{self, Hand};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::model::{
    CrewId, CrewMember, CrewName, Mastery, Practice, Ship, Skill, Skills, SystemLevels,
};
use crate::app::atlas::unit::{Health, Spikes};
use crate::app::atlas::world::{Dice, Stream};

/// Fights of a first look at a rig: enough to leave out what never wins.
pub(super) const A_GLANCE: u32 = 10;
/// Fights that the best of a list have been looked at in before one is picked.
pub(super) const A_LOOK: u32 = 30;
/// Fights that prove one ship.
pub(super) const A_PROOF: u32 = 40;
/// How many of a list that is, and how many new ones a list has a glance at each
/// time it is asked about: the others are for the next time, so that no list uses
/// up the day.
const BEST: usize = 3;
/// Looks at a ship whose rack is not full go by so many spikes at a time, rounded
/// down.
const A_FEW: u8 = 3;
/// Fights of the house in one world with a rig that has no entry, after which it
/// gets one whatever the cap says: it is what the house is betting on.
const A_BET: u32 = 10;

/// How somebody flies who goes by the table. One that is beaten by a hand that
/// only aims may be won against by one that keeps time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Flier {
    Aims,
    Times,
}

impl Flier {
    const ALL: [Flier; 2] = [Flier::Aims, Flier::Times];

    /// `None` for whoever flies what they have and asks nobody.
    pub(super) fn of(hand: Hand) -> Option<Flier> {
        match hand {
            Hand::Careless | Hand::Autopilot => None,
            Hand::Aim => Some(Flier::Aims),
            Hand::Timing => Some(Flier::Times),
        }
    }

    fn hand(self) -> Hand {
        match self {
            Flier::Aims => Hand::Aim,
            Flier::Times => Hand::Timing,
        }
    }
}

/// What fights are flown for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trial {
    /// To find the few of many that are worth more.
    Look,
    /// To find out how good the one is that somebody means to go with.
    Proof,
}

impl Trial {
    const ALL: [Trial; 2] = [Trial::Look, Trial::Proof];
}

/// What a rig is looked at for: a foe, in one hull and by one hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Case {
    pub flier: Flier,
    pub foe: FoeId,
    pub design: HullId,
}

/// Who asks, for what, and in what ship: its guns and parts are what they ask
/// about, and all the rest of it is as they will bring it.
#[derive(Clone, Copy)]
pub(super) struct Asks<'a> {
    pub day: Day,
    pub flier: Flier,
    pub foe: FoeId,
    pub boat: &'a Ship,
}

impl Asks<'_> {
    pub(super) fn case(&self) -> Case {
        Case {
            flier: self.flier,
            foe: self.foe,
            design: self.boat.design,
        }
    }
}

/// Fights there are to be had of one [`Trial`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Share {
    /// For each hand, so that neither uses up what the other needs.
    pub a_day: u32,
    /// For both.
    pub in_all: u32,
}

/// Fights there are to be had, of each [`Trial`] for itself, so that looks do not
/// use up what proofs need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cap {
    pub looks: Share,
    pub proofs: Share,
}

impl Cap {
    /// A fight was measured at 4 to 6 thousandths of a second, so all of both
    /// kinds take 190 to 290 seconds. Whoever gets ready first does not use up what
    /// the others need: a day has the looks for some 15 to 40 new ships by each hand,
    /// and the proofs for two choices of a hull, each of two ships against all four
    /// voices.
    pub(super) const OF_A_RUN: Cap = Cap {
        looks: Share {
            a_day: 400,
            in_all: 32_000,
        },
        proofs: Share {
            a_day: 640,
            in_all: 16_000,
        },
    };
    /// Nothing is flown, and captains go by the estimate.
    pub(super) const NOTHING: Cap = Cap {
        looks: Share {
            a_day: 0,
            in_all: 0,
        },
        proofs: Share {
            a_day: 0,
            in_all: 0,
        },
    };

    fn of(&self, trial: Trial) -> Share {
        match trial {
            Trial::Look => self.looks,
            Trial::Proof => self.proofs,
        }
    }
}

/// What came of some fights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Score {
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

impl Score {
    const NONE: Score = Score {
        fights: 0,
        won: 0,
        worn: 0,
    };

    fn figure(&self) -> Figure {
        Figure {
            won: self.won * 100 / self.fights,
            worn: self.worn / self.fights,
        }
    }

    /// So many fights more, on from where the luck of this ship was left.
    fn fly(&mut self, ship: &Ship, foe: FoeId, hand: Hand, mut dice: Dice, fights: u32) {
        let lucks = iter::repeat_with(|| RollSeed(dice.next()))
            .skip(self.fights as usize)
            .take(fights as usize);
        for luck in lucks {
            let fight = fly(ship, foe, hand, luck);
            self.fights += 1;
            self.won += u32::from(fight.end == Some(FightEnd::Won));
            let [left, whole] = [fight.foe.hull, fight.foe.hull_max].map(|hull| u32::from(hull.0));
            self.worn += 100 - left * 100 / whole;
        }
    }
}

/// A rig that was looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tried {
    pub case: Case,
    /// As [`plain`] has it.
    pub rig: Rig,
    /// As [`by_the_few`] has them.
    pub spikes: Spikes,
    pub score: Score,
}

/// A ship that was proven.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Proven {
    pub flier: Flier,
    pub foe: FoeId,
    /// As [`brings`] has it.
    pub ship: Ship,
    pub score: Score,
}

/// One of a list, by its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pick {
    pub place: usize,
    pub look: Figure,
}

/// A rig and what it goes at.
type Key = (Case, Rig, Spikes);

/// What somebody of the house has won with. It is worth a look by any other, and by
/// a hand like theirs before anything else.
struct Beaten {
    /// `None` for whoever goes by no table.
    by: Option<Flier>,
    foe: FoeId,
    rig: Rig,
    times: u32,
}

/// What the tables cost, for the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tally {
    pub entries: usize,
    /// Fights of all looks.
    pub fights: u32,
    pub proven: usize,
    /// Fights of all proofs.
    pub proofs: u32,
    pub took: Duration,
    /// Times that somebody asked for the proof of a ship that had one.
    pub known: u32,
    /// Different rigs that somebody asked about when the cap had no look left, and
    /// that have no entry.
    pub unflown: usize,
    /// Rigs that were among the best of a list and never had a whole look.
    pub unsure: usize,
    /// Proofs that somebody asked for and the cap did not have.
    pub unproven: u32,
    /// Choices of a hull that went by the looks, because the proofs for them were
    /// not to be had.
    pub by_looks: u32,
    /// Choices that the estimate had to make, because nothing of them was known.
    pub by_estimate: u32,
}

pub(super) struct Trials {
    cap: Cap,
    pub tried: Vec<Tried>,
    pub proven: Vec<Proven>,
    beaten: Vec<Beaten>,
    /// The last day something was flown on, and the fights of it by [`Trial`] and
    /// [`Flier`].
    today: (Day, [[u32; Flier::ALL.len()]; Trial::ALL.len()]),
    /// By [`Trial`].
    flown: [u32; Trial::ALL.len()],
    took: Duration,
    /// All that somebody asked about and the cap left unflown at first.
    missed: HashSet<Key>,
    /// The entries that were among the best of a list.
    favoured: HashSet<usize>,
    /// Fights of the house in this world with what has no entry.
    bets: HashMap<Key, u32>,
    known: u32,
    unproven: u32,
    by_looks: u32,
    by_estimate: u32,
}

impl Trials {
    pub(super) fn new(cap: Cap) -> Trials {
        Trials {
            cap,
            tried: Vec::new(),
            proven: Vec::new(),
            beaten: Vec::new(),
            today: (Day(0), [[0; Flier::ALL.len()]; Trial::ALL.len()]),
            flown: [0; Trial::ALL.len()],
            took: Duration::ZERO,
            missed: HashSet::new(),
            favoured: HashSet::new(),
            bets: HashMap::new(),
            known: 0,
            unproven: 0,
            by_looks: 0,
            by_estimate: 0,
        }
    }

    pub(super) fn tally(&self) -> Tally {
        let missed = self.missed.iter().filter(|key| self.find(key).is_none());
        let is_unsure = |entry: &&usize| self.tried[**entry].score.fights < A_LOOK;
        Tally {
            entries: self.tried.len(),
            fights: self.tried.iter().map(|one| one.score.fights).sum(),
            proven: self.proven.len(),
            proofs: self.proven.iter().map(|one| one.score.fights).sum(),
            took: self.took,
            known: self.known,
            unflown: missed.count(),
            unsure: self.favoured.iter().filter(is_unsure).count(),
            unproven: self.unproven,
            by_looks: self.by_looks,
            by_estimate: self.by_estimate,
        }
    }

    /// The one in the list that looks best. Of two that are one entry the one that
    /// `costs` less stands for both. `None` when nothing of the list is known.
    pub(super) fn pick(
        &mut self,
        asks: &Asks,
        list: &[Rig],
        costs: impl Fn(&Rig) -> u32,
    ) -> Option<Pick> {
        let (place, entry) = *self.best(asks, list, costs).first()?;
        Some(Pick {
            place,
            look: self.tried[entry].score.figure(),
        })
    }

    /// What the looks at a rig with so many spikes came to, if there were any.
    pub(super) fn look_of(&self, case: Case, rig: &Rig, spikes: Spikes) -> Option<Figure> {
        let entry = self.find(&key(case, rig, spikes))?;
        Some(self.tried[entry].score.figure())
    }

    /// How a rig does in the ship they bring, in fights that have nothing to do
    /// with why it was picked. `None` when that is not known and the cap has none
    /// left.
    pub(super) fn prove(&mut self, asks: &Asks, rig: &Rig) -> Option<Figure> {
        let ship = brings(asks.boat, rig);
        let known = self.proof(asks.flier, asks.foe, &ship);
        if known.is_some() {
            self.known += 1;
            return known;
        }
        if !self.is_left_today(asks.day, Trial::Proof, asks.flier, A_PROOF) {
            self.unproven += 1;
            return None;
        }
        let since = Instant::now();
        let mut score = Score::NONE;
        let dice = luck(Trial::Proof, asks.case(), &plain(rig));
        score.fly(&ship, asks.foe, asks.flier.hand(), dice, A_PROOF);
        self.took += since.elapsed();
        self.take(Trial::Proof, asks.flier, A_PROOF);
        self.proven.push(Proven {
            flier: asks.flier,
            foe: asks.foe,
            ship,
            score,
        });
        Some(score.figure())
    }

    /// What was proven of a ship as good as this one is without the wear, whoever's
    /// it was.
    pub(super) fn proof(&self, flier: Flier, foe: FoeId, ship: &Ship) -> Option<Figure> {
        let rig = Rig {
            guns: ship.guns.clone(),
            parts: ship.parts.clone(),
        };
        let ship = brings(ship, &rig);
        let build = Build::of(&ship);
        let mut proven = self
            .proven
            .iter()
            .filter(|one| one.flier == flier && one.foe == foe && one.ship.design == ship.design);
        let known = proven.find(|one| Build::of(&one.ship) == build)?;
        Some(known.score.figure())
    }

    /// The best few of the list by looks, the best first, by their places in it and
    /// in the table. The first few that have no entry yet have a glance, as far as
    /// the day's share goes, and the best of all have a whole look as long as the run
    /// has any left. What a hand like theirs has won with has its glance whatever is
    /// left: it is the one thing on the list that is known to win. What is left
    /// unflown is passed over: the house goes by what it knows.
    fn best(
        &mut self,
        asks: &Asks,
        list: &[Rig],
        costs: impl Fn(&Rig) -> u32,
    ) -> Vec<(usize, usize)> {
        let mut known: Vec<(usize, usize)> = Vec::new();
        let mut asked = 0;
        for (at, rig) in list.iter().enumerate() {
            let key = key(asks.case(), rig, asks.boat.spikes);
            let entry = match self.find(&key) {
                Some(entry) => entry,
                None if self.has_won(asks, rig) => self.enter(key),
                None if asked == BEST => continue,
                None => {
                    asked += 1;
                    if !self.is_left_today(asks.day, Trial::Look, asks.flier, A_GLANCE) {
                        self.missed.insert(key);
                        continue;
                    }
                    self.enter(key)
                }
            };
            match known.iter_mut().find(|(_, other)| *other == entry) {
                Some((place, _)) => {
                    if costs(&list[at]) < costs(&list[*place]) {
                        *place = at;
                    }
                }
                None => known.push((at, entry)),
            }
        }
        self.sort(&mut known);
        known.truncate(BEST);
        for (_, entry) in &known {
            self.favoured.insert(*entry);
            let is_glance = self.tried[*entry].score.fights < A_LOOK;
            if is_glance && self.is_left(Trial::Look, A_LOOK - A_GLANCE) {
                self.look(*entry, A_LOOK - A_GLANCE);
            }
        }
        self.sort(&mut known);
        known
    }

    /// A hull was picked by the looks, for want of a proof.
    pub(super) fn leave_to_looks(&mut self) {
        self.by_looks += 1;
    }

    /// A choice went to the estimate, whole.
    pub(super) fn leave_to_estimate(&mut self) {
        self.by_estimate += 1;
    }

    /// Every rig that was looked at with as many spikes as they bring.
    pub(super) fn measured(&self, asks: &Asks) -> Vec<Rig> {
        let tried = self.tried.iter().filter(|one| {
            one.case == asks.case()
                && one.spikes == by_the_few(one.case.design, &one.rig, asks.boat.spikes)
        });
        tried.map(|one| one.rig.clone()).collect()
    }

    /// The house has fought with this in the world it is in.
    pub(super) fn note_flown(&mut self, case: Case, rig: &Rig, spikes: Spikes) {
        let key = key(case, rig, spikes);
        if self.find(&key).is_some() {
            return;
        }
        let bets = self.bets.entry(key.clone()).or_default();
        *bets += 1;
        if *bets >= A_BET {
            self.enter(key);
        }
    }

    pub(super) fn begin_world(&mut self) {
        self.bets.clear();
    }

    /// Fly one for the first time.
    fn enter(&mut self, (case, rig, spikes): Key) -> usize {
        self.tried.push(Tried {
            case,
            rig,
            spikes,
            score: Score::NONE,
        });
        let entry = self.tried.len() - 1;
        self.look(entry, A_GLANCE);
        entry
    }

    /// Somebody has won with this, for all to see.
    pub(super) fn note_win(&mut self, by: Option<Flier>, foe: FoeId, rig: &Rig) {
        let rig = plain(rig);
        let known = self
            .beaten
            .iter_mut()
            .find(|one| one.by == by && one.foe == foe && one.rig == rig);
        match known {
            Some(one) => one.times += 1,
            None => self.beaten.push(Beaten {
                by,
                foe,
                rig,
                times: 1,
            }),
        }
    }

    /// What the house has won with against a foe: by a hand like theirs before any
    /// other, and what did it most often first.
    pub(super) fn winners(&self, flier: Flier, foe: FoeId) -> Vec<Rig> {
        let mut won: Vec<&Beaten> = self.beaten.iter().filter(|one| one.foe == foe).collect();
        won.sort_by_key(|one| (one.by != Some(flier), Reverse(one.times)));
        let mut rigs: Vec<Rig> = Vec::new();
        for one in won {
            if !rigs.contains(&one.rig) {
                rigs.push(one.rig.clone());
            }
        }
        rigs
    }

    /// Whether a hand like theirs has won with these guns, in whatever hull and with
    /// whatever parts.
    pub(super) fn has_won(&self, asks: &Asks, rig: &Rig) -> bool {
        let guns = plain(rig).guns;
        let mut beaten = self.beaten.iter();
        beaten.any(|one| one.by == Some(asks.flier) && one.foe == asks.foe && one.rig.guns == guns)
    }

    fn find(&self, (case, rig, spikes): &Key) -> Option<usize> {
        let mut tried = self.tried.iter();
        tried.position(|one| one.case == *case && one.spikes == *spikes && one.rig == *rig)
    }

    /// The best first, and of two as good the one that was asked about first.
    fn sort(&self, known: &mut [(usize, usize)]) {
        known.sort_by_key(|(at, entry)| (Reverse(self.tried[*entry].score.figure()), *at));
    }

    /// Whether this hand may fly so many fights more on a day.
    fn is_left_today(&mut self, day: Day, trial: Trial, flier: Flier, fights: u32) -> bool {
        if self.today.0 != day {
            self.today = (day, [[0; Flier::ALL.len()]; Trial::ALL.len()]);
        }
        let today = self.today.1[trial as usize][flier as usize];
        today + fights <= self.cap.of(trial).a_day && self.is_left(trial, fights)
    }

    /// Whether the run has so many fights more.
    fn is_left(&self, trial: Trial, fights: u32) -> bool {
        self.flown[trial as usize] + fights <= self.cap.of(trial).in_all
    }

    /// So many fights were flown, whether or not they were left to be had.
    fn take(&mut self, trial: Trial, flier: Flier, fights: u32) {
        self.today.1[trial as usize][flier as usize] += fights;
        self.flown[trial as usize] += fights;
    }

    fn look(&mut self, entry: usize, fights: u32) {
        let since = Instant::now();
        let one = &mut self.tried[entry];
        let Case { flier, foe, design } = one.case;
        let ship = finished(design, &one.rig, one.spikes, Practice::ABLE);
        let dice = luck(Trial::Look, one.case, &one.rig);
        one.score.fly(&ship, foe, flier.hand(), dice, fights);
        self.took += since.elapsed();
        self.take(Trial::Look, flier, fights);
    }
}

/// What tells two ships apart that are to be proven, both as [`brings`] has them.
/// Of a crew it is how many they are and how good each is at the post they hold.
/// What else they have practised is left out: it moves with every trip, and each
/// step of it would ask for a proof of its own.
#[derive(PartialEq, Eq)]
struct Build<'a> {
    design: HullId,
    reactor: ShipPoints,
    systems: SystemLevels,
    guns: &'a [GunId],
    parts: &'a [PartId],
    spikes: Spikes,
    crew: Vec<Mastery>,
}

impl Build<'_> {
    fn of(ship: &Ship) -> Build<'_> {
        let posts = POSTS.into_iter().map(Some).chain(iter::repeat(None));
        let crew = ship.crew.iter().zip(posts).map(|(hand, post)| match post {
            Some(post) => hand.skills.practice(post).mastery(),
            // They put out fires and meet whoever comes aboard.
            None => hand.skills.repair.max(hand.skills.fighting).mastery(),
        });
        Build {
            design: ship.design,
            reactor: ship.reactor,
            systems: ship.systems,
            guns: &ship.guns,
            parts: &ship.parts,
            spikes: ship.spikes,
            crew: crew.collect(),
        }
    }
}

fn key(case: Case, rig: &Rig, spikes: Spikes) -> Key {
    let rig = plain(rig);
    let spikes = by_the_few(case.design, &rig, spikes);
    (case, rig, spikes)
}

/// A rig as the tables have it, so that two that fight alike are one entry: the
/// guns in one order, and no part that does nothing there.
fn plain(rig: &Rig) -> Rig {
    let mut rig = rig.clone();
    kit::in_order(&mut rig.guns);
    rig.parts.retain(|part| kit::fights_at_source(*part));
    rig.parts.sort_by_key(|part| *part as usize);
    rig
}

/// The spikes that make a difference: none do to guns that take none.
fn racked(guns: &[GunId], spikes: Spikes) -> Spikes {
    match guns.iter().any(|gun| kit::takes_spikes(*gun)) {
        true => spikes,
        false => Spikes(0),
    }
}

/// The spikes a look goes by: a full rack is one, which is what whoever can pay for
/// it brings.
fn by_the_few(design: HullId, rig: &Rig, spikes: Spikes) -> Spikes {
    let spikes = racked(&rig.guns, spikes);
    match spikes == design.spec().spikes {
        true => spikes,
        false => Spikes(spikes.0 - spikes.0 % A_FEW),
    }
}

/// The luck of a trial's fights, by the rig, the hull and the foe and nothing
/// else: both hands have the same, and a proof has none of a look's.
fn luck(trial: Trial, case: Case, rig: &Rig) -> Dice {
    let guns = rig.guns.iter().map(|gun| *gun as u64);
    let parts = rig.parts.iter().map(|part| *part as u64);
    let Case { foe, design, .. } = case;
    let seed = [trial as u64, foe as u64, design as u64, guns.len() as u64]
        .into_iter()
        .chain(guns)
        .chain(parts)
        .fold(0, |seed, one| Dice::new(seed ^ one, Stream::Fight).next());
    Dice::new(seed, Stream::Fight)
}

/// The ship somebody brings, with this rig in it, mended and healed, and with no
/// names and nothing of what a hand has practised that makes no difference yet.
pub(super) fn brings(boat: &Ship, rig: &Rig) -> Ship {
    let Rig { guns, parts } = plain(rig);
    let spec = boat.design.spec();
    Ship {
        design: boat.design,
        hull: spec.hull,
        reactor: boat.reactor,
        systems: boat.systems,
        spikes: racked(&guns, boat.spikes),
        guns,
        parts,
        crew: at_their_posts(&boat.crew),
        tank: spec.tank,
    }
}

/// The posts of a ship in the order in which a fight fills them
/// (`fight/engine.rs`).
const POSTS: [Skill; 4] = [Skill::Helm, Skill::Guns, Skill::Shields, Skill::Engines];

/// A crew in the order in which a fight puts them to their posts, each as good as
/// they are.
fn at_their_posts(crew: &[CrewMember]) -> Vec<CrewMember> {
    let mut waiting: Vec<&CrewMember> = crew.iter().collect();
    let mut hands: Vec<&CrewMember> = Vec::new();
    for post in POSTS {
        let best = waiting
            .iter()
            .enumerate()
            .max_by_key(|(place, hand)| (hand.skills.practice(post), Reverse(*place)))
            .map(|(place, _)| place);
        if let Some(best) = best {
            hands.push(waiting.remove(best));
        }
    }
    hands.extend(waiting);
    let counts = |practice: Practice| match practice.mastery() {
        Mastery::Green => Practice(0),
        Mastery::Able => Practice::ABLE,
        Mastery::Veteran => Practice::VETERAN,
    };
    (0..)
        .zip(hands)
        .map(|(id, hand)| CrewMember {
            id: CrewId(id),
            name: CrewName(String::new()),
            skills: Skills {
                helm: counts(hand.skills.helm),
                engines: counts(hand.skills.engines),
                shields: counts(hand.skills.shields),
                guns: counts(hand.skills.guns),
                repair: counts(hand.skills.repair),
                fighting: counts(hand.skills.fighting),
            },
            health: Health::FULL,
        })
        .collect()
}

/// A ship with nothing left to build, whole, and in every berth somebody who has
/// practised a trade of their own as much as this.
pub(super) fn finished(design: HullId, rig: &Rig, spikes: Spikes, practice: Practice) -> Ship {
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
        spikes,
    };
    let mut dice = Dice::new(1, Stream::Muster);
    for skill in TRADES.into_iter().take(usize::from(spec.crew_limit)) {
        let hand = stowage::recruit(skill, practice, &mut dice);
        stowage::take_aboard(&mut ship, hand);
    }
    ship
}

/// One fight in calm air.
pub(super) fn fly(ship: &Ship, foe: FoeId, hand: Hand, luck: RollSeed) -> Fight {
    let fight = engine::start(&FightSetup {
        ship: ship.clone(),
        foe,
        condition: None,
        luck,
    });
    pilots::fly(fight, hand)
}
