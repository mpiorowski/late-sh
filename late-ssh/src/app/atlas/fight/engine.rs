//! The rules of a fight: how one is set up ([`start`]), what an order does
//! ([`order`]), what a beat does ([`beat`]), and what the ship is like
//! afterwards ([`aftermath`]). Pure; all of the luck is `Fight::dice`.
//!
//! A beat, in order: power is handed out; people walk, then do what their
//! room asks of them (`Doing`); shields and drives charge, then guns, and
//! the ready ones fire; shots that arrive are dodged, stopped or land;
//! static burns, fades and crawls; who has left or lost is decided.
//!
//! Rules the types do not say:
//! - a foe's scanner is its aim: damage to it makes its shots easier to
//!   dodge. The same holds for the captain's, and a scanner that is only
//!   short of power aims as well as ever;
//! - power has a price wherever it goes. What nothing has asked for drives
//!   the guns of a ship; a gun without power loses its charge and shields
//!   lose their layers at once, and engines come up a level at a time;
//! - a foe with a rhythm changes what its guns and its body do as the beats
//!   go by (`rhythm`), and no split of the power is right in all of it;
//! - a system with somebody at it works better, by their skill, and one with
//!   nobody works, but for a ship's helm;
//! - a glyph has nobody aboard: its parts work by themselves, and mend by
//!   themselves too, the one its habit cannot do without soon and the rest
//!   hardly. With its heart hurt its guns and its shell are slower;
//! - a hit on a room with nothing left to break takes half again as much off
//!   the hull, so a part that is down is worth staying on.

use super::gauge::{self, PerSystem, Reading};
use super::model::{
    Aim, Design, Dial, Doing, Drive, Fed, Fight, FightEnd, FightSetup, GunSlot, GunState, Jam,
    Moment, Order, OrderRefusal, Person, PersonId, RoomState, Shields, Side, Systems, Trigger,
    Vessel, Who,
};
use super::told::Told;
use super::view::HelmState;
use super::{crew, habit, noise, numbers, rhythm, strike, walk};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{GunAction, Nature};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::ship::blueprint::{Blueprint, RoomId, RoomUse, System};
use crate::app::atlas::ship::model::{CrewMember, Practice, Ship, Skill, SystemLevels};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power, Spikes};
use crate::app::atlas::world::{Dice, Stream};

/// Where a crew stands when a fight begins, the most needed post first, and
/// what somebody has to be good at there. Whoever is best at a post has it.
const POSTS: [(RoomUse, Skill); 4] = [
    (RoomUse::Helm, Skill::Helm),
    (RoomUse::System(System::Guns), Skill::Guns),
    (RoomUse::System(System::Shields), Skill::Shields),
    (RoomUse::System(System::Engines), Skill::Engines),
];

/// A fight about to start. No order has been given and no beat has run:
/// every system is asked for as far as the reactor goes (shields, guns,
/// engines, scanner, then the medbay), every gun is held and aimed at the
/// body, and the crew stand at the helm, the guns, the shields and the
/// engines, whoever is best at each. The scanner has shown nothing yet but
/// what a part shows for nothing.
pub fn start(setup: &FightSetup) -> Fight {
    let ship = &setup.ship;
    let hull = ship.design.spec();
    let captain = Vessel {
        hull: ship.hull,
        spikes: ship.spikes,
        people: muster(&hull.blueprint, &ship.crew),
        ..fitted(Fitting {
            design: Design::Hull(ship.design),
            hull: hull.hull,
            reactor: Power(ship.reactor.get()),
            systems: ship.systems,
            guns: &ship.guns,
            parts: &ship.parts,
            condition: setup.condition,
            spikes: ship.spikes,
        })
    };
    let sight = gauge::sight_for_nothing(&gauge::read(&captain, setup.condition));
    Fight {
        beat: Beats(0),
        condition: setup.condition,
        against: setup.foe,
        sight,
        captain,
        foe: foe(setup.foe, setup.condition),
        shots: Vec::new(),
        end: None,
        dice: Dice::new(setup.luck.0, Stream::Fight),
    }
}

fn foe(id: FoeId, condition: Option<ConditionId>) -> Vessel {
    let spec = id.spec();
    let motes = match spec.nature {
        Nature::Glyph => 0,
        Nature::DeadShip { motes } => motes,
    };
    Vessel {
        people: motes_at_posts(&spec.body, motes),
        ..fitted(Fitting {
            design: Design::Foe(id),
            hull: spec.hull,
            reactor: spec.reactor,
            systems: spec.systems,
            guns: spec.guns,
            parts: spec.parts,
            condition,
            spikes: spec.spikes,
        })
    }
}

/// What a vessel is put together from.
struct Fitting<'a> {
    design: Design,
    hull: HullPoints,
    reactor: Power,
    systems: SystemLevels,
    guns: &'a [GunId],
    parts: &'a [PartId],
    condition: Option<ConditionId>,
    spikes: Spikes,
}

/// A vessel with nobody aboard, whole, its power handed out and its layers
/// up.
fn fitted(from: Fitting<'_>) -> Vessel {
    let dark = |level| Fed {
        level,
        asked: Power(0),
    };
    let mut vessel = Vessel {
        design: from.design,
        hull: from.hull,
        hull_max: from.hull,
        reactor: from.reactor,
        shields: Shields {
            up: Layers(0),
            spare: Layers(0),
            charge: Beats(0),
        },
        systems: Systems {
            guns: from.systems.guns,
            shields: dark(from.systems.shields),
            engines: dark(from.systems.engines),
            scanner: dark(from.systems.scanner),
            medbay: dark(from.systems.medbay),
        },
        rooms: from
            .design
            .blueprint()
            .rooms
            .iter()
            .map(|_| RoomState {
                damage: Level(0),
                mending: Beats(0),
                jam: None,
                noise: None,
            })
            .collect(),
        guns: from
            .guns
            .iter()
            .map(|gun| GunState {
                gun: *gun,
                on: false,
                charge: Beats(0),
                aim: Aim::Body,
                trigger: Trigger::Held,
            })
            .collect(),
        parts: from.parts.to_vec(),
        spikes: from.spikes,
        drive: Drive {
            charge: Percent(0),
            leaving: false,
        },
        turning: Level(0),
        coming_up: Beats(0),
        people: Vec::new(),
        lost: Vec::new(),
    };
    feed(&mut vessel, Dial::Shields, from.condition);
    for slot in 0..vessel.guns.len() {
        // A gun there is no power, level or spike for stays dark.
        let _ = switch_gun(&mut vessel, gauge::slot(slot), true, from.condition);
    }
    for dial in [Dial::Engines, Dial::Scanner, Dial::Medbay] {
        feed(&mut vessel, dial, from.condition);
    }
    let reading = gauge::read(&vessel, from.condition);
    vessel.turning = Level(reading.takes.engines);
    vessel.shields.spare = Layers(reading.bends.spare_layers);
    vessel.shields.up = Layers(reading.layers_most() + reading.bends.spare_layers);
    vessel
}

/// Ask for as much as a system takes and the reactor has.
fn feed(vessel: &mut Vessel, dial: Dial, condition: Option<ConditionId>) {
    let free = gauge::read(vessel, condition).free;
    let fed = gauge::dial_mut(vessel, dial);
    fed.asked = Power(fed.level.0.min(free));
}

/// The crew at their posts. Whoever is left over waits in a room of their
/// own as far as there is one.
fn muster(drawn: &Blueprint, crew: &[CrewMember]) -> Vec<Person> {
    let mut waiting: Vec<&CrewMember> = crew.iter().collect();
    let mut people = Vec::new();
    for (post, skill) in POSTS {
        let Some(room) = drawn.rooms.iter().position(|room| room.holds == post) else {
            continue;
        };
        let best = waiting
            .iter()
            .enumerate()
            .max_by_key(|(place, member)| {
                (member.skills.practice(skill), std::cmp::Reverse(*place))
            })
            .map(|(place, _)| place);
        if let Some(best) = best {
            let member = waiting.remove(best);
            people.push(aboard(drawn, &people, RoomId(room as u8), member));
        }
    }
    for (member, room) in waiting.into_iter().zip((0..drawn.rooms.len()).cycle()) {
        people.push(aboard(drawn, &people, RoomId(room as u8), member));
    }
    people
}

fn aboard(drawn: &Blueprint, others: &[Person], room: RoomId, member: &CrewMember) -> Person {
    let floor = drawn.rooms[usize::from(room.0)].floor;
    Person {
        id: PersonId(others.len() as u8),
        side: Side::Captain,
        who: Who::Crew {
            id: member.id,
            name: member.name.clone(),
            skills: member.skills,
            learned: Practice(0),
        },
        health: member.health,
        at: walk::post(floor, |tile| others.iter().any(|other| other.at == tile)),
        going: None,
        doing: Doing::Working,
    }
}

/// The motes of a dead ship, at the posts a crew would have.
fn motes_at_posts(drawn: &Blueprint, motes: u8) -> Vec<Person> {
    let posts = POSTS
        .iter()
        .filter_map(|(post, _)| drawn.rooms.iter().position(|room| room.holds == *post));
    let mut people: Vec<Person> = Vec::new();
    for (mote, room) in posts.cycle().take(usize::from(motes)).enumerate() {
        let at = walk::post(drawn.rooms[room].floor, |tile| {
            people.iter().any(|other| other.at == tile)
        });
        people.push(Person {
            id: PersonId(FIRST_MOTE + mote as u8),
            side: Side::Foe,
            who: Who::Mote,
            health: Health::FULL,
            at,
            going: None,
            doing: Doing::Working,
        });
    }
    people
}

/// Motes are numbered from here, past any crew.
pub(super) const FIRST_MOTE: u8 = 100;

/// Change a setting of the captain's ship, at once and between beats.
/// Refused, it changes nothing.
pub fn order(fight: &mut Fight, order: Order) -> Result<(), OrderRefusal> {
    give(fight, Side::Captain, order)
}

/// The same for either side's vessel.
pub(super) fn give(fight: &mut Fight, side: Side, order: Order) -> Result<(), OrderRefusal> {
    if fight.end.is_some() {
        return Err(OrderRefusal::Over);
    }
    let condition = fight.condition;
    match order {
        Order::SetPower { dial, to } => {
            let vessel = vessel_mut(fight, side);
            let free = gauge::read(vessel, condition).free;
            let fed = gauge::dial_mut(vessel, dial);
            if to.0 > fed.level.0 {
                return Err(OrderRefusal::OverLevel { level: fed.level });
            }
            // Asking for less is always allowed, also when the reactor gives
            // less than is asked for.
            if to.0.saturating_sub(fed.asked.0) > free {
                return Err(OrderRefusal::NotEnoughPower { free: Power(free) });
            }
            fed.asked = to;
            Ok(())
        }
        Order::SwitchGun { gun, on } => switch_gun(vessel_mut(fight, side), gun, on, condition),
        Order::Aim { gun, at } => {
            let target = fight.vessel(other(side)).rooms.len();
            let can_aim = gauge::can_aim(fight, side);
            let gun = gun_mut(vessel_mut(fight, side), gun)?;
            check_aim(gun.gun.spec().action, at, target, can_aim)?;
            gun.aim = at;
            Ok(())
        }
        Order::SetTrigger { gun, trigger } => {
            gun_mut(vessel_mut(fight, side), gun)?.trigger = trigger;
            Ok(())
        }
        Order::Volley => {
            for gun in &mut vessel_mut(fight, side).guns {
                if gun.trigger == Trigger::Held && gun.charge >= gun.gun.spec().charge {
                    gun.trigger = Trigger::Once;
                }
            }
            Ok(())
        }
        Order::Send { person, to } => send(fight, side, person, to),
        Order::Leave => {
            let vessel = vessel_mut(fight, side);
            match gauge::helm(vessel) {
                HelmState::Worked => {}
                HelmState::Empty | HelmState::Down => return Err(OrderRefusal::NoHelm),
            }
            if vessel.drive.charge < DRIVE_FULL {
                return Err(OrderRefusal::DriveNotReady);
            }
            vessel.drive.leaving = true;
            Ok(())
        }
        Order::Stay => {
            vessel_mut(fight, side).drive.leaving = false;
            Ok(())
        }
    }
}

const DRIVE_FULL: Percent = Percent(100);

pub(super) fn vessel_mut(fight: &mut Fight, side: Side) -> &mut Vessel {
    match side {
        Side::Captain => &mut fight.captain,
        Side::Foe => &mut fight.foe,
    }
}

pub(super) fn other(side: Side) -> Side {
    match side {
        Side::Captain => Side::Foe,
        Side::Foe => Side::Captain,
    }
}

fn gun_mut(vessel: &mut Vessel, gun: GunSlot) -> Result<&mut GunState, OrderRefusal> {
    match vessel.guns.get_mut(usize::from(gun.0)) {
        Some(gun) => Ok(gun),
        None => Err(OrderRefusal::NoSuchGun),
    }
}

fn switch_gun(
    vessel: &mut Vessel,
    gun: GunSlot,
    on: bool,
    condition: Option<ConditionId>,
) -> Result<(), OrderRefusal> {
    let free = gauge::read(vessel, condition).free;
    let asked = gauge::guns_asked(&vessel.guns);
    let level = vessel.systems.guns;
    let spikes = vessel.spikes;
    let gun = gun_mut(vessel, gun)?;
    if on && !gun.on {
        let spec = gun.gun.spec();
        if asked + spec.power.0 > level.0 {
            return Err(OrderRefusal::OverLevel { level });
        }
        if spec.power.0 > free {
            return Err(OrderRefusal::NotEnoughPower { free: Power(free) });
        }
        if uses_spikes(spec.action) && spikes == Spikes(0) {
            return Err(OrderRefusal::NoSpikes);
        }
    }
    gun.on = on;
    Ok(())
}

pub(super) fn uses_spikes(action: GunAction) -> bool {
    match action {
        GunAction::Spike { .. } => true,
        GunAction::Pulse { .. }
        | GunAction::Cutter { .. }
        | GunAction::Jammer { .. }
        | GunAction::Scatter { .. }
        | GunAction::Brood { .. } => false,
    }
}

/// Whether a gun that does `action` can be pointed at `at`, on a vessel of
/// `rooms` rooms.
fn check_aim(action: GunAction, at: Aim, rooms: usize, can_aim: bool) -> Result<(), OrderRefusal> {
    let there = |room: RoomId| usize::from(room.0) < rooms;
    match (action, at) {
        (_, Aim::Body) => return Ok(()),
        (GunAction::Cutter { .. }, Aim::Line { from, to }) => {
            if from == to {
                return Err(OrderRefusal::WrongAim);
            }
            if !there(from) || !there(to) {
                return Err(OrderRefusal::NoSuchRoom);
            }
        }
        (
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Brood { .. },
            Aim::Room(room),
        ) => {
            if !there(room) {
                return Err(OrderRefusal::NoSuchRoom);
            }
        }
        (GunAction::Cutter { .. } | GunAction::Scatter { .. }, Aim::Room(_))
        | (
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Scatter { .. }
            | GunAction::Brood { .. },
            Aim::Line { .. },
        ) => return Err(OrderRefusal::WrongAim),
    }
    match can_aim {
        true => Ok(()),
        false => Err(OrderRefusal::PartNotSeen),
    }
}

/// Send somebody of `side`'s to a room of the vessel they are on.
fn send(fight: &mut Fight, side: Side, person: PersonId, to: RoomId) -> Result<(), OrderRefusal> {
    for vessel in [&mut fight.captain, &mut fight.foe] {
        let drawn = vessel.design.blueprint();
        let Some(place) = vessel
            .people
            .iter()
            .position(|other| other.id == person && other.side == side)
        else {
            continue;
        };
        if usize::from(to.0) >= drawn.rooms.len() {
            return Err(OrderRefusal::NoSuchRoom);
        }
        let sent = &mut vessel.people[place];
        let there = drawn.rooms[usize::from(to.0)].floor.contains(sent.at);
        sent.going = match there && sent.going.is_none() {
            true => None,
            false => Some(to),
        };
        return Ok(());
    }
    Err(OrderRefusal::NoSuchPerson)
}

/// Play one beat: the foe gives its orders (`habit`), then both sides move
/// together. What the captain could notice of it, in order. An ended fight
/// does not move and answers with nothing.
pub fn beat(fight: &mut Fight) -> Vec<Moment> {
    if fight.end.is_some() {
        return Vec::new();
    }
    habit::play(fight);
    let mut told = Told::new(sight(fight));
    let sound = both_sides(|side| gauge::read(fight.vessel(side), fight.condition).sound);
    both_sides(|side| {
        let Fight {
            captain,
            foe,
            dice,
            beat,
            condition,
            ..
        } = &mut *fight;
        let vessel = match side {
            Side::Captain => captain,
            Side::Foe => foe,
        };
        let reading = gauge::read(vessel, *condition);
        crew::act(vessel, &reading, *beat, dice, &mut told);
        // Hands may have brought something back.
        let reading = gauge::read(vessel, *condition);
        raise_layers(vessel, &reading, *beat);
        charge_drive(vessel, &reading, *beat, &mut told);
    });
    both_sides(|side| strike::charge_and_fire(fight, side, &mut told));
    // Before anything lands: a jam that does has all of its beats to come.
    both_sides(|side| wear_off_jams(vessel_mut(fight, side)));
    strike::fly(fight, &mut told);
    both_sides(|side| {
        let Fight {
            captain,
            foe,
            dice,
            beat,
            condition,
            ..
        } = &mut *fight;
        let vessel = match side {
            Side::Captain => captain,
            Side::Foe => foe,
        };
        let reading = gauge::read(vessel, *condition);
        turn_up(vessel, &reading);
        noise::spread(vessel, &reading, *beat, dice, &mut told);
    });
    if rhythm::static_falls(&fight.foe, fight.beat) {
        let reading = gauge::read(&fight.captain, fight.condition);
        noise::drift(&mut fight.captain, &reading, &mut fight.dice, &mut told);
    }
    let now = both_sides(|side| gauge::read(fight.vessel(side), fight.condition).sound);
    for (side, before, now) in [(Side::Captain, sound.0, now.0), (Side::Foe, sound.1, now.1)] {
        tell_systems(side, &before, &now, &mut told);
    }
    fight.sight = sight(fight);
    fight.beat.0 = fight.beat.0.saturating_add(1);
    fight.end = over(fight);
    if let Some(end) = fight.end {
        told.tell(Moment::Ended(end));
    }
    told.into_moments()
}

/// How far the captain's scanner sees as things stand.
fn sight(fight: &Fight) -> Level {
    gauge::sight(&gauge::read(&fight.captain, fight.condition))
}

/// The captain's side, then the foe's.
fn both_sides<T>(mut of: impl FnMut(Side) -> T) -> (T, T) {
    (of(Side::Captain), of(Side::Foe))
}

/// Layers there is no power behind go down, all but the spare ones.
pub(super) fn drop_layers(shields: &mut Shields, reading: &Reading) {
    let powered = shields.up.0.saturating_sub(shields.spare.0);
    shields.up.0 = shields.spare.0 + powered.min(reading.layers_most());
}

/// What there is no power for goes down; short of what the power holds, the
/// next layer comes back.
fn raise_layers(vessel: &mut Vessel, reading: &Reading, beat: Beats) {
    let speed = (100 + gauge::shield_help(vessel)) * gauge::pulse(vessel) / 100;
    let shields = &mut vessel.shields;
    drop_layers(shields, reading);
    if shields.up.0 >= shields.spare.0 + reading.layers_most() {
        shields.charge = Beats(0);
        return;
    }
    shields.charge.0 = shields.charge.0.saturating_add(gauge::share(beat, speed));
    if shields.charge.0 >= gauge::regrow(reading) {
        shields.charge = Beats(0);
        shields.up.0 += 1;
    }
}

/// Engines come up to what they are given a level at a time, each after its
/// beats under power, unless a part brings all of them up together, and stop
/// at once. What came up works from the next beat on.
fn turn_up(vessel: &mut Vessel, reading: &Reading) {
    let powered = reading.takes.engines;
    vessel.turning.0 = match reading.bends.engines_at_once {
        true => powered,
        false => vessel.turning.0.min(powered),
    };
    if vessel.turning.0 == powered {
        vessel.coming_up = Beats(0);
        return;
    }
    vessel.coming_up.0 = vessel.coming_up.0.saturating_add(1);
    if vessel.coming_up.0 >= numbers::TURNS_UP {
        vessel.coming_up = Beats(0);
        vessel.turning.0 += 1;
    }
}

/// The drive charges while the engines have power and somebody steers.
fn charge_drive(vessel: &mut Vessel, reading: &Reading, beat: Beats, told: &mut Told) {
    let engines = u32::from(reading.works.engines);
    if engines == 0 || vessel.drive.charge >= DRIVE_FULL || !habit::wants_away(vessel) {
        return;
    }
    match gauge::helm(vessel) {
        HelmState::Worked => {}
        HelmState::Empty | HelmState::Down => return,
    }
    let level = match gauge::grown(vessel) {
        true => numbers::DRIVE_PER_TAIL,
        false => numbers::DRIVE_PER_ENGINE,
    };
    let rate = numbers::DRIVE_BASE + level * engines;
    let rate = rate * (100 + reading.bends.faster_drive) / (100 + reading.weather.slower_drive);
    let charged = gauge::share(beat, rate);
    let charge = (u32::from(vessel.drive.charge.0) + charged).min(u32::from(DRIVE_FULL.0));
    vessel.drive.charge = Percent(charge as u8);
    if vessel.drive.charge == DRIVE_FULL {
        let side = gauge::owner(vessel);
        told.tell_inside(side, Moment::DriveReady { side });
    }
}

fn wear_off_jams(vessel: &mut Vessel) {
    for room in &mut vessel.rooms {
        room.jam = room.jam.and_then(|jam| match jam.left.0 {
            0 | 1 => None,
            left => Some(Jam {
                power: jam.power,
                left: Beats(left - 1),
            }),
        });
    }
}

/// Which systems lost their last working level on this beat, or have one
/// again.
fn tell_systems(on: Side, before: &PerSystem, now: &PerSystem, told: &mut Told) {
    for system in [
        System::Guns,
        System::Shields,
        System::Engines,
        System::Scanner,
        System::Medbay,
    ] {
        match (before.get(system), now.get(system)) {
            (0, 0) => {}
            (_, 0) => told.tell_inside(on, Moment::Down { on, system }),
            (0, _) => told.tell_inside(on, Moment::Up { on, system }),
            (_, _) => {}
        }
    }
}

/// Whether anybody has lost or left. When both fall on one beat, the captain
/// has lost; a ship shot down on the beat it would have jumped is down.
fn over(fight: &Fight) -> Option<FightEnd> {
    let Fight { captain, foe, .. } = fight;
    let away = |vessel: &Vessel| {
        vessel.drive.leaving
            && vessel.drive.charge >= DRIVE_FULL
            && match gauge::helm(vessel) {
                HelmState::Worked => true,
                HelmState::Empty | HelmState::Down => false,
            }
    };
    let deserted = match gauge::foe_spec(foe).map(|spec| spec.nature) {
        Some(Nature::DeadShip { .. }) => foe.people.iter().all(|one| one.side != Side::Foe),
        Some(Nature::Glyph) | None => false,
    };
    if captain.hull == HullPoints(0) {
        Some(FightEnd::HullLost)
    } else if captain.people.iter().all(|one| one.side != Side::Captain) {
        Some(FightEnd::CrewLost)
    } else if foe.hull == HullPoints(0) || deserted {
        Some(FightEnd::Won)
    } else if away(captain) {
        Some(FightEnd::Left)
    } else if away(foe) {
        Some(FightEnd::FoeLeft)
    } else {
        None
    }
}

/// `ship` as the fight leaves it: hull, crew, skills and spikes. `ship` is
/// the one the fight was set up from. The dead are not aboard. Only a won
/// fight has taught anybody anything: any other can be had again as soon as
/// it is over, and would be a school.
pub fn aftermath(fight: &Fight, ship: &Ship) -> Ship {
    let teaches = match fight.end {
        Some(FightEnd::Won) => true,
        Some(FightEnd::Left | FightEnd::FoeLeft | FightEnd::HullLost | FightEnd::CrewLost)
        | None => false,
    };
    let crew = ship
        .crew
        .iter()
        .filter_map(|member| {
            fight
                .captain
                .people
                .iter()
                .find_map(|person| match &person.who {
                    Who::Crew {
                        id, name, skills, ..
                    } if *id == member.id => Some(CrewMember {
                        id: *id,
                        name: name.clone(),
                        skills: if teaches { *skills } else { member.skills },
                        health: person.health,
                    }),
                    Who::Crew { .. } | Who::Mote => None,
                })
        })
        .collect();
    Ship {
        hull: fight.captain.hull,
        crew,
        spikes: fight.captain.spikes,
        ..ship.clone()
    }
}
