//! The house of a run: the map, the captains and the clock. It does what the
//! service does, with nothing of the service in it: it hands the rules a
//! captain and the map, and writes what they answer to both. What the clock
//! does by itself is [`House::night`], and what a captain does with a day is
//! `captain.rs`.

use std::collections::VecDeque;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use super::bearings::Lookout;
use super::chronicle::{
    Chronicle, Dark, Day, Dusk, Entry, Flow, Flown, Front, Moved, Offer, Out, Place, Played, Raid,
    Record, RingEnd, Trouble, Waits, Wrong, place,
};
use super::kit;
use super::lists::Lists;
use super::roster::{Habit, Seat};
use super::source::{Away, Bouts, Patience, Wait};
use super::trials::{Cap, Tally, Trials};
use super::ways::Ear;
use crate::app::atlas::base::{dock, outpost, stowage};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::model::Tier;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{RollSeed, Salvage};
use crate::app::atlas::house::model::{
    AdriftOnMap, Deed, HouseMap, LogLine, OwnedWreck, WorldPhase,
};
use crate::app::atlas::house::{ending, night, siege, signal};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::{CaptainId, SiegeId, WreckId};
use crate::app::atlas::voyage::encounter::{self, Belt};
use crate::app::atlas::voyage::model::{Cargo, Clock, ExpeditionEnd, Facing, VoyageEnd, Wreck};
use crate::app::atlas::voyage::{expedition, flight};
use crate::app::atlas::world::{
    Coord, DOORSTEP, Dice, HOME, SHALLOWS, SiteSlot, Stream, WALL_RADIUS, World, WorldSeed,
};

/// How long after they last played a captain still counts, as in the service.
const ACTIVE_FOR: TimeDelta = TimeDelta::days(7);
/// Days the house is measured against itself over.
const WEEK: u32 = 7;

/// A run that is over.
pub(super) struct Run {
    pub told: Chronicle,
    /// Every captain who has joined, and the map, as the last day left them.
    pub captains: Vec<Captain>,
    pub map: HouseMap,
}

pub(super) const BELTS: [Belt; 4] = [Belt::Near, Belt::Mid, Belt::Far, Belt::Deep];

/// One captain, and what the person at the helm remembers.
pub(super) struct Player {
    pub me: CaptainId,
    pub seat: Seat,
    pub captain: Captain,
    pub record: Record,
    /// What of `Record::banked` the house has had its share of.
    pub shared: u32,
    /// When they last gave an order.
    pub played: Option<DateTime<Utc>>,
    /// Their last loss in each belt, for as long as it keeps them away, the
    /// last hunt they lost there, and the last time the ship came back beaten
    /// from there on its own.
    pub burnt: [Option<Loss>; BELTS.len()],
    pub shaken: [Option<Loss>; BELTS.len()],
    pub turned: [Option<Loss>; BELTS.len()],
    /// How often in a row they lost to each voice of the Old Signal, by
    /// `VoiceId`, until they win against it or have its answer.
    pub outsung: [u32; VoiceId::ALL.len()],
    /// Whether they stay away from a voice until they have its answer.
    pub waits: [Wait; VoiceId::ALL.len()],
    /// Whether they leave a voice alone because they win next to nothing against it
    /// with the best they have, by `VoiceId`, as they saw it when they last got
    /// ready.
    pub given_up: [Away; VoiceId::ALL.len()],
    /// What they have thought of for the source.
    pub lists: Lists,
    /// The foes that the ship was last fitted out for.
    pub fitted_for: Vec<FoeId>,
    /// The hunts of the day they have been to, and the sectors they have
    /// looked into today and thought better of.
    pub tried: Vec<Coord>,
    pub avoided: Vec<Coord>,
    /// What they have found and not named yet.
    pub to_name: Vec<(Coord, SiteSlot)>,
    /// How often they left a base today.
    pub flown_today: u32,
    /// Whether it has been said that today ended early.
    pub is_cut_short: bool,
    /// Fights since the last one they won.
    pub since_won: u32,
    /// When something was last put into the ship.
    pub built_on: Day,
    /// Whether it has been said that there is nothing left to buy.
    pub is_done: bool,
}

/// A fight lost, or an expedition turned back.
#[derive(Clone, Copy)]
pub(super) struct Loss {
    pub strength: u32,
    pub on: DateTime<Utc>,
    /// How many in a row in the same belt, with a ship no stronger.
    pub times: i32,
}

pub(super) struct House {
    dark: Dark,
    pub map: HouseMap,
    pub players: Vec<Player>,
    pub day: Day,
    pub now: DateTime<Utc>,
    pub dice: Dice,
    ids: u128,
    /// By sector, the strongest ship that lost there.
    pub lost_with: Vec<u32>,
    pub ear: Ear,
    /// Where the house thinks the source is.
    pub guess: Coord,
    /// Where a ship of the house has heard static.
    pub static_at: Option<Coord>,
    pub source_reached: bool,
    /// By sector, whether it was ever lit.
    lit_once: Vec<bool>,
    /// The standing outposts with no road to home, and since when.
    pub cut: Vec<(Coord, Day)>,
    /// The front as it was this morning, and what moved since noon.
    front: Front,
    moved: Moved,
    /// The locks of the lit sectors nobody has opened.
    pub locks: Vec<(Coord, LockId)>,
    /// The sieges going on, and who has come to each.
    pub raids: Vec<(SiegeId, Raid)>,
    /// What each captain at the helm was offered today.
    pub offers: Vec<Offer>,
    /// What they made of the bearing of the day.
    pub lookout: Lookout,
    /// How the house has done against each voice of this world, by `VoiceId`.
    pub bouts: [Bouts; VoiceId::ALL.len()],
    /// How long its plan has waited for each, by `VoiceId`.
    pub patience: [Patience; VoiceId::ALL.len()],
    /// What everybody knows of how ships do at the source.
    pub trials: Trials,
    pub told: Chronicle,
}

/// Play the house of `seats` from the opening of the world of `seed` on, for
/// so many days, into the worlds after it if it gets that far.
pub(super) fn play(seats: Vec<Seat>, seed: WorldSeed, days: u32, dark: Dark) -> Run {
    let mut house = House::open(seats, seed, dark);
    for _ in 0..days {
        house.play_a_day();
    }
    house.close()
}

impl House {
    /// The evening before the first day.
    pub(super) fn open(seats: Vec<Seat>, seed: WorldSeed, dark: Dark) -> House {
        House {
            dark,
            map: ending::open(World::new(seed), 0),
            players: Vec::new(),
            day: Day(0),
            now: Day(1).midnight(),
            dice: Dice::new(seed.0, Stream::Voyage),
            ids: 0,
            lost_with: vec![0; Coord::all().count()],
            ear: Ear::deaf(),
            guess: HOME,
            static_at: None,
            source_reached: false,
            lit_once: vec![false; Coord::all().count()],
            cut: Vec::new(),
            front: Front::default(),
            moved: Moved::default(),
            locks: Vec::new(),
            raids: Vec::new(),
            offers: Vec::new(),
            lookout: Lookout::default(),
            bouts: Default::default(),
            patience: [Patience::since(Day(0)); VoiceId::ALL.len()],
            trials: Trials::new(Cap::OF_A_RUN),
            told: Chronicle {
                seats,
                worlds: vec![Played {
                    seed,
                    opened: Day(1),
                    fell: None,
                    sung: Default::default(),
                }],
                days: Vec::new(),
                fights: Vec::new(),
                flights: Vec::new(),
                choices: Vec::new(),
                carried: Vec::new(),
                called: Vec::new(),
                bought: Vec::new(),
                heard: Vec::new(),
                finished: Vec::new(),
                books: Vec::new(),
                log: Vec::new(),
                wrongs: Vec::new(),
                waits: Waits::default(),
                given_up: Vec::new(),
                moved_on: Vec::new(),
                trials: Tally::default(),
            },
        }
    }

    pub(super) fn play_a_day(&mut self) {
        self.day = Day(self.day.0 + 1);
        self.moved = Moved::default();
        self.night();
        self.join();
        self.mind_the_plan();
        self.look_at_the_front();
        self.noon();
        self.dusk();
    }

    pub(super) fn close(mut self) -> Run {
        if self.is_open() {
            self.list_unfound();
        }
        self.told.trials = self.trials.tally();
        let captains = self.players.into_iter().map(|player| player.captain);
        Run {
            told: self.told,
            captains: captains.collect(),
            map: self.map,
        }
    }

    /// What the clock does from one noon to the next, in steps short enough
    /// that no siege slips between two of them.
    fn night(&mut self) {
        let noon = self.day.noon();
        self.now = noon - TimeDelta::days(1);
        while self.now < noon {
            let before = self.now;
            self.now += siege::MOMENT;
            if before < self.day.midnight() && self.day.midnight() <= self.now {
                self.judge_the_bearing();
                self.nightfall();
            }
            if let WorldPhase::Closed { next_at, .. } = self.map.phase
                && next_at <= self.now
            {
                self.open_next();
            }
            for player in 0..self.players.len() {
                self.bring_in(player);
            }
            if self.is_open() {
                self.count_active();
                self.end_sieges();
                self.settle_signal();
                self.open_siege();
            }
        }
    }

    /// The dark comes for its share. It is measured by who gave an order the
    /// day before.
    fn nightfall(&mut self) {
        match self.dark {
            Dark::Falls => {}
            Dark::Sleeps => return,
        }
        let day = self.day.midnight().date_naive();
        let day_before = night::day_before(day);
        let played = self
            .players
            .iter()
            .filter(|player| player.played.is_some_and(|at| day_before.contains(&at)));
        let deeds = night::fall(&self.map, played.count() as u32, day);
        self.write(None, deeds);
    }

    /// The morning: which roads are cut, and who can do something about what
    /// went dim.
    fn look_at_the_front(&mut self) {
        let cut: Vec<Coord> = outpost::bases(&self.map)
            .outposts()
            .iter()
            .copied()
            .filter(|base| !outpost::reaches(&self.map, HOME, *base))
            .collect();
        self.cut.retain(|(base, _)| cut.contains(base));
        for base in cut {
            if !self.cut.iter().any(|(known, _)| *known == base) {
                self.cut.push((base, self.day));
            }
        }
        for (base, since) in self.cut.clone() {
            let days = self.day.0 - since.0;
            if days > 0 && days.is_multiple_of(WEEK) {
                self.trouble(None, Wrong::RoadStaysCut { base, days });
            }
        }
        let at_helm: Vec<Place> = (0..self.players.len())
            .filter(|player| self.is_there(*player) && self.is_at_helm(*player))
            .collect();
        let could = |is: &dyn Fn(Place) -> bool| at_helm.iter().filter(|by| is(**by)).count();
        // The first tank of a day is free, so all of them are asked with a full
        // one.
        let tank = |by: Place| stowage::tank_size(&self.players[by].captain.ship);
        self.front = match self.is_open() {
            true => Front {
                dim: self.at_risk().len(),
                at_helm: at_helm.len(),
                reached_by: could(&|by| !self.to_hold(by, tank(by)).is_empty()),
                dared_by: could(&|by| self.pick_hold(by, tank(by)).is_some()),
            },
            false => Front::default(),
        };
        let nobody = self.front.dared_by == 0 && self.front.at_helm > 0;
        match self.dark {
            Dark::Falls if nobody => self.trouble(None, Wrong::NoFront(self.front)),
            Dark::Falls | Dark::Sleeps => {}
        }
    }

    /// The dim sectors that are lost the next night if nobody holds them.
    pub(super) fn at_risk(&self) -> Vec<Coord> {
        Coord::all()
            .filter(|at| self.map.chart.is_dim(*at) && !night::is_kept(&self.map, *at))
            .collect()
    }

    /// Whoever opens the atlas for the first time today.
    pub(super) fn join(&mut self) {
        while let Some(seat) = self.told.seats.get(self.players.len()).copied()
            && seat.joins <= self.day
        {
            let by = self.players.len();
            let me = CaptainId(Uuid::from_u128(by as u128 + 1));
            let captain = dock::new_captain(&self.map.world, me, self.now.date_naive());
            let purse = captain.bank;
            self.players.push(Player {
                me,
                seat,
                captain,
                record: Record::default(),
                shared: 0,
                played: None,
                burnt: [None; BELTS.len()],
                shaken: [None; BELTS.len()],
                turned: [None; BELTS.len()],
                outsung: [0; VoiceId::ALL.len()],
                waits: [Wait::NotYet; VoiceId::ALL.len()],
                given_up: [Away::No; VoiceId::ALL.len()],
                lists: Lists::default(),
                fitted_for: Vec::new(),
                tried: Vec::new(),
                avoided: Vec::new(),
                to_name: Vec::new(),
                flown_today: 0,
                is_cut_short: false,
                since_won: 0,
                built_on: self.day,
                is_done: false,
            });
            self.book(by, Flow::Purse, i64::from(purse.0));
        }
    }

    /// Everybody who plays today looks in, the first one another one every
    /// day.
    fn noon(&mut self) {
        if !self.knows_source() {
            self.guess = self.ear.guess(&self.map.chart);
        }
        self.offers.clear();
        self.lookout = Lookout::default();
        let crew = self.players.len();
        for turn in 0..crew {
            let player = (turn + self.day.0 as usize) % crew;
            if self.is_there(player) {
                self.look_in(player);
            }
        }
    }

    pub(super) fn is_there(&self, player: Place) -> bool {
        self.players[player].seat.plays_on(player, self.day)
    }

    pub(super) fn is_at_helm(&self, player: Place) -> bool {
        match self.players[player].seat.habit {
            Habit::Helm { .. } => true,
            Habit::Sends => false,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        match self.map.phase {
            WorldPhase::Open => true,
            WorldPhase::Closed { .. } => false,
        }
    }

    pub(super) fn id(&mut self) -> Uuid {
        self.ids += 1;
        Uuid::from_u128(self.ids)
    }

    pub(super) fn luck(&mut self) -> RollSeed {
        RollSeed(self.dice.next())
    }

    pub(super) fn clock(&self) -> Clock {
        Clock {
            now: self.now,
            hour: Duration::from_secs(3600),
        }
    }

    pub(super) fn book(&mut self, by: Place, flow: Flow, change: i64) {
        if change != 0 {
            self.told.books.push(Entry {
                day: self.day,
                by,
                flow,
                change,
            });
        }
    }

    /// Book what a rule brought in under `flow`, but for what of it came out
    /// of a wreck. The wrecks of `deeds` are on the map still.
    pub(super) fn book_haul(&mut self, by: Place, flow: Flow, change: i64, deeds: &[Deed]) {
        let salvaged: i64 = deeds
            .iter()
            .filter_map(|deed| {
                if let Deed::WreckRecovered { wreck, owed, .. } = deed {
                    let lost = self
                        .map
                        .wrecks
                        .iter()
                        .find(|lost| lost.wreck.id == *wreck)?;
                    Some(i64::from(lost.wreck.cargo.salvage.0) - i64::from(owed.salvage.0))
                } else {
                    None
                }
            })
            .sum();
        let from_wrecks = salvaged.min(change).max(0);
        self.book(by, Flow::Wreck, from_wrecks);
        self.book(by, flow, change - from_wrecks);
    }

    pub(super) fn trouble(&mut self, by: Option<Place>, what: Wrong) {
        self.told.wrongs.push(Trouble {
            day: self.day,
            by,
            what,
        });
    }

    /// They gave an order, which is what the house counts them for: at the
    /// helm, in a fight, or for an outpost. A ship that lands by itself is
    /// none.
    pub(super) fn has_played(&mut self, player: Place) {
        self.players[player].played = Some(self.now);
        self.count_active();
    }

    fn count_active(&mut self) {
        let since = self.now - ACTIVE_FOR;
        let active = self
            .players
            .iter()
            .filter(|player| player.played.is_some_and(|played| played >= since));
        self.map.active = active.count() as u32;
    }

    /// Land what is due: an expedition, a ship on autopilot, a tow.
    fn bring_in(&mut self, player: Place) {
        let one = &mut self.players[player];
        match &one.captain.whereabouts {
            Whereabouts::Docked { .. } | Whereabouts::Voyage(_) => return,
            Whereabouts::Expedition(_) | Whereabouts::Homeward(_) | Whereabouts::Adrift(_) => {}
        }
        let bank = one.captain.bank;
        let before = wealth(&one.captain);
        let hull = one.captain.ship.hull;
        let landed = expedition::land(&mut one.captain, one.me, &self.map, self.now);
        let ended = flight::come_home(&mut one.captain, self.now);
        one.record.banked += one.captain.bank.0 - bank.0;
        let change = wealth(&one.captain) - before;
        let ship = &one.captain.ship;
        let hull_cost = percent(
            hull.0.saturating_sub(ship.hull.0),
            ship.design.spec().hull.0,
        );
        if let Some((report, deeds)) = landed {
            let flow = match report.end {
                ExpeditionEnd::TurnedBack { .. } => {
                    self.players[player].record.turned_back += 1;
                    self.turned_back(player, report.flown.target);
                    Flow::ExpeditionNew
                }
                ExpeditionEnd::Won { .. } => {
                    self.came_through(player, report.flown.target);
                    Flow::ExpeditionNew
                }
                ExpeditionEnd::Event { .. } | ExpeditionEnd::Still => Flow::ExpeditionNew,
                ExpeditionEnd::Held { .. } | ExpeditionEnd::TookBack { .. } => {
                    self.came_through(player, report.flown.target);
                    Flow::ExpeditionFront
                }
                ExpeditionEnd::AlreadyLit => Flow::ExpeditionLit,
                ExpeditionEnd::Static => {
                    self.hear_static(player, report.flown.target);
                    Flow::ExpeditionNew
                }
            };
            self.book_haul(player, flow, change, &deeds);
            self.told.flights.push(Flown {
                end: report.end,
                brought: report.brought.salvage,
                hull_cost,
            });
            self.note_news(player);
            self.write(Some(player), deeds);
        }
        if let Some(VoyageEnd::Docked { .. }) = ended {
            self.book(player, Flow::Tow, change);
            let at = &mut self.players[player].captain.whereabouts;
            if let Whereabouts::Docked { at } = at {
                *at = outpost::shelter(&self.map, *at);
            }
        }
    }

    /// Put the finished world away and open the next one, with everybody in
    /// it from the start again.
    fn open_next(&mut self) {
        let seed = WorldSeed(self.dice.next());
        self.count_active();
        self.map = ending::open(World::new(seed), self.map.active);
        for ring in &mut self.told.heard {
            ring.end = ring.end.or(Some(RingEnd::WorldOver));
        }
        self.told.worlds.push(Played {
            seed,
            opened: self.day,
            fell: None,
            sung: Default::default(),
        });
        self.lost_with.fill(0);
        self.ear = Ear::deaf();
        self.static_at = None;
        self.source_reached = false;
        self.bouts = Default::default();
        self.trials.begin_world();
        self.lit_once.fill(false);
        self.cut.clear();
        self.locks.clear();
        self.raids.clear();
        for player in 0..self.players.len() {
            let one = &mut self.players[player];
            let old = wealth(&one.captain);
            one.captain =
                ending::carry_over(&one.captain, &self.map.world, one.me, self.now.date_naive());
            one.shared = one.record.banked;
            one.burnt = [None; BELTS.len()];
            one.shaken = [None; BELTS.len()];
            one.turned = [None; BELTS.len()];
            one.outsung = [0; VoiceId::ALL.len()];
            one.waits = [Wait::NotYet; VoiceId::ALL.len()];
            one.given_up = [Away::No; VoiceId::ALL.len()];
            one.fitted_for.clear();
            one.to_name.clear();
            one.built_on = self.day;
            one.is_done = false;
            let purse = i64::from(one.captain.bank.0);
            self.book(player, Flow::OldWorld, -old);
            self.book(player, Flow::Purse, purse);
        }
        self.write(None, vec![Deed::WorldOpened]);
    }

    fn settle_signal(&mut self) {
        let (after, mut deeds) = signal::settle(&self.map.signal, self.map.active, self.now);
        // Its last win lights the source; with none, the house does.
        if deeds.contains(&Deed::HeartFell) {
            deeds.push(Deed::Lit { at: self.source() });
        }
        self.move_signal(after);
        self.write(None, deeds);
    }

    fn open_siege(&mut self) {
        let luck = self.luck();
        let id = SiegeId(self.id());
        let due = siege::due(&self.map, id, self.map.active, self.now, luck);
        let Some((siege, deed)) = due else {
            return;
        };
        self.raids.push((
            id,
            Raid {
                at: siege.at,
                foe: siege.foe,
                opened: self.day,
                needs: siege.needs,
                won: 0,
                beaten: 0,
                no_way_there: 0,
                did_not_dare: 0,
            },
        ));
        self.map.sieges.push(siege);
        self.write(None, vec![deed]);
    }

    /// End every siege that is over: whoever won is paid, and ships at a base
    /// that fell are taken in.
    pub(super) fn end_sieges(&mut self) {
        for siege in std::mem::take(&mut self.map.sieges) {
            let standing = self
                .map
                .outposts
                .iter_mut()
                .find(|outpost| outpost.at == siege.at)
                .expect("a siege is of an outpost");
            let Some(verdict) = siege::verdict(&siege, standing.state, self.now) else {
                self.map.sieges.push(siege);
                continue;
            };
            standing.state = verdict.outpost;
            for winner in &siege.won_by {
                self.pay(place(*winner), Flow::SiegeHeld, verdict.pay);
            }
            let at = self
                .raids
                .iter()
                .position(|(id, _)| *id == siege.id)
                .expect("every siege is watched from its first moment");
            let (_, raid) = self.raids.remove(at);
            self.write(None, vec![verdict.deed]);
            if !outpost::is_base(&self.map, siege.at) {
                self.trouble(None, Wrong::SiegeLost(raid));
                let clock = self.clock();
                for player in 0..self.players.len() {
                    let captain = &mut self.players[player].captain;
                    let deed = flight::base_fell(captain, &self.map, siege.at, clock);
                    self.write(Some(player), deed.into_iter().collect());
                }
            }
        }
    }

    fn pay(&mut self, player: Place, flow: Flow, salvage: Salvage) {
        let bank = &mut self.players[player].captain.bank;
        *bank = Salvage(bank.0 + salvage.0);
        self.book(player, flow, i64::from(salvage.0));
    }

    /// Write what `by` did, or the house if it is nobody's, to the map and to
    /// the log, with whatever comes of it: what `service/ledger.rs` does to
    /// the rows.
    pub(super) fn write(&mut self, by: Option<Place>, deeds: Vec<Deed>) {
        let mut to_do: VecDeque<(Option<Place>, Deed)> =
            deeds.into_iter().map(|deed| (by, deed)).collect();
        while let Some((by, deed)) = to_do.pop_front() {
            let captain = by.map(|by| self.players[by].me);
            self.told.log.push((
                self.day,
                LogLine {
                    at: self.now,
                    captain,
                    deed: deed.clone(),
                },
            ));
            for follows in self.apply(by, deed).into_iter().rev() {
                to_do.push_front((None, follows));
            }
        }
    }

    /// Do one deed to the map. The house's own that come of it.
    fn apply(&mut self, by: Option<Place>, deed: Deed) -> Vec<Deed> {
        let whose = || by.expect("a captain's deed is somebody's");
        match deed {
            Deed::Scouted { at } => self.map.chart.scout(at),
            Deed::Lit { at } => {
                self.map.chart.light(at);
                self.lit_once[at.index()] = true;
                self.ear.hear(&self.map.world, at);
                self.found_in_rings();
                self.locks
                    .extend(encounter::shut(&self.map, at).map(|lock| (at, lock)));
                if let Some(by) = by {
                    self.players[by].record.lit += 1;
                }
            }
            Deed::Found { at, slot } => {
                self.map.chart.find(at, slot);
                self.players[whose()].to_name.push((at, slot));
            }
            Deed::LockOpened { at, .. } => {
                self.map.opened.push(at);
                self.locks.retain(|(shut, _)| *shut != at);
            }
            Deed::Wrecked { at, cargo, .. } => {
                if cargo != Cargo::EMPTY {
                    let wreck = Wreck {
                        id: WreckId(self.id()),
                        at,
                        cargo,
                        fell_at: self.now,
                    };
                    let owner = Some(self.players[whose()].me);
                    self.map.wrecks.push(OwnedWreck { wreck, owner });
                }
            }
            Deed::WreckRecovered {
                wreck, owner, owed, ..
            } => {
                self.map.wrecks.retain(|lost| lost.wreck.id != wreck);
                if let Some(owner) = owner.map(place) {
                    self.pay(owner, Flow::WreckReturned, owed.salvage);
                    self.players[owner].captain.locker.extend(owed.items);
                }
            }
            Deed::WaveBeaten { siege, .. } => {
                let me = self.players[whose()].me;
                for on in self.map.sieges.iter_mut().filter(|on| on.id == siege) {
                    on.won_by.push(me);
                }
                self.end_sieges();
            }
            Deed::VoiceBeaten { voice } => {
                return self.beat_signal(whose(), Facing::Voice(voice));
            }
            Deed::HeartBeaten => return self.beat_signal(whose(), Facing::Heart),
            Deed::HeartFell => {
                self.list_unfound();
                self.map.phase = ending::close(self.now);
                let world = self.told.worlds.last_mut().expect("a world is played");
                world.fell = Some(self.day);
            }
            Deed::WentAdrift { .. } => self.list_adrift(),
            Deed::Held { at } => {
                self.moved.held += 1;
                self.win_back(whose(), at);
            }
            Deed::TakenBack { at } => {
                self.moved.taken_back += 1;
                self.win_back(whose(), at);
            }
            // What waits there now is not what beat anybody there before.
            Deed::WentDim { sectors, .. } => {
                self.moved.dimmed += sectors.len();
                for at in sectors.iter().copied() {
                    self.map.chart.dim(at);
                    self.lost_with[at.index()] = 0;
                }
            }
            Deed::Lost { sectors, .. } => {
                self.moved.lost += sectors.len();
                for at in sectors.iter().copied() {
                    self.map.chart.take(at);
                    self.lost_with[at.index()] = 0;
                }
            }
            Deed::BearingTaken { nth, .. } => {
                let took = self.map.bearings.take(self.now.date_naive());
                assert_eq!(took, Some(nth), "it is the next one of its day");
            }
            // Its sector comes onto the chart by the deed after this one.
            Deed::FixMade => {
                self.map.bearings.fix();
                self.guess = self.source();
            }
            // What these did to the map is done by whoever wrote them.
            Deed::Named { .. }
            | Deed::CrewLost { .. }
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
            | Deed::HeartShut => {}
        }
        Vec::new()
    }

    /// A shade is beaten, and the light is steady there again.
    fn win_back(&mut self, by: Place, at: Coord) {
        self.map.chart.light(at);
        self.players[by].record.held += 1;
    }

    fn beat_signal(&mut self, by: Place, what: Facing) -> Vec<Deed> {
        let me = self.players[by].me;
        let (after, follows) =
            signal::beaten(&self.map.signal, me, what, self.map.active, self.now);
        self.move_signal(after);
        follows
    }

    /// Whoever waits for fuel right now.
    pub(super) fn list_adrift(&mut self) {
        self.map.adrift = self
            .players
            .iter()
            .filter_map(|player| match &player.captain.whereabouts {
                Whereabouts::Adrift(adrift) => Some(AdriftOnMap {
                    captain: player.me,
                    at: adrift.voyage.at,
                }),
                Whereabouts::Docked { .. }
                | Whereabouts::Voyage(_)
                | Whereabouts::Expedition(_)
                | Whereabouts::Homeward(_) => None,
            })
            .collect();
    }

    /// Write the day down, and what of it was not as it should be.
    fn dusk(&mut self) {
        let lit = |wanted: &dyn Fn(Coord) -> bool| {
            Coord::all()
                .filter(|at| *at != HOME && self.map.chart.is_lit(*at) && wanted(*at))
                .count()
        };
        let there = (0..self.players.len()).filter(|player| self.is_there(*player));
        let is_open_ground =
            |at: &Coord| self.lit_once[at.index()] && !night::is_kept(&self.map, *at);
        let open: Vec<Coord> = Coord::all().filter(is_open_ground).collect();
        let held_open = open.iter().filter(|at| self.map.chart.is_lit(**at)).count();
        let dusk = Dusk {
            day: self.day,
            active: self.map.active,
            there: there.count(),
            near_lit: lit(&|at| !at.is_deep()),
            deep_lit: lit(&|at| at.is_deep()),
            at_wall: lit(&|at| at.distance(HOME) >= WALL_RADIUS),
            outposts: self.map.outposts.clone(),
            sieges: self.map.sieges.clone(),
            signal: self.map.signal.clone(),
            bearings: self.map.bearings,
            source_reached: self.source_reached,
            front: self.front,
            moved: self.moved,
            cut: self.cut.iter().map(|(base, _)| *base).collect(),
            held_open,
            ever_open: open.len(),
            records: self.players.iter().map(|player| player.record).collect(),
            ships: self
                .players
                .iter()
                .map(|player| dock::worth(&player.captain.ship))
                .collect(),
            offers: self.offers.clone(),
        };
        self.told.days.push(dusk);
        self.list_finished();
        if self.is_open() {
            self.judge_the_house();
            self.judge_the_rings();
        }
    }

    /// Whoever has nothing left to build, the first evening of it in a world.
    pub(super) fn list_finished(&mut self) {
        let opened = self.told.worlds.last().expect("a world is played").opened;
        let finished = &mut self.told.finished;
        for (by, one) in self.players.iter().enumerate() {
            let is_told = finished
                .iter()
                .any(|(day, who)| *who == by && *day >= opened);
            if !is_told && kit::is_built_up(&one.captain.ship) {
                finished.push((self.day, by));
            }
        }
    }

    fn judge_the_house(&mut self) {
        let nobody_dares =
            !self.offers.is_empty() && self.offers.iter().all(|offer| offer.dared == 0);
        if nobody_dares {
            self.trouble(None, Wrong::NobodyDares);
        }
        let opened = self.told.worlds.last().expect("a world is played").opened;
        let days = &self.told.days;
        let is_a_week = self.day.0.is_multiple_of(WEEK) && self.day.0 >= opened.0 + WEEK;
        if !is_a_week || self.map.active == 0 {
            return;
        }
        let light = |dusk: &Dusk| dusk.near_lit + dusk.deep_lit;
        let is = light(&days[days.len() - 1]);
        let was = light(&days[days.len() - 1 - WEEK as usize]);
        match is.cmp(&was) {
            std::cmp::Ordering::Less => self.trouble(None, Wrong::GoingBack { was, is }),
            std::cmp::Ordering::Equal => self.trouble(None, Wrong::NoNewLight { lit: is }),
            std::cmp::Ordering::Greater => {}
        }
    }
}

/// All the salvage in a captain's hands: in the bank and in the hold.
pub(super) fn wealth(captain: &Captain) -> i64 {
    let hold = match &captain.whereabouts {
        Whereabouts::Docked { .. } | Whereabouts::Expedition(_) => 0,
        Whereabouts::Voyage(voyage) => voyage.cargo.salvage.0,
        Whereabouts::Homeward(homeward) => homeward.cargo.salvage.0,
        Whereabouts::Adrift(adrift) => adrift.voyage.cargo.salvage.0,
    };
    i64::from(captain.bank.0) + i64::from(hold)
}

pub(super) fn percent(part: u16, whole: u16) -> u32 {
    u32::from(part) * 100 / u32::from(whole)
}

/// How far out a sector is to a captain in it.
pub(super) fn out(world: &World, at: Coord) -> Out {
    let away = at.distance(HOME);
    match encounter::tier(world, at) {
        Tier::Near if away <= DOORSTEP => Out::Doorstep,
        Tier::Near if away <= SHALLOWS => Out::Shallows,
        Tier::Near => Out::Near,
        Tier::Mid => Out::Mid,
        Tier::Far => Out::Far,
        Tier::Deep => Out::Deep,
        Tier::Source => Out::Source,
    }
}
