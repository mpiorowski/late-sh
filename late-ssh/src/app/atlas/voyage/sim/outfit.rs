//! What a captain spends at a base, on the ship and on the house's outposts,
//! and where the house starts the next one.

use std::cmp::Reverse;

use super::captain::{SERVES, is_sound};
use super::chronicle::{Flow, Place, Wrong};
use super::house::{House, wealth};
use super::kit::{self, Job, Rig, guns_among, shoots, takes_spikes};
use super::ways::lit_path;
use crate::app::atlas::base::model::{
    DockOrder, DockRefusal, Good, OutpostLevel, OutpostState, Ware, WareSlot,
};
use crate::app::atlas::base::outpost::{self, Given};
use crate::app::atlas::base::{dock, store, stowage};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::expedition::{Salvage, check_ground};
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::house::model::OutpostOnMap;
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::Captain;
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::unit::Spikes;
use crate::app::atlas::voyage::hunt;
use crate::app::atlas::voyage::model::HelmOrder;
use crate::app::atlas::world::{Coord, Distance, HOME};

/// Dark sectors an outpost must bring nearer for the house to start one.
const WORTH_BUILDING: usize = 12;
/// Days with nothing put into the ship after which it stands still, and again
/// after as many more.
const STANDS_STILL: u32 = 14;
/// What a captain keeps for a bad day: a mend, a tank and a new hand.
pub(super) const PUT_BY: Salvage = Salvage(25);
/// Salvage in the bank with nothing left to buy that is a pile.
const PILE: Salvage = Salvage(200);

impl House {
    /// Do it at the dock if it can be done and paid for.
    pub(super) fn dock(&mut self, player: Place, order: DockOrder) -> bool {
        let today = self.now.date_naive();
        let flow = self.dock_flow(player, order);
        let one = &mut self.players[player];
        let before = wealth(&one.captain);
        let done = dock::act(&mut one.captain, &self.map, order, today);
        let change = wealth(&one.captain) - before;
        if change < 0 && is_for_the_ship(order) && flow != Some(Flow::Spikes) {
            one.built_on = self.day;
        }
        if let Some(flow) = flow {
            self.book(player, flow, change);
        }
        match done {
            Ok(()) => true,
            Err(said) => {
                if is_a_surprise(said) {
                    self.trouble(Some(player), Wrong::DockSaidNo { asked: order, said });
                }
                false
            }
        }
    }

    /// What the salvage an order costs or brings is booked under; `None` for
    /// one that has no price.
    fn dock_flow(&self, player: Place, order: DockOrder) -> Option<Flow> {
        match order {
            DockOrder::Repair => Some(Flow::Repair),
            DockOrder::Refuel => Some(Flow::Refuel),
            DockOrder::SellSpare { .. } => Some(Flow::Sold),
            DockOrder::UpgradeSystem(_) => Some(Flow::Systems),
            DockOrder::UpgradeReactor => Some(Flow::Reactor),
            DockOrder::Buy { ware } => {
                let at = self.docked_at(player)?;
                let stock = store::stock(&self.map, at, self.now.date_naive())?;
                let ware = stock.wares.get(usize::from(ware.0))?;
                Some(match ware.good {
                    Good::Item(Item::Gun(_)) => Flow::Guns,
                    Good::Item(Item::Part(_)) => Flow::Parts,
                    Good::Spikes(_) => Flow::Spikes,
                    Good::Crew(_) => Flow::Crew,
                    Good::Design(_) => Flow::Hulls,
                })
            }
            DockOrder::MoveTo { .. }
            | DockOrder::Heal
            | DockOrder::Fit { .. }
            | DockOrder::TakeOutGun { .. }
            | DockOrder::TakeOutPart { .. }
            | DockOrder::SwitchDesign(_)
            | DockOrder::LetGo { .. } => None,
        }
    }

    /// Mended, fuelled and healthy, at home: it has a store every day, with
    /// crew and guns in it. A mend that costs is bought at a yard if there is
    /// one, where it is half the price. With no road home the ship is made
    /// ready where it is, and flown over the gap.
    ///
    /// Home crews a ship up to two for nothing and however often, so nobody
    /// who gets there ends a day for want of a hand.
    pub(super) fn make_ready(&mut self, player: Place) {
        let is_cut_off = |house: &House, at: Coord| !outpost::can_move(&house.map, at, HOME);
        if let Some(at) = self.docked_at(player)
            && is_cut_off(self, at)
        {
            self.mend(player);
            self.fill_rack(player);
            self.cross_over(player, at);
        }
        let Some(at) = self.docked_at(player) else {
            return;
        };
        if is_cut_off(self, at) {
            return;
        }
        let captain = &self.players[player].captain;
        let costs = dock::had(captain, self.now.date_naive()).free_repair_used
            && captain.ship.hull < captain.ship.design.spec().hull;
        if costs && self.base(player).is_some() {
            let bases = self.bases_from(at);
            let yard = bases
                .outposts()
                .iter()
                .find(|base| outpost::level_at(&self.map, **base) >= Some(OutpostLevel::Yard));
            if let Some(base) = yard {
                self.dock(player, DockOrder::MoveTo { base: *base });
                self.dock(player, DockOrder::Repair);
            }
        }
        self.dock(player, DockOrder::MoveTo { base: HOME });
        self.mend(player);
        self.sign_on(player);
        self.fill_rack(player);
    }

    /// One bundle of spikes after another at the store they are docked at, until
    /// the rack is full, for a ship with a gun aboard that takes them. What a trip
    /// needs stays in the bank.
    pub(super) fn fill_rack(&mut self, player: Place) {
        let ship = &self.players[player].captain.ship;
        let takes_them = ship.guns.iter().any(|gun| takes_spikes(*gun));
        if !takes_them || is_racked(ship) {
            return;
        }
        let Some((ware, _)) = self.docked_at(player).and_then(|at| self.bundle(at)) else {
            return;
        };
        let order = DockOrder::Buy { ware };
        while !is_racked(&self.players[player].captain.ship)
            && self.leaves(player, order, PUT_BY)
            && self.dock(player, order)
        {}
    }

    /// The same for a ship that they only think of: what will be in its rack once
    /// they have filled it at this base out of what is in the bank now.
    pub(super) fn rack_up(&self, player: Place, at: Coord, ship: &mut Ship) {
        if is_racked(ship) {
            return;
        }
        let Some((_, Bundle { spikes, price })) = self.bundle(at) else {
            return;
        };
        let bank = self.players[player].captain.bank;
        let mut left = bank.0.saturating_sub(PUT_BY.0);
        while !is_racked(ship) && left >= price.0 {
            stowage::add_spikes(ship, spikes);
            left -= price.0;
        }
    }

    /// The spikes that a base sells today, if it has a store.
    fn bundle(&self, at: Coord) -> Option<(WareSlot, Bundle)> {
        let stock = store::stock(&self.map, at, self.now.date_naive())?;
        (0..)
            .map(WareSlot)
            .zip(stock.wares)
            .find_map(|(slot, ware)| match ware.good {
                Good::Spikes(spikes) => {
                    let price = ware.price;
                    Some((slot, Bundle { spikes, price }))
                }
                Good::Item(_) | Good::Crew(_) | Good::Design(_) => None,
            })
    }

    /// Whoever comes aboard here for nothing.
    fn sign_on(&mut self, player: Place) {
        let today = self.now.date_naive();
        let Some(stock) = self
            .docked_at(player)
            .and_then(|at| store::stock(&self.map, at, today))
        else {
            return;
        };
        for (slot, ware) in (0..).zip(&stock.wares) {
            let order = DockOrder::Buy {
                ware: WareSlot(slot),
            };
            let captain = &self.players[player].captain;
            if matches!(ware.good, Good::Crew(_))
                && dock::price(captain, &self.map, order, today) == Some(Salvage(0))
            {
                self.dock(player, order);
            }
        }
    }

    fn mend(&mut self, player: Place) {
        for order in [DockOrder::Repair, DockOrder::Refuel, DockOrder::Heal] {
            self.dock(player, order);
        }
    }

    /// Half of what came home to the house, and the rest on whatever the ship
    /// is shortest of, saved up for if it has to be.
    pub(super) fn spend(&mut self, player: Place) {
        self.get_ready(player);
        // What the ship is fitted out for and what is kept by change with what
        // is bought, and not with where the ship is docked: reading them anew
        // for every thing on every shelf is most of a long world's time.
        let mut purse = self.purse(player);
        for base in self.stores() {
            self.dock(player, DockOrder::MoveTo { base });
            self.stock_up(player, &mut purse);
        }
        self.dock(player, DockOrder::MoveTo { base: HOME });
        self.fit(player, &purse.job);
        self.give(player);
        while let Some(order) = self.next_upgrade(player, &purse.job) {
            if !self.has_to_spare(player, order) || !self.dock(player, order) {
                break;
            }
        }
    }

    /// Home, and every yard that home can be reached from.
    pub(super) fn stores(&self) -> Vec<Coord> {
        let bases = self.bases_from(HOME);
        let outposts = bases.outposts().iter().copied();
        let yards =
            outposts.filter(|base| outpost::level_at(&self.map, *base) >= Some(OutpostLevel::Yard));
        std::iter::once(HOME).chain(yards).collect()
    }

    /// Whether what the order costs leaves what they put by.
    fn has_to_spare(&self, player: Place, order: DockOrder) -> bool {
        self.leaves(player, order, self.put_by(player))
    }

    /// Whether what the order costs leaves `put_by` in the bank.
    fn leaves(&self, player: Place, order: DockOrder, put_by: Salvage) -> bool {
        let captain = &self.players[player].captain;
        dock::price(captain, &self.map, order, self.now.date_naive())
            .is_some_and(|price| price.0 + put_by.0 <= captain.bank.0)
    }

    fn purse(&self, player: Place) -> Purse {
        Purse {
            job: self.job(player),
            put_by: self.put_by(player),
            is_ready: self.is_getting_ready(player),
        }
    }
}

/// What a captain shops with: what the ship is fitted out for, what stays in
/// the bank, and whether the hull and the guns for the source have been seen to
/// (`ready.rs`).
struct Purse {
    job: Job,
    put_by: Salvage,
    is_ready: bool,
}

/// Spikes as a store sells them.
struct Bundle {
    spikes: Spikes,
    price: Salvage,
}

fn is_racked(ship: &Ship) -> bool {
    ship.spikes >= ship.design.spec().spikes
}

/// Whether what an order costs makes the ship better, and does not only keep
/// it going.
fn is_for_the_ship(order: DockOrder) -> bool {
    match order {
        DockOrder::Buy { .. } | DockOrder::UpgradeSystem(_) | DockOrder::UpgradeReactor => true,
        DockOrder::MoveTo { .. }
        | DockOrder::Repair
        | DockOrder::Refuel
        | DockOrder::Heal
        | DockOrder::Fit { .. }
        | DockOrder::TakeOutGun { .. }
        | DockOrder::TakeOutPart { .. }
        | DockOrder::SellSpare { .. }
        | DockOrder::SwitchDesign(_)
        | DockOrder::LetGo { .. } => false,
    }
}

/// Whether a player would have expected it to work. What costs too much, is
/// done already or has no room is asked for here all the time, to see.
fn is_a_surprise(said: DockRefusal) -> bool {
    match said {
        DockRefusal::NotDocked
        | DockRefusal::NotABase
        | DockRefusal::NoLitWay
        | DockRefusal::NoStore
        | DockRefusal::LastCrew => true,
        DockRefusal::NothingToDo
        | DockRefusal::NotEnoughSalvage { .. }
        | DockRefusal::NoSuchThing
        | DockRefusal::NoFreeSlot
        | DockRefusal::FittedAlready
        | DockRefusal::BoughtAlready
        | DockRefusal::CrewFull
        | DockRefusal::FullSize
        | DockRefusal::Design => false,
    }
}

// The ship.
impl House {
    /// A gun for an empty slot, crew for an empty berth, a hull that is better
    /// in every way that counts, the first time one is on the shelf here and
    /// in reach of the purse.
    fn stock_up(&mut self, player: Place, purse: &mut Purse) {
        let Some(at) = self.docked_at(player) else {
            return;
        };
        let Some(stock) = store::stock(&self.map, at, self.now.date_naive()) else {
            return;
        };
        // Somebody to fly with before anything to fly with.
        let mut wares: Vec<(&Ware, u8)> = stock.wares.iter().zip(0..).collect();
        wares.sort_by_key(|(ware, _)| !matches!(ware.good, Good::Crew(_)));
        let hand = self.hand(player);
        for (ware, slot) in wares {
            let captain = &self.players[player].captain;
            let order = DockOrder::Buy {
                ware: WareSlot(slot),
            };
            // A hand is what it was put by for.
            let has_it = match ware.good {
                Good::Crew(_) => true,
                Good::Item(_) | Good::Spikes(_) | Good::Design(_) => {
                    self.leaves(player, order, purse.put_by)
                }
            };
            if !has_it || !wants(captain, &ware.good, hand, purse) || !self.dock(player, order) {
                continue;
            }
            if let Good::Design(design) = ware.good {
                self.dock(player, DockOrder::SwitchDesign(design));
            }
            self.fit(player, &purse.job);
            *purse = self.purse(player);
        }
    }

    /// What the ship is fitted out for with nothing in particular ahead: the
    /// source if there is something for them there, and otherwise the kinds of
    /// the belt it is a match for.
    pub(super) fn job(&self, player: Place) -> Job {
        match self.goal(player) {
            Some(facing) => self.job_at_source(player, facing),
            None => Job {
                foes: kit::kinds(hunt::fit(&self.players[player].captain.ship)),
                first: Vec::new(),
            },
        }
    }

    /// The best guns for the job of all they have, the parts there is room for, and
    /// the spikes for those guns. What is of no more use is sold.
    pub(super) fn fit(&mut self, player: Place, job: &Job) {
        let hand = self.hand(player);
        let captain = &self.players[player].captain;
        let is_for_source = self.is_getting_ready(player) && kit::goes_by_chance(hand, job);
        let Rig { guns, parts } = match is_for_source {
            true => self.put_together(player, job),
            false => kit::rig(captain, hand, job),
        };
        while self.dock(player, DockOrder::TakeOutGun { slot: 0 }) {}
        for gun in guns {
            self.fit_in(player, Item::Gun(gun));
        }
        let spare = |house: &House| {
            let fitted = &house.players[player].captain.ship.parts;
            (0..)
                .zip(fitted)
                .find(|(_, part)| !parts.contains(*part))
                .map(|(slot, _)| slot)
        };
        while let Some(slot) = spare(self) {
            if !self.dock(player, DockOrder::TakeOutPart { slot }) {
                break;
            }
        }
        for part in &parts {
            let part = Item::Part(*part);
            if !kit::is_fitted(&self.players[player].captain.ship, part) {
                self.fit_in(player, part);
            }
        }
        while let Some(locker) = self.to_sell(player) {
            if !self.dock(player, DockOrder::SellSpare { locker }) {
                break;
            }
        }
        self.players[player].fitted_for = job.foes.clone();
        self.fill_rack(player);
    }

    fn fit_in(&mut self, player: Place, item: Item) {
        let locker = (0..)
            .zip(&self.players[player].captain.locker)
            .find(|(_, loose)| **loose == item)
            .map(|(place, _)| place)
            .expect("it was picked from the locker");
        self.dock(player, DockOrder::Fit { locker });
    }

    /// Guns the routine is no good with go, and parts with no room for them,
    /// and past a few guns the cheapest. Whoever gets ready for the source keeps
    /// all that may do for one of the voices, and sells what they have too many
    /// of. The answer to a voice never goes.
    fn to_sell(&self, player: Place) -> Option<u8> {
        let captain = &self.players[player].captain;
        let is_ready = self.is_getting_ready(player);
        let useless = |item: &Item| match (is_ready, item) {
            (true, _) => is_too_many(captain, *item),
            (false, Item::Gun(gun)) => !shoots(*gun),
            (false, Item::Part(_)) => true,
        };
        let spares: Vec<(u8, &Item)> = (0..)
            .zip(&captain.locker)
            .filter(|(_, item)| kit::answers(**item).is_none())
            .collect();
        let (place, item) = spares
            .iter()
            .min_by_key(|(_, item)| (!useless(item), store::worth(**item)))?;
        let is_one_more = !is_ready && spares.len() > keeps(self.hand(player));
        (useless(item) || is_one_more).then_some(*place)
    }

    /// The cheapest next step of the ones a fight is won with, and the medbay
    /// once there is none of those left.
    fn next_upgrade(&self, player: Place, job: &Job) -> Option<DockOrder> {
        let captain = &self.players[player].captain;
        let steady = |guns: &[GunId]| guns.iter().filter(|gun| !takes_spikes(**gun)).count();
        // At the source two spike guns can be what they want.
        let is_by_chance = kit::goes_by_chance(self.hand(player), job);
        if !is_by_chance && steady(&captain.ship.guns) < 2 {
            // A second gun that needs no spikes comes before everything: room
            // to feed it if there is one, and the purse kept for it if not.
            let spare = guns_among(&captain.locker);
            let spare: Vec<GunId> = spare.into_iter().filter(|gun| shoots(*gun)).collect();
            return (steady(&spare) > 0).then_some(DockOrder::UpgradeSystem(System::Guns));
        }
        let priced = |order: DockOrder| {
            dock::price(captain, &self.map, order, self.now.date_naive())
                .map(|price| (price, order))
        };
        [
            DockOrder::UpgradeReactor,
            DockOrder::UpgradeSystem(System::Shields),
            DockOrder::UpgradeSystem(System::Guns),
            DockOrder::UpgradeSystem(System::Engines),
            DockOrder::UpgradeSystem(System::Scanner),
        ]
        .into_iter()
        .filter_map(priced)
        .min_by_key(|(price, _)| *price)
        .or_else(|| priced(DockOrder::UpgradeSystem(System::Medbay)))
        .map(|(_, order)| order)
    }

    /// Whether what they earn still buys them something.
    pub(super) fn judge_the_purse(&mut self, player: Place) {
        let one = &self.players[player];
        let bank = one.captain.bank;
        let days = self.day.0 - one.built_on.0;
        if one.is_done {
            return;
        }
        if kit::is_built_up(&one.captain.ship) {
            if bank >= PILE {
                self.players[player].is_done = true;
                self.trouble(Some(player), Wrong::NothingToBuy { bank });
            }
        } else if days > 0 && days.is_multiple_of(STANDS_STILL) {
            self.trouble(Some(player), Wrong::ShipStandsStill { days, bank });
        }
    }
}

/// Whether this captain is better off with it. Whoever gets ready for the source
/// has bought what they want of guns, parts and hulls, and has turned the rest
/// down.
fn wants(captain: &Captain, good: &Good, hand: Hand, purse: &Purse) -> bool {
    let ship = &captain.ship;
    let spec = ship.design.spec();
    match good {
        Good::Item(item) => !purse.is_ready && kit::is_of_use(captain, *item, hand, &purse.job),
        // Those are bought by the rack, for the guns that are fitted
        // ([`House::fill_rack`]).
        Good::Spikes(_) => false,
        Good::Crew(_) => stowage::has_berth(ship),
        Good::Design(design) => {
            let new = design.spec();
            !purse.is_ready && new.hull > spec.hull && new.gun_slots >= spec.gun_slots
        }
    }
}

/// Whether they have more of it than any hull of theirs has a use for: a gun for
/// every slot, one of a part that does something in a fight, and none that only
/// earns.
fn is_too_many(captain: &Captain, item: Item) -> bool {
    let Ship {
        design,
        guns,
        parts,
        ..
    } = &captain.ship;
    let spares = captain
        .locker
        .iter()
        .filter(|other| **other == item)
        .count();
    match item {
        Item::Gun(gun) => {
            let fitted = guns.iter().filter(|other| **other == gun).count();
            let hulls = captain.designs.iter().chain([design]);
            let slots = hulls.map(|design| design.spec().gun_slots).max();
            fitted + spares > usize::from(slots.expect("they fly one"))
        }
        Item::Part(part) => !kit::fights(part) || usize::from(parts.contains(&part)) + spares > 1,
    }
}

/// Guns that lie in the locker for another day: more of them for whoever picks
/// by what is ahead.
fn keeps(hand: Hand) -> usize {
    match hand {
        Hand::Careless | Hand::Autopilot => 3,
        Hand::Aim | Hand::Timing => 6,
    }
}

// The house's outposts.
impl House {
    /// A share for the outpost that rises, or for one that can still grow.
    fn give(&mut self, player: Place) {
        let wants = |rising: bool| {
            self.map
                .outposts
                .iter()
                .find(|outpost| match outpost.state {
                    OutpostState::Rising { .. } | OutpostState::Fallen { .. } => rising,
                    OutpostState::Standing { level, .. } => !rising && level < OutpostLevel::Beacon,
                })
                .map(|outpost| outpost.at)
        };
        let Some(at) = wants(true).or_else(|| wants(false)) else {
            return;
        };
        let put_by = self.put_by(player);
        let one = &mut self.players[player];
        let spare = Salvage(one.captain.bank.0.saturating_sub(put_by.0));
        let share = Salvage((one.record.banked - one.shared) / 2).min(spare);
        one.shared = one.record.banked;
        if share == Salvage(0) {
            return;
        }
        let given = outpost::give(&mut one.captain, &self.map, at, share)
            .expect("it takes what a captain has");
        self.build(player, at, given);
    }

    fn build(&mut self, player: Place, at: Coord, given: Given) {
        self.players[player].record.given += given.taken.0;
        self.book(player, Flow::Outposts, -i64::from(given.taken.0));
        match self.map.outposts.iter_mut().find(|one| one.at == at) {
            Some(outpost) => outpost.state = given.state,
            None => self.map.outposts.push(OutpostOnMap {
                at,
                state: given.state,
            }),
        }
        self.has_played(player);
        self.write(Some(player), given.deeds);
    }

    /// With nothing being built, the last flight of their day is to put the
    /// first salvage into the outpost nearest to where they think the source
    /// is, of those they get to that bring enough dark sectors nearer.
    pub(super) fn found_outpost(&mut self, player: Place) {
        let is_rising = self.map.outposts.iter().any(|outpost| match outpost.state {
            OutpostState::Rising { .. } | OutpostState::Fallen { .. } => true,
            OutpostState::Standing { .. } => false,
        });
        if is_rising || !self.is_open() || self.base(player).is_none() {
            return;
        }
        self.dock(player, DockOrder::Refuel);
        if !self.can_found(player) {
            return;
        }
        for ground in self.grounds() {
            if self.lay_out(player, ground) {
                return;
            }
        }
    }

    fn can_found(&self, player: Place) -> bool {
        let captain = &self.players[player].captain;
        is_sound(&captain.ship) && captain.bank >= outpost::FIRST_STONE
    }

    /// Where an outpost is worth building, the best first.
    fn grounds(&self) -> Vec<Coord> {
        let bases = outpost::bases(&self.map);
        let dark: Vec<(Coord, Distance)> = Coord::all()
            .filter(|at| !self.map.chart.is_lit(*at))
            .map(|at| (at, bases.nearest(at).1))
            .filter(|(_, away)| *away > Distance(3))
            .collect();
        // There is no building where a station stands.
        let stations = self.found_stations();
        let mut grounds: Vec<_> = Coord::all()
            .filter(|at| check_ground(&self.map.chart, &bases, &[], *at).is_ok())
            .filter(|at| !stations.contains(at))
            .map(|ground| {
                let nearer = dark.iter().filter(|(at, now)| {
                    let then = ground.distance(*at);
                    then < *now && then <= SERVES
                });
                (Reverse(ground.distance(self.guess)), nearer.count(), ground)
            })
            .filter(|(_, nearer, _)| *nearer >= WORTH_BUILDING)
            .collect();
        grounds.sort_unstable();
        grounds
            .into_iter()
            .rev()
            .map(|(_, _, ground)| ground)
            .collect()
    }

    /// Fly to `ground` through lit space, start an outpost there and fly back.
    /// Whether it was started.
    fn lay_out(&mut self, player: Place, ground: Coord) -> bool {
        let Some(docked) = self.base(player) else {
            return false;
        };
        let (from, home) = self.bases_from(docked).nearest(ground);
        let Some(path) = lit_path(&self.map.chart, from, ground) else {
            return false;
        };
        // The way back is the autopilot's if it has to be.
        let takes = path.len() + usize::from(home.0.div_ceil(2));
        if usize::from(self.players[player].captain.ship.tank.0) < takes
            || !self.can_found(player)
            || self.helm(player, HelmOrder::Launch { from }).is_none()
        {
            return false;
        }
        let is_there = self.follow(player, &path);
        let one = &mut self.players[player];
        let is_started = is_there
            && match outpost::start(&mut one.captain, &self.map, ground, outpost::FIRST_STONE) {
                Ok(given) => {
                    self.build(player, ground, given);
                    true
                }
                Err(_) => false,
            };
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
        is_started
    }
}
