//! For tests alone: the hands a fight can be in, each written down as a
//! routine that gives a captain's orders beat by beat. `play_test.rs` holds
//! the rules to what each of them wins, and the world simulation
//! (`voyage/sim/`) gives every one of its captains one.

use super::autopilot::{self, fly_at};
use super::model::{Aim, Dial, Fight, FightEnd, GunState, Moment, Order, PersonId, Side, Trigger};
use super::{engine, gauge, numbers, rhythm, strike};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{Air, Fire, Guard, Knack, Phase};
use crate::app::atlas::ship::blueprint::{Blueprint, RoomId, RoomPlan, RoomUse, System};
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Percent, Power};

/// How a captain flies a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// Somebody's first evening: some power for the scanner, both guns left to
    /// themselves on one part, the gunner sent into whatever goes down, and
    /// nothing else.
    Careless,
    /// The routine as it is.
    Autopilot,
    /// The same power, every gun at the weak point, a volley held for the
    /// shell, and the power out of a room for as long as there is static in
    /// it. What it does is decided once.
    Aim,
    /// The same aim, and the volley and the power go with the foe's rhythm.
    Timing,
}

/// Beats after which whoever still flies has left: a fight this long is going
/// nowhere.
const LONGEST: Beats = Beats(1000);

/// Fly a fight to its end.
pub fn fly(mut fight: Fight, hand: Hand) -> Fight {
    let mut told = Vec::new();
    let has_shell = has_shell(&fight);
    while fight.end.is_none() {
        if fight.beat >= LONGEST {
            fight.end = Some(FightEnd::Left);
            break;
        }
        orders(&mut fight, hand, has_shell, &told);
        told = engine::beat(&mut fight);
    }
    fight
}

/// Where each foe is weak: the best aim of the arena's report.
fn weak(foe: FoeId) -> RoomUse {
    let system = match foe {
        FoeId::Lurk
        | FoeId::BurnIn
        | FoeId::Reel
        | FoeId::Operators
        | FoeId::Carrier
        | FoeId::Leech => System::Guns,
        FoeId::Flicker
        | FoeId::TestCard
        | FoeId::Moth
        | FoeId::Snow
        | FoeId::Tangle
        | FoeId::Afterimage
        | FoeId::Click
        | FoeId::Whisper => System::Engines,
        FoeId::Burr
        | FoeId::Hive
        | FoeId::Ferry
        | FoeId::Chorus
        | FoeId::Gunboat
        | FoeId::Hum
        | FoeId::SignalHeart => System::Scanner,
        FoeId::Maw => System::Shields,
        FoeId::Hiss | FoeId::Howler | FoeId::GhostFrame | FoeId::Interference | FoeId::Tear => {
            return RoomUse::Heart;
        }
        FoeId::Liner => return RoomUse::Helm,
    };
    RoomUse::System(system)
}

/// The captain's orders for one beat, by what the one before it told.
fn orders(fight: &mut Fight, hand: Hand, has_shell: bool, told: &[Moment]) {
    let weak = weak(fight.against);
    match hand {
        Hand::Careless => learn_the_hard_way(fight, told),
        Hand::Autopilot => autopilot::fly(fight),
        Hand::Aim => {
            fly_at(fight, weak);
            darken_rooms(fight);
            use_knacks(fight, weak);
        }
        Hand::Timing => {
            fly_at(fight, weak);
            move_power(fight);
            dart(fight);
            darken_rooms(fight);
            if has_shell {
                time_guns(fight);
            }
            use_knacks(fight, weak);
            rest_guns(fight);
        }
    }
}

/// What a new player did on their first evening, order for order, and not to
/// be improved on. Every alarm is a pause and a press of space. What the ship
/// or the sky does not allow (a gun that picks its own part, a scanner that
/// sees nothing in a storm) they have not done, and do not notice.
fn learn_the_hard_way(fight: &mut Fight, told: &[Moment]) {
    match fight.beat {
        Beats(0) => {
            for dial in [Dial::Engines, Dial::Scanner] {
                let _ = engine::order(fight, Order::SetPower { dial, to: Power(1) });
            }
        }
        // The scanner shows a throat to shoot at.
        Beats(1) => {
            let throat = gauge::room_of(&fight.foe, RoomUse::System(System::Guns));
            let at = Aim::Room(throat.expect("it fires with something"));
            for slot in 0..fight.captain.guns.len() {
                let gun = gauge::slot(slot);
                let trigger = Trigger::Free;
                let _ = engine::order(fight, Order::Aim { gun, at });
                engine::order(fight, Order::SetTrigger { gun, trigger }).expect("a gun it has");
            }
        }
        Beats(_) => {}
    }
    for moment in told {
        if let Moment::Down {
            on: Side::Captain,
            system,
        } = moment
        {
            let to = gauge::room_of(&fight.captain, RoomUse::System(*system));
            let to = to.expect("a ship has all of them");
            // Nobody is sent once the gunner is dead.
            let _ = engine::order(fight, Order::Send { person: GUNNER, to });
        }
    }
}

/// The second name on the list of the crew.
const GUNNER: PersonId = PersonId(1);

/// No power for a room with static in it, but for the ones a ship that burns
/// it can spare, nor for one with boarders in it on a ship where they choke in
/// the dark.
fn darken_rooms(fight: &mut Fight) {
    let ours = &fight.captain;
    let bends = gauge::read(ours, fight.condition).bends;
    let (chokes, burns) = (bends.chokes_boarders > 0, bends.static_powers > 0);
    let boarded = |plan: &RoomPlan| {
        let mut people = ours.people.iter();
        chokes && people.any(|one| one.side == Side::Foe && plan.floor.contains(one.at))
    };
    let spared = |plan: &RoomPlan| match plan.holds {
        RoomUse::System(System::Shields | System::Engines) => false,
        RoomUse::System(System::Guns | System::Scanner | System::Medbay)
        | RoomUse::Helm
        | RoomUse::Heart
        | RoomUse::Plain => true,
    };
    let dark: Vec<RoomUse> = ours
        .design
        .blueprint()
        .rooms
        .iter()
        .zip(&ours.rooms)
        .filter(|(plan, room)| (room.noise.is_some() && !(burns && spared(plan))) || boarded(plan))
        .map(|(plan, _)| plan.holds)
        .collect();
    for (dial, system) in [
        (Dial::Shields, System::Shields),
        (Dial::Engines, System::Engines),
        (Dial::Scanner, System::Scanner),
        (Dial::Medbay, System::Medbay),
    ] {
        if dark.contains(&RoomUse::System(system)) {
            set(fight, dial, 0);
        }
    }
}

/// The phase the foe will be in so many beats from now. It is counted along
/// by heart, by a captain who has met the kind before.
fn ahead(fight: &Fight, beats: u32) -> Option<&'static Phase> {
    rhythm::now(&fight.foe, Beats(fight.beat.0 + beats)).map(|sight| sight.now)
}

/// Beats to have the engines turning before the foe lets go.
const LEAD: u32 = 14;

/// Whether the foe holds its fire, and still will when the engines are up.
fn is_quiet(fight: &Fight) -> bool {
    (0..=LEAD).all(|beats| ahead(fight, beats).is_some_and(|phase| phase.fire == Fire::Holds))
}

/// Hull under which the way out is worth more than anything, in percent.
const HURT: u32 = 50;

/// While the foe holds its fire, all there is to spare goes to the guns; in
/// time for what it was holding, it is in the engines again. What is not
/// needed is dark while static comes down.
fn move_power(fight: &mut Fight) {
    let Some(now) = ahead(fight, 0) else {
        return;
    };
    let ours = &fight.captain;
    let trapped = u32::from(ours.hull.0) * 100 < u32::from(ours.hull_max.0) * HURT
        && ours.drive.charge < Percent(100);
    // Spare power is nothing to guns that are full already.
    let charging = ours
        .guns
        .iter()
        .any(|gun| gun.on && gun.charge < gun.gun.spec().charge);
    let hurt = ours
        .people
        .iter()
        .any(|one| one.side == Side::Captain && one.health < Health(50));
    let thick = now.air == Air::Thick;
    if is_quiet(fight) && charging && !trapped {
        set(fight, Dial::Engines, 0);
        most(fight, Dial::Scanner, 1);
        most(fight, Dial::Medbay, 1);
    } else {
        raise(fight, Dial::Engines);
        if hurt && !thick {
            raise(fight, Dial::Medbay);
        }
    }
    if thick {
        most(fight, Dial::Scanner, 1);
        set(fight, Dial::Medbay, 0);
    }
}

/// Longer than any round of a rhythm is.
const A_ROUND: u32 = 300;

/// Whether the foe ever shuts its shell. It is the same round after round.
fn has_shell(fight: &Fight) -> bool {
    (0..A_ROUND).any(|beats| {
        ahead(fight, beats).is_some_and(|phase| match phase.guard {
            Guard::Shut => true,
            Guard::Sound | Guard::Open => false,
        })
    })
}

/// A gun that would be ready again before the shell opens waits for it, and
/// is let go so that its shot lands on an open foe.
fn time_guns(fight: &mut Fight) {
    for slot in 0..fight.captain.guns.len() {
        let spec = fight.captain.guns[slot].gun.spec();
        let (_, flight, _) = strike::flight(spec.action);
        let lands = |shut: bool| {
            (0..A_ROUND).find(|beats| {
                ahead(fight, beats + flight - 1).is_some_and(|phase| match phase.guard {
                    Guard::Shut => shut,
                    Guard::Sound | Guard::Open => !shut,
                })
            })
        };
        let (Some(opens), Some(shuts)) = (lands(false), lands(true)) else {
            return;
        };
        let trigger = if opens > 0 && opens < spec.charge.0 * 100 / 120 {
            Trigger::Held
        } else if opens == 0 && (shuts <= 3 || fight.foe.shields.up <= Layers(1)) {
            Trigger::Free
        } else {
            continue;
        };
        let gun = gauge::slot(slot);
        engine::order(fight, Order::SetTrigger { gun, trigger }).expect("a gun it has");
    }
}

/// Engines that are up at once are dark but for the beats a shot needs them
/// to miss, and their power is the guns'.
fn dart(fight: &mut Fight) {
    let reading = gauge::read(&fight.captain, fight.condition);
    if !reading.bends.engines_at_once {
        return;
    }
    // What is fed now turns from the next beat on.
    let mut shots = fight.shots.iter();
    match shots.any(|shot| shot.from == Side::Foe && shot.lands_in <= Beats(2)) {
        true => raise(fight, Dial::Engines),
        false => set(fight, Dial::Engines, 0),
    }
}

/// What a gun with a rule of its own is held for, let go at and aimed at.
fn use_knacks(fight: &mut Fight, weak: RoomUse) {
    for slot in 0..fight.captain.guns.len() {
        let GunState { gun, charge, .. } = fight.captain.guns[slot];
        let spec = gun.spec();
        let (_, flight, _) = strike::flight(spec.action);
        let lands_on = ahead(fight, flight - 1).map(|phase| phase.guard);
        let order = match spec.knack {
            Knack::Plain | Knack::Borrows { .. } | Knack::BurnsHull(_) => continue,
            // Into a shut shell with it, as often as it charges.
            Knack::WaitsOutside => match lands_on {
                Some(Guard::Shut) => trigger(slot, true),
                Some(Guard::Sound | Guard::Open) | None => continue,
            },
            // All it can save, unless there is an open shell to spend it on
            // or nothing to save it for.
            Knack::SavesUp { .. } => {
                let is_full = charge.0 >= spec.charge.0 * strike::charges_most(spec.knack);
                let goes = match lands_on {
                    Some(Guard::Shut) => false,
                    Some(Guard::Open) => true,
                    Some(Guard::Sound) => is_full,
                    None => is_full || fight.foe.shields.up == Layers(0),
                };
                trigger(slot, goes)
            }
            Knack::TurnsBack => trigger(slot, is_worst_coming(fight)),
            Knack::GoesNextDoor => Order::Aim {
                gun: gauge::slot(slot),
                at: Aim::Room(crossroads(fight, weak)),
            },
        };
        // An aim is refused while the scanner shows nothing to aim at.
        let _ = engine::order(fight, order);
    }
}

fn trigger(slot: usize, goes: bool) -> Order {
    Order::SetTrigger {
        gun: gauge::slot(slot),
        trigger: match goes {
            true => Trigger::Free,
            false => Trigger::Held,
        },
    }
}

/// Whether the worst shot the foe has to give is in the air, or it has none
/// that turns.
fn is_worst_coming(fight: &Fight) -> bool {
    let reading = gauge::read(&fight.foe, fight.condition);
    let worst = fight
        .foe
        .guns
        .iter()
        .enumerate()
        .filter(|(slot, _)| reading.feeds(*slot))
        .filter_map(|(_, gun)| strike::turns_for(gun.gun.spec().action))
        .max();
    let coming = strike::heaviest_coming(&fight.shots, Side::Captain)
        .and_then(|place| strike::turns_for(fight.shots[place].gun.spec().action));
    match worst {
        Some(worst) => coming >= Some(worst),
        None => true,
    }
}

/// The room of the foe with the most systems behind its doors, the weak one
/// of two alike.
fn crossroads(fight: &Fight, weak: RoomUse) -> RoomId {
    let drawn = fight.foe.design.blueprint();
    (0..drawn.rooms.len())
        .map(|place| RoomId(place as u8))
        .max_by_key(|room| {
            let holds = drawn.rooms[usize::from(room.0)].holds;
            (behind(drawn, *room), holds == weak)
        })
        .expect("a foe has rooms")
}

/// How many systems the doors of a room lead to.
fn behind(drawn: &Blueprint, room: RoomId) -> usize {
    let is_system = |room: RoomId| match drawn.rooms[usize::from(room.0)].holds {
        RoomUse::System(_) => true,
        RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => false,
    };
    let joins = drawn.doors.iter().map(|door| door.joins);
    joins
        .filter(|(one, other)| {
            (*one == room && is_system(*other)) || (*other == room && is_system(*one))
        })
        .count()
}

/// What a foe shows a captain who has met its kind before, for whoever picks
/// the guns to go at it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shows {
    /// Its layers while its shields are whole.
    pub layers: u8,
    pub hull: HullPoints,
    /// Shots in a hundred its tail takes it out of the way of.
    pub dodges: u32,
    /// Beats of its rhythm its shell is shut, neither, and open for. All in
    /// the middle one for a foe that has none.
    pub shut: u32,
    pub sound: u32,
    pub open: u32,
    /// The most hull a shot of its own takes that can be turned round.
    pub heaviest: Option<HullPoints>,
    /// Systems behind the doors of its best joined room.
    pub joined: usize,
}

pub fn shows(foe: FoeId) -> Shows {
    let spec = foe.spec();
    let lasts = |guard: Guard| -> u32 {
        let phases = spec.rhythm.iter().filter(|phase| phase.guard == guard);
        phases.map(|phase| phase.lasts.0).sum()
    };
    let tail = u32::from(spec.systems.engines.0) * u32::from(numbers::DODGE_PER_TAIL);
    Shows {
        layers: gauge::layers_of(spec.systems.shields.0),
        hull: spec.hull,
        dodges: tail.min(u32::from(numbers::DODGE_MOST)),
        shut: lasts(Guard::Shut),
        sound: match spec.rhythm {
            [] => 1,
            _ => lasts(Guard::Sound),
        },
        open: lasts(Guard::Open),
        heaviest: spec
            .guns
            .iter()
            .filter_map(|gun| strike::turns_for(gun.spec().action))
            .max(),
        joined: (0..spec.body.rooms.len())
            .map(|place| behind(&spec.body, RoomId(place as u8)))
            .max()
            .expect("a foe has rooms"),
    }
}

/// On a ship whose guns keep their charge in the dark, a full gun that waits
/// gives its power to the engines, and has it back to fire.
fn rest_guns(fight: &mut Fight) {
    let reading = gauge::read(&fight.captain, fight.condition);
    if !reading.bends.guns_keep_charge {
        return;
    }
    for slot in 0..fight.captain.guns.len() {
        let GunState {
            gun,
            charge,
            trigger,
            on,
            ..
        } = fight.captain.guns[slot];
        let spec = gun.spec();
        let is_full = charge.0 >= spec.charge.0 * strike::charges_most(spec.knack);
        let rests = is_full && trigger == Trigger::Held;
        if on == !rests {
            continue;
        }
        if !rests {
            let engines = asked(fight, Dial::Engines);
            set(fight, Dial::Engines, engines.saturating_sub(spec.power.0));
        }
        let gun = gauge::slot(slot);
        // Refused where the guns are too broken to feed it.
        let _ = engine::order(fight, Order::SwitchGun { gun, on: !rests });
        if rests {
            raise(fight, Dial::Engines);
        }
    }
}

fn asked(fight: &Fight, dial: Dial) -> u8 {
    let systems = &fight.captain.systems;
    let fed = match dial {
        Dial::Shields => systems.shields,
        Dial::Engines => systems.engines,
        Dial::Scanner => systems.scanner,
        Dial::Medbay => systems.medbay,
    };
    fed.asked.0
}

fn set(fight: &mut Fight, dial: Dial, to: u8) {
    let to = Power(to);
    engine::order(fight, Order::SetPower { dial, to }).expect("it is there to be had");
}

fn most(fight: &mut Fight, dial: Dial, most: u8) {
    set(fight, dial, asked(fight, dial).min(most));
}

/// All there is to spare, as far as the system still works.
fn raise(fight: &mut Fight, dial: Dial) {
    let reading = gauge::read(&fight.captain, fight.condition);
    let sound = match dial {
        Dial::Shields => reading.sound.shields,
        Dial::Engines => reading.sound.engines,
        Dial::Scanner => reading.sound.scanner,
        Dial::Medbay => reading.sound.medbay,
    };
    let has = asked(fight, dial);
    set(fight, dial, (has + reading.free).min(sound.max(has)));
}
