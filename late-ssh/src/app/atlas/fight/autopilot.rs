//! The captain's side played by a plain routine, for expeditions, for the
//! pacing simulation, and for the arena that pins the balance
//! (`arena_test.rs`). A person at the helm should beat it.

use super::drill::{self, Want};
use super::engine;
use super::gauge;
use super::model::{
    Aim, Design, Dial, Fight, FightEnd, FightReport, FightSetup, Order, Side, Trigger,
};
use super::sight;
use super::view::{FightView, FoeParts, FoeSight, PartSight, PartState};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{GunAction, Habit, Knack};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::unit::{Beats, Health, Layers, Percent};

/// A fight that has gone on this long is going nowhere: whoever still flies
/// has left it.
const LONGEST: Beats = Beats(1000);
/// From here on the routine jumps away as soon as it can.
const TIRED: Beats = Beats(600);
/// With less of the hull than this left it jumps away.
const HURT: u32 = 30;
/// With somebody's health under this the medbay gets a power.
const UNWELL: Health = Health(50);
/// Beats between two looks around.
const LOOKS: u32 = 5;

const ALL: u8 = u8::MAX;

/// Give the captain's orders for the next beat. The routine reads
/// `sight::view` alone, so it is as blind as a player with that scanner:
/// every few beats it looks around, and in between it only watches its own
/// guns for the volley. It goes for the guns of whatever stays, and for the
/// tail of what is known to run.
pub fn fly(fight: &mut Fight) {
    let part = match fight.against.spec().habit {
        Habit::Runs { .. } => System::Engines,
        Habit::Hunts(_) | Habit::Smothers | Habit::Boards | Habit::Hungry => System::Guns,
    };
    fly_at(fight, RoomUse::System(part));
}

/// The same routine with every gun it can aim at one part of the foe. The
/// arena tries them all.
pub(super) fn fly_at(fight: &mut Fight, part: RoomUse) {
    if fight.beat.0.is_multiple_of(LOOKS) {
        look_around(fight, part);
    }
    if all_ready(fight) {
        let _ = engine::order(fight, Order::Volley);
    }
}

/// Whether every gun that can charge has. A gun whose shots wait outside is not
/// waited for: a captain lets go of it while the shell is shut, so it would be
/// empty again and again as the others stand ready.
fn all_ready(fight: &Fight) -> bool {
    let ours = &fight.captain;
    let reading = gauge::read(ours, fight.condition);
    ours.guns.iter().enumerate().all(|(slot, gun)| {
        waits_outside(gun.gun) || !reading.feeds(slot) || gun.charge >= gun.gun.spec().charge
    })
}

fn waits_outside(gun: GunId) -> bool {
    match gun.spec().knack {
        Knack::WaitsOutside => true,
        Knack::Plain
        | Knack::TurnsBack
        | Knack::Borrows { .. }
        | Knack::SavesUp { .. }
        | Knack::BurnsHull(_)
        | Knack::GoesNextDoor => false,
    }
}

fn look_around(fight: &mut Fight, part: RoomUse) {
    let view = sight::view(fight);
    let away = view.gauges.drive == Percent(100) && gives_up(&view);
    let hurt = view
        .ours
        .people
        .iter()
        .any(|one| one.side == Side::Captain && one.health < UNWELL);
    let trigger = trigger(&view);
    let aims = aims(&view, fight.foe.design, part);
    if away {
        // Refused while nobody can steer.
        let _ = engine::order(fight, Order::Leave);
    }
    hand_out_power(fight, hurt);
    for order in aims {
        let _ = engine::order(fight, order);
    }
    for gun in 0..fight.captain.guns.len() {
        let gun = gauge::slot(gun);
        let _ = engine::order(fight, Order::SetTrigger { gun, trigger });
    }
    drill::send_hands(fight, Side::Captain);
}

fn gives_up(view: &FightView<'_>) -> bool {
    let hull = u32::from(view.ours.hull.0) * 100;
    view.beat >= TIRED || hull < u32::from(view.ours.hull_max.0) * HURT
}

fn hand_out_power(fight: &mut Fight, hurt: bool) {
    let medbay = Want::Dial(Dial::Medbay, u8::from(hurt));
    let wants = [
        Want::Dial(Dial::Shields, ALL),
        Want::Guns,
        Want::Dial(Dial::Scanner, 1),
        medbay,
        Want::Dial(Dial::Engines, ALL),
        Want::Dial(Dial::Scanner, ALL),
    ];
    drill::feed(fight, Side::Captain, &wants);
}

/// Guns are held for one volley while more than one layer is up. One alone is
/// cheaper to pick off with whatever is ready, and so is a shell nobody sees.
fn trigger(view: &FightView<'_>) -> Trigger {
    let up = match &view.foe {
        FoeSight::Shape(_) => Layers(0),
        FoeSight::Parts { parts, .. }
        | FoeSight::Guns { parts, .. }
        | FoeSight::Whole { parts, .. } => parts.layers,
    };
    match up > Layers(1) {
        true => Trigger::Held,
        false => Trigger::Free,
    }
}

/// Every gun at one part of the foe, and still there once it is broken down:
/// that is where a hit goes deepest. Jammers go for the shell first, which is
/// what lets the rest through.
fn aims(view: &FightView<'_>, body: Design, part: RoomUse) -> Vec<Order> {
    let parts = match &view.foe {
        FoeSight::Shape(_) => None,
        FoeSight::Parts { parts, .. }
        | FoeSight::Guns { parts, .. }
        | FoeSight::Whole { parts, .. } => Some(parts),
    };
    let find = |part: RoomUse| parts.and_then(|parts| seen(parts, body, part));
    let shell = find(RoomUse::System(System::Shields)).filter(|shell| match shell.state {
        PartState::Whole | PartState::Damaged => true,
        PartState::Down => false,
    });
    let shell = shell.map(|shell| shell.room);
    let target = find(part).map(|target| target.room);
    let room = |room: Option<RoomId>| room.map_or(Aim::Body, Aim::Room);
    view.ours
        .guns
        .iter()
        .enumerate()
        .map(|(slot, gun)| Order::Aim {
            gun: gauge::slot(slot),
            at: match gun.gun.spec().action {
                GunAction::Pulse { .. } | GunAction::Spike { .. } | GunAction::Brood { .. } => {
                    room(target)
                }
                GunAction::Jammer { .. } => room(shell.or(target)),
                GunAction::Cutter { .. } => {
                    target.map_or(Aim::Body, |from| drill::longest_line(body, from))
                }
                GunAction::Scatter { .. } => Aim::Body,
            },
        })
        .collect()
}

/// The part of a foe that is for something. Its drawing tells no more than
/// the parts' names tell a person.
fn seen(parts: &FoeParts, body: Design, part: RoomUse) -> Option<&PartSight> {
    let rooms = body.blueprint().rooms;
    parts
        .parts
        .iter()
        .find(|seen| rooms[usize::from(seen.room.0)].holds == part)
}

/// Set a fight up and play it to its end. It always ends: when it goes
/// nowhere the routine jumps away, and past a fixed number of beats that is
/// what it is counted as.
pub fn autoplay(setup: &FightSetup) -> FightReport {
    let mut fight = engine::start(setup);
    let end = loop {
        if let Some(end) = fight.end {
            break end;
        }
        if fight.beat >= LONGEST {
            break FightEnd::Left;
        }
        fly(&mut fight);
        engine::beat(&mut fight);
    };
    fight.end = Some(end);
    FightReport {
        end,
        beats: fight.beat,
        ship: engine::aftermath(&fight, &setup.ship),
        lost: fight.captain.lost.clone(),
    }
}
