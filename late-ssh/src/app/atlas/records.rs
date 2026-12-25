//! What the service hands out, and how it is read back from the rows of
//! `late_core::models::atlas`: the shared map ([`AtlasSnapshot`]) and one
//! player's own ship ([`PlayerShip`]). No I/O here; a row that does not add
//! up is an error, not a guess.

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use late_core::models::atlas::{
    AtlasAloft, AtlasFind, AtlasGift, AtlasLanded, AtlasOutpost, AtlasPlayer, AtlasShip, AtlasSpot,
    AtlasSurvey, AtlasTrip, AtlasTripEnd, AtlasWorld,
};
use uuid::Uuid;

use super::expedition::{
    Bases, Chart, Fuel, Loadout, Outcome, Outpost, Salvage, ShipPoints, fuel_needed,
};
use super::name::SiteName;
use super::world::{Coord, Distance, HiddenSlot, Site, SiteSlot, World, WorldSeed};

/// The shared map, the same for every session. It holds everything,
/// whatever is past the wall included: who may see what is the screen's to
/// ask (`AtlasService::reach`).
#[derive(Clone, Debug)]
pub struct AtlasSnapshot {
    pub world: World,
    pub opened_at: DateTime<Utc>,
    pub chart: Chart,
    pub bases: Bases,
    /// Standing and being built, the oldest first.
    pub outposts: Vec<OutpostRecord>,
    /// By sector, the main find first.
    pub finds: HashMap<Coord, Vec<FindRecord>>,
    /// Every ship in the air, the next to land first.
    pub aloft: Vec<ShipAloft>,
}

/// A site somebody found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindRecord {
    pub slot: SiteSlot,
    pub site: Site,
    /// `None` until its finder names it; `Site::suggested_name` until then.
    pub name: Option<SiteName>,
    /// `None` once the account is gone.
    pub finder: Option<AtlasPlayer>,
    pub found_at: DateTime<Utc>,
}

/// An outpost and the names on its plate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutpostRecord {
    pub at: Coord,
    pub outpost: Outpost,
    /// `None` while it is being built.
    pub stood_at: Option<DateTime<Utc>>,
    /// Whoever gave the most first.
    pub plate: Vec<Giver>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Giver {
    pub player: AtlasPlayer,
    pub salvage: Salvage,
}

/// A trip as it was launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voyage {
    pub from: Coord,
    pub target: Coord,
    pub distance: Distance,
    pub loadout: Loadout,
    pub launched_at: DateTime<Utc>,
    pub lands_at: DateTime<Utc>,
}

/// A ship in the air.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShipAloft {
    /// `None` once the account is gone.
    pub captain: Option<AtlasPlayer>,
    pub voyage: Voyage,
}

/// A trip that came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    pub trip_id: Uuid,
    pub voyage: Voyage,
    pub outcome: Outcome,
}

/// One player's side of the atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerShip {
    pub points: ShipPoints,
    pub salvage: Salvage,
    pub aloft: Option<Voyage>,
    /// Landed and not looked at yet, the oldest first.
    pub landings: Vec<Landing>,
}

/// Everything the shared map is read from.
pub(super) struct MapRows {
    pub world: AtlasWorld,
    pub surveys: Vec<AtlasSurvey>,
    pub finds: Vec<AtlasFind>,
    pub outposts: Vec<AtlasOutpost>,
    pub gifts: Vec<AtlasGift>,
    pub aloft: Vec<AtlasAloft>,
}

impl AtlasSnapshot {
    pub(super) fn read(rows: MapRows) -> Result<AtlasSnapshot> {
        let world = world(&rows.world);
        let chart = chart(&rows.surveys, &rows.finds)?;
        let bases = Grounds::read(&rows.outposts)?.bases;
        let mut plates: HashMap<Uuid, Vec<Giver>> = HashMap::new();
        for gift in rows.gifts {
            plates.entry(gift.outpost_id).or_default().push(Giver {
                salvage: salvage(gift.salvage)?,
                player: gift.giver,
            });
        }
        let mut outposts = Vec::with_capacity(rows.outposts.len());
        for row in rows.outposts {
            outposts.push(OutpostRecord {
                at: coord(row.at)?,
                outpost: Outpost::with(salvage(row.paid)?),
                stood_at: row.stood_at,
                plate: plates.remove(&row.id).unwrap_or_default(),
            });
        }
        let mut finds: HashMap<Coord, Vec<FindRecord>> = HashMap::new();
        for row in rows.finds {
            let at = coord(row.at)?;
            let slot = site_slot(row.slot)?;
            finds.entry(at).or_default().push(FindRecord {
                slot,
                site: site(&world, at, slot)?,
                name: row.name.map(SiteName::stored),
                finder: row.finder,
                found_at: row.found_at,
            });
        }
        let mut aloft = Vec::with_capacity(rows.aloft.len());
        for row in rows.aloft {
            aloft.push(ShipAloft {
                voyage: Voyage::read(&row.trip)?,
                captain: row.captain,
            });
        }
        Ok(AtlasSnapshot {
            world,
            opened_at: rows.world.opened_at,
            chart,
            bases,
            outposts,
            finds,
            aloft,
        })
    }
}

impl Voyage {
    pub(super) fn read(trip: &AtlasTrip) -> Result<Voyage> {
        let (fuel, scanner, hold) = (small(trip.fuel)?, small(trip.scanner)?, small(trip.hold)?);
        // A loadout is the whole ship, so the three make the ship it was.
        let ship = u16::from(fuel) + u16::from(scanner) + u16::from(hold);
        let ship = ship_points(i16::try_from(ship).context("reading an atlas loadout")?)?;
        let Ok(loadout) = Loadout::new(ship, fuel, scanner, hold) else {
            bail!("atlas trip {} has a loadout that is not its ship", trip.id);
        };
        Ok(Voyage {
            from: coord(trip.base)?,
            target: coord(trip.target)?,
            distance: Distance(small(trip.distance)?),
            loadout,
            launched_at: trip.launched_at,
            lands_at: trip.lands_at,
        })
    }
}

impl Landing {
    pub(super) fn read(world: &World, landed: &AtlasLanded) -> Result<Landing> {
        let voyage = Voyage::read(&landed.trip)?;
        let mut slots = Vec::with_capacity(landed.slots.len());
        for slot in &landed.slots {
            slots.push(site_slot(*slot)?);
        }
        let outcome = outcome(world, &voyage, landed.end, &slots, salvage(landed.salvage)?)
            .with_context(|| format!("reading atlas trip {}", landed.trip.id))?;
        Ok(Landing {
            trip_id: landed.trip.id,
            voyage,
            outcome,
        })
    }
}

impl PlayerShip {
    /// `ship` is `None` for a player who has not launched: theirs is new.
    pub(super) fn read(
        world: &World,
        ship: Option<AtlasShip>,
        aloft: Option<AtlasTrip>,
        landed: &[AtlasLanded],
    ) -> Result<PlayerShip> {
        let (points, salvage) = match ship {
            Some(ship) => (ship_points(ship.points)?, salvage(ship.salvage)?),
            None => (ShipPoints::START, Salvage(0)),
        };
        let aloft = match aloft {
            Some(trip) => Some(Voyage::read(&trip)?),
            None => None,
        };
        let mut landings = Vec::with_capacity(landed.len());
        for landed in landed {
            landings.push(Landing::read(world, landed)?);
        }
        Ok(PlayerShip {
            points,
            salvage,
            aloft,
            landings,
        })
    }
}

/// Where outposts are.
pub(super) struct Grounds {
    pub bases: Bases,
    /// The ones still being built.
    pub rising: Vec<Coord>,
}

impl Grounds {
    pub(super) fn read(outposts: &[AtlasOutpost]) -> Result<Grounds> {
        let (mut standing, mut rising) = (Vec::new(), Vec::new());
        for row in outposts {
            let at = coord(row.at)?;
            match row.stood_at {
                Some(_) => standing.push(at),
                None => rising.push(at),
            }
        }
        Ok(Grounds {
            bases: Bases::new(standing),
            rising,
        })
    }
}

pub(super) fn world(row: &AtlasWorld) -> World {
    World::new(WorldSeed(row.seed as u64))
}

/// What the players know of the map.
pub(super) fn chart(surveys: &[AtlasSurvey], finds: &[AtlasFind]) -> Result<Chart> {
    let mut chart = Chart::dark();
    for survey in surveys {
        let at = coord(survey.at)?;
        match survey.lit {
            true => chart.light(at),
            false => chart.scout(at),
        }
    }
    for find in finds {
        chart.find(coord(find.at)?, site_slot(find.slot)?);
    }
    Ok(chart)
}

pub(super) fn spot(at: Coord) -> AtlasSpot {
    AtlasSpot {
        x: i16::from(at.x()),
        y: i16::from(at.y()),
    }
}

pub(super) fn coord(at: AtlasSpot) -> Result<Coord> {
    Coord::new(i32::from(at.x), i32::from(at.y))
        .with_context(|| format!("atlas sector {},{} is off the map", at.x, at.y))
}

pub(super) fn ship_points(points: i16) -> Result<ShipPoints> {
    ShipPoints::new(small(points)?).with_context(|| format!("no atlas ship has {points} points"))
}

pub(super) fn salvage(stored: i32) -> Result<Salvage> {
    Ok(Salvage(
        u32::try_from(stored).context("reading atlas salvage")?,
    ))
}

pub(super) fn stored_salvage(salvage: Salvage) -> Result<i32> {
    i32::try_from(salvage.0).context("storing atlas salvage")
}

/// How a trip that ended in `outcome` is stored; its finds go in their own
/// table.
pub(super) fn trip_end(outcome: Outcome) -> AtlasTripEnd {
    match outcome {
        Outcome::TurnedBack { .. } => AtlasTripEnd::TurnedBack,
        Outcome::Found { .. } => AtlasTripEnd::Found,
        Outcome::Uncovered { .. } => AtlasTripEnd::Uncovered,
        Outcome::SalvageOnly { .. } => AtlasTripEnd::SalvageOnly,
        Outcome::Nothing => AtlasTripEnd::Nothing,
    }
}

/// [`trip_end`] undone, from the world and the slots the trip found.
fn outcome(
    world: &World,
    voyage: &Voyage,
    end: AtlasTripEnd,
    slots: &[SiteSlot],
    salvage: Salvage,
) -> Result<Outcome> {
    let target = voyage.target;
    Ok(match (end, slots) {
        (AtlasTripEnd::TurnedBack, []) => {
            let danger = world.sector(target).danger;
            let short = fuel_needed(voyage.distance, danger)
                .0
                .checked_sub(voyage.loadout.fuel().0)
                .context("it turned back with fuel to spare")?;
            Outcome::TurnedBack {
                danger,
                short: Fuel(short),
            }
        }
        (AtlasTripEnd::Found, [SiteSlot::Main]) => Outcome::Found {
            main: site(world, target, SiteSlot::Main)?,
            hidden: None,
            salvage,
        },
        (AtlasTripEnd::Found, [SiteSlot::Main, hidden @ SiteSlot::Hidden(HiddenSlot::One)]) => {
            Outcome::Found {
                main: site(world, target, SiteSlot::Main)?,
                hidden: Some(site(world, target, *hidden)?),
                salvage,
            }
        }
        (AtlasTripEnd::Uncovered, [SiteSlot::Hidden(slot)]) => Outcome::Uncovered {
            slot: *slot,
            site: site(world, target, SiteSlot::Hidden(*slot))?,
            salvage,
        },
        (AtlasTripEnd::SalvageOnly, []) => Outcome::SalvageOnly { salvage },
        (AtlasTripEnd::Nothing, []) => Outcome::Nothing,
        (
            AtlasTripEnd::TurnedBack
            | AtlasTripEnd::Found
            | AtlasTripEnd::Uncovered
            | AtlasTripEnd::SalvageOnly
            | AtlasTripEnd::Nothing,
            slots,
        ) => bail!("it ended as {} with {slots:?} found", end.as_str()),
    })
}

fn site(world: &World, at: Coord, slot: SiteSlot) -> Result<Site> {
    world.sector(at).site(slot).with_context(|| {
        format!(
            "atlas sector {},{} has no such site: {slot:?}",
            at.x(),
            at.y()
        )
    })
}

fn site_slot(stored: i16) -> Result<SiteSlot> {
    SiteSlot::from_number(small(stored)?).with_context(|| format!("no atlas site slot {stored}"))
}

fn small(stored: i16) -> Result<u8> {
    u8::try_from(stored).with_context(|| format!("atlas number {stored} is out of range"))
}
