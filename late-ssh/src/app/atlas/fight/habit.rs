//! How a foe plays: one rule for each `content::model::Habit`. It gives its
//! orders through `engine::give`, as the captain does, and knows nothing of
//! the captain's ship that is not on the captain's own screen.
//!
//! Private to `fight/`: `engine::beat` calls it and nothing else does.

use super::drill::{self, Want};
use super::model::{Aim, Dial, Fight, Order, PersonId, Side, Trigger, Vessel};
use super::walk::Way;
use super::{engine, gauge, numbers};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{GunAction, Habit, Nature};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse};
use crate::app::atlas::unit::Layers;

/// Beats between two looks around. A foe is no quicker than a person, and
/// what it is about to do can be read off the screen before it does it.
const LOOKS: u32 = 5;

const ALL: u8 = u8::MAX;

/// The foe's orders for this beat.
pub(super) fn play(fight: &mut Fight) {
    if !fight.beat.0.is_multiple_of(LOOKS) {
        return;
    }
    let Some(spec) = gauge::foe_spec(&fight.foe) else {
        return;
    };
    let habit = spec.habit;
    hand_out_power(fight, habit);
    for slot in 0..fight.foe.guns.len() {
        point(fight, habit, slot);
    }
    if wants_away(&fight.foe) && runs(habit) {
        // Refused until the drive is full.
        let _ = engine::give(fight, Side::Foe, Order::Leave);
    }
    match spec.nature {
        Nature::DeadShip { .. } => drill::send_hands(fight, Side::Foe),
        Nature::Glyph => {}
    }
    lead_boarders(fight);
}

fn runs(habit: Habit) -> bool {
    match habit {
        Habit::Runs { .. } => true,
        Habit::Hunts(_) | Habit::Smothers | Habit::Boards | Habit::Hungry => false,
    }
}

/// Whether a vessel's drive is charging: a captain's always, a foe's once it
/// has had enough. The rest never leave.
pub(super) fn wants_away(vessel: &Vessel) -> bool {
    let Some(spec) = gauge::foe_spec(vessel) else {
        return true;
    };
    match spec.habit {
        Habit::Runs { under } => {
            u32::from(vessel.hull.0) * 100 < u32::from(vessel.hull_max.0) * u32::from(under.0)
        }
        Habit::Hunts(_) | Habit::Smothers | Habit::Boards | Habit::Hungry => false,
    }
}

fn hand_out_power(fight: &mut Fight, habit: Habit) {
    use Dial::{Engines, Medbay, Scanner, Shields};
    let guns_first = [
        Want::Guns,
        Want::Dial(Shields, ALL),
        Want::Dial(Engines, ALL),
        Want::Dial(Scanner, ALL),
        Want::Dial(Medbay, ALL),
    ];
    let shell_first = [
        Want::Dial(Shields, ALL),
        Want::Guns,
        Want::Dial(Engines, ALL),
        Want::Dial(Scanner, ALL),
        Want::Dial(Medbay, ALL),
    ];
    let away = [
        Want::Dial(Engines, ALL),
        Want::Dial(Shields, ALL),
        Want::Guns,
        Want::Dial(Scanner, ALL),
        Want::Dial(Medbay, ALL),
    ];
    let wants = match habit {
        Habit::Hunts(_) | Habit::Boards | Habit::Hungry => guns_first,
        Habit::Smothers => match fight.captain.rooms.iter().any(|room| room.noise.is_some()) {
            true => shell_first,
            false => guns_first,
        },
        Habit::Runs { .. } => match wants_away(&fight.foe) {
            true => away,
            false => guns_first,
        },
    };
    drill::feed(fight, Side::Foe, &wants);
}

/// Aim one gun by the habit and let it fire when it is ready.
fn point(fight: &mut Fight, habit: Habit, slot: usize) {
    let action = fight.foe.guns[slot].gun.spec().action;
    let ours = &fight.captain;
    let room = match (action, habit) {
        // What goes through a shield goes for the crew.
        (GunAction::Spike { .. }, Habit::Boards) => sorest(ours),
        // Motes go where the crew are thinnest, whoever throws them.
        (GunAction::Brood { .. }, _) | (_, Habit::Boards) => thinnest(ours),
        (_, Habit::Hunts(system)) => gauge::room_of(ours, RoomUse::System(system)),
        (_, Habit::Smothers) => best_fed(ours),
        (_, Habit::Runs { .. } | Habit::Hungry) => weakest(ours),
    };
    let at = match (action, room) {
        (GunAction::Scatter { .. }, _) | (_, None) => Aim::Body,
        (GunAction::Cutter { .. }, Some(room)) => drill::longest_line(ours.design, room),
        (
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Brood { .. },
            Some(room),
        ) => Aim::Room(room),
    };
    let gun = gauge::slot(slot);
    if fight.foe.guns[slot].aim != at {
        // With its eyes gone it shoots at anything.
        let _ = engine::give(fight, Side::Foe, Order::Aim { gun, at });
    }
    let trigger = trigger(fight, slot);
    if fight.foe.guns[slot].trigger != trigger {
        let _ = engine::give(fight, Side::Foe, Order::SetTrigger { gun, trigger });
    }
}

/// Everything fires as it comes ready, but for the one shot a foe has to
/// waste on a layer: with a smaller gun to pick at the shields, that waits,
/// ready, for the last layer to go. A captain who sees it wait knows what for.
fn trigger(fight: &Fight, slot: usize) -> Trigger {
    let guns = &fight.foe.guns;
    let heavy = weight(guns[slot].gun);
    let picks = guns
        .iter()
        .enumerate()
        .any(|(other, gun)| other != slot && gun.on && weight(gun.gun) < heavy);
    match heavy >= numbers::HEAVY && picks && fight.captain.shields.up == Layers(1) {
        true => Trigger::Held,
        false => Trigger::Free,
    }
}

/// What one layer would cost it: the hull a single shot takes.
fn weight(gun: GunId) -> u16 {
    match gun.spec().action {
        GunAction::Pulse { shots: 1, hit } => hit.hull.0,
        GunAction::Pulse { .. }
        | GunAction::Scatter { .. }
        | GunAction::Spike { .. }
        | GunAction::Cutter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Brood { .. } => 0,
    }
}

fn rooms(vessel: &Vessel) -> impl Iterator<Item = RoomId> {
    (0..vessel.rooms.len()).map(|room| RoomId(room as u8))
}

/// The working system nearest to failing, one with nobody in it before one
/// with somebody.
fn weakest(ours: &Vessel) -> Option<RoomId> {
    let reading = gauge::read(ours, None);
    rooms(ours)
        .filter_map(|room| {
            let plan = &ours.design.blueprint().rooms[usize::from(room.0)];
            match plan.holds {
                RoomUse::System(system) if reading.works.get(system) > 0 => {
                    Some((reading.sound.get(system), crew_in(ours, room), room))
                }
                RoomUse::System(_) | RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => None,
            }
        })
        .min()
        .map(|(_, _, room)| room)
}

fn crew_in(ours: &Vessel, room: RoomId) -> usize {
    let floor = ours.design.blueprint().rooms[usize::from(room.0)].floor;
    ours.people
        .iter()
        .filter(|person| person.side == Side::Captain && floor.contains(person.at))
        .count()
}

/// The powered room without static that has the most powered rooms around it.
fn best_fed(ours: &Vessel) -> Option<RoomId> {
    let reading = gauge::read(ours, None);
    let drawn = ours.design.blueprint();
    let fed = |room: RoomId| match drawn.rooms[usize::from(room.0)].holds {
        RoomUse::System(system) => {
            reading.takes.get(system) > 0 && ours.rooms[usize::from(room.0)].noise.is_none()
        }
        RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => false,
    };
    rooms(ours).filter(|room| fed(*room)).max_by_key(|room| {
        let around = drawn
            .doors
            .iter()
            .filter(|door| {
                (door.joins.0 == *room && fed(door.joins.1))
                    || (door.joins.1 == *room && fed(door.joins.0))
            })
            .count();
        (around, std::cmp::Reverse(*room))
    })
}

/// The working system farthest from any of the crew.
fn thinnest(ours: &Vessel) -> Option<RoomId> {
    let reading = gauge::read(ours, None);
    let drawn = ours.design.blueprint();
    rooms(ours)
        .filter(|room| match drawn.rooms[usize::from(room.0)].holds {
            RoomUse::System(system) => reading.sound.get(system) > 0,
            RoomUse::Helm => true,
            RoomUse::Heart | RoomUse::Plain => false,
        })
        .max_by_key(|room| {
            let way = Way::into_room(drawn, *room);
            let nearest = ours
                .people
                .iter()
                .filter(|person| person.side == Side::Captain)
                .map(|person| way.beats(person.at))
                .min();
            (nearest, std::cmp::Reverse(*room))
        })
}

/// Where whoever of the crew is nearest to death stands.
fn sorest(ours: &Vessel) -> Option<RoomId> {
    ours.people
        .iter()
        .filter(|person| person.side == Side::Captain)
        .filter_map(|person| Some((person.health, person.id, gauge::room_with(ours, person)?)))
        .min_by_key(|(health, id, _)| (*health, *id))
        .map(|(_, _, room)| room)
}

/// A boarder with nothing left to break goes on to the nearest room that
/// still works.
fn lead_boarders(fight: &mut Fight) {
    let ours = &fight.captain;
    let reading = gauge::read(ours, None);
    let drawn = ours.design.blueprint();
    let mut orders: Vec<(PersonId, RoomId)> = Vec::new();
    for mote in ours.people.iter().filter(|person| person.side == Side::Foe) {
        if mote.going.is_some() {
            continue;
        }
        let worth = |room: RoomId| match drawn.rooms[usize::from(room.0)].holds {
            RoomUse::System(system) => reading.sound.get(system) > 0,
            RoomUse::Helm => ours.rooms[usize::from(room.0)].damage.0 == 0,
            RoomUse::Heart | RoomUse::Plain => false,
        };
        let here = gauge::room_with(ours, mote);
        if here.is_some_and(|here| worth(here) || crew_in(ours, here) > 0) {
            continue;
        }
        let next = rooms(ours)
            .filter(|room| worth(*room))
            .min_by_key(|room| (Way::into_room(drawn, *room).beats(mote.at), *room));
        if let Some(next) = next {
            orders.push((mote.id, next));
        }
    }
    for (person, to) in orders {
        let _ = engine::give(fight, Side::Foe, Order::Send { person, to });
    }
}
