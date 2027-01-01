//! Guns and shots: a gun charges and fires, a shot flies, and where it comes
//! down it is dodged, stopped or lands.

use super::gauge::{self, Reading};
use super::model::{
    Aim, Design, Doing, Fight, Jam, Moment, Person, PersonId, Shot, Side, Trigger, Vessel, Who,
};
use super::told::Told;
use super::{crew, drill, engine, noise, numbers, rhythm, walk};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{GunAction, Hit, Knack};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System, Tile};
use crate::app::atlas::ship::model::Skill;
use crate::app::atlas::unit::{Beats, Health, HullPoints, Level, Percent, Power, Spikes};
use crate::app::atlas::world::Dice;

/// A gun going off.
struct Volley {
    gun: GunId,
    aim: Aim,
    /// More than one only from a gun that saved up.
    charges: u32,
}

/// Charge the guns of one side and fire the ready ones.
pub(super) fn charge_and_fire(fight: &mut Fight, side: Side, told: &mut Told) {
    let beat = fight.beat;
    let reading = gauge::read(fight.vessel(side), fight.condition);
    let can_aim = gauge::can_aim(fight, side);
    let vessel = engine::vessel_mut(fight, side);
    let help = gauge::gun_help(vessel);
    let spare = gauge::spare(vessel, &reading);
    let speed = (100 + help + spare + reading.bends.faster_guns + reading.weather.faster_guns)
        * gauge::pulse(vessel)
        * rhythm::pace(vessel, beat)
        / 100
        / (100 + reading.weather.slower_guns);
    let holds = rhythm::holds(vessel, beat);
    let battery = gauge::room_of(vessel, RoomUse::System(System::Guns));
    let charged = gauge::share(beat, speed);
    let dark = gauge::share(beat, speed * numbers::DARK_CHARGE / 100);
    let mut fired: Vec<Volley> = Vec::new();
    for slot in 0..vessel.guns.len() {
        let gun = &mut vessel.guns[slot];
        let spec = gun.gun.spec();
        let most = spec.charge.0 * charges_most(spec.knack);
        let more = |charged: u32| Beats(gun.charge.0.saturating_add(charged).min(most));
        if !reading.feeds(slot) {
            // A room too far gone to run it charges nothing, and nor does a
            // spike gun with no spike to load.
            let dry = engine::uses_spikes(spec.action) && vessel.spikes == Spikes(0);
            let runs = !gun.on && !dry && reading.sound.guns >= spec.power.0.max(1);
            gun.charge = match (reading.bends.guns_keep_charge, runs) {
                (true, true) => more(dark),
                (true, false) => more(0),
                (false, true | false) => Beats(0),
            };
            continue;
        }
        gun.charge = more(charged);
        let goes = match gun.trigger {
            Trigger::Free | Trigger::Once => gun.charge >= spec.charge && !holds,
            Trigger::Held => false,
        };
        if !goes {
            continue;
        }
        if engine::uses_spikes(spec.action) {
            if vessel.spikes == Spikes(0) {
                continue;
            }
            vessel.spikes.0 -= 1;
        }
        if let Knack::BurnsHull(burns) = spec.knack {
            if vessel.hull <= burns {
                continue;
            }
            vessel.hull.0 -= burns.0;
            told.tell(Moment::Burned {
                on: side,
                room: battery.and_then(|room| told.room(side, room)),
                hull: burns,
            });
        }
        let charges = gun.charge.0 / spec.charge.0;
        gun.charge = Beats(0);
        if gun.trigger == Trigger::Once {
            gun.trigger = Trigger::Held;
        }
        // A part nobody can see any more is not aimed at.
        let aim = if can_aim { gun.aim } else { Aim::Body };
        fired.push(Volley {
            gun: gun.gun,
            aim,
            charges,
        });
        told.tell(Moment::Fired {
            side,
            gun: told.sees_guns(side).then_some(gun.gun),
        });
    }
    if fired.is_empty() {
        return;
    }
    if vessel.spikes == Spikes(0) {
        // With no spikes left the gun gives its power back.
        for gun in &mut vessel.guns {
            if engine::uses_spikes(gun.gun.spec().action) {
                gun.on = false;
            }
        }
    }
    let guns = RoomUse::System(System::Guns);
    crew::practise(vessel, guns, Skill::Guns, numbers::PRACTICE_SHOT, told);
    for volley in fired {
        let_go(fight, side, volley, told);
    }
}

/// The most charges a gun can hold.
pub(super) fn charges_most(knack: Knack) -> u32 {
    match knack {
        Knack::SavesUp { most } => u32::from(most),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => 1,
    }
}

/// Put what a gun throws in the air.
fn let_go(fight: &mut Fight, side: Side, volley: Volley, told: &mut Told) {
    let Volley { gun, aim, charges } = volley;
    let turned = match gun.spec().knack {
        Knack::TurnsBack => heaviest_coming(&fight.shots, side),
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => None,
    };
    if let Some(place) = turned {
        let gun = fight.shots.remove(place).gun;
        told.tell(Moment::Turned {
            by: side,
            shot: told.sees_guns(engine::other(side)).then_some(gun),
        });
        let action = gun.spec().action;
        let target = fight.vessel(engine::other(side)).design;
        let (_, flies, _) = flight(action);
        let shot = Shot {
            from: side,
            gun,
            aim: aim_as(action, aim, target),
            lands_in: Beats(flies),
            has_waited: false,
        };
        put_in_the_air(fight, shot);
        return;
    }
    let (shots, flies, apart) = flight(gun.spec().action);
    for shot in 0..u32::from(shots) * charges {
        let shot = Shot {
            from: side,
            gun,
            aim,
            lands_in: Beats(flies + apart.max(u32::from(charges > 1)) * shot),
            has_waited: false,
        };
        put_in_the_air(fight, shot);
    }
}

fn put_in_the_air(fight: &mut Fight, shot: Shot) {
    let place = fight
        .shots
        .partition_point(|other| other.lands_in <= shot.lands_in);
    fight.shots.insert(place, shot);
}

/// What a shot takes off the hull for whoever would turn it. What is alive
/// does not turn round.
pub(super) fn turns_for(action: GunAction) -> Option<HullPoints> {
    match action {
        GunAction::Pulse { hit, .. }
        | GunAction::Spike { hit }
        | GunAction::Cutter { hit, .. }
        | GunAction::Scatter { hit, .. } => Some(hit.hull),
        GunAction::Jammer { .. } => Some(HullPoints(0)),
        GunAction::Brood { .. } => None,
    }
}

/// The shot on its way to `side` that takes the most hull, the next to land
/// of two alike.
pub(super) fn heaviest_coming(shots: &[Shot], side: Side) -> Option<usize> {
    shots
        .iter()
        .enumerate()
        .filter(|(_, shot)| shot.from != side)
        .filter_map(|(place, shot)| {
            let hull = turns_for(shot.gun.spec().action)?;
            Some((hull, std::cmp::Reverse(place)))
        })
        .max()
        .map(|(_, std::cmp::Reverse(place))| place)
}

/// An aim at one room, for a shot of another gun.
fn aim_as(action: GunAction, aim: Aim, target: Design) -> Aim {
    match (action, aim) {
        (GunAction::Cutter { .. }, Aim::Room(room)) => drill::longest_line(target, room),
        (GunAction::Scatter { .. }, _) => Aim::Body,
        (
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Brood { .. },
            _,
        )
        | (GunAction::Cutter { .. }, Aim::Body | Aim::Line { .. }) => aim,
    }
}

/// How many shots a gun throws, how long the first flies, and how many beats
/// lie between two.
pub(super) fn flight(action: GunAction) -> (u8, u32, u32) {
    match action {
        GunAction::Pulse { shots: 1, hit } if hit.hull.0 >= numbers::HEAVY => {
            (1, numbers::FLIGHT_HEAVY, 0)
        }
        GunAction::Pulse { shots, .. } => (shots, numbers::FLIGHT_PULSE, 1),
        GunAction::Spike { .. } => (1, numbers::FLIGHT_SPIKE, 0),
        GunAction::Cutter { .. } => (1, numbers::FLIGHT_CUTTER, 0),
        GunAction::Jammer { .. } => (1, numbers::FLIGHT_JAMMER, 0),
        GunAction::Scatter { shots, .. } => (shots, numbers::FLIGHT_SCATTER, 0),
        GunAction::Brood { .. } => (1, numbers::FLIGHT_BROOD, 0),
    }
}

/// Every shot flies a beat, and those that are there come down, but for one
/// that waits outside a shut shell: it hangs there, first in the row, and is
/// through as the shell opens, before a layer of shield is in its way.
pub(super) fn fly(fight: &mut Fight, told: &mut Told) {
    for shot in &mut fight.shots {
        shot.lands_in.0 = shot.lands_in.0.saturating_sub(1);
    }
    let down = fight
        .shots
        .partition_point(|shot| shot.lands_in == Beats(0));
    let down: Vec<Shot> = fight.shots.drain(..down).collect();
    let mut outside: Vec<Shot> = Vec::new();
    for shot in down {
        if !waits(fight, &shot) {
            land(fight, shot, told);
            continue;
        }
        if !shot.has_waited {
            told.tell(Moment::Waits { from: shot.from });
        }
        outside.push(Shot {
            has_waited: true,
            ..shot
        });
    }
    fight.shots.splice(0..0, outside);
}

fn waits(fight: &Fight, shot: &Shot) -> bool {
    match shot.gun.spec().knack {
        Knack::WaitsOutside => rhythm::is_shut(fight.vessel(engine::other(shot.from)), fight.beat),
        Knack::Plain
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => false,
    }
}

fn land(fight: &mut Fight, shot: Shot, told: &mut Told) {
    let Fight {
        captain,
        foe,
        dice,
        condition,
        beat,
        ..
    } = fight;
    let (target, from) = match shot.from {
        Side::Captain => (foe, &*captain),
        Side::Foe => (captain, &*foe),
    };
    let at = engine::other(shot.from);
    let reading = gauge::read(target, *condition);
    let spec = shot.gun.spec();
    let action = spec.action;
    if dodged(target, from, &reading, action, dice, told) {
        told.tell(Moment::Dodged { at });
        return;
    }
    if rhythm::glances(target, *beat, action) {
        told.tell(Moment::Stopped { at });
        return;
    }
    // What is in its way: nothing of what comes up as the shell opens.
    let layers = match shot.has_waited {
        true => 0,
        false => target.shields.up.0,
    };
    let bare = rhythm::bare(target, *beat);
    match action {
        GunAction::Pulse { hit, .. } | GunAction::Scatter { hit, .. } => {
            if layers > 0 {
                stop(target, at, told);
                borrow(engine::vessel_mut(fight, shot.from), spec.knack, told);
                return;
            }
            let room = room_hit(target, shot.aim, dice);
            strike(target, &reading, room, bare, hit, dice, told);
            go_next_door(target, spec.knack, room, hit.room, told);
        }
        GunAction::Spike { hit } => {
            let room = room_hit(target, shot.aim, dice);
            let hit = curtained(target, &reading, &[room], hit, told);
            strike(target, &reading, room, bare, hit, dice, told);
            go_next_door(target, spec.knack, room, hit.room, told);
        }
        GunAction::Cutter { hit, weakened } => {
            let left = 100u32.saturating_sub(u32::from(weakened.0) * u32::from(layers));
            let hit = weaker(hit, left);
            if hit.hull == HullPoints(0) && hit.room.0 == 0 {
                told.tell(Moment::Stopped { at });
                return;
            }
            let mut rooms = rooms_crossed(target, shot.aim, dice);
            if reading.bends.stops_lines && rooms.len() > 1 {
                rooms.truncate(1);
                told.tell(Moment::LineStopped { on: at });
            }
            let hit = curtained(target, &reading, &rooms, hit, told);
            for room in rooms {
                strike(target, &reading, room, bare, hit, dice, told);
            }
        }
        GunAction::Jammer { power, lasts } => {
            let room = room_hit(target, shot.aim, dice);
            jam(target, room, power, lasts);
            let reading = gauge::read(target, *condition);
            engine::drop_layers(&mut target.shields, &reading);
            told.tell(Moment::Jammed {
                on: at,
                room: told.room(at, room),
            });
        }
        GunAction::Brood { motes } => {
            if layers > 0 {
                stop(target, at, told);
                return;
            }
            let room = room_hit(target, shot.aim, dice);
            let motes = board(target, from, room, motes);
            if motes > 0 {
                told.tell(Moment::Boarded {
                    on: at,
                    room,
                    motes,
                });
            }
        }
    }
}

/// Whether the vessel is not there when the shot is. A cutter's line sweeps
/// and cannot be dodged.
fn dodged(
    target: &mut Vessel,
    from: &Vessel,
    reading: &Reading,
    action: GunAction,
    dice: &mut Dice,
    told: &mut Told,
) -> bool {
    match action {
        GunAction::Cutter { .. } => return false,
        GunAction::Pulse { .. }
        | GunAction::Spike { .. }
        | GunAction::Jammer { .. }
        | GunAction::Scatter { .. }
        | GunAction::Brood { .. } => {}
    }
    let dodge = u64::from(gauge::dodge(target, reading));
    let wild = u64::from(gauge::wild(from));
    let roll = dice.below(100);
    if roll < dodge {
        let engines = RoomUse::System(System::Engines);
        let practice = numbers::PRACTICE_DODGE;
        crew::practise(target, RoomUse::Helm, Skill::Helm, practice, told);
        crew::practise(target, engines, Skill::Engines, practice, told);
    }
    roll < (dodge + wild).min(u64::from(numbers::DODGE_MOST))
}

/// A layer takes the shot, and goes down for it.
fn stop(target: &mut Vessel, at: Side, told: &mut Told) {
    lose_layer(target, told);
    told.tell(Moment::Stopped { at });
}

/// Whether there was a layer to lose.
fn lose_layer(target: &mut Vessel, told: &mut Told) -> bool {
    if target.shields.up.0 == 0 {
        return false;
    }
    target.shields.up.0 -= 1;
    target.shields.spare.0 = target.shields.spare.0.saturating_sub(1);
    let shields = RoomUse::System(System::Shields);
    let practice = numbers::PRACTICE_LAYER;
    crew::practise(target, shields, Skill::Shields, practice, told);
    true
}

/// The layer a gun took down, if it is one that keeps them.
fn borrow(from: &mut Vessel, knack: Knack, told: &mut Told) {
    match knack {
        Knack::Borrows { most } => {
            if from.shields.spare < most {
                from.shields.spare.0 += 1;
                from.shields.up.0 = from.shields.up.0.saturating_add(1);
                told.tell(Moment::LayerKept {
                    by: gauge::owner(from),
                });
            }
        }
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => {}
    }
}

/// What a hit on `room` breaks behind its doors.
fn go_next_door(target: &mut Vessel, knack: Knack, room: RoomId, breaks: Level, told: &mut Told) {
    match knack {
        Knack::GoesNextDoor => {}
        Knack::Plain
        | Knack::WaitsOutside
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_) => return,
    }
    let at = gauge::owner(target);
    let doors = target.design.blueprint().doors;
    for next in (0..target.rooms.len()).map(|place| RoomId(place as u8)) {
        let joined = |(one, two)| (one, two) == (room, next) || (two, one) == (room, next);
        if doors.iter().any(|door| joined(door.joins)) {
            crew::break_level(target, next, breaks.0);
            told.tell(Moment::Hit {
                at,
                room: told.room(at, next),
                hull: HullPoints(0),
            });
        }
    }
}

/// `hit` as it is for a ship that gives a layer for its crew: where somebody
/// would be hurt behind one, the layer goes and they are not.
fn curtained(
    target: &mut Vessel,
    reading: &Reading,
    rooms: &[RoomId],
    hit: Hit,
    told: &mut Told,
) -> Hit {
    if !reading.bends.layers_for_crew || hit.crew == Health(0) {
        return hit;
    }
    let home = gauge::owner(target);
    let there = |person: &Person| {
        person.side == home
            && gauge::room_with(target, person).is_some_and(|room| rooms.contains(&room))
    };
    let anybody = target.people.iter().any(there);
    if !anybody || !lose_layer(target, told) {
        return hit;
    }
    told.tell(Moment::LayerForCrew { on: home });
    Hit {
        crew: Health(0),
        ..hit
    }
}

/// The room a shot comes down in.
fn room_hit(target: &Vessel, aim: Aim, dice: &mut Dice) -> RoomId {
    match aim {
        Aim::Room(room) => room,
        // Only a cutter is aimed along a line, and it is asked for its rooms
        // by `rooms_crossed`.
        Aim::Body | Aim::Line { .. } => RoomId(dice.below(target.rooms.len() as u64) as u8),
    }
}

/// Every room on the line a cutter draws, once each.
fn rooms_crossed(target: &Vessel, aim: Aim, dice: &mut Dice) -> Vec<RoomId> {
    let rooms = target.rooms.len() as u64;
    let (from, to) = match aim {
        Aim::Line { from, to } => (from, to),
        Aim::Body | Aim::Room(_) => {
            let from = dice.below(rooms);
            // On a body of one room the line begins and ends in it.
            let to = (from + 1 + dice.below((rooms - 1).max(1))) % rooms;
            (RoomId(from as u8), RoomId(to as u8))
        }
    };
    crossed(target.design, from, to)
}

/// The rooms under the straight line between the middles of two.
pub(super) fn crossed(design: Design, from: RoomId, to: RoomId) -> Vec<RoomId> {
    let drawn = design.blueprint();
    let middle = |room: RoomId| walk::middle(drawn.rooms[usize::from(room.0)].floor);
    let (from, to) = (middle(from), middle(to));
    let steps = i32::from(from.x.abs_diff(to.x).max(from.y.abs_diff(to.y))).max(1);
    let along = |from: u8, to: u8, step: i32| {
        let (from, to) = (i32::from(from), i32::from(to));
        // To the nearest tile.
        let twice = 2 * from * steps + 2 * (to - from) * step + steps;
        (twice / (2 * steps)) as u8
    };
    let mut crossed: Vec<RoomId> = Vec::new();
    for step in 0..=steps {
        let tile = Tile {
            x: along(from.x, to.x, step),
            y: along(from.y, to.y, step),
        };
        let under = drawn
            .rooms
            .iter()
            .position(|room| room.floor.contains(tile));
        if let Some(room) = under.map(|place| RoomId(place as u8))
            && !crossed.contains(&room)
        {
            crossed.push(room);
        }
    }
    crossed
}

/// `hit` with `left` of a hundred of it left.
fn weaker(hit: Hit, left: u32) -> Hit {
    let part = |whole: u32| whole * left / 100;
    Hit {
        hull: HullPoints(part(u32::from(hit.hull.0)) as u16),
        room: Level(part(u32::from(hit.room.0)) as u8),
        crew: Health(part(u32::from(hit.crew.0)) as u8),
        leaves_static: Percent(part(u32::from(hit.leaves_static.0)) as u8),
    }
}

/// A hit on a room: the hull, by how `bare` the vessel is and more where
/// nothing is left to break, the system in it, whoever stands there, and the
/// static it may leave.
fn strike(
    target: &mut Vessel,
    reading: &Reading,
    room: RoomId,
    bare: u32,
    hit: Hit,
    dice: &mut Dice,
    told: &mut Told,
) {
    let at = gauge::owner(target);
    let through = match gauge::broken_down(target, room) {
        true => numbers::WOUND,
        false => 100,
    };
    let hull = HullPoints((u32::from(hit.hull.0) * through * bare / 10_000) as u16);
    target.hull = HullPoints(target.hull.0.saturating_sub(hull.0));
    crew::break_level(target, room, hit.room.0);
    told.tell(Moment::Hit {
        at,
        room: told.room(at, room),
        hull,
    });
    let floor = target.design.blueprint().rooms[usize::from(room.0)].floor;
    for one in 0..target.people.len() {
        if floor.contains(target.people[one].at) {
            crew::hurt(target, one, u32::from(hit.crew.0), told);
        }
    }
    crew::bury(target, room, told);
    if dice.below(100) < u64::from(hit.leaves_static.0) {
        noise::settle(target, reading, room, told);
    }
}

/// Knock power out of a room. A second jam adds to the first and lasts as
/// long as the longer.
fn jam(target: &mut Vessel, room: RoomId, power: Power, lasts: Beats) {
    let most = gauge::damage_most(target, room);
    let jam = &mut target.rooms[usize::from(room.0)].jam;
    let (before, left) = match jam {
        Some(jam) => (jam.power.0, jam.left),
        None => (0, Beats(0)),
    };
    *jam = Some(Jam {
        power: Power(before.saturating_add(power.0).min(most)),
        left: left.max(lasts),
    });
}

/// Motes come aboard into a room, as many as there is room for on the
/// vessel. How many that was.
fn board(target: &mut Vessel, from: &Vessel, room: RoomId, motes: u8) -> u8 {
    let side = gauge::owner(from);
    let floor = target.design.blueprint().rooms[usize::from(room.0)].floor;
    let mut boarded = 0;
    for _ in 0..motes {
        let aboard = target.people.iter().filter(|one| one.side == side).count();
        if aboard >= numbers::MOTES_MOST {
            break;
        }
        let id = (engine::FIRST_MOTE..=u8::MAX).map(PersonId).find(|id| {
            let mut people = target.people.iter().chain(&from.people);
            people.all(|other| other.id != *id)
        });
        let Some(id) = id else { break };
        let at = walk::post(floor, |tile| {
            target.people.iter().any(|other| other.at == tile)
        });
        target.people.push(Person {
            id,
            side,
            who: Who::Mote,
            health: numbers::MOTE_HEALTH,
            at,
            going: None,
            doing: Doing::Wrecking,
        });
        boarded += 1;
    }
    boarded
}
