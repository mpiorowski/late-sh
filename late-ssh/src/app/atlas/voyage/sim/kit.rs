//! What a captain puts into the slots of a ship, and what of a shelf or a
//! counter is worth having for it. Pure.
//!
//! A careless captain and the autopilot fit the dearest guns they can feed.
//! One who aims or keeps time looks at what is ahead: how many layers it has
//! up, whether it shuts, how often it is not where the shot is
//! (`pilots::shows`). What that comes to is a rule of thumb of a captain's,
//! and not what a fight will be. For the source they look harder, at the whole
//! ship ([`Outfit`]), and whoever gets ready for it has the best few of those
//! flown (`trials.rs`).

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::weigh::{Meeting, waits_outside};
use crate::app::atlas::base::{dock, store};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{GunAction, Hit, HullSpec, Knack, PartEffect, Rank, Tier};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::content::stations::{self, Kept};
use crate::app::atlas::expedition::{Salvage, ShipPoints};
use crate::app::atlas::fight::pilots::{Hand, Shows, shows};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::unit::{HullPoints, Level, Spikes};
use crate::app::atlas::voyage::encounter::{self, Belt};

/// What a ship is fitted out for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Job {
    /// Whatever it may meet: one if it is known, or every plain kind there is
    /// that far out.
    pub foes: Vec<FoeId>,
    /// What has to be aboard for it before anything else, of what they have.
    pub first: Vec<Item>,
}

/// What is in the slots of a ship.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Rig {
    pub guns: Vec<GunId>,
    pub parts: Vec<PartId>,
}

impl Rig {
    fn items(&self) -> impl Iterator<Item = Item> {
        let guns = self.guns.iter().copied().map(Item::Gun);
        guns.chain(self.parts.iter().copied().map(Item::Part))
    }
}

/// Whether they fit out for it by what the whole ship makes of the foe: at the
/// source, and by whoever looks at what is ahead.
pub(super) fn goes_by_chance(hand: Hand, job: &Job) -> bool {
    match hand {
        Hand::Careless | Hand::Autopilot => false,
        Hand::Aim | Hand::Timing => job.foes.iter().all(|foe| foe.spec().tier == Tier::Source),
    }
}

/// The plain kinds of a belt.
pub(super) fn kinds(belt: Belt) -> Vec<FoeId> {
    let tier = match belt {
        Belt::Near => Tier::Near,
        Belt::Mid => Tier::Mid,
        Belt::Far => Tier::Far,
        Belt::Deep => Tier::Deep,
    };
    encounter::foes(tier, Rank::Plain)
}

/// The thing off a station's counter that makes a fair fight of a voice.
pub(super) fn answer(voice: VoiceId) -> Item {
    match voice {
        VoiceId::Hum => Item::Part(PartId::SaltLine),
        VoiceId::Click => Item::Gun(GunId::PatientKnock),
        VoiceId::Whisper => Item::Part(PartId::LeadCurtain),
        VoiceId::Carrier => Item::Part(PartId::FireDoors),
    }
}

/// The voice a thing is the answer to.
pub(super) fn answers(item: Item) -> Option<VoiceId> {
    VoiceId::ALL
        .into_iter()
        .find(|voice| answer(*voice) == item)
}

pub(super) fn is_fitted(ship: &Ship, item: Item) -> bool {
    match item {
        Item::Gun(gun) => ship.guns.contains(&gun),
        Item::Part(part) => ship.parts.contains(&part),
    }
}

/// What they have in no slot: in the locker, and in the hold on a trip.
fn loose(captain: &Captain) -> Vec<Item> {
    let mut loose = captain.locker.clone();
    match &captain.whereabouts {
        Whereabouts::Voyage(voyage) => loose.extend(&voyage.cargo.items),
        Whereabouts::Docked { .. }
        | Whereabouts::Expedition(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => {}
    }
    loose
}

/// All they have, at no price, for whoever picks among that and what is sold.
pub(super) fn owned(captain: &Captain) -> Vec<Kept> {
    let ship = &captain.ship;
    let guns = ship.guns.iter().copied().map(Item::Gun);
    let parts = ship.parts.iter().copied().map(Item::Part);
    loose(captain)
        .into_iter()
        .chain(guns)
        .chain(parts)
        .map(|item| Kept {
            item,
            price: Salvage(0),
        })
        .collect()
}

/// What it costs to have all of `wanted`, each from where it is cheapest.
/// `None` when there are not as many.
fn costs(wanted: &[Item], have: &[Kept]) -> Option<u32> {
    let mut sum = 0;
    for (place, item) in wanted.iter().enumerate() {
        let before = wanted[..place].iter().filter(|other| *other == item);
        let mut prices: Vec<u32> = have
            .iter()
            .filter(|kept| kept.item == *item)
            .map(|kept| kept.price.0)
            .collect();
        prices.sort_unstable();
        sum += prices.get(before.count())?;
    }
    Some(sum)
}

/// Fitted, in the locker or in the hold.
pub(super) fn owns(captain: &Captain, item: Item) -> bool {
    is_fitted(&captain.ship, item) || loose(captain).contains(&item)
}

// Guns.

pub(super) fn guns_among(items: &[Item]) -> Vec<GunId> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Gun(gun) => Some(*gun),
            Item::Part(_) => None,
        })
        .collect()
}

/// A gun the routine does something with by itself: it does not wait for a
/// jammer.
pub(super) fn shoots(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Scatter { .. }
        | GunAction::Spike { .. } => true,
        GunAction::Jammer { .. } | GunAction::Brood { .. } => false,
    }
}

pub(super) fn takes_spikes(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Spike { .. } => true,
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Scatter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Brood { .. } => false,
    }
}

/// How good a set of guns is, by what counts first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rate {
    /// Guns of `Job::first` in it.
    first: usize,
    /// Two before one, because what one gun strips off a shield grows back,
    /// and then two that need no spikes.
    pair: usize,
    steady: usize,
    /// Salvage for whoever goes by the price, and for the others what of the
    /// foes ahead is gone in a while.
    worth: u32,
}

fn rate(set: &[GunId], hand: Hand, job: &Job) -> Rate {
    let steady = set.iter().filter(|gun| !takes_spikes(**gun));
    Rate {
        first: firsts(set, &job.first),
        pair: set.len().min(2),
        steady: steady.count().min(2),
        worth: match hand {
            Hand::Careless | Hand::Autopilot => set
                .iter()
                .filter_map(|gun| store::worth(Item::Gun(*gun)))
                .map(|worth| worth.0)
                .sum(),
            Hand::Aim | Hand::Timing => job.foes.iter().map(|foe| bite(set, shows(*foe))).sum(),
        },
    }
}

/// Whether a signature gun is in it twice: a ship fits one of each.
fn is_doubled(set: &[GunId]) -> bool {
    set.iter().enumerate().any(|(place, gun)| {
        set[..place].contains(gun) && stations::price(Item::Gun(*gun)).is_some()
    })
}

/// Guns of a set that have to be aboard.
fn firsts(set: &[GunId], first: &[Item]) -> usize {
    let first = set.iter().filter(|gun| first.contains(&Item::Gun(**gun)));
    first.count()
}

/// Guns in the one order that makes the same set of them the same list.
pub(super) fn in_order(guns: &mut [GunId]) {
    guns.sort_by_key(|gun| *gun as usize);
}

/// Pairs that the estimate is a poor judge of, so the best with each is put on
/// the short list whatever it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hunch {
    Spikes,
    Jams,
    Hail,
}

impl Hunch {
    const ALL: [Hunch; 3] = [Hunch::Spikes, Hunch::Jams, Hunch::Hail];

    fn is_in(self, set: &[GunId]) -> bool {
        let is_one = |gun: &GunId| match self {
            Hunch::Spikes => takes_spikes(*gun),
            Hunch::Jams => match gun.spec().action {
                GunAction::Jammer { .. } => true,
                GunAction::Pulse { .. }
                | GunAction::Spike { .. }
                | GunAction::Cutter { .. }
                | GunAction::Scatter { .. }
                | GunAction::Brood { .. } => false,
            },
            Hunch::Hail => *gun == GunId::Hail,
        };
        set.len() > 1 && set.iter().any(is_one)
    }
}

/// A set of guns and how good it is.
struct Rated {
    rate: Rate,
    /// Its guns by the places of their kinds, in order, so that no set comes
    /// twice.
    kinds: Vec<usize>,
    guns: Vec<GunId>,
}

/// Leave the first so many of sets in order, and the first of each hunch.
fn shorten(sets: &mut Vec<Rated>, most: usize, hunches: &[Hunch]) {
    let firsts: Vec<usize> = hunches
        .iter()
        .filter_map(|hunch| sets.iter().position(|set| hunch.is_in(&set.guns)))
        .collect();
    let mut places = 0..;
    sets.retain(|_| {
        let place = places.next();
        place.is_some_and(|place| place < most || firsts.contains(&place))
    });
}

/// Whether the guns can be fed and all had out of `have` for the purse.
fn can_be_had(guns: &[GunId], have: &[Kept], purse: u32, power: Level) -> bool {
    let fed: u8 = guns.iter().map(|gun| gun.spec().power.0).sum();
    let items: Vec<Item> = guns.iter().copied().map(Item::Gun).collect();
    fed <= power.0 && !is_doubled(guns) && costs(&items, have).is_some_and(|cost| cost <= purse)
}

/// Sets of guns they go on with when they look for one gun more to add. Every
/// pair is looked at.
const GOES_ON_WITH: usize = 8;

/// The best sets of guns out of `have` that the purse pays for, as many as there
/// are slots for and the gun room feeds, the best first and with those of each
/// hunch. Of two as good, the smaller one comes first. No guns at all are a set
/// too, so there always is one.
fn rated_guns(
    have: &[Kept],
    purse: u32,
    slots: u8,
    power: Level,
    hunches: &[Hunch],
    rate: impl Fn(&[GunId]) -> Rate,
) -> Vec<Rated> {
    let mut kinds: Vec<GunId> = Vec::new();
    for kept in have {
        if let Item::Gun(gun) = kept.item
            && !kinds.contains(&gun)
        {
            kinds.push(gun);
        }
    }
    let rated = |set: Vec<usize>| {
        let guns: Vec<GunId> = set.iter().map(|kind| kinds[*kind]).collect();
        can_be_had(&guns, have, purse, power).then(|| Rated {
            rate: rate(&guns),
            kinds: set,
            guns,
        })
    };
    let mut all = vec![Rated {
        rate: rate(&[]),
        kinds: Vec::new(),
        guns: Vec::new(),
    }];
    let mut sets: Vec<Vec<usize>> = vec![Vec::new()];
    for size in 1..=slots {
        let mut grown: BTreeSet<Vec<usize>> = BTreeSet::new();
        for set in &sets {
            for kind in 0..kinds.len() {
                let mut more = [&set[..], &[kind]].concat();
                more.sort_unstable();
                grown.insert(more);
            }
        }
        let mut grown: Vec<Rated> = grown.into_iter().filter_map(rated).collect();
        grown.sort_by_key(|set| Reverse(set.rate));
        if size > 1 {
            shorten(&mut grown, GOES_ON_WITH, hunches);
        }
        sets = grown.iter().map(|set| set.kinds.clone()).collect();
        all.extend(grown);
    }
    all.sort_by_key(|set| Reverse(set.rate));
    all
}

/// The best guns of all they have, and the parts there is room for.
pub(super) fn rig(captain: &Captain, hand: Hand, job: &Job) -> Rig {
    let (ship, have) = (&captain.ship, owned(captain));
    match goes_by_chance(hand, job) {
        true => with_a_full_rack(ship, &have, job).best(),
        false => Rig {
            guns: everyday_guns(ship, have, hand, job),
            parts: best_parts(ship, &loose(captain), &job.first),
        },
    }
}

/// Out of what they have, by whoever has yet to get ready: they think that they
/// will have all the spikes the ship holds by then.
fn with_a_full_rack<'a>(ship: &'a Ship, have: &'a [Kept], job: &'a Job) -> Outfit<'a> {
    let design = ship.design;
    Outfit::new(ship, design, design.spec().spikes, have, Salvage(0), job)
}

fn everyday_guns(ship: &Ship, mut have: Vec<Kept>, hand: Hand, job: &Job) -> Vec<GunId> {
    have.retain(|kept| match kept.item {
        Item::Gun(gun) => shoots(gun),
        Item::Part(_) => false,
    });
    let slots = ship.design.spec().gun_slots;
    let rate = |set: &[GunId]| rate(set, hand, job);
    let mut sets = rated_guns(&have, 0, slots, ship.systems.guns, &[], rate);
    sets.swap_remove(0).guns
}

/// How a set of what they have rates.
fn best_rate(ship: &Ship, have: Vec<Kept>, hand: Hand, job: &Job) -> Rate {
    match goes_by_chance(hand, job) {
        true => {
            let outfit = with_a_full_rack(ship, &have, job);
            let rig = outfit.best();
            Rate {
                first: firsts(&rig.guns, &job.first),
                pair: 0,
                steady: 0,
                worth: outfit.chance(&rig),
            }
        }
        false => rate(&everyday_guns(ship, have, hand, job), hand, job),
    }
}

/// Whether one gun more makes a better set of the ones they have. Whoever
/// looks at what is ahead does not pay for a little, unless it is one foe that
/// they go at until it is beaten, or there is nothing left to build.
fn is_better_with(captain: &Captain, gun: GunId, hand: Hand, job: &Job) -> bool {
    let ship = &captain.ship;
    let have = owned(captain);
    let one = Kept {
        item: Item::Gun(gun),
        price: Salvage(0),
    };
    let with = best_rate(ship, [&have[..], &[one]].concat(), hand, job);
    let now = best_rate(ship, have, hand, job);
    match hand {
        Hand::Careless | Hand::Autopilot => with > now,
        Hand::Aim | Hand::Timing => {
            let is_another_kind = Rate { worth: 0, ..with } > Rate { worth: 0, ..now };
            let is_worth_a_little = job.foes.len() == 1 || is_built_up(ship);
            let is_enough = is_worth_a_little || with.worth * 4 >= now.worth * 5;
            is_another_kind || (with.worth > now.worth && is_enough)
        }
    }
}

// The source.

/// Whether it is better by enough to pay for: one part in twenty.
pub(super) fn is_clearly_better(now: u32, then: u32) -> bool {
    then * 20 > now * 21
}

/// Sets of guns on a short list for being the best by the estimate, which ranks
/// them poorly, and for having won already.
const BY_ESTIMATE: usize = 8;
const COPIED: usize = 3;
/// How many of the first are on it with other parts as well: those are worth as
/// much as the guns.
const WITH_OTHER_PARTS: usize = 4;

/// What a ship for the source is put together from: this hull, and what the
/// purse pays for out of `have`. A spike gun or a jammer is as good as any other
/// here if the fight says so.
pub(super) struct Outfit<'a> {
    spec: &'static HullSpec,
    /// What the gun room feeds.
    power: Level,
    /// With all that is ahead.
    meetings: Vec<Meeting<'a>>,
    have: &'a [Kept],
    purse: Salvage,
    /// [`Job::first`].
    first: &'a [Item],
}

impl<'a> Outfit<'a> {
    pub(super) fn new(
        ship: &'a Ship,
        design: HullId,
        spikes: Spikes,
        have: &'a [Kept],
        purse: Salvage,
        job: &'a Job,
    ) -> Outfit<'a> {
        let foes = job.foes.iter();
        let meeting = |foe: &FoeId| Meeting::new(ship, design, spikes, *foe);
        Outfit {
            spec: design.spec(),
            power: ship.systems.guns,
            meetings: foes.map(meeting).collect(),
            have,
            purse,
            first: &job.first,
        }
    }

    /// The estimate of how the ship stands with this aboard against all that is
    /// ahead ([`Meeting::chance`]).
    pub(super) fn chance(&self, rig: &Rig) -> u32 {
        self.stands(&rig.guns, &rig.parts)
    }

    fn stands(&self, guns: &[GunId], parts: &[PartId]) -> u32 {
        let each = self.meetings.iter();
        each.map(|meeting| meeting.chance(guns, parts)).sum()
    }

    /// The best by the estimate, guns and parts for each other.
    pub(super) fn best(&self) -> Rig {
        let mut sets = self.sets(&[]);
        // Of sets that stand no chance at all the one with the most guns, and not
        // the smallest: nobody leaves a slot empty for that.
        let if_lost = |set: &Rated| match set.rate.worth {
            0 => set.guns.len(),
            _ => 0,
        };
        sets.sort_by_key(|set| Reverse((set.rate, if_lost(set))));
        self.with_parts(sets.swap_remove(0).guns, &[])
    }

    /// The best by the estimate of all but what has to be aboard; `None` if there
    /// is no such thing.
    fn best_without(&self) -> Option<Rig> {
        if self.first.is_empty() {
            return None;
        }
        let mut have = self.have.to_vec();
        have.retain(|kept| !self.first.contains(&kept.item));
        let outfit = Outfit {
            spec: self.spec,
            power: self.power,
            meetings: self.meetings.clone(),
            have: &have,
            purse: self.purse,
            first: &[],
        };
        Some(outfit.best()).filter(|rig| !rig.guns.is_empty())
    }

    /// The same guns without the part that the estimate makes the most of, and
    /// with what it would have in place of that. `None` if there is nothing to have
    /// there.
    fn with_other_parts(&self, rig: &Rig) -> Option<Rig> {
        let is_first = |part: PartId| self.first.contains(&Item::Part(part));
        let mut parts = rig.parts.iter().copied();
        let best = parts.find(|part| fights_at_source(*part) && !is_first(*part))?;
        let mut have = self.have.to_vec();
        have.retain(|kept| kept.item != Item::Part(best));
        let outfit = Outfit {
            spec: self.spec,
            power: self.power,
            meetings: self.meetings.clone(),
            have: &have,
            purse: self.purse,
            first: self.first,
        };
        let fighting = |rig: &Rig| {
            let parts = rig.parts.iter();
            parts.filter(|part| fights_at_source(**part)).count()
        };
        let other = outfit.with_parts(rig.guns.clone(), &[]);
        Some(other).filter(|other| fighting(other) >= fighting(rig))
    }

    /// What of a rig out of these is still to be paid.
    pub(super) fn price(&self, rig: &Rig) -> u32 {
        let items: Vec<Item> = rig.items().collect();
        costs(&items, self.have).expect("it was put together out of these")
    }

    /// A ship with just these guns, and of the parts that fight just these, if
    /// all of it can be had. What only earns stays in the slots that are left.
    pub(super) fn as_it_is(&self, rig: &Rig) -> Option<Rig> {
        let slots = usize::from(self.spec.part_slots);
        let has_room =
            rig.guns.len() <= usize::from(self.spec.gun_slots) && rig.parts.len() <= slots;
        if !has_room || !can_be_had(&rig.guns, self.have, self.purse.0, self.power) {
            return None;
        }
        let all: Vec<Item> = rig.items().collect();
        costs(&all, self.have).filter(|cost| *cost <= self.purse.0)?;
        let mut parts = rig.parts.clone();
        for kept in self.have {
            if let Item::Part(part) = kept.item
                && kept.price == Salvage(0)
                && !fights_at_source(part)
                && !parts.contains(&part)
            {
                parts.push(part);
            }
        }
        parts.truncate(slots);
        Some(Rig {
            guns: rig.guns.clone(),
            parts,
        })
    }

    /// What is worth a look in real fights: what the house has won with, the
    /// best few by the estimate, the first of them with other parts too, the best
    /// of each hunch, and the best that does
    /// without what has to be aboard: whether it has to be is for them to say.
    pub(super) fn short_list(&self, winners: &[Rig]) -> Vec<Rig> {
        let slots = usize::from(self.spec.gun_slots);
        let copied = winners
            .iter()
            .filter(|rig| {
                rig.guns.len() <= slots
                    && can_be_had(&rig.guns, self.have, self.purse.0, self.power)
            })
            .map(|rig| self.with_parts(rig.guns.clone(), &rig.parts))
            .take(COPIED);
        let mut sets = self.sets(&Hunch::ALL);
        sets.retain(|set| !set.guns.is_empty());
        // Of two that the estimate gives as little, the one with more guns.
        sets.sort_by_key(|set| Reverse((set.rate, set.guns.len())));
        shorten(&mut sets, BY_ESTIMATE, &Hunch::ALL);
        let thought_of: Vec<Rig> = sets
            .into_iter()
            .map(|set| self.with_parts(set.guns, &[]))
            .collect();
        let other_parts: Vec<Rig> = thought_of
            .iter()
            .take(WITH_OTHER_PARTS)
            .filter_map(|rig| self.with_other_parts(rig))
            .collect();
        let thought_of = thought_of.into_iter().chain(other_parts);
        let mut list: Vec<Rig> = Vec::new();
        for mut rig in copied.chain(thought_of).chain(self.best_without()) {
            in_order(&mut rig.guns);
            if !list.contains(&rig) {
                list.push(rig);
            }
        }
        list
    }

    /// Sets of guns, the best first: the guns for no parts, the parts for those,
    /// and the guns for those parts.
    fn sets(&self, hunches: &[Hunch]) -> Vec<Rated> {
        let rated = |parts: &[PartId], hunches: &[Hunch]| {
            let purse = self.left(parts.iter().copied().map(Item::Part).collect());
            let rate = |set: &[GunId]| Rate {
                first: firsts(set, self.first),
                pair: 0,
                steady: 0,
                worth: self.stands(set, parts),
            };
            let slots = self.spec.gun_slots;
            rated_guns(self.have, purse, slots, self.power, hunches, rate)
        };
        let bare = rated(&[], &[]).swap_remove(0).guns;
        let Rig { parts, .. } = self.with_parts(bare, &[]);
        rated(&parts, hunches)
    }

    /// The best parts for these guns: what has to be aboard, then those of
    /// somebody who won with them as far as they can be had, then what the
    /// estimate makes the most of.
    fn with_parts(&self, guns: Vec<GunId>, copied: &[PartId]) -> Rig {
        let purse = self.left(guns.iter().copied().map(Item::Gun).collect());
        let mut first = self.first.to_vec();
        for part in copied.iter().copied().map(Item::Part) {
            let with = [&first[..], &[part]].concat();
            let parts: Vec<Item> = parts_among(&with).into_iter().map(Item::Part).collect();
            if !first.contains(&part) && costs(&parts, self.have).is_some_and(|cost| cost <= purse)
            {
                first = with;
            }
        }
        let chance = |parts: &[PartId]| self.stands(&guns, parts);
        let parts = pick_parts(self.have, purse, self.spec.part_slots, &first, chance);
        Rig { guns, parts }
    }

    /// What is left of the purse.
    fn left(&self, spent: Vec<Item>) -> u32 {
        let cost = costs(&spent, self.have);
        self.purse.0 - cost.expect("it was picked out of these, within the purse")
    }
}

/// What has to be aboard, then one after the other the part that makes the most
/// of the ship, and in what slots are left those they have already: the ones
/// that do something in a fight before the ones that only earn.
fn pick_parts(
    have: &[Kept],
    purse: u32,
    slots: u8,
    first: &[Item],
    chance: impl Fn(&[PartId]) -> u32,
) -> Vec<PartId> {
    let slots = usize::from(slots);
    let mut parts = parts_among(first);
    parts.truncate(slots);
    let mut others: Vec<PartId> = Vec::new();
    for kept in have {
        if let Item::Part(part) = kept.item
            && !parts.contains(&part)
            && !others.contains(&part)
        {
            others.push(part);
        }
    }
    let cost = |parts: &[PartId]| {
        let items: Vec<Item> = parts.iter().copied().map(Item::Part).collect();
        costs(&items, have)
    };
    while parts.len() < slots {
        let now = chance(&parts);
        let best = others
            .iter()
            .filter(|part| !parts.contains(*part))
            .map(|part| [&parts[..], &[*part]].concat())
            .filter(|with| cost(with).is_some_and(|cost| cost <= purse))
            .map(|with| (chance(&with), with))
            .max_by_key(|(then, _)| *then);
        match best {
            Some((then, with)) if then > now => parts = with,
            Some(_) | None => break,
        }
    }
    others.retain(|part| !parts.contains(part) && cost(&[*part]) == Some(0));
    others.sort_by_key(|part| !fights_at_source(*part));
    parts.extend(others);
    parts.truncate(slots);
    parts
}

/// What of a rig they have still to buy.
pub(super) fn missing(rig: &Rig, have: &[Kept]) -> Vec<Item> {
    let mut have: Vec<Item> = have.iter().map(|kept| kept.item).collect();
    let mut wanted: Vec<Item> = rig.items().collect();
    wanted.retain(|item| match have.iter().position(|one| one == item) {
        Some(place) => {
            have.swap_remove(place);
            false
        }
        None => true,
    });
    wanted
}

// A volley, by rule of thumb.

/// Beats of a gun's charge in which a layer of a foe comes back: some 25 of a
/// fight, in which a gun with somebody at it charges half as much again.
const LAYER_BACK: u32 = 38;

/// What a volley does to a foe in a while, in parts of a thousand of its hull,
/// by rule of thumb. All of it waits for the slowest gun, the thinnest shots
/// go first to strip the layers, and what breaks a part counts for half of
/// what comes off the hull. A foe that shuts has all of its layers up again by
/// the time it opens; any other is shot at all the while, and has only those
/// that grew since the volley before. A gun whose shots hang outside a shut
/// shell fires all the while it is shut, and those come down past every layer.
fn bite(guns: &[GunId], foe: Shows) -> u32 {
    let Some(volley) = guns.iter().map(|gun| gun.spec().charge.0).max() else {
        return 0;
    };
    let mut stopped: Vec<u32> = Vec::new();
    let mut through = 0;
    let mut lines = Vec::new();
    for gun in guns {
        let spec = gun.spec();
        let tells = |hit: Hit| worth(hit, spec.knack, foe) * lands(foe) / 100;
        let reaches = |worth: u32| worth * (100 - foe.dodges) / 100;
        match spec.action {
            GunAction::Pulse { shots, hit } | GunAction::Scatter { shots, hit } => {
                let each = reaches(tells(hit));
                if waits_outside(spec.knack) {
                    // As often in a round as it charges while that is shut, and
                    // double if it opens after. Somebody at the guns makes its
                    // charge shorter and the volley's by as much, so that is the
                    // same with nobody there.
                    let double = 1 + u32::from(foe.open > 0);
                    let hit = reaches(worth(hit, spec.knack, foe) * double);
                    let shut = hit * u32::from(shots) * foe.shut;
                    through += shut * volley / (spec.charge.0 * round(foe));
                }
                let times = saved(spec.knack, volley / spec.charge.0);
                stopped.extend((0..u32::from(shots) * times).map(|_| each));
                stopped.extend(turned(spec.knack, foe).map(reaches));
            }
            GunAction::Spike { hit } => {
                // The one thing a shut shell takes only half of.
                let shut = u32::from(hit.hull.0) * foe.shut / round(foe);
                through += reaches(tells(hit) + shut);
            }
            GunAction::Cutter { hit, weakened } => lines.push((tells(hit), weakened)),
            GunAction::Jammer { .. } | GunAction::Brood { .. } => {}
        }
    }
    stopped.sort_unstable();
    // In hundredths of a layer.
    let whole = 100 * u32::from(foe.layers);
    let mut up = match foe.shut > 0 {
        true => whole,
        false => whole.min(100 * volley / LAYER_BACK),
    };
    for worth in stopped {
        let stops = up.min(100);
        up -= stops;
        through += worth * (100 - stops) / 100;
    }
    for (worth, weakened) in lines {
        through += worth * 100_u32.saturating_sub(u32::from(weakened.0) * up / 100) / 100;
    }
    through * 100_000 / volley / u32::from(foe.hull.0)
}

fn round(foe: Shows) -> u32 {
    foe.shut + foe.sound + foe.open
}

/// A hit past every layer: the hull counts double, and a gun that breaks what
/// is behind the doors too breaks that much more.
fn worth(hit: Hit, knack: Knack, foe: Shows) -> u32 {
    let Level(breaks) = hit.room;
    let rooms = match knack {
        Knack::GoesNextDoor => 1 + foe.joined as u32,
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_) => 1,
    };
    let own = match knack {
        Knack::BurnsHull(own) => own,
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::GoesNextDoor => HullPoints(0),
    };
    let hull = hit.hull.0.saturating_sub(own.0);
    2 * u32::from(hull) + u32::from(breaks) * rooms + u32::from(hit.leaves_static.0) / 50
}

/// How much of what it throws tells over a round of the foe's rhythm, in
/// percent: nothing into a shut shell and double into an open one.
fn lands(foe: Shows) -> u32 {
    (foe.sound + 2 * foe.open) * 100 / round(foe)
}

/// Charges in one volley, of `times` it could have had by then.
fn saved(knack: Knack, times: u32) -> u32 {
    match knack {
        Knack::SavesUp { most } => times.clamp(1, u32::from(most)),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => 1,
    }
}

/// The foe's own shot that comes back with one, if it has any that turn.
fn turned(knack: Knack, foe: Shows) -> Option<u32> {
    match knack {
        Knack::TurnsBack => foe.heaviest.map(|hull| 2 * u32::from(hull.0)),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => None,
    }
}

// Parts and the counter.

/// Levels and power there are still to be had for the ship.
pub(super) fn steps_left(ship: &Ship) -> u32 {
    let levels = [
        (ship.systems.guns, System::Guns),
        (ship.systems.shields, System::Shields),
        (ship.systems.engines, System::Engines),
        (ship.systems.scanner, System::Scanner),
        (ship.systems.medbay, System::Medbay),
    ]
    .into_iter()
    .map(|(level, system)| dock::level_cap(system).0 - level.0);
    let power = ShipPoints::CAP.get() - ship.reactor.get();
    levels.chain([power]).map(u32::from).sum()
}

/// Every level and all the power there is.
pub(super) fn is_built_up(ship: &Ship) -> bool {
    steps_left(ship) == 0
}

/// Where a part does anything in a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tells {
    Anywhere,
    /// Where the air is not calm, which it always is at the source.
    InAStorm,
    Nowhere,
}

/// Whether a part does anything in a fight.
pub(super) fn fights(part: PartId) -> bool {
    match tells(part) {
        Tells::Anywhere | Tells::InAStorm => true,
        Tells::Nowhere => false,
    }
}

/// Whether it does in one at the source.
pub(super) fn fights_at_source(part: PartId) -> bool {
    match tells(part) {
        Tells::Anywhere => true,
        Tells::InAStorm | Tells::Nowhere => false,
    }
}

fn tells(part: PartId) -> Tells {
    match part.spec().effect {
        PartEffect::HalvesCondition => Tells::InAStorm,
        PartEffect::FreeScanner(_)
        | PartEffect::SpareLayers(_)
        | PartEffect::FasterGuns(_)
        | PartEffect::FasterDrive(_)
        | PartEffect::SlowerStatic(_)
        | PartEffect::FasterRepair(_)
        | PartEffect::KeepsStaticOut(_)
        | PartEffect::GunsKeepCharge
        | PartEffect::EnginesAtOnce
        | PartEffect::LayersForCrew
        | PartEffect::StopsLines
        | PartEffect::StaticPowers(_)
        | PartEffect::ChokesBoarders(_) => Tells::Anywhere,
        PartEffect::Key
        | PartEffect::CarriesWrecks
        | PartEffect::MoreSalvage(_)
        | PartEffect::SlipsPast(_)
        | PartEffect::BiggerTank(_) => Tells::Nowhere,
    }
}

/// The parts they fly with: what has to be aboard, then what is fitted
/// already, then what lies loose. With nothing left to build, what only earns
/// comes after what fights. Two of a kind do not add up.
pub(super) fn best_parts(ship: &Ship, loose: &[Item], first: &[Item]) -> Vec<PartId> {
    let fitted = ship.parts.iter().copied();
    let mut rest: Vec<PartId> = fitted.chain(parts_among(loose)).collect();
    if is_built_up(ship) {
        rest.sort_by_key(|part| !fights(*part));
    }
    let mut parts: Vec<PartId> = Vec::new();
    for part in parts_among(first).into_iter().chain(rest) {
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts.truncate(usize::from(ship.design.spec().part_slots));
    parts
}

fn parts_among(items: &[Item]) -> Vec<PartId> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Part(part) => Some(*part),
            Item::Gun(_) => None,
        })
        .collect()
}

/// Whether one more thing would be of use beside all they have: a gun that
/// makes a better set, and a part that they would fly with. One that lies in
/// the locker already goes into the slot before it.
pub(super) fn is_of_use(captain: &Captain, item: Item, hand: Hand, job: &Job) -> bool {
    match item {
        Item::Gun(gun) => {
            let by_chance = goes_by_chance(hand, job);
            (by_chance || shoots(gun)) && is_better_with(captain, gun, hand, job)
        }
        Item::Part(part) => {
            let mut with = captain.clone();
            with.locker.push(item);
            !owns(captain, item) && rig(&with, hand, job).parts.contains(&part)
        }
    }
}

/// What they buy off a counter with this much in the bank: something they are
/// after for all they have, and otherwise what is of use, with `put_by` left
/// for a bad day.
pub(super) fn to_buy(
    captain: &Captain,
    keeps: &[Kept],
    after: &[Item],
    put_by: Salvage,
    hand: Hand,
    job: &Job,
) -> Option<Kept> {
    let bank = captain.bank.0;
    let is_new = |kept: &&Kept| !owns(captain, kept.item);
    let wanted = keeps
        .iter()
        .filter(is_new)
        .find(|kept| after.contains(&kept.item) && kept.price.0 <= bank);
    let useful = keeps
        .iter()
        .filter(is_new)
        .find(|kept| kept.price.0 + put_by.0 <= bank && is_of_use(captain, kept.item, hand, job));
    wanted.or(useful).copied()
}
