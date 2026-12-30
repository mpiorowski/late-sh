//! Everybody aboard a vessel, on one beat: they walk, then do what the room
//! they stand in asks of them. A body with nobody aboard mends itself.

use super::gauge::{self, Reading};
use super::model::{Doing, Moment, Person, Side, Vessel, Who};
use super::numbers;
use super::told::Told;
use super::walk::{self, Way};
use crate::app::atlas::content::model::Nature;
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::ship::model::{Practice, Skill, Skills};
use crate::app::atlas::unit::{Beats, Health, Level};
use crate::app::atlas::world::Dice;

pub(super) fn act(
    vessel: &mut Vessel,
    reading: &Reading,
    beat: Beats,
    dice: &mut Dice,
    told: &mut Told,
) {
    match gauge::foe_spec(vessel).map(|spec| spec.nature) {
        Some(Nature::Glyph) => mend_itself(vessel, reading, beat, told),
        Some(Nature::DeadShip { .. }) | None => {}
    }
    if vessel.people.is_empty() {
        return;
    }
    walk(vessel);
    let tasks: Vec<(Doing, Option<RoomId>)> = vessel
        .people
        .iter()
        .map(|person| task(vessel, reading, person))
        .collect();
    let mut fighting = false;
    for (one, (doing, room)) in tasks.iter().enumerate() {
        vessel.people[one].doing = *doing;
        let Some(room) = *room else { continue };
        match doing {
            Doing::Clearing => clear(vessel, one, room, beat, told),
            Doing::Repairing => repair(vessel, one, room, reading, beat, told),
            Doing::Healing => {
                let healed = gauge::share(beat, numbers::HEALS * u32::from(reading.works.medbay));
                let health = &mut vessel.people[one].health;
                health.0 = (u32::from(health.0) + healed).min(u32::from(Health::FULL.0)) as u8;
            }
            Doing::Wrecking => {
                if dice.below(numbers::MOTE_WRECKS) == 0 {
                    break_level(vessel, room, 1);
                }
            }
            Doing::Fighting => fighting = true,
            Doing::Walking | Doing::Working | Doing::Idle => {}
        }
    }
    if fighting {
        fight(vessel, &tasks, beat, told);
    }
    choke(vessel, reading, told);
}

/// Boarders in the room of a system that takes no power, on a ship with a
/// part against them.
fn choke(vessel: &mut Vessel, reading: &Reading, told: &mut Told) {
    if reading.bends.chokes_boarders == 0 {
        return;
    }
    let home = gauge::owner(vessel);
    for (place, plan) in vessel.design.blueprint().rooms.iter().enumerate() {
        let room = RoomId(place as u8);
        if gauge::is_dark(vessel, reading, room) != Some(true) {
            continue;
        }
        for one in 0..vessel.people.len() {
            let person = &vessel.people[one];
            if person.side != home && plan.floor.contains(person.at) {
                hurt(vessel, one, reading.bends.chokes_boarders, told);
            }
        }
        bury(vessel, room, told);
    }
}

fn walk(vessel: &mut Vessel) {
    let drawn = vessel.design.blueprint();
    for one in 0..vessel.people.len() {
        let Some(room) = vessel.people[one].going else {
            continue;
        };
        let floor = drawn.rooms[usize::from(room.0)].floor;
        let to =
            walk::post(floor, |tile| {
                vessel.people.iter().enumerate().any(|(other, person)| {
                    other != one && person.going.is_none() && person.at == tile
                })
            });
        let person = &mut vessel.people[one];
        person.at = Way::new(drawn, room, to).step(person.at);
        if person.at == to {
            person.going = None;
        }
    }
}

/// What somebody does where they are: boarders first, then static, then
/// damage, then the system. A boarder with nobody to fight takes the room
/// apart.
fn task(vessel: &Vessel, reading: &Reading, person: &Person) -> (Doing, Option<RoomId>) {
    let Some(room) = gauge::room_with(vessel, person) else {
        return (Doing::Walking, None);
    };
    if person.going.is_some() {
        return (Doing::Walking, Some(room));
    }
    let plan = &vessel.design.blueprint().rooms[usize::from(room.0)];
    let state = &vessel.rooms[usize::from(room.0)];
    let company = vessel
        .people
        .iter()
        .any(|other| other.side != person.side && plan.floor.contains(other.at));
    let doing = if company {
        Doing::Fighting
    } else if person.side != gauge::owner(vessel) {
        match state.damage.0 < gauge::damage_most(vessel, room) {
            true => Doing::Wrecking,
            false => Doing::Idle,
        }
    } else if state.noise.is_some() {
        Doing::Clearing
    } else if state.damage.0 > 0 {
        Doing::Repairing
    } else {
        match plan.holds {
            RoomUse::System(System::Medbay) => {
                match person.health < Health::FULL && reading.works.medbay > 0 {
                    true => Doing::Healing,
                    false => Doing::Idle,
                }
            }
            RoomUse::System(System::Guns | System::Shields | System::Engines) | RoomUse::Helm => {
                Doing::Working
            }
            RoomUse::System(System::Scanner) | RoomUse::Heart | RoomUse::Plain => Doing::Idle,
        }
    };
    (doing, Some(room))
}

fn clear(vessel: &mut Vessel, one: usize, room: RoomId, beat: Beats, told: &mut Told) {
    let speed = numbers::hand_speed(gauge::mastery(&vessel.people[one], Skill::Repair));
    let work = gauge::share(beat, numbers::STATIC_CLEARED * speed / 100);
    if quieten(vessel, room, work, told) {
        learn(vessel, one, Skill::Repair, numbers::PRACTICE_CLEAR, told);
    }
}

fn repair(
    vessel: &mut Vessel,
    one: usize,
    room: RoomId,
    reading: &Reading,
    beat: Beats,
    told: &mut Told,
) {
    let speed = numbers::hand_speed(gauge::mastery(&vessel.people[one], Skill::Repair));
    let work = gauge::share(
        beat,
        speed * (100 + reading.bends.faster_repair) / (100 + reading.weather.slower_mending),
    );
    if mend(vessel, room, work) {
        learn(vessel, one, Skill::Repair, numbers::PRACTICE_MEND, told);
    }
}

/// A body has no hands: every part of it shakes static off and grows back by
/// itself, the one it looks after soon and the others hardly.
fn mend_itself(vessel: &mut Vessel, reading: &Reading, beat: Beats, told: &mut Told) {
    let shaken = gauge::share(beat, numbers::STATIC_SHAKEN);
    let tended = gauge::tended(vessel);
    let slower = 100 + reading.weather.slower_mending;
    let soon = gauge::share(beat, numbers::BODY_TENDS * 100 / slower);
    let hardly = gauge::share(beat, numbers::BODY_NEGLECTS * 100 / slower);
    for place in 0..vessel.rooms.len() {
        let room = RoomId(place as u8);
        if vessel.rooms[place].noise.is_some() {
            quieten(vessel, room, shaken, told);
        } else if vessel.rooms[place].damage.0 > 0 {
            let work = if tended == Some(room) { soon } else { hardly };
            mend(vessel, room, work);
        }
    }
}

/// Take `work` off the static in a room. Whether that was the last of it.
pub(super) fn quieten(vessel: &mut Vessel, room: RoomId, work: u32, told: &mut Told) -> bool {
    let on = gauge::owner(vessel);
    let state = &mut vessel.rooms[usize::from(room.0)];
    let Some(noise) = &mut state.noise else {
        return false;
    };
    noise.strength.0 = u32::from(noise.strength.0).saturating_sub(work) as u8;
    if noise.strength.0 > 0 {
        return false;
    }
    state.noise = None;
    told.tell_inside(on, Moment::StaticGone { on, room });
    true
}

/// Put `work` into a damaged room. Whether a level came back.
fn mend(vessel: &mut Vessel, room: RoomId, work: u32) -> bool {
    let state = &mut vessel.rooms[usize::from(room.0)];
    if state.damage.0 == 0 {
        return false;
    }
    state.mending.0 += work;
    if state.mending.0 < numbers::MEND_WORK {
        return false;
    }
    state.mending = Beats(0);
    state.damage.0 -= 1;
    true
}

/// Take levels off a room, as many as it has.
pub(super) fn break_level(vessel: &mut Vessel, room: RoomId, levels: u8) {
    let most = gauge::damage_most(vessel, room);
    let damage = &mut vessel.rooms[usize::from(room.0)].damage;
    *damage = Level(damage.0.saturating_add(levels).min(most));
}

/// Everybody in a fight hits the weakest of the other side in their room,
/// all at once.
fn fight(vessel: &mut Vessel, tasks: &[(Doing, Option<RoomId>)], beat: Beats, told: &mut Told) {
    let mut blows: Vec<(usize, u32)> = Vec::new();
    for (one, (doing, room)) in tasks.iter().enumerate() {
        let (Doing::Fighting, Some(room)) = (doing, room) else {
            continue;
        };
        let person = &vessel.people[one];
        let floor = vessel.design.blueprint().rooms[usize::from(room.0)].floor;
        let foe = vessel
            .people
            .iter()
            .enumerate()
            .filter(|(_, other)| other.side != person.side && floor.contains(other.at))
            .min_by_key(|(place, other)| (other.health, *place));
        let hits = match &person.who {
            Who::Crew { .. } => {
                let speed = numbers::hand_speed(gauge::mastery(person, Skill::Fighting));
                numbers::CREW_HITS * speed / 100
            }
            Who::Mote => numbers::MOTE_HITS,
        };
        if let Some((foe, _)) = foe {
            blows.push((foe, gauge::share(beat, hits)));
        }
    }
    for (foe, health) in blows {
        hurt(vessel, foe, health, told);
    }
    for place in 0..vessel.rooms.len() {
        let room = RoomId(place as u8);
        let felled = bury(vessel, room, told);
        if felled.is_empty() {
            continue;
        }
        let floor = vessel.design.blueprint().rooms[place].floor;
        for one in 0..vessel.people.len() {
            let person = &vessel.people[one];
            let won = felled.iter().any(|side| *side != person.side);
            if won && person.doing == Doing::Fighting && floor.contains(person.at) {
                learn(vessel, one, Skill::Fighting, numbers::PRACTICE_KILL, told);
            }
        }
    }
}

/// Take health off somebody. The dead are still aboard until [`bury`].
pub(super) fn hurt(vessel: &mut Vessel, one: usize, health: u32, told: &mut Told) {
    let person = &mut vessel.people[one];
    let before = person.health;
    person.health = Health(u32::from(before.0).saturating_sub(health) as u8);
    let fell = before >= numbers::BADLY_HURT && person.health < numbers::BADLY_HURT;
    match &person.who {
        Who::Crew { .. } if fell && person.health > Health(0) => {
            told.tell(Moment::BadlyHurt { person: person.id });
        }
        Who::Crew { .. } | Who::Mote => {}
    }
}

/// Take the dead out of a room, and answer whose they were.
pub(super) fn bury(vessel: &mut Vessel, room: RoomId, told: &mut Told) -> Vec<Side> {
    let floor = vessel.design.blueprint().rooms[usize::from(room.0)].floor;
    let home = gauge::owner(vessel);
    let boarders = |people: &[Person]| people.iter().any(|person| person.side != home);
    let mut felled = Vec::new();
    let boarded = boarders(&vessel.people);
    let lost = &mut vessel.lost;
    vessel.people.retain(|person| {
        let dead = person.health == Health(0) && floor.contains(person.at);
        if dead {
            felled.push(person.side);
            match &person.who {
                Who::Crew { id, name, .. } => {
                    lost.push(*id);
                    told.tell(Moment::Died {
                        name: name.clone(),
                        room,
                    });
                }
                Who::Mote => {}
            }
        }
        !dead
    });
    if boarded && !boarders(&vessel.people) {
        told.tell(Moment::BoardersGone { on: home });
    }
    felled
}

/// Whoever works `room` got better at it.
pub(super) fn practise(
    vessel: &mut Vessel,
    holds: RoomUse,
    skill: Skill,
    practice: u16,
    told: &mut Told,
) {
    let worker =
        gauge::room_of(vessel, holds).and_then(|room| gauge::worker_at(vessel, room, skill));
    if let Some(worker) = worker {
        learn(vessel, worker, skill, practice, told);
    }
}

/// Practice for one of the crew, as far as this fight has any left to teach
/// them.
fn learn(vessel: &mut Vessel, one: usize, skill: Skill, practice: u16, told: &mut Told) {
    let person = &mut vessel.people[one];
    let id = person.id;
    match &mut person.who {
        Who::Crew {
            skills, learned, ..
        } => {
            let practice = practice.min(numbers::PRACTICE_MOST.saturating_sub(learned.0));
            learned.0 = learned.0.saturating_add(practice);
            let done = practice_mut(skills, skill);
            let before = done.mastery();
            done.0 = done.0.saturating_add(practice);
            if done.mastery() > before {
                told.tell(Moment::Learned { person: id });
            }
        }
        Who::Mote => {}
    }
}

fn practice_mut(skills: &mut Skills, skill: Skill) -> &mut Practice {
    match skill {
        Skill::Helm => &mut skills.helm,
        Skill::Engines => &mut skills.engines,
        Skill::Shields => &mut skills.shields,
        Skill::Guns => &mut skills.guns,
        Skill::Repair => &mut skills.repair,
        Skill::Fighting => &mut skills.fighting,
    }
}
