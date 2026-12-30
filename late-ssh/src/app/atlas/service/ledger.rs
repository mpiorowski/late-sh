//! One transaction over the atlas: the map as it was read, the captains
//! held, and every deed written to the rows it moves. The rules change a
//! captain and answer with deeds; what a deed means in the tables is here
//! and nowhere else.
//!
//! The caller holds the atlas's lock (`AtlasWorld::lock_open`), so there is
//! one ledger open at a time in the whole house. That is the order captains
//! are locked in: whoever locks two of them has this lock first. The rows
//! are locked as well, against the helm and the checkpoints, which take
//! nothing but the one row they write.
//!
//! Private to `service/`.

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use late_core::models::atlas::{
    AtlasCaptain, AtlasDeed, AtlasFind, AtlasFindParams, AtlasGift, AtlasOutpost, AtlasRest,
    AtlasSector, AtlasSiege, AtlasSiegeParams, AtlasSpot, AtlasWorld, AtlasWorldState, AtlasWreck,
    AtlasWreckParams,
};
use serde_json::Value;
use tokio_postgres::{GenericClient, Transaction};
use uuid::Uuid;

use super::rows::{self, CutOff, MapRows, Unread, Unreadable};
use crate::app::atlas::base::model::OutpostState;
use crate::app::atlas::base::outpost::{self, Given};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::model::{
    Deed, HouseMap, LogLine, OldSignal, OutpostOnMap, Siege, WorldPhase,
};
use crate::app::atlas::house::{ending, siege, signal};
use crate::app::atlas::records::{spot, stored_salvage};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::unit::{CaptainId, SiegeId, WreckId};
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{Cargo, Clock, Facing};
use crate::app::atlas::world::Coord;

/// How long after they last played a captain still counts as active. Playing
/// is an order to the ship, fuel passed on, a fight flown to its end, or
/// salvage for an outpost, while the world is open. A ship that lands by
/// itself, work at a dock, a name given and a report read are not.
const ACTIVE_FOR: Duration = Duration::days(7);

/// The rows of the shared map, for the rules and for the snapshot alike.
pub(super) async fn read_map(
    client: &impl GenericClient,
    world: AtlasWorld,
    now: DateTime<Utc>,
) -> Result<MapRows> {
    Ok(MapRows {
        active: active(client, now).await?,
        world,
        state: AtlasWorldState::find(client, world.id).await?,
        sectors: AtlasSector::list(client, world.id).await?,
        finds: AtlasFind::list(client, world.id).await?,
        outposts: AtlasOutpost::list(client, world.id).await?,
        wrecks: AtlasWreck::list_lying(client, world.id).await?,
        out: AtlasCaptain::list_out(client, world.id).await?,
        sieges: AtlasSiege::list_open(client, world.id).await?,
    })
}

/// How many captains played in the last week, the last world's included: a
/// house is as big on the first day of a world as on the last of the one
/// before.
pub(super) async fn active(client: &impl GenericClient, now: DateTime<Utc>) -> Result<u32> {
    let flown = AtlasCaptain::count_flown_since(client, now - ACTIVE_FOR).await?;
    u32::try_from(flown).context("counting the captains who played")
}

/// What a ledger wrote.
#[derive(Debug)]
pub(super) struct Closed {
    /// What happened, in order.
    pub log: Vec<LogLine>,
    /// Whoever it went by because they do not read back.
    pub unread: Vec<Unread>,
}

pub(super) struct Ledger<'a, 't> {
    tx: &'a Transaction<'t>,
    world_id: Uuid,
    /// As it stood when the ledger was opened, but for the sieges, the
    /// outposts, the signal, the bearings and what a night does to the chart,
    /// which a deed can move on at once.
    pub(super) map: HouseMap,
    /// The last day whose night was done.
    pub(super) night: NaiveDate,
    /// The signal as stored, to move it on from.
    signal: Option<Value>,
    outposts: Vec<AtlasOutpost>,
    captains: BTreeMap<CaptainId, Captain>,
    /// Of those, what was left out as they were read.
    cut_off: BTreeMap<CaptainId, CutOff>,
    /// Who was wanted and does not read back.
    unread: BTreeMap<CaptainId, anyhow::Error>,
    clock: Clock,
    /// What happened, in order.
    log: Vec<LogLine>,
}

impl<'a, 't> Ledger<'a, 't> {
    pub(super) async fn open(
        tx: &'a Transaction<'t>,
        world: AtlasWorld,
        clock: Clock,
    ) -> Result<Ledger<'a, 't>> {
        let rows = read_map(tx, world, clock.now).await?;
        // What does not read back is told of when the map is read to be shown.
        let (map, _) = rows::house_map(&rows)?;
        Ok(Ledger {
            tx,
            world_id: world.id,
            map,
            night: rows.state.night,
            signal: rows.state.signal,
            outposts: rows.outposts,
            captains: BTreeMap::new(),
            cut_off: BTreeMap::new(),
            unread: BTreeMap::new(),
            clock,
            log: Vec::new(),
        })
    }

    /// Read these captains and hold them to the end. Whoever is held
    /// already is left as they are. One who never opened this world is not
    /// there, and nor is one who does not read back.
    pub(super) async fn hold(&mut self, captains: &[CaptainId]) -> Result<()> {
        let wanted: Vec<Uuid> = captains
            .iter()
            .filter(|captain| {
                !self.captains.contains_key(captain) && !self.unread.contains_key(captain)
            })
            .map(|captain| captain.0)
            .collect();
        if wanted.is_empty() {
            return Ok(());
        }
        for row in AtlasCaptain::lock_by_users(self.tx, self.world_id, &wanted).await? {
            let id = CaptainId(row.user_id);
            match rows::captain(row) {
                Ok(read) => {
                    self.captains.insert(id, read.captain);
                    if let Some(cut_off) = read.cut_off {
                        self.cut_off.insert(id, cut_off);
                    }
                }
                Err(error) => {
                    self.unread.insert(id, error);
                }
            }
        }
        Ok(())
    }

    /// The captain and the map, to hand to a rule. `None` when there is no
    /// such captain.
    pub(super) async fn find(
        &mut self,
        me: CaptainId,
    ) -> Result<Option<(&mut Captain, &HouseMap)>> {
        self.hold(&[me]).await?;
        if let Some(error) = self.unread.remove(&me) {
            return Err(error);
        }
        let map = &self.map;
        Ok(self.captains.get_mut(&me).map(|captain| (captain, map)))
    }

    /// [`Self::find`] for somebody who has asked for something, and so has
    /// one.
    pub(super) async fn captain(&mut self, me: CaptainId) -> Result<(&mut Captain, &HouseMap)> {
        self.find(me)
            .await?
            .with_context(|| format!("{} has no atlas captain", me.0))
    }

    /// Two captains at once. `None` when `other` is `me`, or has not got
    /// one.
    pub(super) async fn pair(
        &mut self,
        me: CaptainId,
        other: CaptainId,
    ) -> Result<Option<(&mut Captain, &mut Captain)>> {
        self.hold(&[me, other]).await?;
        self.captain(me).await?;
        let (mut mine, mut theirs) = (None, None);
        for (id, captain) in &mut self.captains {
            if *id == me {
                mine = Some(captain);
            } else if *id == other {
                theirs = Some(captain);
            }
        }
        let mine = mine.with_context(|| format!("{} has no atlas captain", me.0))?;
        Ok(theirs.map(|theirs| (mine, theirs)))
    }

    /// Let a ship go from what it is in the middle of, if that does not read
    /// back: to where it came from, as from a fight it left, with all it has.
    /// Why it had to.
    pub(super) async fn slip_away(&mut self, me: CaptainId) -> Result<Option<anyhow::Error>> {
        self.hold(&[me]).await?;
        let (Some(CutOff { error, now: _ }), Some(captain)) =
            (self.cut_off.remove(&me), self.captains.get_mut(&me))
        else {
            return Ok(None);
        };
        let Whereabouts::Voyage(voyage) = &mut captain.whereabouts else {
            bail!("{} was cut off and is not out", me.0);
        };
        voyage.at = voyage.came_from;
        let at = voyage.at;
        // For a ship that is out this is the look at its tank: with nothing
        // in it, it is adrift there.
        let deed = flight::base_fell(captain, &self.map, at, self.clock);
        match self.map.phase {
            WorldPhase::Open => {
                let deeds = deed.into_iter().collect();
                self.write(Some(me), deeds, self.clock.now).await?;
            }
            WorldPhase::Closed { .. } => {}
        }
        Ok(Some(error))
    }

    /// Write what `by` did, or the house if it is nobody's, to the rows and
    /// to the log, with whatever comes of it. A deed somebody else was
    /// first to did not happen, and is no line in the log.
    pub(super) async fn write(
        &mut self,
        by: Option<CaptainId>,
        deeds: Vec<Deed>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let mut to_do: VecDeque<(Option<CaptainId>, Deed)> =
            deeds.into_iter().map(|deed| (by, deed)).collect();
        while let Some((by, deed)) = to_do.pop_front() {
            let follows = match self.apply(by, &deed, at).await? {
                Applied::Happened { follows } => follows,
                Applied::NotTheFirst => continue,
            };
            AtlasDeed::write_in_tx(
                self.tx,
                self.world_id,
                by.map(|captain| captain.0),
                &rows::stored(&deed)?,
                at,
            )
            .await?;
            self.log.push(LogLine {
                at,
                captain: by,
                deed,
            });
            // Next in line, ahead of what the caller had after it.
            for deed in follows.into_iter().rev() {
                to_do.push_front((None, deed));
            }
        }
        Ok(())
    }

    /// Move the rows of one deed.
    async fn apply(
        &mut self,
        by: Option<CaptainId>,
        deed: &Deed,
        at: DateTime<Utc>,
    ) -> Result<Applied> {
        let (tx, world_id) = (self.tx, self.world_id);
        let captain = || by.with_context(|| format!("{deed:?} is nobody's"));
        Ok(match deed {
            Deed::Scouted { at: sector } => {
                AtlasSector::scout_in_tx(tx, world_id, spot(*sector)).await?;
                Applied::HAPPENED
            }
            Deed::Lit { at: sector } => {
                Applied::first(AtlasSector::light_in_tx(tx, world_id, spot(*sector), at).await?)
            }
            Deed::Found { at: sector, slot } => Applied::first(
                AtlasFind::claim_in_tx(
                    tx,
                    AtlasFindParams {
                        world_id,
                        finder_id: captain()?.0,
                        at: spot(*sector),
                        slot: i16::from(slot.number()),
                        found_at: at,
                    },
                )
                .await?,
            ),
            Deed::LockOpened { at: sector, .. } => {
                // What was behind it is in the captain's hold by now.
                if !AtlasSector::open_lock_in_tx(tx, world_id, spot(*sector), at).await? {
                    bail!("an atlas lock was opened twice at {sector:?}");
                }
                Applied::HAPPENED
            }
            Deed::Wrecked {
                at: sector, cargo, ..
            } => {
                if *cargo != Cargo::EMPTY {
                    let params = AtlasWreckParams {
                        world_id,
                        owner_id: captain()?.0,
                        at: spot(*sector),
                        cargo: rows::stored(cargo)?,
                        fell_at: at,
                    };
                    AtlasWreck::create_in_tx(tx, &params).await?;
                }
                Applied::HAPPENED
            }
            Deed::WreckRecovered {
                wreck, owner, owed, ..
            } => {
                self.recover(captain()?, *wreck, *owner, owed, at).await?;
                Applied::HAPPENED
            }
            Deed::WaveBeaten { siege, .. } => self.beat_wave(captain()?, *siege, at).await?,
            Deed::VoiceBeaten { voice } => {
                self.beat_signal(captain()?, Facing::Voice(*voice), at)
                    .await?
            }
            Deed::HeartBeaten => self.beat_signal(captain()?, Facing::Heart, at).await?,
            Deed::Held { at: sector } => {
                Applied::first(AtlasSector::hold_in_tx(tx, world_id, spot(*sector)).await?)
            }
            Deed::TakenBack { at: sector } => {
                Applied::first(AtlasSector::take_back_in_tx(tx, world_id, spot(*sector)).await?)
            }
            Deed::WentDim { sectors, .. } => {
                let spots: Vec<AtlasSpot> = sectors.iter().copied().map(spot).collect();
                let dimmed = AtlasSector::dim_in_tx(tx, world_id, &spots, at).await?;
                if dimmed != spots.len() as u64 {
                    bail!("the dark was on some of these atlas sectors already: {sectors:?}");
                }
                for sector in sectors {
                    self.map.chart.dim(*sector);
                }
                Applied::HAPPENED
            }
            Deed::Lost { sectors, .. } => {
                let spots: Vec<AtlasSpot> = sectors.iter().copied().map(spot).collect();
                let taken = AtlasSector::take_in_tx(tx, world_id, &spots, at).await?;
                if taken != spots.len() as u64 {
                    bail!("the dark had some of these atlas sectors already: {sectors:?}");
                }
                for sector in sectors {
                    self.map.chart.take(*sector);
                }
                Applied::HAPPENED
            }
            Deed::BearingTaken { nth, .. } => {
                let (number, day) = (i16::from(nth.get()), at.date_naive());
                let is_next =
                    AtlasWorldState::take_bearing_in_tx(tx, world_id, number, day).await?;
                if !is_next || self.map.bearings.take(day) != Some(*nth) {
                    bail!("atlas bearing {number} of {day} is not the next one");
                }
                Applied::HAPPENED
            }
            Deed::FixMade => {
                if !AtlasWorldState::make_fix_in_tx(tx, world_id).await? {
                    bail!("the atlas house got its fix twice");
                }
                self.map.bearings.fix();
                Applied::HAPPENED
            }
            Deed::HeartFell => {
                self.finish_world(at).await?;
                Applied::HAPPENED
            }
            // The row is written by whoever wrote the deed: a find is
            // named, an outpost paid and a siege opened or ended by the
            // answer of a rule that says more than the deed does, and where
            // a ship is and who is aboard are the captain's.
            Deed::Named { .. }
            | Deed::OutpostStarted { .. }
            | Deed::OutpostGiven { .. }
            | Deed::OutpostStood { .. }
            | Deed::OutpostRaised { .. }
            | Deed::SiegeOpened { .. }
            | Deed::SiegeHeld { .. }
            | Deed::SiegeLost { .. }
            | Deed::CrewLost { .. }
            | Deed::WentAdrift { .. }
            | Deed::FuelPassed { .. }
            | Deed::WorldOpened
            // And the signal by the change that came with these.
            | Deed::VoiceSilenced { .. }
            | Deed::VoiceReturned { .. }
            | Deed::HeartOpened { .. }
            | Deed::HeartShut => Applied::HAPPENED,
        })
    }

    async fn recover(
        &mut self,
        by: CaptainId,
        wreck: WreckId,
        owner: Option<CaptainId>,
        owed: &Cargo,
        at: DateTime<Utc>,
    ) -> Result<()> {
        // What was in it is in the captain's hold by now.
        if !AtlasWreck::recover_in_tx(self.tx, self.world_id, wreck.0, by.0, at).await? {
            bail!("atlas wreck {} was recovered twice", wreck.0);
        }
        let Some(owner) = owner else {
            return Ok(());
        };
        self.hold(&[owner]).await?;
        // An account that went since the map was read is owed nothing.
        if let Some(owner) = self.captains.get_mut(&owner) {
            pay(owner, owed.salvage);
            owner.locker.extend(owed.items.iter().copied());
        }
        Ok(())
    }

    /// Count a win against a siege, once a captain, and end the siege if it
    /// was the last one it took.
    async fn beat_wave(
        &mut self,
        by: CaptainId,
        id: SiegeId,
        at: DateTime<Utc>,
    ) -> Result<Applied> {
        if !AtlasSiege::win_in_tx(self.tx, self.world_id, id.0, by.0, at).await? {
            return Ok(Applied::NotTheFirst);
        }
        let place = self
            .map
            .sieges
            .iter()
            .position(|siege| siege.id == id)
            .with_context(|| format!("atlas siege {} is not on the map", id.0))?;
        self.map.sieges[place].won_by.push(by);
        let follows = self.end_siege(place, at).await?;
        Ok(Applied::Happened { follows })
    }

    /// End every siege that is over, by the clock.
    pub(super) async fn end_sieges(&mut self, at: DateTime<Utc>) -> Result<()> {
        // Taken from the back, so a place stays what it was.
        for place in (0..self.map.sieges.len()).rev() {
            let besieged = self.map.sieges[place].at;
            let deeds = self.end_siege(place, at).await?;
            let is_over = !deeds.is_empty();
            self.write(None, deeds, at).await?;
            if is_over && !outpost::is_base(&self.map, besieged) {
                self.take_in(besieged).await?;
            }
        }
        Ok(())
    }

    /// The siege at `place` on the map, if it is over: pay whoever won and
    /// store what stands there now. What there is to write of it.
    async fn end_siege(&mut self, place: usize, at: DateTime<Utc>) -> Result<Vec<Deed>> {
        let over: Siege = self.map.sieges[place].clone();
        let standing = self
            .map
            .outposts
            .iter_mut()
            .find(|outpost| outpost.at == over.at)
            .with_context(|| format!("no outpost under atlas siege {}", over.id.0))?;
        let Some(verdict) = siege::verdict(&over, standing.state, at) else {
            return Ok(Vec::new());
        };
        standing.state = verdict.outpost;
        self.map.sieges.remove(place);
        let held = outpost::is_base(&self.map, over.at);
        if !AtlasSiege::end_in_tx(self.tx, self.world_id, over.id.0, held, at).await? {
            bail!("atlas siege {} ended twice", over.id.0);
        }
        self.store_outpost(over.at, verdict.outpost, Salvage(0))
            .await?;
        self.hold(&over.won_by).await?;
        for winner in &over.won_by {
            if let Some(winner) = self.captains.get_mut(winner) {
                pay(winner, verdict.pay);
            }
        }
        Ok(vec![verdict.deed])
    }

    /// See to every ship at a base that is none any more.
    async fn take_in(&mut self, fallen: Coord) -> Result<()> {
        let there = AtlasCaptain::list_ships_at(self.tx, self.world_id, spot(fallen)).await?;
        let there: Vec<CaptainId> = there.into_iter().map(CaptainId).collect();
        self.hold(&there).await?;
        for id in there {
            let Some(captain) = self.captains.get_mut(&id) else {
                continue;
            };
            let deed = flight::base_fell(captain, &self.map, fallen, self.clock);
            self.write(Some(id), deed.into_iter().collect(), self.clock.now)
                .await?;
        }
        Ok(())
    }

    /// Open a siege. Nothing when one opened moments ago and is over: two
    /// replicas look at the same moment.
    pub(super) async fn open_siege(&mut self, siege: Siege, deed: Deed) -> Result<()> {
        let params = AtlasSiegeParams {
            id: siege.id.0,
            world_id: self.world_id,
            at: spot(siege.at),
            foe: rows::stored(&siege.foe)?,
            needs: i16::from(siege.needs.0),
            opened_at: siege.opened_at,
            closes_at: siege.closes_at,
        };
        let quiet_since = self.clock.now - siege::MOMENT;
        if AtlasSiege::open_in_tx(self.tx, &params, quiet_since).await? {
            self.map.sieges.push(siege);
            self.write(None, vec![deed], self.clock.now).await?;
        }
        Ok(())
    }

    /// How many captains last played in this world within `window`.
    pub(super) async fn played_in(&self, window: Range<DateTime<Utc>>) -> Result<u32> {
        let flown = AtlasCaptain::count_flown_in_world(self.tx, self.world_id, window).await?;
        u32::try_from(flown).context("counting the captains who played in a world")
    }

    /// They played just now (see [`ACTIVE_FOR`]). Asked before what they did is
    /// written, so whoever ends the world played in it: once it is over
    /// nothing in it is play.
    pub(super) async fn note_play(&self, me: CaptainId) -> Result<()> {
        match self.map.phase {
            WorldPhase::Open => {
                let now = self.clock.now;
                AtlasCaptain::note_flown_in_tx(self.tx, self.world_id, me.0, now).await
            }
            WorldPhase::Closed { .. } => Ok(()),
        }
    }

    /// Lay out an outpost with the first salvage in it, or put more into
    /// one: what a rule said came of it.
    pub(super) async fn pay_outpost(
        &mut self,
        me: CaptainId,
        at: Coord,
        given: Given,
    ) -> Result<()> {
        let known = self.outposts.iter().any(|row| row.at == spot(at));
        if !known {
            let row = AtlasOutpost::start_in_tx(self.tx, self.world_id, spot(at)).await?;
            self.outposts.push(row);
            self.map.outposts.push(OutpostOnMap {
                at,
                state: given.state,
            });
        }
        let id = self.store_outpost(at, given.state, given.taken).await?;
        let taken = stored_salvage(given.taken)?;
        AtlasGift::add_in_tx(self.tx, id, me.0, taken).await?;
        self.write(Some(me), given.deeds, self.clock.now).await
    }

    async fn store_outpost(
        &mut self,
        at: Coord,
        state: OutpostState,
        taken: Salvage,
    ) -> Result<Uuid> {
        let row = self
            .outposts
            .iter_mut()
            .find(|row| row.at == spot(at))
            .with_context(|| format!("no atlas outpost at {at:?}"))?;
        *row = rows::outpost_row(row, state, taken, self.clock.now)?;
        AtlasOutpost::store_in_tx(self.tx, row).await?;
        Ok(row.id)
    }

    /// Count a win against a voice or the heart, once a captain.
    async fn beat_signal(
        &mut self,
        by: CaptainId,
        what: Facing,
        at: DateTime<Utc>,
    ) -> Result<Applied> {
        let active = active(self.tx, at).await?;
        let (after, follows) = signal::beaten(&self.map.signal, by, what, active, at);
        if after == self.map.signal {
            return Ok(Applied::NotTheFirst);
        }
        self.move_signal(after).await?;
        Ok(Applied::Happened { follows })
    }

    /// What the clock has done to the Old Signal by now.
    pub(super) async fn settle_signal(&mut self) -> Result<()> {
        let active = active(self.tx, self.clock.now).await?;
        let (after, mut deeds) = signal::settle(&self.map.signal, active, self.clock.now);
        // Its last win lights the source; with none, the house does.
        if deeds.contains(&Deed::HeartFell) {
            let source = Coord::all().find(|at| self.map.world.is_source(*at));
            deeds.extend(source.map(|at| Deed::Lit { at }));
        }
        if after != self.map.signal {
            self.move_signal(after).await?;
        }
        self.write(None, deeds, self.clock.now).await
    }

    async fn move_signal(&mut self, to: OldSignal) -> Result<()> {
        let stored = rows::stored(&to)?;
        let from = self.signal.as_ref();
        if !AtlasWorldState::move_signal_in_tx(self.tx, self.world_id, from, &stored).await? {
            bail!("the old signal moved under the lock it was read in");
        }
        self.signal = Some(stored);
        self.map.signal = to;
        Ok(())
    }

    async fn finish_world(&mut self, at: DateTime<Utc>) -> Result<()> {
        let closed = ending::close(at);
        let rest = match closed {
            WorldPhase::Closed { at, next_at } => AtlasRest {
                finished_at: at,
                next_at,
            },
            WorldPhase::Open => bail!("a finished atlas world is open"),
        };
        if !AtlasWorldState::finish_in_tx(self.tx, self.world_id, rest).await? {
            bail!("the atlas world finished twice");
        }
        self.map.phase = closed;
        Ok(())
    }

    /// Write the captains back.
    pub(super) async fn close(mut self) -> Result<Closed> {
        for (me, captain) in &self.captains {
            let mut params = rows::captain_params(self.world_id, *me, captain)?;
            if let Some(cut_off) = self.cut_off.remove(me) {
                cut_off.keep_in(&mut params);
            }
            AtlasCaptain::store_in_tx(self.tx, &params).await?;
        }
        let unread = self.unread.into_iter().map(|(captain, error)| Unread {
            what: Unreadable::Captain,
            id: captain.0,
            error,
        });
        Ok(Closed {
            log: self.log,
            unread: unread.collect(),
        })
    }
}

/// What writing a deed came to.
enum Applied {
    Happened {
        /// The house's own, that come of it.
        follows: Vec<Deed>,
    },
    /// Somebody was first, or they were themselves.
    NotTheFirst,
}

impl Applied {
    const HAPPENED: Applied = Applied::Happened {
        follows: Vec::new(),
    };

    fn first(claimed: bool) -> Applied {
        match claimed {
            true => Applied::HAPPENED,
            false => Applied::NotTheFirst,
        }
    }
}

fn pay(captain: &mut Captain, salvage: Salvage) {
    captain.bank = Salvage(captain.bank.0.saturating_add(salvage.0));
}
