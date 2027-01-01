//! The atlas played by a rule, a day at a time, through the real rules, so
//! its pace is a number `sim_test.rs` can hold to GAMEPLAY.md, "Pace": when
//! a house of thirty reaches the wall and the source, and what a player who
//! only sends expeditions has against one at the helm. Pure.
//!
//! For the tests of `voyage/` alone. Everything a simulated captain does is
//! an order to `flight::act`, `dock::act` or `outpost::give`, and what comes
//! of it is written to the map as the service would. A fight at the helm is
//! flown by the autopilot, so a house of people is faster than this one.
//!
//! A captain at the helm flies one trip a day: out of the base nearest to
//! what they are after, one dark sector after another while the hull and the
//! tank allow it, and back to a base. They keep away from where a ship like
//! theirs lost. Then the ship goes out on its own overnight if it is fit to,
//! to a lit sector when no dark one is left that they dare. A captain who
//! only sends expeditions does the last part alone. Both give half of what
//! comes home to the outposts and spend the rest on the ship.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use super::encounter::{self, Belt};
use super::hunt::{self, Hunt};
use super::model::{
    Cargo, ChoiceId, Clock, Encounter, ExpeditionEnd, HelmDone, HelmOrder, HelmRefusal, Known,
    Situation, Stakes, Voyage, VoyageEnd, Wreck,
};
use super::{event, expedition, flight, spoils};
use crate::app::atlas::base::model::{DockOrder, Good, OutpostLevel, OutpostState, Ware, WareSlot};
use crate::app::atlas::base::outpost::{self, Given};
use crate::app::atlas::base::{dock, store, stowage};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::GunAction;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Bases, RollSeed, Salvage, check_ground};
use crate::app::atlas::fight::autopilot;
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{Fight, FightEnd};
use crate::app::atlas::house::model::{Deed, HouseMap, OutpostOnMap, OwnedWreck};
use crate::app::atlas::house::{ending, siege, signal};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{Item, Ship};
use crate::app::atlas::unit::{CaptainId, ExpeditionId, SiegeId, WreckId};
use crate::app::atlas::voyage::model::Facing;
use crate::app::atlas::world::{
    Coord, Danger, Dice, Distance, HOME, SiteSlot, Stream, WALL_RADIUS, World, WorldSeed,
};

/// How a simulated captain plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Play {
    /// A trip by hand every day, and an expedition overnight.
    Helm,
    /// Two minutes a day: an expedition and nothing else.
    Send,
}

/// What one captain has done so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Record {
    pub lit: u32,
    pub trips: u32,
    /// Dark sectors met at the helm, whatever came of them.
    pub met: u32,
    pub fights: u32,
    pub won: u32,
    pub wrecks: u32,
    pub hunts: u32,
    pub hunts_won: u32,
    pub sent: u32,
    pub turned_back: u32,
    /// Salvage brought home, and what of it went into outposts and into the
    /// ship.
    pub banked: u32,
    pub given: u32,
    pub built: u32,
}

/// What there was to fight for one captain when they looked in: in belts
/// they had not just lost in, near enough to a base for their tank.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Offer {
    /// The hunts of the day, won or not.
    pub hunts: usize,
    /// Dark sectors with a nest in them.
    pub nests: usize,
    /// Dark sectors in reach, whatever is in them and whether they dare or
    /// not.
    pub dark: usize,
}

/// The house at the end of one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dusk {
    pub near_lit: usize,
    pub deep_lit: usize,
    /// Lit sectors as far from home as the wall or farther.
    pub at_wall: usize,
    pub bases: usize,
    /// A ship has been to the source.
    pub source_known: bool,
    pub sieges_held: u32,
    pub sieges_lost: u32,
    /// By captain, in the order they were given.
    pub records: Vec<Record>,
    /// What each captain at the helm could have flown to that day.
    pub offers: Vec<Offer>,
}

/// The day, counted from 1, that ends with the house at the wall: ten
/// sectors lit there, because one ship that got through is not a house.
pub(super) fn wall_on(days: &[Dusk]) -> Option<usize> {
    first_day(days, |dusk| dusk.at_wall >= 10)
}

/// The day a ship first comes to the source.
pub(super) fn source_on(days: &[Dusk]) -> Option<usize> {
    first_day(days, |dusk| dusk.source_known)
}

fn first_day(days: &[Dusk], is: impl Fn(&Dusk) -> bool) -> Option<usize> {
    days.iter().position(is).map(|day| day + 1)
}

struct Player {
    me: CaptainId,
    play: Play,
    captain: Captain,
    /// Their last loss in each belt, for as long as it keeps them away.
    burnt: [Option<Loss>; BELTS.len()],
    /// The hunts of the day they have been to.
    tried: Vec<Coord>,
    /// The last hunt they lost in each belt.
    shaken: [Option<Loss>; BELTS.len()],
    record: Record,
    /// What of `Record::banked` the house has had its share of.
    shared: u32,
}

/// A fight lost, or an expedition turned back.
#[derive(Clone, Copy)]
struct Loss {
    strength: u32,
    on: DateTime<Utc>,
}

struct House {
    map: HouseMap,
    players: Vec<Player>,
    dice: Dice,
    now: DateTime<Utc>,
    /// By sector, the strongest ship that lost there.
    lost_with: Vec<u32>,
    ids: u128,
    guess: Coord,
    dusk: Dusk,
}

/// Play `plays` on the world of `seed` for `days`, a [`Dusk`] each.
pub(super) fn play(plays: &[Play], seed: WorldSeed, days: usize) -> Vec<Dusk> {
    let world = World::new(seed);
    let now = DateTime::<Utc>::UNIX_EPOCH;
    let players: Vec<Player> = plays
        .iter()
        .zip(1..)
        .map(|(play, n)| {
            let me = CaptainId(Uuid::from_u128(n));
            Player {
                me,
                play: *play,
                captain: dock::new_captain(&world, me, now.date_naive()),
                burnt: [None; BELTS.len()],
                tried: Vec::new(),
                shaken: [None; BELTS.len()],
                record: Record::default(),
                shared: 0,
            }
        })
        .collect();
    let mut house = House {
        map: ending::open(world, plays.len() as u32),
        dusk: Dusk {
            near_lit: 0,
            deep_lit: 0,
            at_wall: 0,
            bases: 1,
            source_known: false,
            sieges_held: 0,
            sieges_lost: 0,
            records: Vec::new(),
            offers: Vec::new(),
        },
        players,
        dice: Dice::new(seed.0, Stream::Voyage),
        now,
        lost_with: vec![0; Coord::all().count()],
        ids: 0,
        guess: HOME,
    };
    (0..days).map(|day| house.day(day)).collect()
}

/// A sector somebody could go to: how many jumps, and the way there.
struct Way {
    to: Coord,
    path: Vec<Coord>,
}

impl House {
    fn day(&mut self, day: usize) -> Dusk {
        // Everybody looks in at noon, the first one another one every day.
        self.now = DateTime::<Utc>::UNIX_EPOCH + TimeDelta::days(day as i64) + TimeDelta::hours(12);
        self.clockwork();
        self.guess = self.guess();
        self.found_outpost();
        self.dusk.offers.clear();
        let crew = self.players.len();
        for turn in 0..crew {
            self.look_in((turn + day) % crew);
        }
        self.dusk.bases = 1 + outpost::bases(&self.map).outposts().len();
        self.dusk.records = self.players.iter().map(|player| player.record).collect();
        self.dusk.clone()
    }

    fn id(&mut self) -> Uuid {
        self.ids += 1;
        Uuid::from_u128(self.ids)
    }

    fn luck(&mut self) -> RollSeed {
        RollSeed(self.dice.next())
    }

    fn clock(&self) -> Clock {
        Clock {
            now: self.now,
            hour: Duration::from_secs(3600),
        }
    }

    /// A day of what the service does by the clock.
    fn clockwork(&mut self) {
        let active = self.players.len() as u32;
        let mut now = self.now - TimeDelta::days(1);
        while now < self.now {
            now += siege::MOMENT;
            let luck = self.luck();
            let id = SiegeId(self.id());
            if let Some((siege, _)) = siege::due(&self.map, id, active, now, luck) {
                self.map.sieges.push(siege);
            }
            self.end_sieges(now);
        }
        let (signal, _) = signal::settle(&self.map.signal, active, self.now);
        self.map.signal = signal;
    }

    fn end_sieges(&mut self, now: DateTime<Utc>) {
        let clock = Clock {
            now,
            ..self.clock()
        };
        for siege in std::mem::take(&mut self.map.sieges) {
            let standing = self
                .map
                .outposts
                .iter_mut()
                .find(|outpost| outpost.at == siege.at)
                .expect("a siege is of an outpost");
            let Some(verdict) = siege::verdict(&siege, standing.state, now) else {
                self.map.sieges.push(siege);
                continue;
            };
            standing.state = verdict.outpost;
            match standing.state {
                OutpostState::Fallen { .. } => self.dusk.sieges_lost += 1,
                OutpostState::Rising { .. } | OutpostState::Standing { .. } => {
                    self.dusk.sieges_held += 1;
                }
            }
            for player in &mut self.players {
                if siege.won_by.contains(&player.me) {
                    let bank = &mut player.captain.bank;
                    *bank = Salvage(bank.0 + verdict.pay.0);
                }
                if !outpost::is_base(&self.map, siege.at) {
                    flight::base_fell(&mut player.captain, &self.map, siege.at, clock);
                }
            }
        }
    }

    /// One captain's day.
    fn look_in(&mut self, player: usize) {
        self.bring_in(player);
        if self.docked_at(player).is_none() {
            return;
        }
        self.make_ready(player);
        self.players[player].tried.clear();
        self.spend(player);
        match self.players[player].play {
            Play::Helm => {
                let offer = self.offer(player);
                self.dusk.offers.push(offer);
                self.defend(player);
                self.hunt(player);
                self.bring_in(player);
                self.make_ready(player);
                self.trip(player);
                self.bring_in(player);
            }
            Play::Send => {}
        }
        self.send_out(player);
    }

    fn docked_at(&self, player: usize) -> Option<Coord> {
        match self.players[player].captain.whereabouts {
            Whereabouts::Docked { at } => Some(at),
            Whereabouts::Voyage(_)
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_) => None,
        }
    }

    /// Land what has come home since they last looked.
    fn bring_in(&mut self, player: usize) {
        let one = &mut self.players[player];
        let bank = one.captain.bank;
        let landed = expedition::land(&mut one.captain, one.me, &self.map, self.now);
        let ended = flight::come_home(&mut one.captain, self.now);
        one.record.banked += one.captain.bank.0 - bank.0;
        if let Some((report, deeds)) = landed {
            match report.end {
                ExpeditionEnd::TurnedBack { .. } => {
                    one.record.turned_back += 1;
                    self.learn(player, report.flown.target);
                }
                ExpeditionEnd::Won { .. }
                | ExpeditionEnd::Event { .. }
                | ExpeditionEnd::Still
                | ExpeditionEnd::AlreadyLit => {}
            }
            self.write(player, deeds);
        }
        if let Some(VoyageEnd::Docked { .. }) = ended {
            let at = &mut self.players[player].captain.whereabouts;
            if let Whereabouts::Docked { at } = at {
                *at = outpost::shelter(&self.map, *at);
            }
        }
    }

    /// A captain who lost somewhere keeps to other belts for a while, or
    /// until the ship is clearly stronger, and the whole house keeps away
    /// from that very sector without a stronger ship.
    fn learn(&mut self, player: usize, at: Coord) {
        let on = self.now;
        let one = &mut self.players[player];
        let strength = strength(&one.captain.ship);
        one.burnt[encounter::belt(at) as usize] = Some(Loss { strength, on });
        // Everybody wants to see the source for themselves.
        if !self.map.world.is_source(at) {
            let lost = &mut self.lost_with[at.index()];
            *lost = (*lost).max(strength);
        }
    }

    /// A dark sector they would go into with the ship as it is.
    fn dares(&self, player: usize, at: Coord) -> bool {
        let ship = &self.players[player].captain.ship;
        let beat_others = match self.lost_with[at.index()] {
            0 => true,
            lost => strength(ship) >= lost + STRONGER_BY,
        };
        beat_others && (is_strong(ship) || self.shown(at) != Danger::Storm)
    }

    /// Do it at the dock if it can be done and paid for.
    fn dock(&mut self, player: usize, order: DockOrder) -> bool {
        let one = &mut self.players[player];
        let bank = one.captain.bank;
        let done = dock::act(&mut one.captain, &self.map, order, self.now.date_naive()).is_ok();
        one.record.built += bank.0.saturating_sub(one.captain.bank.0);
        done
    }

    fn make_ready(&mut self, player: usize) {
        // Home has a store every day, with crew and guns in it.
        self.dock(player, DockOrder::MoveTo { base: HOME });
        for order in [DockOrder::Repair, DockOrder::Refuel, DockOrder::Heal] {
            self.dock(player, order);
        }
    }

    /// Half of what came home to the house, and the rest on whatever
    /// the ship is shortest of, saved up for if it has to be.
    fn spend(&mut self, player: usize) {
        self.stock_up(player);
        self.fit(player);
        self.give(player);
        while let Some(order) = self.next_upgrade(player) {
            if !self.dock(player, order) {
                break;
            }
        }
    }

    /// A gun for an empty slot, crew for an empty berth, a hull that is
    /// better in every way that counts, the first time one is on the shelf
    /// and in reach of the purse.
    fn stock_up(&mut self, player: usize) {
        let Some(at) = self.docked_at(player) else {
            return;
        };
        let Some(stock) = store::stock(&self.map, at, self.now.date_naive()) else {
            return;
        };
        // Somebody to fly with before anything to fly with.
        let mut wares: Vec<(&Ware, u8)> = stock.wares.iter().zip(0..).collect();
        wares.sort_by_key(|(ware, _)| !matches!(ware.good, Good::Crew(_)));
        for (ware, slot) in wares {
            let ship = &self.players[player].captain.ship;
            let spec = ship.design.spec();
            let (wanted, design) = match &ware.good {
                Good::Item(Item::Gun(gun)) => {
                    let mut guns = ship.guns.clone();
                    let now = best_guns(ship, &guns);
                    guns.push(*gun);
                    (best_guns(ship, &guns) != now, None)
                }
                Good::Item(Item::Part(_)) => {
                    (ship.parts.len() < usize::from(spec.part_slots), None)
                }
                Good::Spikes(_) => (
                    ship.guns.iter().any(|gun| takes_spikes(*gun))
                        && ship.spikes.0 * 2 < spec.spikes.0,
                    None,
                ),
                Good::Crew(_) => (stowage::has_berth(ship), None),
                Good::Design(design) => {
                    let new = design.spec();
                    (
                        new.hull > spec.hull && new.gun_slots >= spec.gun_slots,
                        Some(*design),
                    )
                }
            };
            if wanted
                && self.dock(
                    player,
                    DockOrder::Buy {
                        ware: WareSlot(slot),
                    },
                )
            {
                if let Some(design) = design {
                    self.dock(player, DockOrder::SwitchDesign(design));
                }
                self.fit(player);
            }
        }
    }

    /// The best guns the gun room can feed, and whatever parts there is
    /// room for. The rest is sold.
    fn fit(&mut self, player: usize) {
        while self.dock(player, DockOrder::TakeOutGun { slot: 0 }) {}
        let captain = &self.players[player].captain;
        for gun in best_guns(&captain.ship, &guns_among(&captain.locker)) {
            let locker = (0..)
                .zip(&self.players[player].captain.locker)
                .find(|(_, item)| **item == Item::Gun(gun))
                .map(|(place, _)| place)
                .expect("it was picked from the locker");
            self.dock(player, DockOrder::Fit { locker });
        }
        let parts = |house: &House| {
            (0..)
                .zip(&house.players[player].captain.locker)
                .find(|(_, item)| matches!(item, Item::Part(_)))
                .map(|(place, _)| place)
        };
        while let Some(locker) = parts(self) {
            if !self.dock(player, DockOrder::Fit { locker }) {
                break;
            }
        }
        // Guns the autopilot is no good with go, and past a few the
        // cheapest of whatever is left.
        while let Some(locker) = self.to_sell(player) {
            if !self.dock(player, DockOrder::SellSpare { locker }) {
                break;
            }
        }
    }

    fn to_sell(&self, player: usize) -> Option<u8> {
        let locker = &self.players[player].captain.locker;
        let useless = |item: &Item| match item {
            Item::Gun(gun) => !shoots(*gun),
            Item::Part(_) => true,
        };
        let (place, item) = (0..)
            .zip(locker)
            .min_by_key(|(_, item)| (!useless(item), store::worth(**item)))?;
        (useless(item) || locker.len() > 3).then_some(place)
    }

    /// The cheapest next step of the ones a fight is won with.
    fn next_upgrade(&self, player: usize) -> Option<DockOrder> {
        let captain = &self.players[player].captain;
        let steady = |guns: &[GunId]| guns.iter().filter(|gun| !takes_spikes(**gun)).count();
        if steady(&captain.ship.guns) < 2 {
            // A second gun that needs no spikes comes before everything: room
            // to feed it if there is one, and the purse kept for it if not.
            let spare = guns_among(&captain.locker);
            let spare: Vec<GunId> = spare.into_iter().filter(|gun| shoots(*gun)).collect();
            return (steady(&spare) > 0).then_some(DockOrder::UpgradeSystem(System::Guns));
        }
        [
            DockOrder::UpgradeReactor,
            DockOrder::UpgradeSystem(System::Shields),
            DockOrder::UpgradeSystem(System::Guns),
            DockOrder::UpgradeSystem(System::Engines),
            DockOrder::UpgradeSystem(System::Scanner),
        ]
        .into_iter()
        .filter_map(|order| {
            dock::price(captain, &self.map, order, self.now.date_naive())
                .map(|price| (price, order))
        })
        .min_by_key(|(price, _)| *price)
        .map(|(_, order)| order)
    }

    /// A share for the outpost that rises, or for one that can still grow.
    fn give(&mut self, player: usize) {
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
        let one = &mut self.players[player];
        let share = Salvage((one.record.banked - one.shared) / 2);
        one.shared = one.record.banked;
        if let Ok(given) = outpost::give(&mut one.captain, &self.map, at, share) {
            self.build(player, at, given);
        }
    }

    fn build(&mut self, player: usize, at: Coord, given: Given) {
        self.players[player].record.given += given.taken.0;
        match self.map.outposts.iter_mut().find(|one| one.at == at) {
            Some(outpost) => outpost.state = given.state,
            None => self.map.outposts.push(OutpostOnMap {
                at,
                state: given.state,
            }),
        }
    }

    /// With nothing being built, whoever can flies out and puts the first
    /// salvage into the outpost nearest to where they think the source is, of
    /// those somebody gets to that bring enough dark sectors nearer.
    fn found_outpost(&mut self) {
        let building: Vec<Coord> = self
            .map
            .outposts
            .iter()
            .filter(|outpost| match outpost.state {
                OutpostState::Rising { .. } | OutpostState::Fallen { .. } => true,
                OutpostState::Standing { .. } => false,
            })
            .map(|outpost| outpost.at)
            .collect();
        if !building.is_empty() {
            return;
        }
        let bases = outpost::bases(&self.map);
        let dark: Vec<(Coord, Distance)> = Coord::all()
            .filter(|at| !self.map.chart.is_lit(*at))
            .map(|at| (at, bases.nearest(at).1))
            .filter(|(_, away)| *away > Distance(3))
            .collect();
        let mut grounds: Vec<_> = Coord::all()
            .filter(|at| check_ground(&self.map.chart, &bases, &building, *at).is_ok())
            .map(|ground| {
                let nearer = dark
                    .iter()
                    .filter(|(at, now)| {
                        let then = ground.distance(*at);
                        then < *now && then <= OUTPOST_SERVES
                    })
                    .count();
                (Reverse(ground.distance(self.guess)), nearer, ground)
            })
            .filter(|(_, nearer, _)| *nearer >= WORTH_BUILDING)
            .collect();
        grounds.sort_unstable();
        for (_, _, ground) in grounds.into_iter().rev() {
            for player in 0..self.players.len() {
                if self.lay_out(player, ground) {
                    return;
                }
            }
        }
    }

    /// Fly to `ground` through lit space, start an outpost there and fly
    /// back. Whether it was started.
    fn lay_out(&mut self, player: usize, ground: Coord) -> bool {
        let Some(docked) = self.docked_at(player) else {
            return false;
        };
        let (from, home) = self.bases_from(docked).nearest(ground);
        let Some(path) = self.lit_path(from, ground) else {
            return false;
        };
        self.dock(player, DockOrder::Refuel);
        let captain = &self.players[player].captain;
        if captain.bank < outpost::FIRST_STONE
            // The way back is the autopilot's if it has to be.
            || usize::from(captain.ship.tank.0) < path.len() + usize::from(home.0.div_ceil(2))
            || self.helm(player, HelmOrder::Launch { from }).is_err()
        {
            return false;
        }
        self.follow_lit(player, &path);
        let one = &mut self.players[player];
        let started = outpost::start(&mut one.captain, &self.map, ground, outpost::FIRST_STONE);
        let is_started = started.is_ok();
        if let Ok(given) = started {
            self.build(player, ground, given);
        }
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
        is_started
    }

    /// The jumps from `from` to `to` through lit space.
    fn lit_path(&self, from: Coord, to: Coord) -> Option<Vec<Coord>> {
        let mut came: Vec<Option<Coord>> = vec![None; Coord::all().count()];
        came[from.index()] = Some(from);
        let mut open = VecDeque::from([from]);
        while let Some(at) = open.pop_front() {
            if at == to {
                let mut path = Vec::new();
                let mut back = at;
                while back != from {
                    path.push(back);
                    back = came[back.index()]?;
                }
                path.reverse();
                return Some(path);
            }
            for near in at.neighbours().filter(|near| self.map.chart.is_lit(*near)) {
                if came[near.index()].is_none() {
                    came[near.index()] = Some(at);
                    open.push_back(near);
                }
            }
        }
        None
    }

    /// A wave of the siege that is on, if they have not won one.
    fn defend(&mut self, player: usize) {
        let me = self.players[player].me;
        let Some((id, at)) = self
            .map
            .sieges
            .iter()
            .find(|siege| !siege.won_by.contains(&me))
            .map(|siege| (siege.id, siege.at))
        else {
            return;
        };
        if !self.dared(player).contains(&encounter::belt(at)) {
            return;
        }
        self.dock(player, DockOrder::MoveTo { base: at });
        if self.helm(player, HelmOrder::Defend { siege: id }).is_ok() {
            self.fly_fight(player);
            if self.helm(player, HelmOrder::Dock).is_ok() {
                self.make_ready(player);
            }
        }
        self.end_sieges(self.now);
    }

    /// An order at the helm, and what it does to the map.
    fn helm(&mut self, player: usize, order: HelmOrder) -> Result<HelmDone, HelmRefusal> {
        let clock = self.clock();
        let luck = self.luck();
        let one = &mut self.players[player];
        let bank = one.captain.bank;
        let done = flight::act(&mut one.captain, one.me, &self.map, order, clock, luck)?;
        one.record.banked += one.captain.bank.0.saturating_sub(bank.0);
        self.write(player, done.deeds.clone());
        Ok(done)
    }

    /// The trip of the day.
    fn trip(&mut self, player: usize) {
        let Some(docked) = self.docked_at(player) else {
            return;
        };
        let Some((from, target)) = self.pick_trip(player, docked) else {
            return;
        };
        if self.helm(player, HelmOrder::Launch { from }).is_err() {
            return;
        }
        self.players[player].record.trips += 1;
        self.follow(player, &target);
        while let Some(at) = self.free_at(player) {
            match self.next_dark(player, at) {
                Some(way) => self.follow(player, &way),
                None => {
                    self.go_home(player, at);
                    return;
                }
            }
        }
    }

    /// The hunts of the day they dare, for as long as the ship is fit for
    /// more.
    fn hunt(&mut self, player: usize) {
        loop {
            self.bring_in(player);
            if self.docked_at(player).is_none() {
                return;
            }
            self.make_ready(player);
            if !is_sound(&self.players[player].captain.ship) {
                return;
            }
            let Some((from, way)) = self.pick_hunt(player) else {
                return;
            };
            if self.helm(player, HelmOrder::Launch { from }).is_err() {
                return;
            }
            let record = &mut self.players[player].record;
            record.met += 1;
            record.hunts += 1;
            let won = record.won;
            self.follow_lit(player, &way);
            let record = &mut self.players[player].record;
            record.hunts_won += record.won - won;
            if let Some(at) = self.free_at(player) {
                self.go_home(player, at);
            }
        }
    }

    /// The best paid one in a belt they have not just lost in, and the way to
    /// it from the base nearest to it.
    fn pick_hunt(&mut self, player: usize) -> Option<(Coord, Vec<Coord>)> {
        let dared = self.dared(player);
        let one = &self.players[player];
        let shaken = one.shaken;
        let strength = strength(&one.captain.ship);
        let hunt = self
            .hunts(player)
            .into_iter()
            .filter(|hunt| {
                let belt = encounter::belt(hunt.at);
                dared.contains(&belt) && !self.shies(shaken[belt as usize], strength)
            })
            .max_by_key(|hunt| hunt.pays)?;
        self.players[player].tried.push(hunt.at);
        let (from, _) = outpost::bases(&self.map).nearest(hunt.at);
        self.lit_path(from, hunt.at).map(|path| (from, path))
    }

    /// What is left of today's that they have not been to.
    fn hunts(&self, player: usize) -> Vec<Hunt> {
        let one = &self.players[player];
        hunt::today(&self.map, one.me, self.now.date_naive(), &one.captain)
            .into_iter()
            .filter(|hunt| !hunt.done && !one.tried.contains(&hunt.at))
            .collect()
    }

    fn follow_lit(&mut self, player: usize, path: &[Coord]) {
        for to in path {
            if !self.jump(player, *to) {
                return;
            }
        }
    }

    fn offer(&self, player: usize) -> Offer {
        let Some(at) = self.docked_at(player) else {
            return Offer::default();
        };
        let bases = self.bases_from(at);
        let reach = Distance(stowage::tank_size(&self.players[player].captain.ship).0 / 2);
        let dark = self.targets(&bases, reach, |target| !self.map.chart.is_lit(target));
        let dared = self.dared(player);
        let nests = dark
            .iter()
            .filter(|(_, at)| dared.contains(&encounter::belt(*at)) && self.dares(player, *at))
            .filter(
                |(_, at)| match encounter::holds(&self.map.world, *at).encounter {
                    Encounter::Nest(_) => true,
                    Encounter::Event(_) | Encounter::Still | Encounter::OldSignal => false,
                },
            )
            .count();
        // One may be won already, on a trip that left after midnight.
        let one = &self.players[player];
        let hunts = hunt::today(&self.map, one.me, self.now.date_naive(), &one.captain);
        Offer {
            hunts: hunts.len(),
            nests,
            dark: dark.len(),
        }
    }

    /// Where a ship is that is out with nothing going on.
    fn free_at(&self, player: usize) -> Option<Coord> {
        let voyage = self.voyage(player)?;
        match voyage.now {
            Situation::Clear => Some(voyage.at),
            Situation::Event { .. } | Situation::Fight { .. } => None,
        }
    }

    fn voyage(&self, player: usize) -> Option<&Voyage> {
        match &self.players[player].captain.whereabouts {
            Whereabouts::Voyage(voyage) => Some(voyage),
            Whereabouts::Docked { .. }
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_) => None,
        }
    }

    /// Jump along `way`, and deal with whatever is at the end of it.
    fn follow(&mut self, player: usize, way: &Way) {
        self.follow_lit(player, &way.path);
        if self.voyage(player).is_none_or(|voyage| voyage.at != way.to) {
            return;
        }
        self.players[player].record.met += 1;
        self.face_source(player, way.to);
        self.deal(player);
    }

    /// One jump, and the hunt on the way if there is one. Whether the ship
    /// is there and out still.
    fn jump(&mut self, player: usize, to: Coord) -> bool {
        if self.helm(player, HelmOrder::Jump { to }).is_err() {
            return false;
        }
        if self.map.chart.is_lit(to) {
            self.deal(player);
            return self.free_at(player) == Some(to);
        }
        self.voyage(player).is_some()
    }

    /// Whatever is at the end of a jump, until nothing is.
    fn deal(&mut self, player: usize) {
        loop {
            let now = self.voyage(player).map(|voyage| match voyage.now {
                Situation::Clear => None,
                Situation::Event { event } => Some(Some(event)),
                Situation::Fight { .. } => Some(None),
            });
            match now {
                None | Some(None) => return,
                Some(Some(None)) => self.fly_fight(player),
                Some(Some(Some(event))) => {
                    // The first bold thing a sound ship can do.
                    let cargo = self
                        .voyage(player)
                        .map_or(Cargo::EMPTY, |voyage| voyage.cargo.clone());
                    let ship = &self.players[player].captain.ship;
                    let offered = event::choices(event, ship, &cargo);
                    let choice = match is_sound(ship) {
                        true => offered[0],
                        false => ChoiceId::Safe,
                    };
                    self.helm(player, HelmOrder::Choose(choice))
                        .expect("it was offered");
                }
            }
        }
    }

    /// At the source a captain has one fight in them a day.
    fn face_source(&mut self, player: usize, at: Coord) {
        if !self.map.world.is_source(at) {
            return;
        }
        self.dusk.source_known = true;
        let voices = VoiceId::ALL.into_iter().map(Facing::Voice);
        for facing in std::iter::once(Facing::Heart).chain(voices) {
            if self.helm(player, HelmOrder::Face(facing)).is_ok() {
                return;
            }
        }
    }

    /// Fly the fight the ship is in to its end.
    fn fly_fight(&mut self, player: usize) {
        let clock = self.clock();
        let one = &mut self.players[player];
        let Whereabouts::Voyage(voyage) = &mut one.captain.whereabouts else {
            return;
        };
        let Situation::Fight { fight, stakes, .. } = &voyage.now else {
            return;
        };
        let (at, stakes) = (voyage.at, *stakes);
        let fight = fly_out((**fight).clone());
        let done = flight::fight_over(&mut one.captain, one.me, &self.map, &fight, clock)
            .expect("the fight has ended");
        one.record.fights += 1;
        let won = match fight.end.expect("the fight has ended") {
            FightEnd::Won => true,
            FightEnd::Left | FightEnd::FoeLeft => false,
            FightEnd::HullLost | FightEnd::CrewLost => {
                one.record.wrecks += 1;
                false
            }
        };
        one.record.won += u32::from(won);
        if !won {
            match stakes {
                Stakes::Hunt => {
                    let on = self.now;
                    let one = &mut self.players[player];
                    let strength = strength(&one.captain.ship);
                    one.shaken[encounter::belt(at) as usize] = Some(Loss { strength, on });
                }
                Stakes::Nest
                | Stakes::Event { .. }
                | Stakes::Siege { .. }
                | Stakes::Voice { .. }
                | Stakes::Heart => self.learn(player, at),
            }
        }
        self.write(player, done.deeds);
    }

    /// Home and the outposts a ship docked at `at` can be moved to.
    fn bases_from(&self, at: Coord) -> Bases {
        let outposts = outpost::bases(&self.map).outposts().to_vec();
        let near = outposts
            .into_iter()
            .filter(|base| outpost::reaches(&self.map, at, *base))
            .collect();
        Bases::new(near)
    }

    /// The base to leave from and the sector to start with: of the ones they
    /// dare that a full tank reaches and leaves, one in the best tier there
    /// is, picked by luck.
    fn pick_trip(&mut self, player: usize, docked: Coord) -> Option<(Coord, Way)> {
        let bases = self.bases_from(docked);
        let from: Vec<Coord> = std::iter::once(HOME)
            .chain(bases.outposts().iter().copied())
            .collect();
        let dared = self.dared(player);
        let mut open: Vec<(Coord, Way)> = Vec::new();
        for base in from {
            let ways = self.ways(player, base, &bases, &dared);
            open.extend(ways.into_iter().map(|way| (base, way)));
        }
        let first = dared
            .into_iter()
            .find(|belt| open.iter().any(|(_, way)| encounter::belt(way.to) == *belt))?;
        open.retain(|(_, way)| encounter::belt(way.to) == first);
        self.choose(player, open, |(_, way)| way.to)
    }

    /// The belts they look for a sector in, in order: from the one the ship is
    /// a match for inward, then what is farther out, and for one captain in
    /// three from the outside in. Never one they lost in with a ship like the
    /// one they have.
    fn dared(&self, player: usize) -> Vec<Belt> {
        let one = &self.players[player];
        let strength = strength(&one.captain.ship);
        let match_first = hunt::inward(hunt::fit(&one.captain.ship));
        let beyond = BELTS.into_iter().filter(|belt| !match_first.contains(belt));
        let order: Vec<Belt> = match player.is_multiple_of(3) {
            true => hunt::inward(Belt::Deep).to_vec(),
            false => match_first.iter().copied().chain(beyond).collect(),
        };
        order
            .into_iter()
            .filter(|belt| !self.shies(one.burnt[*belt as usize], strength))
            .collect()
    }

    /// Whether a loss still keeps a ship as strong as this out of a belt.
    fn shies(&self, loss: Option<Loss>, strength: u32) -> bool {
        match loss {
            Some(loss) => strength < loss.strength + STRONGER_BY && self.now - loss.on < SHY_FOR,
            None => false,
        }
    }

    /// The next one from where the ship is, if it is fit to go on.
    fn next_dark(&mut self, player: usize, at: Coord) -> Option<Way> {
        let ship = &self.players[player].captain.ship;
        if !is_sound(ship) || self.is_laden(player) {
            return None;
        }
        let bases = outpost::bases(&self.map);
        let mut ways = self.ways(player, at, &bases, &self.dared(player));
        let nearest = ways.iter().map(|way| way.path.len()).min()?;
        ways.retain(|way| way.path.len() <= nearest + 1);
        self.choose(player, ways, |way| way.to)
    }

    fn is_laden(&self, player: usize) -> bool {
        let hold = self.players[player].captain.ship.design.spec().hold;
        self.voyage(player)
            .is_some_and(|voyage| voyage.cargo.salvage.0 * 10 >= hold.salvage.0 * 9)
    }

    /// Of the farthest belt among `open`, one by luck. In the deep two captains
    /// in three go for the one nearest to where they think the source is.
    fn choose<T>(&mut self, player: usize, open: Vec<T>, at: impl Fn(&T) -> Coord) -> Option<T> {
        let belt = |one: &T| encounter::belt(at(one));
        let best = open.iter().map(belt).max()?;
        let loud = !player.is_multiple_of(3) && best == Belt::Deep;
        let mut open: Vec<T> = open.into_iter().filter(|one| belt(one) == best).collect();
        if loud {
            let nearest = open.iter().map(|one| at(one).distance(self.guess)).min();
            open.retain(|one| Some(at(one).distance(self.guess)) == nearest);
        }
        let picked = self.dice.below(open.len() as u64) as usize;
        Some(open.swap_remove(picked))
    }

    /// Where the house thinks the source is: the dark sector of the deep that
    /// the readings it has fit best, the ones close by counting for more.
    /// Everybody looks at the same map.
    fn guess(&self) -> Coord {
        let heard: Vec<(Coord, f64)> = Coord::all()
            .filter(|at| self.map.chart.is_lit(*at))
            .filter_map(|at| {
                let site = self.map.world.sector(at).site(SiteSlot::Main)?;
                Some((at, f64::from(site.signal.get())))
            })
            .collect();
        let misfit = |source: Coord| -> f64 {
            heard
                .iter()
                .map(|(at, signal)| {
                    let away = f64::from(at.distance(source).0);
                    let spread = 1.0 + 0.4 * away;
                    let off = signal - (100.0 - 2.0 * away).max(0.0);
                    (off / spread).powi(2) + 2.0 * spread.ln()
                })
                .sum()
        };
        // As good as there: it is one of the sectors beside that reading.
        let beside = heard
            .iter()
            .filter(|(_, signal)| *signal >= AS_GOOD_AS_THERE)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .and_then(|(at, _)| at.neighbours().find(|near| !self.map.chart.is_lit(*near)));
        if let Some(beside) = beside {
            return beside;
        }
        Coord::all()
            .filter(|at| at.is_deep() && !self.map.chart.is_lit(*at))
            .map(|at| (misfit(at), at))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(HOME, |(_, at)| at)
    }

    /// Every dark sector the ship can jump to through lit space from `from`
    /// and still come back from to a base, among the ones the captain dares.
    fn ways(&self, player: usize, from: Coord, bases: &Bases, dared: &[Belt]) -> Vec<Way> {
        let one = &self.players[player];
        let tank = usize::from(one.captain.ship.tank.0);
        let mut came: Vec<Option<Coord>> = vec![None; Coord::all().count()];
        came[from.index()] = Some(from);
        let mut open = VecDeque::from([(from, 0)]);
        let mut ways = Vec::new();
        while let Some((at, jumps)) = open.pop_front() {
            if jumps + 1 >= tank {
                break;
            }
            for near in at.neighbours() {
                if came[near.index()].is_some() {
                    continue;
                }
                came[near.index()] = Some(at);
                if self.map.chart.is_lit(near) {
                    open.push_back((near, jumps + 1));
                    continue;
                }
                let home = usize::from(bases.nearest(near).1.0);
                if dared.contains(&encounter::belt(near))
                    && jumps + 1 + home <= tank
                    && self.dares(player, near)
                {
                    let mut path = vec![near];
                    let mut back = at;
                    while back != from {
                        path.push(back);
                        back = came[back.index()].expect("it was come to from somewhere");
                    }
                    path.reverse();
                    ways.push(Way { to: near, path });
                }
            }
        }
        ways
    }

    fn shown(&self, at: Coord) -> Danger {
        match encounter::known(&self.map, at) {
            Known::Dark { forecast, .. } => forecast,
            Known::Scouted(_) | Known::Lit { .. } => self.map.world.sector(at).danger,
        }
    }

    /// Back to the nearest base through lit space, or on autopilot when the
    /// tank is too low for that.
    fn go_home(&mut self, player: usize, at: Coord) {
        let bases = outpost::bases(&self.map);
        let (to, _) = bases.nearest(at);
        let mut here = at;
        while here != to {
            let next = here
                .neighbours()
                .filter(|near| self.map.chart.is_lit(*near))
                .min_by_key(|near| near.distance(to));
            let nearer = next.filter(|near| near.distance(to) < here.distance(to));
            let tank = self.players[player].captain.ship.tank.0;
            match nearer {
                Some(near) if tank > here.distance(to).0.saturating_sub(1) => {
                    self.jump(player, near);
                    match self.free_at(player) {
                        Some(at) => here = at,
                        None => return,
                    }
                }
                Some(_) | None => {
                    if self.helm(player, HelmOrder::HandOver).is_err() {
                        self.burn_out(player);
                    }
                    return;
                }
            }
        }
        let _ = self.helm(player, HelmOrder::Dock);
    }

    /// Too little fuel even for the autopilot: on until it is gone and a tow
    /// comes.
    fn burn_out(&mut self, player: usize) {
        while let Some(at) = self.free_at(player) {
            let lit = at.neighbours().find(|near| self.map.chart.is_lit(*near));
            let jumped = lit.map(|to| self.helm(player, HelmOrder::Jump { to }));
            if !matches!(jumped, Some(Ok(_))) {
                return;
            }
        }
    }

    /// The ship goes out alone to a dark sector they dare, no more than a
    /// day away.
    fn send_out(&mut self, player: usize) {
        let Some(at) = self.docked_at(player) else {
            return;
        };
        self.dock(player, DockOrder::Refuel);
        let one = &self.players[player];
        if !is_sound(&one.captain.ship) {
            return;
        }
        let reach = Distance(one.captain.ship.tank.0).min(OUTPOST_SERVES);
        let bases = self.bases_from(at);
        let mut found = None;
        // A captain who only sends is after what is certain every other day.
        let sent = one.record.sent;
        let belts = match one.play {
            Play::Send if sent % 2 == 1 => Vec::new(),
            Play::Send | Play::Helm => self.dared(player),
        };
        for belt in belts {
            let open = self.targets(&bases, reach, |target| {
                encounter::belt(target) == belt
                    && self.is_for_autopilot(target)
                    && self.dares(player, target)
            });
            found = self.choose(player, open, |(_, target)| *target);
            if found.is_some() {
                break;
            }
        }
        if found.is_none() {
            // The one that pays best, as anybody would.
            let ship = &self.players[player].captain.ship;
            found = self
                .targets(&bases, reach, |target| self.map.chart.is_lit(target))
                .into_iter()
                .max_by_key(|(_, target)| {
                    spoils::glean(&self.map, *target, ship, &mut Cargo::EMPTY.clone()).salvage
                });
        }
        let Some((base, target)) = found else {
            return;
        };
        if base != at && !self.dock(player, DockOrder::MoveTo { base }) {
            return;
        }
        let id = ExpeditionId(self.id());
        if self.helm(player, HelmOrder::SendOut { id, target }).is_ok() {
            self.players[player].record.sent += 1;
        }
    }

    /// Dark, and not known to hold an event: those take a captain.
    fn is_for_autopilot(&self, at: Coord) -> bool {
        match encounter::known(&self.map, at) {
            Known::Dark { .. } => true,
            Known::Scouted(holds) => match holds.encounter {
                Encounter::Nest(_) | Encounter::Still => true,
                Encounter::Event(_) | Encounter::OldSignal => false,
            },
            Known::Lit { .. } => false,
        }
    }

    /// Every `wanted` sector within `reach` of a base, and that base.
    fn targets(
        &self,
        bases: &Bases,
        reach: Distance,
        wanted: impl Fn(Coord) -> bool,
    ) -> Vec<(Coord, Coord)> {
        Coord::all()
            .map(|target| (bases.nearest(target), target))
            .filter(|((_, away), _)| *away <= reach)
            .map(|((base, _), target)| (base, target))
            .filter(|(_, target)| !outpost::is_base(&self.map, *target) && wanted(*target))
            .collect()
    }

    /// Write what happened to the map, as the service does.
    fn write(&mut self, player: usize, deeds: Vec<Deed>) {
        let me = self.players[player].me;
        let active = self.players.len() as u32;
        for deed in deeds {
            match deed {
                Deed::Scouted { at } => self.map.chart.scout(at),
                Deed::Lit { at } => {
                    self.map.chart.light(at);
                    self.players[player].record.lit += 1;
                    match at.is_deep() {
                        true => self.dusk.deep_lit += 1,
                        false => self.dusk.near_lit += 1,
                    }
                    self.dusk.at_wall += usize::from(at.distance(HOME) >= WALL_RADIUS);
                }
                Deed::Found { at, slot } => self.map.chart.find(at, slot),
                Deed::LockOpened { at, .. } => self.map.opened.push(at),
                Deed::Wrecked { at, cargo, .. } => {
                    if !cargo.is_empty() {
                        let id = WreckId(self.id());
                        self.map.wrecks.push(OwnedWreck {
                            wreck: Wreck {
                                id,
                                at,
                                cargo,
                                fell_at: self.now,
                            },
                            owner: Some(me),
                        });
                    }
                }
                Deed::WreckRecovered {
                    wreck, owner, owed, ..
                } => {
                    self.map.wrecks.retain(|lost| lost.wreck.id != wreck);
                    let theirs = self
                        .players
                        .iter_mut()
                        .find(|player| Some(player.me) == owner);
                    if let Some(player) = theirs {
                        let captain = &mut player.captain;
                        captain.bank = Salvage(captain.bank.0 + owed.salvage.0);
                        captain.locker.extend(owed.items);
                    }
                }
                Deed::WaveBeaten { siege, .. } => {
                    for on in &mut self.map.sieges {
                        if on.id == siege {
                            on.won_by.push(me);
                        }
                    }
                }
                Deed::VoiceBeaten { voice } => {
                    let voice = Facing::Voice(voice);
                    self.map.signal =
                        signal::beaten(&self.map.signal, me, voice, active, self.now).0;
                }
                Deed::HeartBeaten => {
                    self.map.signal =
                        signal::beaten(&self.map.signal, me, Facing::Heart, active, self.now).0;
                }
                Deed::Named { .. }
                | Deed::CrewLost { .. }
                | Deed::WentAdrift { .. }
                | Deed::FuelPassed { .. }
                | Deed::OutpostStarted { .. }
                | Deed::OutpostGiven { .. }
                | Deed::OutpostStood { .. }
                | Deed::OutpostRaised { .. }
                | Deed::WorldOpened
                | Deed::SiegeOpened { .. }
                | Deed::SiegeHeld { .. }
                | Deed::SiegeLost { .. }
                | Deed::VoiceSilenced { .. }
                | Deed::VoiceReturned { .. }
                | Deed::HeartOpened { .. }
                | Deed::HeartShut
                | Deed::HeartFell => {}
            }
        }
    }
}

/// How far around itself an outpost is thought of as opening the map.
const OUTPOST_SERVES: Distance = Distance(8);
/// Dark sectors an outpost must bring nearer for the house to start one.
const WORTH_BUILDING: usize = 12;

const BELTS: [Belt; 4] = [Belt::Near, Belt::Mid, Belt::Far, Belt::Deep];

/// What of a ship wins fights, in points.
fn strength(ship: &Ship) -> u32 {
    let points = [
        ship.reactor.get(),
        ship.systems.shields.0,
        ship.systems.guns.0,
        ship.systems.engines.0,
    ];
    points.into_iter().map(u32::from).sum()
}

/// How much stronger a ship goes back to where it lost.
const STRONGER_BY: u32 = 2;
/// A reading only found next to the source, or nearly.
const AS_GOOD_AS_THERE: f64 = 97.0;

/// How long a captain keeps out of a belt they lost in with the same ship.
const SHY_FOR: TimeDelta = TimeDelta::days(2);

fn guns_among(items: &[Item]) -> Vec<GunId> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Gun(gun) => Some(*gun),
            Item::Part(_) => None,
        })
        .collect()
}

/// Of `guns`, the ones this ship fights best with: two before one, because
/// what one gun strips off a shield grows back, then the ones that need no
/// spikes, and then the dearest its gun room can feed.
fn best_guns(ship: &Ship, guns: &[GunId]) -> Vec<GunId> {
    let slots = usize::from(ship.design.spec().gun_slots);
    let guns: Vec<GunId> = guns.iter().copied().filter(|gun| shoots(*gun)).collect();
    (0..1_u32 << guns.len())
        .map(|picked| {
            let picks = |(place, _): &(u32, &GunId)| picked & (1 << place) != 0;
            (0..)
                .zip(&guns)
                .filter(picks)
                .map(|(_, gun)| *gun)
                .collect::<Vec<GunId>>()
        })
        .filter(|set| {
            let power: u8 = set.iter().map(|gun| gun.spec().power.0).sum();
            set.len() <= slots && power <= ship.systems.guns.0
        })
        .max_by_key(|set| {
            let worth: u32 = set
                .iter()
                .filter_map(|gun| store::worth(Item::Gun(*gun)))
                .map(|worth| worth.0)
                .sum();
            let without = set.iter().filter(|gun| !takes_spikes(**gun)).count();
            (set.len().min(2), without.min(2), worth)
        })
        .unwrap_or_default()
}

/// A gun the autopilot does something with by itself: it does not wait for a
/// jammer.
fn shoots(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Scatter { .. }
        | GunAction::Spike { .. } => true,
        GunAction::Jammer { .. } | GunAction::Brood { .. } => false,
    }
}

fn takes_spikes(gun: GunId) -> bool {
    match gun.spec().action {
        GunAction::Spike { .. } => true,
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Scatter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Brood { .. } => false,
    }
}

/// Fit to meet something: most of its hull and somebody at the helm.
fn is_sound(ship: &Ship) -> bool {
    let whole = ship.design.spec().hull;
    u32::from(ship.hull.0) * 100 >= u32::from(whole.0) * 60 && ship.crew.len() > 1
}

/// Built up enough to go into a storm on purpose.
fn is_strong(ship: &Ship) -> bool {
    ship.systems.shields.0 >= 4
}

/// Play a fight to its end with the autopilot at the helm.
fn fly_out(mut fight: Fight) -> Fight {
    while fight.end.is_none() {
        autopilot::fly(&mut fight);
        engine::beat(&mut fight);
        // Nobody waits for ever: the routine gives a fight like this up too.
        if fight.beat.0 > 1500 {
            fight.end = Some(FightEnd::Left);
        }
    }
    fight
}
