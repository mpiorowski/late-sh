//! What a foe and the autopilot do alike: hand out power by a list, and send
//! hands to where they are needed. It reads nothing but the vessel it gives
//! orders for.

use super::engine;
use super::gauge;
use super::model::{Aim, Design, Dial, Fight, Order, Person, PersonId, Side, Vessel, Who};
use super::strike;
use super::walk::Way;
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::ship::model::Skill;
use crate::app::atlas::unit::{Power, Spikes};

/// Something power is wanted for, the first of a list first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Want {
    /// This much for a system, or as much of it as still works.
    Dial(Dial, u8),
    /// Every gun, by its slot.
    Guns,
}

/// Set the power of `side`'s vessel so that the first wants are met first.
pub(super) fn feed(fight: &mut Fight, side: Side, wants: &[Want]) {
    let vessel = fight.vessel(side);
    let reading = gauge::read(vessel, fight.condition);
    let mut left = reading.gives;
    let mut orders: Vec<Order> = Vec::with_capacity(wants.len() + vessel.guns.len());
    for want in wants {
        match *want {
            Want::Dial(dial, most) => {
                let to = most.min(reading.sound.get(system(dial))).min(left);
                left -= to;
                orders.push(Order::SetPower {
                    dial,
                    to: Power(to),
                });
            }
            Want::Guns => {
                let mut level = reading.sound.guns;
                for (slot, gun) in vessel.guns.iter().enumerate() {
                    let spec = gun.gun.spec();
                    let takes = spec.power.0;
                    let empty = engine::uses_spikes(spec.action) && vessel.spikes == Spikes(0);
                    let on = !empty && takes <= level && takes <= left;
                    if on {
                        level -= takes;
                        left -= takes;
                    }
                    orders.push(Order::SwitchGun {
                        gun: gauge::slot(slot),
                        on,
                    });
                }
            }
        }
    }
    // What gives power back goes first, so there is some to ask for.
    for order in &orders {
        if lowers(fight.vessel(side), *order) {
            let _ = engine::give(fight, side, *order);
        }
    }
    for order in &orders {
        if raises(fight.vessel(side), *order) {
            let _ = engine::give(fight, side, *order);
        }
    }
}

fn lowers(vessel: &Vessel, order: Order) -> bool {
    match order {
        Order::SetPower { dial, to } => to < asked(vessel, dial),
        Order::SwitchGun { gun, on } => !on && vessel.guns[usize::from(gun.0)].on,
        Order::Aim { .. }
        | Order::SetTrigger { .. }
        | Order::Volley
        | Order::Send { .. }
        | Order::Leave
        | Order::Stay => false,
    }
}

fn raises(vessel: &Vessel, order: Order) -> bool {
    match order {
        Order::SetPower { dial, to } => to > asked(vessel, dial),
        Order::SwitchGun { gun, on } => on && !vessel.guns[usize::from(gun.0)].on,
        Order::Aim { .. }
        | Order::SetTrigger { .. }
        | Order::Volley
        | Order::Send { .. }
        | Order::Leave
        | Order::Stay => false,
    }
}

fn asked(vessel: &Vessel, dial: Dial) -> Power {
    match dial {
        Dial::Shields => vessel.systems.shields.asked,
        Dial::Engines => vessel.systems.engines.asked,
        Dial::Scanner => vessel.systems.scanner.asked,
        Dial::Medbay => vessel.systems.medbay.asked,
    }
}

fn system(dial: Dial) -> System {
    match dial {
        Dial::Shields => System::Shields,
        Dial::Engines => System::Engines,
        Dial::Scanner => System::Scanner,
        Dial::Medbay => System::Medbay,
    }
}

/// Under this somebody goes to the medbay, and stays until they are over the
/// other.
const SICK: u8 = 35;
const WELL: u8 = 85;

/// Send `side`'s people where they are needed aboard their own vessel, the
/// most needed place first: the sick to the medbay, one to the helm, one to
/// every boarder of a room and at most two, one to every room with static and to every one
/// that is broken down, one to the guns, one to the rest of the damage, and
/// whoever is left to the shields and the engines.
pub(super) fn send_hands(fight: &mut Fight, side: Side) {
    let vessel = fight.vessel(side);
    let mut free: Vec<&Person> = vessel
        .people
        .iter()
        .filter(|person| person.side == side)
        .collect();
    if free.is_empty() {
        return;
    }
    let mut sent: Vec<(PersonId, RoomId)> = Vec::with_capacity(free.len());
    if let Some(medbay) = gauge::room_of(vessel, RoomUse::System(System::Medbay))
        && gauge::read(vessel, fight.condition).works.medbay > 0
    {
        free.retain(|person| {
            let healing = bound_for(vessel, person) == Some(medbay) && person.health.0 < WELL;
            let sick = match person.who {
                Who::Crew { .. } => person.health.0 < SICK || healing,
                Who::Mote => false,
            };
            if sick {
                sent.push((person.id, medbay));
            }
            !sick
        });
    }
    if let Some(helm) = gauge::room_of(vessel, RoomUse::Helm) {
        sent.extend(nearest(vessel, &mut free, helm, Skill::Helm));
    }
    for room in rooms(vessel, |room| boarders(vessel, side, room) > 0) {
        for _ in 0..boarders(vessel, side, room).min(2) {
            sent.extend(nearest(vessel, &mut free, room, Skill::Fighting));
        }
    }
    let state = |room: RoomId| &vessel.rooms[usize::from(room.0)];
    for room in rooms(vessel, |room| state(room).noise.is_some()) {
        sent.extend(nearest(vessel, &mut free, room, Skill::Repair));
    }
    let down = |room: RoomId| state(room).damage.0 >= gauge::damage_most(vessel, room);
    let damaged = |room: RoomId| state(room).damage.0 > 0 && state(room).noise.is_none();
    for room in rooms(vessel, |room| damaged(room) && down(room)) {
        sent.extend(nearest(vessel, &mut free, room, Skill::Repair));
    }
    let post = |free: &mut Vec<&Person>, system: System, skill: Skill| {
        let room = gauge::room_of(vessel, RoomUse::System(system))?;
        nearest(vessel, free, room, skill)
    };
    sent.extend(post(&mut free, System::Guns, Skill::Guns));
    for room in rooms(vessel, |room| damaged(room) && !down(room)) {
        sent.extend(nearest(vessel, &mut free, room, Skill::Repair));
    }
    sent.extend(post(&mut free, System::Shields, Skill::Shields));
    sent.extend(post(&mut free, System::Engines, Skill::Engines));
    sent.retain(|(id, room)| {
        let person = vessel.people.iter().find(|person| person.id == *id);
        person.is_some_and(|person| bound_for(vessel, person) != Some(*room))
    });
    for (person, to) in sent {
        let _ = engine::give(fight, side, Order::Send { person, to });
    }
}

/// Where somebody is, or is on their way to.
fn bound_for(vessel: &Vessel, person: &Person) -> Option<RoomId> {
    person.going.or_else(|| gauge::room_with(vessel, person))
}

fn rooms(vessel: &Vessel, which: impl Fn(RoomId) -> bool) -> Vec<RoomId> {
    (0..vessel.rooms.len())
        .map(|room| RoomId(room as u8))
        .filter(|room| which(*room))
        .collect()
}

pub(super) fn boarders(vessel: &Vessel, home: Side, room: RoomId) -> usize {
    let floor = vessel.design.blueprint().rooms[usize::from(room.0)].floor;
    vessel
        .people
        .iter()
        .filter(|person| person.side != home && floor.contains(person.at))
        .count()
}

/// Take whoever is best placed for a room out of those with nothing to do: a
/// step nearer counts, and being good at it is worth ten.
fn nearest(
    vessel: &Vessel,
    free: &mut Vec<&Person>,
    room: RoomId,
    skill: Skill,
) -> Option<(PersonId, RoomId)> {
    if free.is_empty() {
        return None;
    }
    let way = Way::into_room(vessel.design.blueprint(), room);
    let (place, _) = free.iter().enumerate().min_by_key(|(_, person)| {
        let away = match bound_for(vessel, person) == Some(room) {
            true => 0,
            false => way.beats(person.at) + 1,
        };
        let better = 10 * (gauge::mastery(person, skill) as u32);
        (away + 20 - better, person.id)
    })?;
    let person = free.remove(place);
    Some((person.id, room))
}

/// The line from the middle of `room` that crosses the most others.
pub(super) fn longest_line(design: Design, room: RoomId) -> Aim {
    (0..design.blueprint().rooms.len())
        .map(|to| RoomId(to as u8))
        .filter(|to| *to != room)
        .max_by_key(|to| {
            let crossed = strike::crossed(design, room, *to).len();
            (crossed, std::cmp::Reverse(*to))
        })
        .map_or(Aim::Body, |to| Aim::Line { from: room, to })
}
