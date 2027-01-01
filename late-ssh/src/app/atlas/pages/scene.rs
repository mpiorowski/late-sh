//! What a page is drawn from and asks its questions of: the captain, the
//! house and the clock, as the session holds them. Pure.
//!
//! A page never works out for itself whether something can be done or what
//! it costs. It asks the rule that will do it, on a copy of the captain
//! ([`Scene::try_helm`], [`Scene::try_dock`]), so a page cannot offer what
//! the dock or the helm then refuses.

use std::collections::{HashMap, VecDeque};

use chrono::{DateTime, NaiveDate, Utc};

use crate::app::atlas::base::model::{
    DockOrder, DockRefusal, Good, OutpostRefusal, OutpostState, WareSlot,
};
use crate::app::atlas::base::{dock, outpost, store};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::expedition::{RollSeed, Salvage, Survey};
use crate::app::atlas::house::model::{HouseMap, OutpostOnMap, Siege, WorldPhase};
use crate::app::atlas::house::siege;
use crate::app::atlas::records::{FindRecord, Keeper};
use crate::app::atlas::service::rows::HouseSnapshot;
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::Ship;
use crate::app::atlas::ui::next_night;
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::hunt::{self, Hunt};
use crate::app::atlas::voyage::model::{
    Adrift, Cargo, Clock, Expedition, ExpeditionReport, HelmOrder, HelmRefusal, Homeward,
    Situation, Voyage,
};
use crate::app::atlas::voyage::rumour::{self, Ring};
use crate::app::atlas::voyage::station::{self, Counter, KnownStation};
use crate::app::atlas::world::{Coord, HOME};

/// Everything the pages are drawn from. The session fills it for every
/// frame and every key.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub me: CaptainId,
    pub captain: &'a Captain,
    /// Expeditions that are back and not read, the oldest first.
    pub reports: &'a [ExpeditionReport],
    pub house: &'a HouseSnapshot,
    pub clock: Clock,
}

/// What the ship is in the middle of, which decides the page that is on
/// show.
#[derive(Clone, Copy)]
pub(super) enum Place<'a> {
    Dock {
        at: Coord,
    },
    Event {
        voyage: &'a Voyage,
        event: EventId,
    },
    /// The fight's own screen has it.
    Fight {
        voyage: &'a Voyage,
    },
    /// Out by hand, with nothing going on.
    Out(&'a Voyage),
    Expedition(&'a Expedition),
    Homeward(&'a Homeward),
    Adrift(&'a Adrift),
}

/// The way to the nearest base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WayHome {
    pub base: Coord,
    pub jumps: u8,
    /// All of it through lit sectors with no hunt in them.
    pub lit: bool,
}

impl<'a> Scene<'a> {
    pub(super) fn map(&self) -> &'a HouseMap {
        &self.house.map
    }

    pub(super) fn ship(&self) -> &'a Ship {
        &self.captain.ship
    }

    pub(super) fn today(&self) -> NaiveDate {
        self.clock.now.date_naive()
    }

    pub(super) fn is_closed(&self) -> bool {
        match self.map().phase {
            WorldPhase::Open => false,
            WorldPhase::Closed { .. } => true,
        }
    }

    /// The page belongs to the fight's own screen then.
    pub fn is_in_a_fight(&self) -> bool {
        match self.place() {
            Place::Fight { .. } => true,
            Place::Dock { .. }
            | Place::Event { .. }
            | Place::Out(_)
            | Place::Expedition(_)
            | Place::Homeward(_)
            | Place::Adrift(_) => false,
        }
    }

    pub(super) fn place(&self) -> Place<'a> {
        match &self.captain.whereabouts {
            Whereabouts::Docked { at } => Place::Dock { at: *at },
            Whereabouts::Voyage(voyage) => match &voyage.now {
                Situation::Clear => Place::Out(voyage),
                Situation::Event { event } => Place::Event {
                    voyage,
                    event: *event,
                },
                Situation::Fight { .. } => Place::Fight { voyage },
            },
            Whereabouts::Expedition(flown) => Place::Expedition(flown),
            Whereabouts::Homeward(homeward) => Place::Homeward(homeward),
            Whereabouts::Adrift(adrift) => Place::Adrift(adrift),
        }
    }

    /// The sector the captain's eye starts at: where the ship is, or where
    /// it is going while nobody is at the helm.
    pub(super) fn at(&self) -> Coord {
        match self.place() {
            Place::Dock { at } => at,
            Place::Event { voyage, .. } | Place::Fight { voyage } | Place::Out(voyage) => voyage.at,
            Place::Expedition(flown) => flown.target,
            Place::Homeward(homeward) => homeward.to,
            Place::Adrift(adrift) => adrift.voyage.at,
        }
    }

    /// What is in the hold, while there is a trip for it to be at risk on.
    pub(super) fn cargo(&self) -> Option<&'a Cargo> {
        match self.place() {
            Place::Event { voyage, .. } | Place::Fight { voyage } | Place::Out(voyage) => {
                Some(&voyage.cargo)
            }
            Place::Homeward(homeward) => Some(&homeward.cargo),
            Place::Adrift(adrift) => Some(&adrift.voyage.cargo),
            Place::Dock { .. } | Place::Expedition(_) => None,
        }
    }

    /// Somebody by name: "You" for the captain who looks.
    pub(super) fn who(&self, captain: Option<CaptainId>) -> &'a str {
        match captain {
            Some(captain) if captain == self.me => "You",
            Some(captain) => self
                .house
                .captains
                .get(&captain)
                .map_or("Someone", String::as_str),
            None => "Someone",
        }
    }

    /// The same in the middle of a sentence.
    pub(super) fn whom(&self, captain: Option<CaptainId>) -> &'a str {
        match self.who(captain) {
            "You" => "you",
            "Someone" => "someone",
            name => name,
        }
    }

    pub(super) fn finds(&self, at: Coord) -> &'a [FindRecord] {
        self.house.finds.get(&at).map_or(&[], Vec::as_slice)
    }

    /// Who won a sector from the dark, every time it was.
    pub(super) fn keepers(&self, at: Coord) -> &'a [Keeper] {
        self.house.keepers.get(&at).map_or(&[], Vec::as_slice)
    }

    /// Every station that is found, as far as this captain knows it.
    pub(super) fn stations(&self) -> Vec<KnownStation<'a>> {
        station::known(self.map(), &self.house.finds, Some(self.captain))
    }

    pub(super) fn station(&self, at: Coord) -> Option<KnownStation<'a>> {
        self.stations().into_iter().find(|station| station.at == at)
    }

    /// The counter the ship stands at on a trip by hand. One in a sector the
    /// dark took is shut.
    pub(super) fn counter(&self) -> Option<Counter> {
        let Place::Out(voyage) = self.place() else {
            return None;
        };
        let is_open = !self.is_closed() && self.map().chart.is_lit(voyage.at);
        self.station(voyage.at)
            .filter(|_| is_open)
            .and_then(|station| station.counter)
    }

    /// Where the captain heard that a station is, one ring for each.
    pub(super) fn rings(&self) -> Vec<Ring> {
        rumour::rings(self.map(), self.captain)
    }

    /// When the dark takes what it is on.
    pub(super) fn next_night(&self) -> DateTime<Utc> {
        next_night(self.clock.now)
    }

    /// Finds of the captain's own in a sector that have no name yet.
    pub(super) fn to_name(&self, at: Coord) -> Vec<&'a FindRecord> {
        self.finds(at)
            .iter()
            .filter(|find| find.name.is_none())
            .filter(|find| self.is_mine(find))
            .collect()
    }

    pub(super) fn is_mine(&self, find: &FindRecord) -> bool {
        find.finder
            .as_ref()
            .is_some_and(|finder| finder.user_id == self.me.0)
    }

    pub(super) fn outpost(&self, at: Coord) -> Option<OutpostState> {
        self.map()
            .outposts
            .iter()
            .find(|outpost| outpost.at == at)
            .map(|OutpostOnMap { state, .. }| *state)
    }

    pub(super) fn siege(&self, at: Coord) -> Option<&'a Siege> {
        self.map()
            .sieges
            .iter()
            .find(|siege| siege.at == at && siege::goes_on(siege, self.clock.now))
    }

    /// The captain's hunts of the day, the ones they won first.
    pub(super) fn hunts(&self) -> Vec<Hunt> {
        hunt::today(self.map(), self.me, self.today(), self.captain)
    }

    /// The hunt that is still to be won at `at`: whoever jumps there is in a
    /// fight.
    pub(super) fn hunt(&self, at: Coord) -> Option<Hunt> {
        self.hunts()
            .into_iter()
            .find(|hunt| hunt.at == at && !hunt.done)
    }

    /// Where the source is, once somebody has been told. It asks only about
    /// sectors that are known, so it gives nothing away.
    pub(super) fn source(&self) -> Option<Coord> {
        let map = self.map();
        Coord::all()
            .filter(|at| map.chart.survey(*at) != Survey::Dark)
            .find(|at| map.world.is_source(*at))
    }

    /// What the helm says to an order: `Ok` when it would do it. What would
    /// come of it is nobody's business before it does.
    pub(super) fn try_helm(&self, order: HelmOrder) -> Result<(), HelmRefusal> {
        const NO_LUCK: RollSeed = RollSeed(0);
        let mut copy = self.captain.clone();
        flight::act(&mut copy, self.me, self.map(), order, self.clock, NO_LUCK).map(|_| ())
    }

    /// The captain as an order at the dock would leave them.
    pub(super) fn try_dock(&self, order: DockOrder) -> Result<Captain, DockRefusal> {
        let mut copy = self.captain.clone();
        dock::act(&mut copy, self.map(), order, self.today()).map(|()| copy)
    }

    /// The price of an order at the dock. `None` for what has no price or
    /// would be refused for anything but it.
    pub(super) fn price(&self, order: DockOrder) -> Option<Salvage> {
        dock::price(self.captain, self.map(), order, self.today())
    }

    /// Whether somebody at home would sign on to this ship for nothing, as
    /// they do when it is short of hands.
    pub(super) fn hires_for_nothing(&self) -> bool {
        let mut at_home = self.captain.clone();
        at_home.whereabouts = Whereabouts::Docked { at: HOME };
        let stock = store::stock(self.map(), HOME, self.today());
        let wares = stock.map_or_else(Vec::new, |stock| stock.wares);
        (0..).map(WareSlot).zip(&wares).any(|(ware, on_sale)| {
            let price = dock::price(&at_home, self.map(), DockOrder::Buy { ware }, self.today());
            matches!(on_sale.good, Good::Crew(_)) && price == Some(Salvage(0))
        })
    }

    /// Whether an outpost can be started at `at` with what is in the bank.
    pub(super) fn try_start(&self, at: Coord) -> Result<(), OutpostRefusal> {
        let mut copy = self.captain.clone();
        outpost::start(&mut copy, self.map(), at, self.captain.bank).map(|_| ())
    }

    pub(super) fn try_give(&self, at: Coord) -> Result<(), OutpostRefusal> {
        let mut copy = self.captain.clone();
        outpost::give(&mut copy, self.map(), at, self.captain.bank).map(|_| ())
    }

    /// The jumps from `from` to the nearest sector that is what is wanted,
    /// with nothing dark and no fight on the way. `None` when there is no
    /// such way.
    fn lit_way(&self, from: Coord, is_there: impl Fn(Coord) -> bool) -> Option<Vec<Coord>> {
        let chart = &self.map().chart;
        let hunts = self.hunts();
        let is_safe =
            |at: Coord| chart.is_lit(at) && !hunts.iter().any(|hunt| hunt.at == at && !hunt.done);
        let mut came: HashMap<Coord, Coord> = HashMap::new();
        let mut open = VecDeque::from([from]);
        while let Some(at) = open.pop_front() {
            for near in at.neighbours() {
                if near == from || came.contains_key(&near) {
                    continue;
                }
                if is_there(near) {
                    let mut way = vec![near];
                    let mut back = at;
                    while back != from {
                        way.push(back);
                        back = came[&back];
                    }
                    way.reverse();
                    return Some(way);
                }
                if is_safe(near) {
                    came.insert(near, at);
                    open.push_back(near);
                }
            }
        }
        None
    }

    /// The nearest base by jumps: through the light if there is a way, else
    /// as straight as a ship can fly.
    pub(super) fn way_home(&self, from: Coord) -> Option<WayHome> {
        let map = self.map();
        if outpost::is_base(map, from) {
            return None;
        }
        if let Some(way) = self.lit_way(from, |at| outpost::is_base(map, at)) {
            return way.last().map(|base| WayHome {
                base: *base,
                jumps: u8::try_from(way.len()).unwrap_or(u8::MAX),
                lit: true,
            });
        }
        std::iter::once(HOME)
            .chain(outpost::bases(map).outposts().iter().copied())
            .min_by_key(|base| jumps(from, *base))
            .map(|base| WayHome {
                base,
                jumps: jumps(from, base),
                lit: false,
            })
    }
}

/// Jumps between two sectors with nothing in the way: a jump goes to any of
/// the eight around.
pub(super) fn jumps(from: Coord, to: Coord) -> u8 {
    from.x().abs_diff(to.x()).max(from.y().abs_diff(to.y()))
}
