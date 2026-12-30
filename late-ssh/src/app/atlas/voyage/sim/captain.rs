//! What one captain does with a day, by plain rules. Everything is an order
//! to `flight::act`, `dock::act` or `outpost::give`, as a session gives them.
//!
//! A captain at the helm mends and fits the ship, beats a wave of a siege if
//! they dare, holds one dim sector they can fly to, flies the day's hunts,
//! runs one errand (a ship adrift, a wreck, a lock they have the key of), and
//! flies one trip into the dark: one sector after another while hull and tank
//! allow it, the gap of a cut road first and then the rings on their chart.
//! What is left of the day may start the house's next outpost.
//! Between holding and the trip they may fly to a station (`seek.rs`), and
//! what they make of the source is `source.rs`. Past the wall the trip may be
//! for the bearing of the day and comes first (`bearings.rs`). They keep away
//! from where a ship like theirs lost, but whoever would dare no fight at all
//! for that puts it behind them and flies. Then the ship goes out on its own
//! overnight, against the dark if there is anything for it to do there. A
//! captain who only sends expeditions does the last part alone. Both give half
//! of what comes home to the outposts and spend the rest on the ship
//! (`outfit.rs`). With the road home cut, getting over the gap comes before
//! all of it, or a tow home.

use chrono::{DateTime, TimeDelta, Utc};

use super::chronicle::{Chose, Crossing, Flow, Fought, Idle, Offer, Place, Wrong};
use super::house::{BELTS, House, Loss, out, percent, wealth};
use super::kit::{self, Job, Rig};
use super::roster::Habit;
use super::trials::{Case, Flier};
use super::ways::{Way, dark_ways, in_reach, joined, lit_path, trip_ways, way_across};
use crate::app::atlas::base::model::DockOrder;
use crate::app::atlas::base::{outpost, stowage};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::Rank;
use crate::app::atlas::expedition::{Bases, Flight, Fuel, Salvage};
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::{self, Hand};
use crate::app::atlas::house::model::{Deed, HouseMap};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{CrewMember, Item, Ship};
use crate::app::atlas::unit::{ExpeditionId, Health};
use crate::app::atlas::voyage::encounter::{self, Belt};
use crate::app::atlas::voyage::event::{self, Scene};
use crate::app::atlas::voyage::hunt::{self, Hunt};
use crate::app::atlas::voyage::model::{
    Cargo, ChoiceId, Encounter, HelmDone, HelmOrder, Known, Situation, Stakes, Told, Voyage,
};
use crate::app::atlas::voyage::{flight, spoils};
use crate::app::atlas::world::{Coord, Danger, Distance, HOME};

/// How far from a base an expedition is sent, and how far around itself an
/// outpost is thought of as opening the map.
pub(super) const SERVES: Distance = Distance(8);
/// How much stronger a ship goes back to where it lost.
const STRONGER_BY: u32 = 2;
/// How long a captain keeps out of a belt they lost in with the same ship: as
/// long again for every loss in a row, up to so many.
const SHY_FOR: TimeDelta = TimeDelta::days(2);
const SHYEST: i32 = 3;
/// A ship is fit to meet something with this much of its hull, in percent.
const SOUND: u32 = 60;
/// Fights without a win after which it is a losing run, and again after as
/// many more.
const LOSING: u32 = 5;
/// How many dark sectors a trip flown by hand is good for at the least
/// (GAMEPLAY.md, "Pace").
const A_TRIP: usize = 3;
/// Cargo a captain adrift does not wait half a day for.
const NOT_WORTH_A_TOW: Salvage = Salvage(10);

// The day.
impl House {
    pub(super) fn look_in(&mut self, player: Place) {
        let one = &mut self.players[player];
        one.record.days += 1;
        one.tried.clear();
        one.avoided.clear();
        one.flown_today = 0;
        one.is_cut_short = false;
        let named = std::mem::take(&mut one.to_name);
        self.write(
            Some(player),
            named
                .into_iter()
                .map(|(at, slot)| Deed::Named { at, slot })
                .collect(),
        );
        self.get_in(player);
        if !self.is_open() {
            return;
        }
        if self.docked_at(player).is_none() {
            self.trouble(Some(player), Wrong::NothingToDo(Idle::ShipIsOut));
            return;
        }
        self.make_ready(player);
        if self.base(player).is_none() {
            return;
        }
        self.spend(player);
        let is_fit = is_sound(&self.players[player].captain.ship);
        if !is_fit {
            let captain = &self.players[player].captain;
            let stuck = Wrong::CannotGetGoing {
                hull: hull_left(&captain.ship),
                crew: captain.ship.crew.len(),
                bank: captain.bank,
            };
            self.trouble(Some(player), stuck);
        }
        let offer = self.offer(player);
        match self.players[player].seat.habit {
            Habit::Helm { .. } => {
                self.offers.push(offer);
                if is_fit && offer.dared == 0 {
                    self.put_behind(player);
                }
                self.look_past_the_wall(player);
                self.defend(player);
                self.hold(player);
                self.shop(player);
                self.count_waits(player);
                // A fresh hull is there once a day: the trip gets it one day
                // and the hunts the next, and the trip every day there is
                // something at the source for them, or a bearing to take.
                if self.day.0.is_multiple_of(2)
                    || self.goal(player).is_some()
                    || !self.to_light(player).is_empty()
                {
                    self.trip(player);
                    self.hunt(player);
                    self.run_errand(player);
                } else {
                    self.hunt(player);
                    self.run_errand(player);
                    self.make_ready(player);
                    self.trip(player);
                }
                self.found_outpost(player);
            }
            Habit::Sends => {}
        }
        self.send_out(player);
        if self.is_open() && self.players[player].flown_today == 0 {
            let idle = if !is_fit {
                Idle::NotFit
            } else if offer.in_reach > 0 {
                Idle::NothingDared
            } else {
                Idle::NothingInReach
            };
            self.trouble(Some(player), Wrong::NothingToDo(idle));
        }
        self.judge_the_purse(player);
    }

    /// Whatever was left out there comes in first: a ship adrift with next to
    /// nothing aboard gives it up, and one at the helm turns for home.
    fn get_in(&mut self, player: Place) {
        self.list_adrift();
        match &self.players[player].captain.whereabouts {
            Whereabouts::Adrift(adrift) if adrift.voyage.cargo.salvage < NOT_WORTH_A_TOW => {
                self.helm(player, HelmOrder::AbandonCargo);
                self.list_adrift();
            }
            Whereabouts::Voyage(voyage) => {
                let at = voyage.at;
                self.go_home(player, at);
            }
            Whereabouts::Adrift(_)
            | Whereabouts::Docked { .. }
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_) => {}
        }
    }

    pub(super) fn docked_at(&self, player: Place) -> Option<Coord> {
        match self.players[player].captain.whereabouts {
            Whereabouts::Docked { at } => Some(at),
            Whereabouts::Voyage(_)
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_) => None,
        }
    }

    /// Where a docked ship is that home can be reached from: from there it
    /// can leave any other base that can.
    pub(super) fn base(&self, player: Place) -> Option<Coord> {
        self.docked_at(player)
            .filter(|at| outpost::reaches(&self.map, *at, HOME))
    }

    pub(super) fn hand(&self, player: Place) -> Hand {
        match self.players[player].seat.habit {
            Habit::Helm { hand, .. } => hand,
            // They are never at the helm.
            Habit::Sends => Hand::Autopilot,
        }
    }

    /// An order at the helm, and what it does to the map. What the rules
    /// refuse goes into the report: nothing is asked here that is not thought
    /// to work.
    pub(super) fn helm(&mut self, player: Place, order: HelmOrder) -> Option<HelmDone> {
        let clock = self.clock();
        let luck = self.luck();
        let one = &mut self.players[player];
        let (bank, before) = (one.captain.bank, wealth(&one.captain));
        let done = match flight::act(&mut one.captain, one.me, &self.map, order, clock, luck) {
            Ok(done) => done,
            Err(said) => {
                self.trouble(Some(player), Wrong::HelmSaidNo { asked: order, said });
                return None;
            }
        };
        one.record.banked += one.captain.bank.0.saturating_sub(bank.0);
        let change = wealth(&one.captain) - before;
        self.has_played(player);
        self.book_haul(player, flow(order, &done.told), change, &done.deeds);
        match order {
            HelmOrder::Launch { .. } | HelmOrder::SendOut { .. } | HelmOrder::Defend { .. } => {
                self.players[player].flown_today += 1;
            }
            HelmOrder::Jump { .. }
            | HelmOrder::Scan { .. }
            | HelmOrder::Choose(_)
            | HelmOrder::OpenLock
            | HelmOrder::Dock
            | HelmOrder::HandOver
            | HelmOrder::AbandonCargo
            | HelmOrder::Hold
            | HelmOrder::Face(_)
            | HelmOrder::Buy { .. }
            | HelmOrder::TowHome => {}
        }
        if let Told::Bought { item, .. } = done.told {
            self.note_bought(player, item);
        }
        if let (HelmOrder::Jump { to: at } | HelmOrder::Scan { at }, Told::Static) =
            (order, &done.told)
        {
            self.hear_static(player, at);
        }
        self.note_news(player);
        self.write(Some(player), done.deeds.clone());
        Some(done)
    }
}

/// What salvage is booked under that an order brings in or takes.
fn flow(order: HelmOrder, told: &Told) -> Flow {
    match order {
        HelmOrder::Jump { .. } if matches!(told, Told::Arrived { met: Some(_) }) => Flow::Still,
        HelmOrder::Jump { .. } | HelmOrder::Launch { .. } => Flow::Wreck,
        HelmOrder::Scan { .. } => Flow::Search,
        HelmOrder::Choose(_) => Flow::Event,
        HelmOrder::OpenLock => Flow::Lock,
        HelmOrder::AbandonCargo => Flow::Tow,
        HelmOrder::Buy { .. } => Flow::Stations,
        // These move nothing: what is in the hold goes to the bank, or stays.
        HelmOrder::Dock
        | HelmOrder::HandOver
        | HelmOrder::SendOut { .. }
        | HelmOrder::Defend { .. }
        | HelmOrder::Hold
        | HelmOrder::Face(_)
        | HelmOrder::TowHome => Flow::Wreck,
    }
}

// What they dare.
impl House {
    /// A captain who lost somewhere keeps to other belts for a while, or
    /// until the ship is clearly stronger, and the whole house keeps away
    /// from that very sector without a stronger ship.
    fn learn(&mut self, player: Place, at: Coord) {
        let on = self.now;
        let one = &mut self.players[player];
        let burnt = &mut one.burnt[encounter::belt(at) as usize];
        *burnt = Some(one_more(*burnt, strength(&one.captain.ship), on));
        self.warn(player, at);
    }

    /// The ship came back beaten from an expedition. That says where not to
    /// send it, and nothing of where they can go themselves.
    pub(super) fn turned_back(&mut self, player: Place, at: Coord) {
        let on = self.now;
        let one = &mut self.players[player];
        let turned = &mut one.turned[encounter::belt(at) as usize];
        *turned = Some(one_more(*turned, strength(&one.captain.ship), on));
        self.warn(player, at);
    }

    /// The ship won on its own where it was beaten before.
    pub(super) fn came_through(&mut self, player: Place, at: Coord) {
        self.players[player].turned[encounter::belt(at) as usize] = None;
    }

    /// The whole house hears which sector beat how strong a ship.
    fn warn(&mut self, player: Place, at: Coord) {
        let strength = strength(&self.players[player].captain.ship);
        // Everybody wants to see the source for themselves.
        if !self.map.world.is_source(at) {
            let lost = &mut self.lost_with[at.index()];
            *lost = (*lost).max(strength);
        }
    }

    /// Nobody sits out a day over a loss: with no fight left that they dare, they
    /// go again for what their ship is a match for.
    fn put_behind(&mut self, player: Place) {
        let one = &mut self.players[player];
        for belt in hunt::inward(hunt::fit(&one.captain.ship)) {
            one.burnt[*belt as usize] = None;
            one.shaken[*belt as usize] = None;
        }
    }

    /// Whether a loss still keeps a ship as strong as this out of a belt.
    fn shies(&self, loss: Option<Loss>, strength: u32) -> bool {
        match loss {
            Some(loss) => {
                let shy_for = SHY_FOR * loss.times.min(SHYEST);
                strength < loss.strength + STRONGER_BY && self.now - loss.on < shy_for
            }
            None => false,
        }
    }

    /// The same of a loss of theirs, with the ship they have now.
    fn is_shy_of(&self, player: Place, loss: Option<Loss>) -> bool {
        self.shies(loss, strength(&self.players[player].captain.ship))
    }

    /// The belts they look for a sector in, in order: from the one the ship is
    /// a match for inward, then what is farther out, and for one captain in
    /// three from the outside in. Never one they lost in with a ship like the
    /// one they have.
    pub(super) fn dared(&self, player: Place) -> Vec<Belt> {
        let one = &self.players[player];
        let strength = strength(&one.captain.ship);
        let match_first = hunt::inward(hunt::fit(&one.captain.ship));
        let beyond = BELTS.into_iter().filter(|belt| !match_first.contains(belt));
        let order: Vec<Belt> = match is_bold(player) {
            true => hunt::inward(Belt::Deep).to_vec(),
            false => match_first.iter().copied().chain(beyond).collect(),
        };
        order
            .into_iter()
            .filter(|belt| !self.shies(one.burnt[*belt as usize], strength))
            .collect()
    }

    /// The belts they send the ship to on its own: the ones they dare, but for
    /// those it came back beaten from.
    pub(super) fn sends_to(&self, player: Place) -> Vec<Belt> {
        let turned = &self.players[player].turned;
        let mut belts = self.dared(player);
        belts.retain(|belt| !self.is_shy_of(player, turned[*belt as usize]));
        belts
    }

    /// A dark sector they would go into with the ship as it is. The source is
    /// one like any other, until they hear that it is static or have the fix.
    pub(super) fn dares(&self, player: Place, at: Coord) -> bool {
        let one = &self.players[player];
        let ship = &one.captain.ship;
        if one.avoided.contains(&at) || self.is_known_static(at) {
            return false;
        }
        if self.knows_source() && self.map.world.is_source(at) {
            return self.goal(player).is_some();
        }
        let beat_others = match self.lost_with[at.index()] {
            0 => true,
            lost => strength(ship) >= lost + STRONGER_BY,
        };
        beat_others && (is_strong(ship) || self.shown(at) != Danger::Storm)
    }

    pub(super) fn shown(&self, at: Coord) -> Danger {
        match encounter::known(&self.map, at) {
            Known::Dark { forecast, .. } => forecast,
            Known::Scouted(_) | Known::Taken(_) | Known::Lit { .. } => {
                self.map.world.sector(at).danger
            }
        }
    }

    /// What there is to fight for them today, by what the rules offer, what the
    /// ship gets to and what it is a match for (`hunt::fit`), and beside it
    /// what of that they dare. Storms, whose foes are the strong ones, and the
    /// source are never counted, nor is what is farther out than the ship is a
    /// match for, but for the one hunt a day that the rules put there.
    pub(super) fn offer(&self, player: Place) -> Offer {
        let at = self.base(player).expect("they have just made ready");
        let bases = self.bases_from(at);
        let starts = starts(&bases);
        let ship = &self.players[player].captain.ship;
        let chart = &self.map.chart;
        let matched = hunt::inward(hunt::fit(ship));
        let is_match = |at: Coord| {
            matched.contains(&encounter::belt(at))
                && self.map.world.sector(at).danger != Danger::Storm
                && !self.map.world.is_source(at)
        };
        let mut nests = trip_ways(chart, &bases, &starts, ship.tank, A_TRIP, is_match);
        nests.retain(|(at, _)| self.is_fight(*at));
        let dark = dark_ways(chart, &bases, &starts, ship.tank, |_| true);
        let hunts = self.hunts(player);
        // A gentle one is a match for its ship wherever it is.
        let is_harder =
            |hunt: &Hunt| hunt.condition.is_none() && !matched.contains(&encounter::belt(hunt.at));
        let dared_hunts = hunts
            .iter()
            .filter(|(hunt, ..)| self.dares_hunt(player, hunt));
        let dared_dark = self
            .ways(player, &starts, &bases, &self.dared(player))
            .into_iter()
            .filter(|way| self.is_goal(player, way.to) || self.is_fight(way.to));
        Offer {
            hunts: hunts.len(),
            harder: hunts.iter().filter(|(hunt, ..)| is_harder(hunt)).count(),
            nests: nests.len(),
            past_dark: nests.iter().filter(|(_, before)| *before > 0).count(),
            dared: dared_hunts.count() + dared_dark.count(),
            in_reach: dark.len() + hunts.len(),
        }
    }

    /// The hunts of the day they have not won and can fly to with what is in
    /// the tank, with the base to leave from and the way.
    fn hunts(&self, player: Place) -> Vec<(Hunt, Coord, Vec<Coord>)> {
        let one = &self.players[player];
        hunt::today(&self.map, one.me, self.now.date_naive(), &one.captain)
            .into_iter()
            .filter(|hunt| !hunt.done)
            .filter_map(|hunt| {
                let (from, path) = self.lit_way(hunt.at, one.captain.ship.tank)?;
                Some((hunt, from, path))
            })
            .collect()
    }

    /// Not in a belt they have just lost a hunt in. What beat them in the dark
    /// there is another matter: a hunt was picked for their ship.
    fn dares_hunt(&self, player: Place, hunt: &Hunt) -> bool {
        let shaken = self.players[player].shaken[encounter::belt(hunt.at) as usize];
        !self.is_shy_of(player, shaken)
    }

    /// Whether what is in a dark sector is a fight.
    fn is_fight(&self, at: Coord) -> bool {
        match encounter::known(&self.map, at) {
            Known::Taken(_) => true,
            Known::Dark { .. } | Known::Scouted(_) | Known::Lit { .. } => {
                match encounter::holds(&self.map.world, at).encounter {
                    Encounter::Nest(_) => true,
                    Encounter::Event(_) | Encounter::Still | Encounter::OldSignal => false,
                }
            }
        }
    }

    /// Home and the outposts a ship docked at `at` can be moved to.
    pub(super) fn bases_from(&self, at: Coord) -> Bases {
        let standing = outpost::bases(&self.map);
        Bases::new(joined(&self.map.chart, at, standing.outposts()))
    }
}

/// Every base a trip can leave from.
pub(super) fn starts(bases: &Bases) -> Vec<Coord> {
    std::iter::once(HOME)
        .chain(bases.outposts().iter().copied())
        .collect()
}

/// The loss after `before`, in the same belt.
fn one_more(before: Option<Loss>, strength: u32, on: DateTime<Utc>) -> Loss {
    let times = match before {
        Some(before) if strength < before.strength + STRONGER_BY => before.times + 1,
        Some(_) | None => 1,
    };
    Loss {
        strength,
        on,
        times,
    }
}

/// One captain in three goes for what is farthest out, and does not care where
/// the signal comes from.
fn is_bold(player: Place) -> bool {
    player.is_multiple_of(3)
}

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

fn hull_left(ship: &Ship) -> u32 {
    percent(ship.hull.0, ship.design.spec().hull.0)
}

/// Fit to meet something: most of its hull and somebody beside the helm.
pub(super) fn is_sound(ship: &Ship) -> bool {
    hull_left(ship) >= SOUND && ship.crew.len() > 1
}

fn is_at_source(stakes: Stakes) -> bool {
    match stakes {
        Stakes::Voice { .. } | Stakes::Heart => true,
        Stakes::Nest
        | Stakes::Event { .. }
        | Stakes::Siege { .. }
        | Stakes::Hunt
        | Stakes::Hold
        | Stakes::TakeBack => false,
    }
}

/// Neither the hull nor anybody aboard has taken any harm.
fn is_whole(ship: &Ship) -> bool {
    let is_well = |hand: &CrewMember| hand.health == Health::FULL;
    ship.hull == ship.design.spec().hull && ship.crew.iter().all(is_well)
}

/// Built up enough to go into a storm on purpose.
pub(super) fn is_strong(ship: &Ship) -> bool {
    ship.systems.shields.0 >= 4
}

// Fights and events.
impl House {
    /// Whatever is at the end of a jump, until nothing is.
    pub(super) fn deal(&mut self, player: Place) {
        loop {
            let event = match self.voyage(player).map(|voyage| &voyage.now) {
                None | Some(Situation::Clear) => return,
                Some(Situation::Fight { .. }) => None,
                Some(Situation::Event { event }) => Some(*event),
            };
            match event {
                None => {
                    let end = self.fly_fight(player);
                    self.judge_the_run(player, end);
                }
                Some(event) => self.choose(player, event),
            }
        }
    }

    /// A sound ship takes one of the bold choices it has, by luck, and a
    /// battered one the safe one.
    fn choose(&mut self, player: Place, event: EventId) {
        let captain = &self.players[player].captain;
        let cargo = self
            .voyage(player)
            .map_or(Cargo::EMPTY, |voyage| voyage.cargo.clone());
        let mut bold = event::choices(event, &captain.ship, &cargo);
        bold.retain(|choice| *choice != ChoiceId::Safe);
        let choice = match is_sound(&captain.ship) && !bold.is_empty() {
            true => *self.dice.pick(&bold),
            false => ChoiceId::Safe,
        };
        let chose = comes_to(&self.map, captain, event, choice);
        let Some(done) = self.helm(player, HelmOrder::Choose(choice)) else {
            return;
        };
        // There is nothing left to choose in a sector somebody else has lit.
        if !matches!(done.told, Told::Chosen { .. }) {
            return;
        }
        self.told.choices.push(chose);
        let is_fight = self
            .voyage(player)
            .is_some_and(|voyage| matches!(voyage.now, Situation::Fight { .. }));
        if is_fight {
            let end = self.fly_fight(player);
            if let Some(last) = self.told.choices.last_mut() {
                last.fight = Some(end);
            }
            self.judge_the_run(player, end);
        }
    }

    /// Fly the fight the ship is in to its end, with the captain's own hand.
    fn fly_fight(&mut self, player: Place) -> FightEnd {
        let hand = self.hand(player);
        let clock = self.clock();
        let one = &mut self.players[player];
        let Whereabouts::Voyage(voyage) = &one.captain.whereabouts else {
            unreachable!("a fight is on a trip");
        };
        let Situation::Fight { fight, stakes } = &voyage.now else {
            unreachable!("the ship is in a fight");
        };
        let (at, stakes) = (voyage.at, *stakes);
        let ship = &one.captain.ship;
        let guns = ship.guns.iter().copied().map(Item::Gun);
        let aboard: Vec<Item> = guns
            .chain(ship.parts.iter().copied().map(Item::Part))
            .collect();
        let rig = Rig {
            guns: ship.guns.clone(),
            parts: ship.parts.clone(),
        };
        let (design, before, spikes) = (ship.design, ship.hull, ship.spikes);
        let takes_spikes = ship.guns.iter().any(|gun| kit::takes_spikes(*gun));
        let holds = design.spec().spikes;
        let rack = takes_spikes.then(|| percent(u16::from(spikes.0), u16::from(holds.0)));
        let is_built_up = kit::is_built_up(ship);
        // Nothing was tried for whoever goes by no table, and nothing was proven of
        // a ship that is the worse for a fight before this one.
        let case = Flier::of(hand).map(|flier| Case {
            flier,
            foe: fight.against,
            design,
        });
        let proof = |case: Case| self.trials.proof(case.flier, case.foe, ship);
        let expected = case.filter(|_| is_whole(ship)).and_then(proof);
        let look = |case: Case| self.trials.look_of(case, &rig, spikes);
        let looked = case.filter(|_| is_whole(ship)).and_then(look);
        let purse = wealth(&one.captain);
        let fight = pilots::fly((**fight).clone(), hand);
        let done = flight::fight_over(&mut one.captain, one.me, &self.map, &fight, clock)
            .expect("the fight has ended");
        let end = fight.end.expect("the fight has ended");
        let change = wealth(&one.captain) - purse;
        let whole = one.captain.ship.design.spec().hull;
        let hull_cost = percent(before.0.saturating_sub(fight.captain.hull.0), whole.0);
        self.told.fights.push(Fought {
            day: self.day,
            by: player,
            hand,
            design,
            is_built_up,
            out: out(&self.map.world, at),
            foe: fight.against,
            stakes,
            end,
            expected: expected.map(|figure| figure.won),
            looked: looked.map(|figure| figure.won),
            hull: percent(before.0, whole.0),
            hull_cost,
            rack,
            foe_hull: percent(fight.foe.hull.0, fight.foe.hull_max.0),
            crew_lost: fight.captain.lost.len(),
            beats: fight.beat.0,
        });
        let place = self.told.fights.len() - 1;
        let aboard = aboard.into_iter().map(|item| (place, item));
        self.told.carried.extend(aboard);
        let flow = match end {
            FightEnd::HullLost | FightEnd::CrewLost => Flow::Wrecked,
            FightEnd::Won | FightEnd::Left | FightEnd::FoeLeft => match stakes {
                Stakes::Nest => Flow::Nest,
                Stakes::Hold | Stakes::TakeBack => Flow::Shade,
                Stakes::Event { .. } => Flow::Event,
                Stakes::Siege { .. } => Flow::SiegeWave,
                Stakes::Hunt => Flow::Hunt,
                Stakes::Voice { .. } | Stakes::Heart => Flow::OldSignal,
            },
        };
        self.book_haul(player, flow, change, &done.deeds);
        // However it ended: a wreck is a bet like any other.
        if let Some(case) = case
            && is_at_source(stakes)
        {
            self.trials.note_flown(case, &rig, spikes);
        }
        match end {
            FightEnd::Won => {
                if is_at_source(stakes) {
                    self.trials.note_win(Flier::of(hand), fight.against, &rig);
                }
                self.gain_heart(player, at, stakes);
            }
            FightEnd::Left | FightEnd::FoeLeft | FightEnd::HullLost | FightEnd::CrewLost => {
                self.take_to_heart(player, at, stakes);
            }
        }
        if let Stakes::Voice { voice } = stakes {
            self.judge_the_voice(player, voice, end);
        }
        self.has_played(player);
        self.note_news(player);
        self.write(Some(player), done.deeds);
        end
    }

    /// A hunt lost keeps them from hunts in that belt, and any other fight from
    /// the belt. One with a voice is counted and keeps them from nothing: the
    /// house needs that win.
    pub(super) fn take_to_heart(&mut self, player: Place, at: Coord, stakes: Stakes) {
        match stakes {
            Stakes::Hunt => {
                let on = self.now;
                let one = &mut self.players[player];
                let strength = strength(&one.captain.ship);
                let shaken = &mut one.shaken[encounter::belt(at) as usize];
                *shaken = Some(one_more(*shaken, strength, on));
            }
            Stakes::Voice { voice } => self.players[player].outsung[voice as usize] += 1,
            Stakes::Nest
            | Stakes::Hold
            | Stakes::TakeBack
            | Stakes::Event { .. }
            | Stakes::Siege { .. }
            | Stakes::Heart => self.learn(player, at),
        }
    }

    /// A win where they lost before, and they are over it.
    fn gain_heart(&mut self, player: Place, at: Coord, stakes: Stakes) {
        let one = &mut self.players[player];
        let belt = encounter::belt(at) as usize;
        match stakes {
            Stakes::Hunt => one.shaken[belt] = None,
            Stakes::Voice { voice } => one.outsung[voice as usize] = 0,
            Stakes::Nest
            | Stakes::Hold
            | Stakes::TakeBack
            | Stakes::Event { .. }
            | Stakes::Siege { .. }
            | Stakes::Heart => one.burnt[belt] = None,
        }
    }

    fn judge_the_run(&mut self, player: Place, end: FightEnd) {
        let one = &mut self.players[player];
        if end == FightEnd::Won {
            one.since_won = 0;
            return;
        }
        one.since_won += 1;
        let fights = one.since_won;
        if fights.is_multiple_of(LOSING) {
            let last = *self.told.fights.last().expect("one has just ended");
            self.trouble(Some(player), Wrong::LosingRun { fights, last });
        }
    }

    pub(super) fn voyage(&self, player: Place) -> Option<&Voyage> {
        match &self.players[player].captain.whereabouts {
            Whereabouts::Voyage(voyage) => Some(voyage),
            Whereabouts::Docked { .. }
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_) => None,
        }
    }

    /// Where a ship is that is out with nothing going on.
    pub(super) fn free_at(&self, player: Place) -> Option<Coord> {
        let voyage = self.voyage(player)?;
        match voyage.now {
            Situation::Clear => Some(voyage.at),
            Situation::Event { .. } | Situation::Fight { .. } => None,
        }
    }
}

/// What an event can change on a ship.
struct Aboard {
    salvage: i64,
    items: usize,
    fuel: i64,
    hull: i64,
    crew: i64,
    health: u32,
}

fn aboard(captain: &Captain) -> Aboard {
    let ship = &captain.ship;
    Aboard {
        salvage: wealth(captain),
        items: match &captain.whereabouts {
            Whereabouts::Voyage(voyage) => voyage.cargo.items.len(),
            Whereabouts::Docked { .. }
            | Whereabouts::Expedition(_)
            | Whereabouts::Homeward(_)
            | Whereabouts::Adrift(_) => 0,
        },
        fuel: i64::from(ship.tank.0),
        hull: i64::from(ship.hull.0),
        crew: ship.crew.len() as i64,
        health: ship.crew.iter().map(|hand| u32::from(hand.health.0)).sum(),
    }
}

/// What `choice` alone does to a captain in the middle of `event`: the rule
/// itself, on a copy of them and with the luck they will have. At the helm the
/// light of the sector comes with it, which puts a jump back into the tank and
/// brings the sector's own find and its wrecks aboard, unless it turns into a
/// fight. None of that is the choice's.
fn comes_to(map: &HouseMap, captain: &Captain, event: EventId, choice: ChoiceId) -> Chose {
    let mut then = captain.clone();
    let Whereabouts::Voyage(voyage) = &mut then.whereabouts else {
        unreachable!("an event is on a trip");
    };
    let outcome = event::outcome(event, choice, &then.ship, &voyage.cargo, &mut voyage.dice)
        .expect("it is one of the choices they have");
    let (came, _) = event::apply(
        outcome.effects,
        &mut Scene {
            map,
            at: voyage.at,
            ship: &mut then.ship,
            designs: &mut then.designs,
            rumours: &mut then.rumours,
            cargo: &mut voyage.cargo,
            dice: &mut voyage.dice,
        },
    );
    let (before, after) = (aboard(captain), aboard(&then));
    let scouted = |deed: &&Deed| matches!(deed, Deed::Scouted { .. });
    Chose {
        event,
        choice,
        salvage: after.salvage - before.salvage,
        items: after.items.saturating_sub(before.items),
        fuel: after.fuel - before.fuel,
        hull: after.hull - before.hull,
        crew: after.crew - before.crew,
        hurt: after.health < before.health,
        scouted: came.deeds.iter().filter(scouted).count(),
        fight: None,
    }
}

// Flying.
impl House {
    /// One jump, and the hunt on the way if there is one. Whether the ship is
    /// there with nothing going on.
    fn jump(&mut self, player: Place, to: Coord) -> bool {
        if self.helm(player, HelmOrder::Jump { to }).is_none() {
            return false;
        }
        self.deal(player);
        self.free_at(player) == Some(to)
    }

    /// Along `path`, for as long as nothing stops the ship. Whether it got to
    /// the end.
    pub(super) fn follow(&mut self, player: Place, path: &[Coord]) -> bool {
        path.iter().all(|to| self.jump(player, *to))
    }

    /// Go to the dark sector at the end of `way` and deal with what is in it.
    /// A captain who looks before they jump may think better of it. Whether
    /// the ship is out there still, with nothing going on.
    fn go_into(&mut self, player: Place, way: &Way) -> bool {
        let lit = &way.path[..way.path.len() - 1];
        if !self.follow(player, lit) {
            return self.free_at(player).is_some();
        }
        if self.looks_first(player, way.to) && !self.likes(player, way.to) {
            self.players[player].avoided.push(way.to);
            return true;
        }
        if self.helm(player, HelmOrder::Jump { to: way.to }).is_none() {
            return false;
        }
        self.players[player].record.met += 1;
        self.follow_rings(way.to);
        self.deal(player);
        self.face_source(player);
        self.free_at(player).is_some()
    }

    /// Scan the dark sector beside the ship: whoever aims looks before they
    /// jump, if the scanner reads it, there is fuel to spare and it is not
    /// known already. Whether they know now what is in it.
    fn looks_first(&mut self, player: Place, at: Coord) -> bool {
        match self.hand(player) {
            Hand::Careless | Hand::Autopilot => return false,
            Hand::Aim | Hand::Timing => {}
        }
        match encounter::known(&self.map, at) {
            Known::Scouted(_) | Known::Taken(_) => return true,
            Known::Lit { .. } => return false,
            Known::Dark { .. } => {}
        }
        let ship = &self.players[player].captain.ship;
        let home = outpost::bases(&self.map).nearest(at).1;
        let needs = encounter::scan_needs(encounter::tier(&self.map.world, at));
        stowage::scanner(ship) >= needs
            && ship.tank > Fuel(home.0 + 3)
            && self.helm(player, HelmOrder::Scan { at }).is_some()
    }

    /// Whether they go into a sector they know what is in.
    fn likes(&self, player: Place, at: Coord) -> bool {
        let ship = &self.players[player].captain.ship;
        let is_too_much = self
            .waits(at)
            .is_some_and(|foe| foe.spec().rank == Rank::Strong)
            && !is_strong(ship);
        self.dares(player, at) && !is_too_much
    }

    /// The foe that is known to wait in a sector.
    fn waits(&self, at: Coord) -> Option<FoeId> {
        match encounter::known(&self.map, at) {
            Known::Taken(shade) => Some(shade.foe),
            Known::Lit { shade, .. } => shade.map(|shade| shade.foe),
            Known::Scouted(holds) => match holds.encounter {
                Encounter::Nest(foe) => Some(foe),
                Encounter::Event(_) | Encounter::Still | Encounter::OldSignal => None,
            },
            Known::Dark { .. } => None,
        }
    }

    /// Fit the ship out for what it meets where it goes next, as far as that is
    /// known. A careless captain and the autopilot fly as they are.
    fn arm(&mut self, player: Place, at: Coord, meets: Option<FoeId>) {
        match self.hand(player) {
            Hand::Careless | Hand::Autopilot => return,
            Hand::Aim | Hand::Timing => {}
        }
        let job = match self.goal(player) {
            Some(facing) if self.map.world.is_source(at) => self.job_at_source(player, facing),
            Some(_) | None => Job {
                foes: match meets {
                    Some(foe) => vec![foe],
                    None => kit::kinds(encounter::belt(at)),
                },
                first: Vec::new(),
            },
        };
        self.fit(player, &job);
    }

    /// The trip of the day: for the house's bearing if it is theirs to take.
    pub(super) fn trip(&mut self, player: Place) {
        let Some(docked) = self.base(player) else {
            return;
        };
        if !self.can_go_on(player) {
            return;
        }
        let new_ground = self.to_light(player);
        let is_for_bearing = !new_ground.is_empty();
        let way = match is_for_bearing {
            true => {
                self.lookout.tried_by += 1;
                self.pick(player, new_ground, |way| way.to)
            }
            false => self.pick_trip(player, docked),
        };
        let Some(way) = way else {
            return;
        };
        self.arm(player, way.to, self.waits(way.to));
        let from = way.from;
        if self.helm(player, HelmOrder::Launch { from }).is_none() {
            return;
        }
        self.players[player].record.trips += 1;
        let mut next = Some(way);
        while let Some(way) = next {
            if !self.go_into(player, &way) {
                return;
            }
            self.open_lock(player);
            next = match is_for_bearing {
                true => self.next_new_ground(player),
                false => None,
            };
            if next.is_none() {
                next = self.next_dark(player);
            }
        }
        self.search(player);
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
    }

    /// Whether the ship is fit for more today. One that is not, with a mend
    /// they cannot pay for, has ended their day.
    pub(super) fn can_go_on(&mut self, player: Place) -> bool {
        let captain = &self.players[player].captain;
        if is_sound(&captain.ship) {
            return true;
        }
        let short = Wrong::DayCutShort {
            hull: hull_left(&captain.ship),
            crew: captain.ship.crew.len(),
            bank: captain.bank,
        };
        let one = &mut self.players[player];
        if one.flown_today > 0 && !std::mem::replace(&mut one.is_cut_short, true) {
            self.trouble(Some(player), short);
        }
        false
    }

    /// The sector to start with, and the base to leave from: of the ones they
    /// dare that a full tank reaches and leaves, one in the best belt there
    /// is. A gap in a road comes before that, and then a ring on their chart.
    fn pick_trip(&mut self, player: Place, docked: Coord) -> Option<Way> {
        if !self.is_open() {
            return None;
        }
        let bases = self.bases_from(docked);
        let dared = self.dared(player);
        let mut open = self.ways(player, &starts(&bases), &bases, &dared);
        let gaps = self.gaps();
        let first = open
            .iter()
            .position(|way| self.is_goal(player, way.to))
            .or_else(|| open.iter().position(|way| gaps.contains(&way.to)))
            .or_else(|| self.in_ring(player, &open));
        if let Some(first) = first {
            return Some(open.swap_remove(first));
        }
        let first = dared
            .into_iter()
            .find(|belt| open.iter().any(|way| encounter::belt(way.to) == *belt))?;
        open.retain(|way| encounter::belt(way.to) == first);
        self.pick(player, open, |way| way.to)
    }

    /// The dark sectors that lie between home and a base that is cut off.
    fn gaps(&self) -> Vec<Coord> {
        let chart = &self.map.chart;
        self.cut
            .iter()
            .filter_map(|(base, _)| way_across(chart, HOME, |at| at == *base))
            .flatten()
            .filter(|at| !chart.is_lit(*at))
            .collect()
    }

    /// Where the ship is, if it is fit to go on from there.
    fn goes_on_from(&self, player: Place) -> Option<Coord> {
        let is_fit = is_sound(&self.players[player].captain.ship);
        self.free_at(player)
            .filter(|_| self.is_open() && is_fit && !self.is_laden(player))
    }

    /// More new ground past the wall, if the first gave no bearing.
    fn next_new_ground(&mut self, player: Place) -> Option<Way> {
        let at = self.goes_on_from(player)?;
        let open = self.next_to_light(player, at);
        self.pick(player, open, |way| way.to)
    }

    /// The next one from where the ship is.
    fn next_dark(&mut self, player: Place) -> Option<Way> {
        let at = self.goes_on_from(player)?;
        let bases = outpost::bases(&self.map);
        let mut ways = self.ways(player, &[at], &bases, &self.dared(player));
        let goal = ways.iter().position(|way| self.is_goal(player, way.to));
        if let Some(first) = goal.or_else(|| self.in_ring(player, &ways)) {
            return Some(ways.swap_remove(first));
        }
        let nearest = ways.iter().map(|way| way.path.len()).min()?;
        ways.retain(|way| way.path.len() <= nearest + 1);
        self.pick(player, ways, |way| way.to)
    }

    fn ways(&self, player: Place, starts: &[Coord], bases: &Bases, dared: &[Belt]) -> Vec<Way> {
        let tank = self.players[player].captain.ship.tank;
        dark_ways(&self.map.chart, bases, starts, tank, |at| {
            self.is_goal(player, at)
                || dared.contains(&encounter::belt(at)) && self.dares(player, at)
        })
    }

    fn is_laden(&self, player: Place) -> bool {
        let hold = self.players[player].captain.ship.design.spec().hold;
        self.voyage(player)
            .is_some_and(|voyage| voyage.cargo.salvage.0 * 10 >= hold.salvage.0 * 9)
    }

    /// Of the farthest belt among `open`, one by luck. In the deep two
    /// captains in three go for the one nearest to where they think the
    /// source is, and once it is found so does everybody who has a fight left
    /// there.
    fn pick<T>(&mut self, player: Place, open: Vec<T>, at: impl Fn(&T) -> Coord) -> Option<T> {
        let belt = |one: &T| encounter::belt(at(one));
        let best = open.iter().map(belt).max()?;
        let follows = !is_bold(player) || (self.knows_source() && self.to_face(player).is_some());
        let mut open: Vec<T> = open.into_iter().filter(|one| belt(one) == best).collect();
        if follows && best == Belt::Deep {
            let nearest = open.iter().map(|one| at(one).distance(self.guess)).min();
            open.retain(|one| Some(at(one).distance(self.guess)) == nearest);
        }
        let picked = self.dice.below(open.len() as u64) as usize;
        Some(open.swap_remove(picked))
    }

    /// Back to the nearest base through lit space, or on autopilot when the
    /// tank is too low for that or the way is dark.
    pub(super) fn go_home(&mut self, player: Place, at: Coord) {
        let to = outpost::bases(&self.map).nearest(at).0;
        let mut here = at;
        while here != to && self.is_open() {
            let away = here.distance(to);
            let tank = self.players[player].captain.ship.tank;
            let nearer = here
                .neighbours()
                .filter(|near| self.map.chart.is_lit(*near))
                .min_by_key(|near| near.distance(to))
                .filter(|near| near.distance(to) < away && tank >= Fuel(away.0));
            let Some(near) = nearer else {
                break;
            };
            self.jump(player, near);
            match self.free_at(player) {
                Some(at) => here = at,
                None => return,
            }
        }
        if here == to {
            self.helm(player, HelmOrder::Dock);
            return;
        }
        let fuel = outpost::bases(&self.map).nearest(here).1.0.div_ceil(2);
        if !self.is_open() || self.players[player].captain.ship.tank >= Fuel(fuel) {
            self.helm(player, HelmOrder::HandOver);
        } else {
            self.burn_out(player);
        }
    }

    /// Too little fuel even for the autopilot: on until it is gone and a tow
    /// comes, through the light if there is any.
    fn burn_out(&mut self, player: Place) {
        while let Some(at) = self.free_at(player) {
            if outpost::is_base(&self.map, at) {
                self.helm(player, HelmOrder::Dock);
                return;
            }
            let lit = at.neighbours().find(|near| self.map.chart.is_lit(*near));
            let Some(to) = lit.or_else(|| at.neighbours().next()) else {
                return;
            };
            if self.helm(player, HelmOrder::Jump { to }).is_none() {
                return;
            }
            self.deal(player);
        }
    }
}

// What else there is to fly to.
impl House {
    /// A wave of the siege that is on, if they have not won one.
    fn defend(&mut self, player: Place) {
        let me = self.players[player].me;
        let Some((id, at, foe)) = self
            .map
            .sieges
            .iter()
            .find(|siege| !siege.won_by.contains(&me))
            .map(|siege| (siege.id, siege.at, siege.foe))
        else {
            return;
        };
        let dares = self.dared(player).contains(&encounter::belt(at));
        let gets_there = self
            .docked_at(player)
            .is_some_and(|docked| outpost::reaches(&self.map, docked, at));
        let raid = self
            .raids
            .iter_mut()
            .find(|(raid, _)| *raid == id)
            .map(|(_, raid)| raid)
            .expect("every siege is watched from its first moment");
        if !gets_there {
            raid.no_way_there += 1;
            return;
        }
        if !dares {
            raid.did_not_dare += 1;
            return;
        }
        self.arm(player, at, Some(foe));
        self.dock(player, DockOrder::MoveTo { base: at });
        if self.helm(player, HelmOrder::Defend { siege: id }).is_none() {
            return;
        }
        let fought = self.told.fights.len();
        self.deal(player);
        let won = self.told.fights[fought..]
            .iter()
            .any(|fought| fought.end == FightEnd::Won);
        // The last win a siege needs has ended it.
        if let Some((_, raid)) = self.raids.iter_mut().find(|(raid, _)| *raid == id) {
            raid.won += u32::from(won);
            raid.beaten += u32::from(!won);
        }
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
        self.make_ready(player);
    }

    /// The dim sectors they could fly to and back from with `tank`, with the
    /// way to each from the base nearest to it.
    pub(super) fn to_hold(&self, player: Place, tank: Fuel) -> Vec<(Coord, Vec<Coord>)> {
        let Some(docked) = self.base(player) else {
            return Vec::new();
        };
        let bases = self.bases_from(docked);
        self.at_risk()
            .into_iter()
            .filter_map(|at| {
                let (from, _) = bases.nearest(at);
                lit_path(&self.map.chart, from, at).map(|path| (from, path))
            })
            .filter(|(_, path)| path.len() * 2 <= usize::from(tank.0))
            .collect()
    }

    /// The nearest of them that they dare to fight for.
    pub(super) fn pick_hold(&self, player: Place, tank: Fuel) -> Option<(Coord, Vec<Coord>)> {
        let dared = self.dared(player);
        let strength = strength(&self.players[player].captain.ship);
        self.to_hold(player, tank)
            .into_iter()
            .filter(|(_, path)| {
                path.last().is_some_and(|at| {
                    let lost = self.lost_with[at.index()];
                    dared.contains(&encounter::belt(*at))
                        && (lost == 0 || strength >= lost + STRONGER_BY)
                })
            })
            .min_by_key(|(_, path)| path.len())
    }

    /// Fly to one dim sector and fight for it.
    pub(super) fn hold(&mut self, player: Place) {
        if self.base(player).is_none() || !self.is_open() {
            return;
        }
        let tank = self.players[player].captain.ship.tank;
        let Some((from, path)) = self.pick_hold(player, tank) else {
            return;
        };
        if !self.can_go_on(player) {
            return;
        }
        if let Some(at) = path.last() {
            self.arm(player, *at, self.waits(*at));
        }
        if self.helm(player, HelmOrder::Launch { from }).is_none() {
            return;
        }
        if self.follow(player, &path) && self.helm(player, HelmOrder::Hold).is_some() {
            self.deal(player);
        }
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
        self.make_ready(player);
    }

    /// From an outpost with no road home, by hand over as little dark as
    /// there is on the way to one that has a road. Whoever does not make it
    /// that day has the ship towed home.
    pub(super) fn cross_over(&mut self, player: Place, from: Coord) {
        let then = self.crossing(player, from);
        self.trouble(Some(player), Wrong::CutOff { at: from, then });
        if let Some(at) = self.docked_at(player)
            && !outpost::can_move(&self.map, at, HOME)
        {
            self.helm(player, HelmOrder::TowHome);
        }
    }

    fn crossing(&mut self, player: Place, from: Coord) -> Crossing {
        if !self.is_at_helm(player) {
            return Crossing::NotAtHelm;
        }
        if !is_sound(&self.players[player].captain.ship) {
            return Crossing::NotFit;
        }
        let jumps = self.way_to_road(from).len();
        if jumps > usize::from(self.players[player].captain.ship.tank.0) {
            return Crossing::TooFar { jumps };
        }
        let before = self.told.fights.len();
        self.helm(player, HelmOrder::Launch { from });
        // Whatever stopped it on the way and left it free, it goes on.
        while let Some(here) = self.free_at(player) {
            let path = self.way_to_road(here);
            let tank = self.players[player].captain.ship.tank;
            if path.is_empty() || path.len() > usize::from(tank.0) {
                break;
            }
            self.follow(player, &path);
            if self.free_at(player) == Some(here) {
                break;
            }
        }
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
        if self.base(player).is_some() {
            return Crossing::Home;
        }
        let fought = &self.told.fights[before..];
        Crossing::Stopped {
            lost: fought.iter().filter(|one| one.end != FightEnd::Won).count(),
        }
    }

    /// The jumps to the nearest base with a road home, over as little dark as
    /// there is.
    fn way_to_road(&self, from: Coord) -> Vec<Coord> {
        let map = &self.map;
        way_across(&map.chart, from, |at| {
            at == HOME || (outpost::is_base(map, at) && outpost::reaches(map, HOME, at))
        })
        .expect("home is somewhere on the map")
    }

    /// The hunts of the day they dare, for as long as the ship is fit for
    /// more.
    pub(super) fn hunt(&mut self, player: Place) {
        while self.base(player).is_some() && self.is_open() {
            self.make_ready(player);
            if self.base(player).is_none() || !self.can_go_on(player) {
                return;
            }
            let Some((from, way, foe)) = self.pick_hunt(player) else {
                return;
            };
            if let Some(at) = way.last() {
                self.arm(player, *at, Some(foe));
            }
            if self.helm(player, HelmOrder::Launch { from }).is_none() {
                return;
            }
            self.follow(player, &way);
            if let Some(at) = self.free_at(player) {
                self.go_home(player, at);
            }
        }
    }

    /// The best paid one they dare and have not been to today, and the way to
    /// it from the base nearest to it.
    fn pick_hunt(&mut self, player: Place) -> Option<(Coord, Vec<Coord>, FoeId)> {
        let tried = &self.players[player].tried;
        let (hunt, from, path) = self
            .hunts(player)
            .into_iter()
            .filter(|(hunt, ..)| !tried.contains(&hunt.at) && self.dares_hunt(player, hunt))
            .max_by_key(|(hunt, ..)| hunt.pays)?;
        self.players[player].tried.push(hunt.at);
        Some((from, path, hunt.foe))
    }

    /// One thing worth flying to through lit space: a ship adrift, a wreck,
    /// or a lock they have the key of, whichever is nearest to a base.
    fn run_errand(&mut self, player: Place) {
        let Some(docked) = self.base(player) else {
            return;
        };
        if !self.is_open() || !self.can_go_on(player) {
            return;
        }
        let Some((from, path)) = self.pick_errand(player, docked) else {
            return;
        };
        if self.helm(player, HelmOrder::Launch { from }).is_none() {
            return;
        }
        if self.follow(player, &path) {
            self.open_lock(player);
            self.pass_fuel(player);
        }
        if let Some(at) = self.free_at(player) {
            self.go_home(player, at);
        }
    }

    fn pick_errand(&self, player: Place, docked: Coord) -> Option<(Coord, Vec<Coord>)> {
        let one = &self.players[player];
        let ship = &one.captain.ship;
        let adrift = self.map.adrift.iter().map(|adrift| adrift.at);
        let wrecks = self.map.wrecks.iter().map(|lost| lost.wreck.at);
        let locks = self
            .locks
            .iter()
            .filter(|(_, lock)| event::meets(ship, lock.spec().needs))
            .map(|(at, _)| *at);
        let bases = self.bases_from(docked);
        adrift
            .chain(wrecks)
            .chain(locks)
            .filter(|at| self.map.chart.is_lit(*at))
            .filter_map(|at| {
                let from = bases.nearest(at).0;
                lit_path(&self.map.chart, from, at).map(|path| (from, path))
            })
            .filter(|(_, path)| path.len() * 2 <= usize::from(ship.tank.0) && !path.is_empty())
            .min_by_key(|(_, path)| path.len())
    }

    fn open_lock(&mut self, player: Place) {
        let Some(at) = self.free_at(player) else {
            return;
        };
        let ship = &self.players[player].captain.ship;
        let has_key = encounter::shut(&self.map, at)
            .is_some_and(|lock| event::meets(ship, lock.spec().needs));
        if has_key && self.is_open() {
            self.helm(player, HelmOrder::OpenLock);
        }
    }

    /// Give a ship adrift here what it takes to get to its base. Its own
    /// captain flies it there, when they next look in.
    pub(super) fn pass_fuel(&mut self, player: Place) {
        let Some(at) = self.free_at(player) else {
            return;
        };
        let stranded = (0..self.players.len()).find(|other| {
            *other != player
                && match &self.players[*other].captain.whereabouts {
                    Whereabouts::Adrift(adrift) => adrift.voyage.at == at,
                    Whereabouts::Docked { .. }
                    | Whereabouts::Voyage(_)
                    | Whereabouts::Expedition(_)
                    | Whereabouts::Homeward(_) => false,
                }
        });
        let home = outpost::bases(&self.map).nearest(at).1;
        let spare = self.players[player].captain.ship.tank.0;
        let fuel = Fuel(home.0.min(spare.saturating_sub(home.0)));
        let Some(stranded) = stranded.filter(|_| fuel > Fuel(0)) else {
            return;
        };
        let to = self.players[stranded].me;
        let phase = self.map.phase;
        let [mine, theirs] = self
            .players
            .get_disjoint_mut([player, stranded])
            .expect("they are two");
        let passed = flight::pass_fuel(&mut mine.captain, &mut theirs.captain, phase, to, fuel);
        if let Ok(done) = passed {
            self.write(Some(player), done.deeds);
            self.list_adrift();
        }
    }

    /// With fuel to spare at the end of a trip, look the last sector over for
    /// a hidden site.
    fn search(&mut self, player: Place) {
        let Some(at) = self.free_at(player) else {
            return;
        };
        let home = outpost::bases(&self.map).nearest(at).1;
        let has_fuel = self.players[player].captain.ship.tank > Fuel(home.0 + 1);
        let is_worth_it = at != HOME && spoils::next_hidden(&self.map, at).is_some();
        if self.is_open() && has_fuel && is_worth_it {
            self.helm(player, HelmOrder::Scan { at });
        }
    }

    /// The ship goes out alone to a dark sector they dare, no more than a day
    /// away, or to the lit one that pays best.
    pub(super) fn send_out(&mut self, player: Place) {
        let Some(at) = self.base(player) else {
            return;
        };
        if !self.is_open() {
            return;
        }
        self.dock(player, DockOrder::Refuel);
        self.fill_rack(player);
        let one = &self.players[player];
        let ship = &one.captain.ship;
        if !is_sound(ship) {
            return;
        }
        let reach = Distance(ship.tank.0).min(SERVES);
        let bases = self.bases_from(at);
        // A captain who only sends is after what is certain every other day.
        let belts = match one.seat.habit {
            Habit::Sends if one.record.sent % 2 == 1 => Vec::new(),
            Habit::Sends | Habit::Helm { .. } => self.sends_to(player),
        };
        let front = self.front_for_autopilot(player, &bases, reach, &belts);
        let dark = belts.into_iter().find_map(|belt| {
            let open = in_reach(&self.map, &bases, reach, |target| {
                encounter::belt(target) == belt
                    && self.is_for_autopilot(target)
                    && self.dares(player, target)
            });
            (!open.is_empty()).then_some(open)
        });
        let found = match (front, dark) {
            (Some(front), _) => Some(front),
            (None, Some(open)) => self.pick(player, open, |(_, target)| *target),
            (None, None) => {
                let ship = &self.players[player].captain.ship;
                let glean = |target| {
                    spoils::glean(&self.map, target, ship, &mut Cargo::EMPTY.clone()).salvage
                };
                in_reach(&self.map, &bases, reach, |target| {
                    self.map.chart.is_lit(target)
                })
                .into_iter()
                .max_by_key(|(_, target)| glean(*target))
            }
        };
        let Some((base, target)) = found else {
            return;
        };
        if base != at && !self.dock(player, DockOrder::MoveTo { base }) {
            return;
        }
        let id = ExpeditionId(self.id());
        if self
            .helm(player, HelmOrder::SendOut { id, target })
            .is_some()
        {
            self.players[player].record.sent += 1;
        }
    }

    /// What the ship can do against the dark on its own: hold a dim sector it
    /// comes to before the night does, or take a lost one back. The nearest
    /// one that no other ship is on its way to.
    fn front_for_autopilot(
        &self,
        player: Place,
        bases: &Bases,
        reach: Distance,
        belts: &[Belt],
    ) -> Option<(Coord, Coord)> {
        let is_taken_care_of = |at: Coord| {
            self.players
                .iter()
                .any(|other| match &other.captain.whereabouts {
                    Whereabouts::Expedition(flown) => flown.target == at,
                    Whereabouts::Docked { .. }
                    | Whereabouts::Voyage(_)
                    | Whereabouts::Homeward(_)
                    | Whereabouts::Adrift(_) => false,
                })
        };
        let at_risk = self.at_risk();
        let tomorrow = (self.day.midnight() + TimeDelta::days(1)) - self.now;
        let is_in_time = |at: Coord| {
            let hours = Flight::over(bases.nearest(at).1).hours();
            TimeDelta::hours(i64::from(hours.0)) < tomorrow
        };
        in_reach(&self.map, bases, reach, |at| {
            let is_front = match encounter::known(&self.map, at) {
                Known::Taken(_) => true,
                Known::Lit { .. } => at_risk.contains(&at) && is_in_time(at),
                Known::Dark { .. } | Known::Scouted(_) => false,
            };
            is_front
                && belts.contains(&encounter::belt(at))
                && self.dares(player, at)
                && !is_taken_care_of(at)
        })
        .into_iter()
        .min_by_key(|(base, at)| base.distance(*at))
    }

    /// Dark, and not known to hold an event: those take a captain.
    fn is_for_autopilot(&self, at: Coord) -> bool {
        match encounter::known(&self.map, at) {
            Known::Dark { .. } | Known::Taken(_) => true,
            Known::Scouted(holds) => match holds.encounter {
                Encounter::Nest(_) | Encounter::Still => true,
                Encounter::Event(_) | Encounter::OldSignal => false,
            },
            Known::Lit { .. } => false,
        }
    }
}
