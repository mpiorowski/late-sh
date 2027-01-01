//! Getting ready for the source. Once the ship is nearly built and the house is
//! near its fix, a captain looks at what is ahead there (`source.rs`) and at all
//! that is on the shelves that day, and moves to the hull that does best against
//! it and buys the guns and parts for it. Which those are is found out in real
//! fights (`trials.rs`). Guns and parts go by the looks. A hull has to be proven as
//! well, in the ship they will bring ([`House::by_tonight`]), and goes by the looks
//! when there is no proof to be had. A voice is left alone for a proof and nothing
//! less. Where no look is known it is for the estimate (`weigh.rs`) to say.

use super::captain::starts;
use super::chronicle::Place;
use super::house::House;
use super::kit::{self, Job, Outfit, Rig};
use super::lists::MadeOf;
use super::source::NEXT_TO_NOTHING;
use super::trials::{Asks, Flier, brings};
use super::ways::dark_ways;
use crate::app::atlas::base::model::{DockOrder, Good, Ware, WareSlot};
use crate::app::atlas::base::{dock, store, stowage};
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::HullSpec;
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::{Fuel, Salvage};
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::bearing::Bearing;
use crate::app::atlas::ship::model::{CrewMember, Item, Practice, Ship, Skill};
use crate::app::atlas::world::{Coord, Dice, HOME, Stream};

/// Levels and power still to buy with which a ship is nearly built.
const NEARLY: u32 = 8;

/// Fights in a hundred more to win that are worth salvage, for a gun or a part
/// against one foe and for a hull against each of all that are ahead. A proof of a
/// ship is right to about as many.
const WORTH_PAYING_FOR: u32 = 10;

/// Something on the shelf of a base that they have not bought today.
pub(super) struct OnShelf {
    pub base: Coord,
    pub slot: WareSlot,
    pub ware: Ware,
}

/// Who says how good a ship is. All that is held against each other goes by the
/// same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Judge {
    /// Fights won in a hundred.
    Trials,
    /// [`Outfit::chance`].
    Estimate,
}

impl Judge {
    /// Whether what stands `then`, with so many foes together, is better than
    /// `now` by enough to pay for.
    fn is_worth_it(self, now: u32, then: u32, foes: u32) -> bool {
        match self {
            Judge::Trials => then > now + WORTH_PAYING_FOR * foes,
            Judge::Estimate => kit::is_clearly_better(now, then),
        }
    }
}

/// The ship they would fight in, and what its judge gives it.
struct Picked {
    rig: Rig,
    score: u32,
}

/// What they would buy for one fight, and what they would go with then.
struct Shopped {
    buys: Vec<Item>,
    picked: Picked,
}

/// What they have, what is for sale, and what they have to pay with.
#[derive(Clone)]
struct Bag {
    owned: Vec<Kept>,
    shelf: Vec<Kept>,
    purse: u32,
}

impl Bag {
    fn all(&self) -> Vec<Kept> {
        [&self.owned[..], &self.shelf[..]].concat()
    }

    /// Off the shelf where it is cheapest.
    fn buy(&mut self, item: Item) {
        let sold = self.shelf.iter().enumerate();
        let (place, _) = sold
            .filter(|(_, kept)| kept.item == item)
            .min_by_key(|(_, kept)| kept.price)
            .expect("it was picked off the shelf");
        let Kept { price, .. } = self.shelf.remove(place);
        self.purse -= price.0;
        self.owned.push(Kept {
            item,
            price: Salvage(0),
        });
    }
}

impl House {
    /// Whether what they buy is for the source: the ship is nearly built, and
    /// the house has its fix or three bearings of four. Whoever does not look
    /// at what is ahead never does.
    pub(super) fn is_getting_ready(&self, player: Place) -> bool {
        let looks_ahead = match self.hand(player) {
            Hand::Careless | Hand::Autopilot => false,
            Hand::Aim | Hand::Timing => true,
        };
        let bearings = self.map.bearings;
        let taken = u32::from(bearings.taken());
        let is_near = bearings.is_fix() || taken * 4 >= u32::from(Bearing::FIX.get()) * 3;
        looks_ahead && is_near && kit::steps_left(&self.players[player].captain.ship) <= NEARLY
    }

    /// The hull for all that is ahead, and then what each fight asks for, the
    /// one they go for today first.
    pub(super) fn get_ready(&mut self, player: Place) {
        if !self.is_getting_ready(player) {
            return;
        }
        let mut jobs = self.ahead(player);
        let today = self.job(player).foes;
        jobs.sort_by_key(|job| job.foes != today);
        let shelves = self.on_shelves(player);
        if let Some(design) = self.pick_hull(player, &jobs, &shelves) {
            self.move_into(player, design);
        }
        for job in &jobs {
            self.buy_for(player, job);
        }
        self.give_up(player);
    }

    fn on_shelves(&self, player: Place) -> Vec<OnShelf> {
        let today = self.now.date_naive();
        let bought = dock::had(&self.players[player].captain, today).bought;
        self.stores()
            .into_iter()
            .filter_map(|base| store::stock(&self.map, base, today))
            .flat_map(|stock| {
                let base = stock.base;
                let slots = (0..).map(WareSlot);
                slots
                    .zip(stock.wares)
                    .map(move |(slot, ware)| OnShelf { base, slot, ware })
            })
            .filter(|one| !bought.contains(&(one.base, one.slot)))
            .collect()
    }

    /// What they have for guns and parts in this hull. What they put by is not
    /// there for them, nor is a hand for every berth that is empty in it, or for
    /// everybody who has to go ashore. `None` when it does not come to that.
    pub(super) fn to_spend(&self, player: Place, design: HullId) -> Option<u32> {
        let captain = &self.players[player].captain;
        let berths = usize::from(design.spec().crew_limit);
        let hands = berths.abs_diff(captain.ship.crew.len()) as u32;
        let kept = self.put_by(player).0 + hands * self.wage();
        captain.bank.0.checked_sub(kept)
    }

    /// Ask the trials, and the estimate for all of it if they know nothing.
    fn settle<T>(&mut self, ask: impl Fn(&mut House, Judge) -> Option<T>) -> T {
        match ask(self, Judge::Trials) {
            Some(said) => said,
            None => {
                self.trials.leave_to_estimate();
                ask(self, Judge::Estimate).expect("the estimate knows every ship")
            }
        }
    }

    /// The ship they will have in this hull once they have shopped: as many of the
    /// crew as it has berths for, somebody they keep a wage for in every berth that
    /// is left, whom they do not know yet, and the rack as full as they can pay for
    /// today, before anything else is bought.
    pub(super) fn by_tonight(&self, player: Place, design: HullId) -> Ship {
        let mut ship = self.players[player].captain.ship.clone();
        ship.design = design;
        ship.spikes = ship.spikes.min(design.spec().spikes);
        while ship.crew.len() > usize::from(design.spec().crew_limit) {
            let id = greenest(&ship.crew).id;
            ship.crew.retain(|hand| hand.id != id);
        }
        let mut dice = Dice::new(1, Stream::Muster);
        while stowage::has_berth(&ship) {
            let hand = stowage::recruit(Skill::Repair, Practice::ABLE, &mut dice);
            stowage::take_aboard(&mut ship, hand);
        }
        self.rack_up(player, HOME, &mut ship);
        ship
    }

    fn asks<'a>(&self, player: Place, boat: &'a Ship, job: &Job) -> Asks<'a> {
        let [foe] = job.foes[..] else {
            unreachable!("a fight at the source is with one foe");
        };
        Asks {
            day: self.day,
            flier: Flier::of(self.hand(player)).expect("whoever gets ready aims at least"),
            foe,
            boat,
        }
    }

    /// The best of what they have for a fight at the source, in the ship as it is
    /// but for the spikes, which are bought once the guns are in
    /// ([`House::fill_rack`]).
    pub(super) fn put_together(&mut self, player: Place, job: &Job) -> Rig {
        let captain = &self.players[player].captain;
        let (mut boat, owned) = (captain.ship.clone(), kit::owned(captain));
        if let Some(at) = self.docked_at(player) {
            self.rack_up(player, at, &mut boat);
        }
        self.settle(|house, judge| {
            let picked = house.pick_rig(player, &boat, &owned, Salvage(0), job, judge);
            picked.map(|picked| picked.rig)
        })
    }

    /// Whether what looks best of all they have is proven to win next to nothing in
    /// this ship. Looks flatter a ship, so one that does not look that bad is not
    /// worth a proof, and with no proof to be had nobody is to say so.
    pub(super) fn is_hopeless(&mut self, player: Place, boat: &Ship, job: &Job) -> bool {
        let owned = kit::owned(&self.players[player].captain);
        let best = self.pick_rig(player, boat, &owned, Salvage(0), job, Judge::Trials);
        let Some(Picked { rig, score }) = best else {
            return false;
        };
        let asks = self.asks(player, boat, job);
        let known = self.trials.proof(asks.flier, asks.foe, &brings(boat, &rig));
        if known.is_none() && score >= NEXT_TO_NOTHING {
            return false;
        }
        let proof = self.trials.prove(&asks, &rig);
        proof.is_some_and(|figure| figure.won < NEXT_TO_NOTHING)
    }

    /// The short list, as far as the purse goes, and all that was looked at already
    /// and can be had. A list is thought out once for as long as nothing it is made
    /// of has changed.
    fn worth_a_look(
        &mut self,
        player: Place,
        asks: &Asks,
        outfit: &Outfit,
        have: &[Kept],
        purse: Salvage,
        job: &Job,
    ) -> Vec<Rig> {
        let winners = self.trials.winners(asks.flier, asks.foe);
        let made_of = MadeOf::new(asks.boat, have, purse, job, winners);
        let lists = &mut self.players[player].lists;
        let mut list = lists.ask(self.day, made_of, |winners| outfit.short_list(winners));
        list.retain(|rig| outfit.price(rig) <= purse.0);
        let measured = self.trials.measured(asks);
        list.extend(measured.iter().filter_map(|rig| outfit.as_it_is(rig)));
        list
    }

    /// The best for a fight at the source in this ship that the purse pays for
    /// out of `have`: what looks best in the trials by a hand like theirs, or the
    /// best by the estimate. `None` if the trials have looked at nothing of it.
    fn pick_rig(
        &mut self,
        player: Place,
        boat: &Ship,
        have: &[Kept],
        purse: Salvage,
        job: &Job,
        judge: Judge,
    ) -> Option<Picked> {
        let outfit = Outfit::new(boat, boat.design, boat.spikes, have, purse, job);
        match judge {
            Judge::Trials => {
                let asks = self.asks(player, boat, job);
                let mut list = self.worth_a_look(player, &asks, &outfit, have, purse, job);
                let costs = |rig: &Rig| outfit.price(rig);
                let pick = self.trials.pick(&asks, &list, costs)?;
                Some(Picked {
                    rig: list.swap_remove(pick.place),
                    score: pick.look.won,
                })
            }
            Judge::Estimate => {
                let rig = outfit.best();
                let score = outfit.chance(&rig);
                Some(Picked { rig, score })
            }
        }
    }

    /// What they would buy for one fight, if it looks better by enough. `None` if
    /// the judge does not know the best of what they have, or nothing of what they
    /// could: a ship nobody has tried is not a bad one. But what a hand like theirs
    /// has won with is taken before one that nobody has tried.
    fn shop_for(
        &mut self,
        player: Place,
        boat: &Ship,
        bag: &Bag,
        job: &Job,
        judge: Judge,
    ) -> Option<Shopped> {
        let (have, purse) = (bag.all(), Salvage(bag.purse));
        let now = self.pick_rig(player, boat, &bag.owned, Salvage(0), job, judge);
        let then = self.pick_rig(player, boat, &have, purse, job, judge)?;
        let kept = match now {
            Some(now) if judge.is_worth_it(now.score, then.score, 1) => None,
            Some(now) => Some(now),
            None => match self
                .trials
                .has_won(&self.asks(player, boat, job), &then.rig)
            {
                true => None,
                false => return None,
            },
        };
        Some(match kept {
            Some(now) => Shopped {
                buys: Vec::new(),
                picked: now,
            },
            None => Shopped {
                buys: kit::missing(&then.rig, &bag.owned),
                picked: then,
            },
        })
    }

    /// How a hull looks against all that is ahead, once they have bought for one
    /// fight after the other out of the one purse, and what they would go at each
    /// with.
    fn fares(
        &mut self,
        player: Place,
        boat: &Ship,
        mut bag: Bag,
        jobs: &[Job],
        judge: Judge,
    ) -> Option<(u32, Vec<Rig>)> {
        let (mut sum, mut rigs) = (0, Vec::new());
        for job in jobs {
            let Shopped { buys, picked } = self.shop_for(player, boat, &bag, job, judge)?;
            for item in buys {
                bag.buy(item);
            }
            sum += picked.score;
            rigs.push(picked.rig);
        }
        Some((sum, rigs))
    }

    /// What this ship is proven to win against all that is ahead, with one of these
    /// against each. `None` if there is no proof to be had of one of them.
    fn proven(&mut self, player: Place, boat: &Ship, jobs: &[Job], rigs: &[Rig]) -> Option<u32> {
        let mut sum = 0;
        for (job, rig) in jobs.iter().zip(rigs) {
            let asks = self.asks(player, boat, job);
            sum += self.trials.prove(&asks, rig)?.won;
        }
        Some(sum)
    }

    /// Another hull, theirs already or for sale, that does better against what is
    /// ahead than the one they fly by enough to move for: the one that looks best,
    /// if it is proven to, or if there is no proof to be had of the two. If that one does not get them to the source and
    /// another does, the best looking of those that do. A hull that the trials do
    /// not know against all of it is passed over, and if they do not know theirs or
    /// no other, the estimate has all of them.
    pub(super) fn pick_hull(
        &mut self,
        player: Place,
        jobs: &[Job],
        shelves: &[OnShelf],
    ) -> Option<HullId> {
        let captain = &self.players[player].captain;
        let now = captain.ship.design;
        let price = |design: HullId| match captain.designs.contains(&design) {
            true => Some(0),
            false => shelves
                .iter()
                .filter(|one| one.ware.good == Good::Design(design))
                .map(|one| one.ware.price.0)
                .min(),
        };
        let bag = |purse: u32| Bag {
            owned: kit::owned(captain),
            shelf: items(shelves),
            purse,
        };
        // With what is left for guns and parts, and whether they get there in it.
        let mut others: Vec<(Ship, Bag, bool)> = HullId::ALL
            .into_iter()
            .filter(|design| *design != now)
            .filter_map(|design| {
                let price = price(design)?;
                let left = self.to_spend(player, design)?.checked_sub(price)?;
                let boat = self.by_tonight(player, design);
                Some((boat, bag(left), self.gets_there(design.spec().tank)))
            })
            .collect();
        let is_stuck = self.knows_source() && !self.gets_there(stowage::tank_size(&captain.ship));
        let is_way_out = is_stuck && others.iter().any(|(_, _, gets_there)| *gets_there);
        others.retain(|(boat, _, gets_there)| match is_way_out {
            true => *gets_there,
            false => {
                let (new, old) = (boat.design.spec(), now.spec());
                !is_outdone(new, old) && (new.tank >= old.tank || *gets_there)
            }
        });
        if others.is_empty() {
            return None;
        }
        let is_now = bag(self.to_spend(player, now).unwrap_or(0));
        let theirs = self.by_tonight(player, now);
        let foes = jobs.len() as u32;
        self.settle(|house, judge| {
            // Their own first: what is left of the day's looks is for that.
            let stay = match is_way_out {
                true => None,
                false => Some(house.fares(player, &theirs, is_now.clone(), jobs, judge)?),
            };
            let mut best: Option<(u32, Vec<Rig>, &Ship)> = None;
            for (boat, bag, _) in &others {
                let then = house.fares(player, boat, bag.clone(), jobs, judge);
                if let Some((then, rigs)) = then
                    && best.as_ref().is_none_or(|(most, _, _)| then > *most)
                {
                    best = Some((then, rigs, boat));
                }
            }
            let (then, rigs, boat) = best?;
            let Some((stands, old)) = stay else {
                return Some(Some(boat.design));
            };
            if !judge.is_worth_it(stands, then, foes) {
                return Some(None);
            }
            let is_worth_it = match judge {
                Judge::Estimate => true,
                Judge::Trials => {
                    let proven = match house.proven(player, &theirs, jobs, &old) {
                        Some(stands) => {
                            let then = house.proven(player, boat, jobs, &rigs);
                            then.map(|then| judge.is_worth_it(stands, then, foes))
                        }
                        None => None,
                    };
                    match proven {
                        Some(is_worth_it) => is_worth_it,
                        None => {
                            house.trials.leave_to_looks();
                            true
                        }
                    }
                }
            };
            Some(is_worth_it.then_some(boat.design))
        })
    }

    /// What somebody who comes aboard asks for at home.
    fn wage(&self) -> u32 {
        let stock = store::stock(&self.map, HOME, self.now.date_naive());
        stock
            .expect("home has a store every day")
            .wares
            .iter()
            .filter(|ware| matches!(ware.good, Good::Crew(_)))
            .map(|ware| ware.price.0)
            .min()
            .expect("somebody always signs on at home")
    }

    /// Whether they would fly to where they think the source is on this tank, by
    /// the rule that every trip goes by: there through the light, and as far back
    /// ([`dark_ways`]).
    fn gets_there(&self, tank: Fuel) -> bool {
        let source = match self.knows_source() {
            true => self.source(),
            false => self.guess,
        };
        let bases = self.bases_from(HOME);
        let ways = dark_ways(&self.map.chart, &bases, &starts(&bases), tank, |at| {
            at == source
        });
        !ways.is_empty()
    }

    pub(super) fn move_into(&mut self, player: Place, design: HullId) {
        let is_theirs = self.players[player].captain.designs.contains(&design);
        if !is_theirs && !self.buy(player, &Good::Design(design)) {
            return;
        }
        let berths = usize::from(design.spec().crew_limit);
        while self.players[player].captain.ship.crew.len() > berths {
            let crew = greenest(&self.players[player].captain.ship.crew).id;
            if !self.dock(player, DockOrder::LetGo { crew }) {
                return;
            }
        }
        self.dock(player, DockOrder::SwitchDesign(design));
        self.dock(player, DockOrder::Refuel);
    }

    /// Buy what is missing for one fight, if it makes the ship better at it by
    /// enough.
    fn buy_for(&mut self, player: Place, job: &Job) {
        let captain = &self.players[player].captain;
        let design = captain.ship.design;
        let shelves = self.on_shelves(player);
        let boat = self.by_tonight(player, design);
        let bag = Bag {
            owned: kit::owned(captain),
            shelf: items(&shelves),
            purse: self.to_spend(player, design).unwrap_or(0),
        };
        let buys = self.settle(|house, judge| {
            let shopped = house.shop_for(player, &boat, &bag, job, judge);
            shopped.map(|shopped| shopped.buys)
        });
        for item in buys {
            self.buy(player, &Good::Item(item));
        }
    }

    /// Buy one where it is cheapest today.
    fn buy(&mut self, player: Place, good: &Good) -> bool {
        let shelves = self.on_shelves(player);
        let cheapest = shelves
            .iter()
            .filter(|one| one.ware.good == *good)
            .min_by_key(|one| one.ware.price);
        let Some(OnShelf { base, slot, .. }) = cheapest else {
            return false;
        };
        self.dock(player, DockOrder::MoveTo { base: *base });
        self.dock(player, DockOrder::Buy { ware: *slot })
    }
}

fn items(shelves: &[OnShelf]) -> Vec<Kept> {
    shelves
        .iter()
        .filter_map(|one| match one.ware.good {
            Good::Item(item) => Some(Kept {
                item,
                price: one.ware.price,
            }),
            Good::Spikes(_) | Good::Crew(_) | Good::Design(_) => None,
        })
        .collect()
}

/// Whether a hull has nothing over another: no more hull, berths, slots or
/// spikes. It is so of the one they fly itself.
fn is_outdone(hull: &HullSpec, by: &HullSpec) -> bool {
    hull.hull <= by.hull
        && hull.crew_limit <= by.crew_limit
        && hull.gun_slots <= by.gun_slots
        && hull.part_slots <= by.part_slots
        && hull.spikes <= by.spikes
}

/// Who goes ashore when a hull has no berth for everybody.
fn greenest(crew: &[CrewMember]) -> &CrewMember {
    let greenest = crew.iter().min_by_key(|hand| practice(hand));
    greenest.expect("there are more than it has berths")
}

/// All that somebody of the crew has done.
fn practice(hand: &CrewMember) -> u32 {
    [
        Skill::Helm,
        Skill::Engines,
        Skill::Shields,
        Skill::Guns,
        Skill::Repair,
        Skill::Fighting,
    ]
    .into_iter()
    .map(|skill| u32::from(hand.skills.practice(skill).0))
    .sum()
}
