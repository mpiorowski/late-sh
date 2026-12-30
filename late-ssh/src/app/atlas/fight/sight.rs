//! What the captain sees of a fight: the one place a [`super::model::Fight`]
//! is cut down to a [`super::view::FightView`]. [`view`] is the fight as its
//! captain may see it on this beat.
//!
//! How far the scanner sees is the power it worked at on the last beat, after
//! damage, jams and static, with what the ship's parts add and the condition
//! takes away: `Fight::sight`, which `engine::beat` sets.
//! `engine::order` refuses an aim at a part by the same number, so what can
//! be aimed at is what is on the screen.

use super::gauge::{self, Reading};
use super::model::{Fight, Side, Vessel};
use super::numbers;
use super::rhythm;
use super::view::{
    FightView, FoeGun, FoeInside, FoeParts, FoeShape, FoeSight, Gauges, GunCharge, PartSight,
    PartState, PersonSight, RhythmSight, ShotSight,
};
use crate::app::atlas::ship::blueprint::{RoomId, RoomPlan, RoomUse};
use crate::app::atlas::unit::{Layers, Level, Percent, Power};

/// Sight at which each step of [`FoeSight`] begins.
pub(super) const SEES_PARTS: Level = Level(1);
pub(super) const SEES_GUNS: Level = Level(2);
pub(super) const SEES_INSIDE: Level = Level(3);

pub fn view(fight: &Fight) -> FightView<'_> {
    let ours = gauge::read(&fight.captain, fight.condition);
    let sight = fight.sight;
    let shots = fight
        .shots
        .iter()
        .map(|shot| match shot.from {
            Side::Captain => ShotSight {
                from: shot.from,
                gun: Some(shot.gun),
                aim: Some(shot.aim),
                lands_in: shot.lands_in,
            },
            Side::Foe => ShotSight {
                from: shot.from,
                gun: (sight >= SEES_GUNS).then_some(shot.gun),
                aim: (sight >= SEES_INSIDE).then_some(shot.aim),
                lands_in: shot.lands_in,
            },
        })
        .collect();
    FightView {
        beat: fight.beat,
        condition: fight.condition,
        ours: &fight.captain,
        gauges: gauges(fight, &ours, sight),
        foe: foe(fight, sight),
        phase: rhythm::now(&fight.foe, fight.beat).map(|phase| match sight >= SEES_GUNS {
            true => RhythmSight::Timed(phase),
            false => RhythmSight::Now(phase.now),
        }),
        shots,
        end: fight.end,
    }
}

/// The dodge counts how wild the foe shoots only once its eyes can be seen.
fn gauges(fight: &Fight, reading: &Reading, sight: Level) -> Gauges {
    let ours = &fight.captain;
    let wild = match sight >= SEES_PARTS {
        true => gauge::wild(&fight.foe),
        false => 0,
    };
    let dodge = (gauge::dodge(ours, reading) + wild).min(numbers::DODGE_MOST);
    Gauges {
        free: Power(reading.free),
        shields: Power(reading.works.shields),
        engines: Power(reading.works.engines),
        scanner: Power(reading.works.scanner),
        medbay: Power(reading.works.medbay),
        guns: Level(reading.sound.guns),
        layers_max: Layers(reading.layers_most().saturating_add(ours.shields.spare.0)),
        layer: part_of(ours.shields.charge.0, gauge::regrow(reading)),
        dodge: Percent(dodge as u8),
        helm: gauge::helm(ours),
        drive: ours.drive.charge,
        charges: charges(ours, reading),
    }
}

fn charges(vessel: &Vessel, reading: &Reading) -> Vec<GunCharge> {
    vessel
        .guns
        .iter()
        .enumerate()
        .map(|(slot, gun)| {
            let whole = gun.gun.spec().charge;
            match reading.feeds(slot) {
                false => GunCharge::Dark,
                true if gun.charge >= whole => GunCharge::Ready,
                true => GunCharge::Charging(part_of(gun.charge.0, whole.0)),
            }
        })
        .collect()
}

fn part_of(done: u32, whole: u32) -> Percent {
    let part = u64::from(done) * 100 / u64::from(whole.max(1));
    Percent(part.min(100) as u8)
}

fn foe(fight: &Fight, sight: Level) -> FoeSight {
    let foe = &fight.foe;
    let reading = gauge::read(foe, fight.condition);
    let shape = shape(fight);
    let parts = || parts(foe, &reading);
    let guns = || {
        foe.guns
            .iter()
            .zip(charges(foe, &reading))
            .map(|(gun, charge)| FoeGun {
                gun: gun.gun,
                charge,
            })
            .collect()
    };
    match sight {
        Level(0) => FoeSight::Shape(shape),
        SEES_PARTS => FoeSight::Parts {
            shape,
            parts: parts(),
        },
        SEES_GUNS => FoeSight::Guns {
            shape,
            parts: parts(),
            guns: guns(),
        },
        _ => FoeSight::Whole {
            shape,
            parts: parts(),
            guns: guns(),
            inside: inside(foe, &reading),
        },
    }
}

fn shape(fight: &Fight) -> FoeShape {
    let spec = fight.against.spec();
    FoeShape {
        name: spec.name,
        art: spec.body.art,
        hull: fight.foe.hull,
        hull_max: fight.foe.hull_max,
    }
}

fn parts(foe: &Vessel, reading: &Reading) -> FoeParts {
    FoeParts {
        layers: foe.shields.up,
        // What the shell could hold: how much power is in it is told by a
        // scanner that sees inside.
        layers_max: Layers(gauge::layers_of(reading.sound.shields)),
        parts: foe
            .design
            .blueprint()
            .rooms
            .iter()
            .enumerate()
            .map(|(place, plan)| part(foe, reading, RoomId(place as u8), plan))
            .collect(),
    }
}

fn part(foe: &Vessel, reading: &Reading, room: RoomId, plan: &RoomPlan) -> PartSight {
    let state = &foe.rooms[usize::from(room.0)];
    let down = match plan.holds {
        RoomUse::System(system) => reading.sound.get(system) == 0,
        RoomUse::Helm => state.damage.0 > 0 || state.noise.is_some(),
        RoomUse::Heart | RoomUse::Plain => state.damage.0 >= gauge::damage_most(foe, room),
    };
    PartSight {
        room,
        name: plan.name,
        floor: plan.floor,
        state: match (down, state.damage.0) {
            (true, _) => PartState::Down,
            (false, 0) => PartState::Whole,
            (false, _) => PartState::Damaged,
        },
        noisy: state.noise.is_some(),
    }
}

fn inside(foe: &Vessel, reading: &Reading) -> FoeInside {
    FoeInside {
        aims: foe
            .guns
            .iter()
            .enumerate()
            .filter(|(slot, _)| reading.feeds(*slot))
            .map(|(slot, gun)| (gauge::slot(slot), gun.aim))
            .collect(),
        people: foe
            .people
            .iter()
            .map(|person| PersonSight {
                at: person.at,
                health: person.health,
            })
            .collect(),
        power: foe
            .design
            .blueprint()
            .rooms
            .iter()
            .map(|plan| match plan.holds {
                RoomUse::System(system) => Power(reading.takes.get(system)),
                RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => Power(0),
            })
            .collect(),
    }
}
