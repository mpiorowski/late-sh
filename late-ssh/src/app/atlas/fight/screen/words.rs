//! A fight in plain words: what a beat brought, why an order was not taken,
//! how it ended.

use crate::app::atlas::content::model::{Air, Fire, Guard, Phase};
use crate::app::atlas::fight::gauge;
use crate::app::atlas::fight::model::{
    Design, FightEnd, Moment, OrderRefusal, PersonId, Side, Vessel, Who,
};
use crate::app::atlas::fight::view::{FightView, FoeParts, FoeShape, FoeSight};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::unit::{BEAT, Beats, HullPoints, Level, Power};

/// How a line is to be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Good,
    Bad,
    Plain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Said {
    pub words: String,
    pub tone: Tone,
}

fn said(tone: Tone, words: impl Into<String>) -> Option<Said> {
    Some(Said {
        words: words.into(),
        tone,
    })
}

/// `None` for what the picture tells better, or what is not the captain's
/// business. `guard` is the foe's shell on the beat that is told.
pub(super) fn moment(view: &FightView<'_>, guard: Guard, moment: &Moment) -> Option<Said> {
    let foe = called(shape(&view.foe).name);
    let the_foe = opening(&foe);
    let our = |room: RoomId| room_name(view.ours, room);
    match moment {
        Moment::Fired {
            side: Side::Captain,
            gun: _,
        } => None,
        Moment::Fired {
            side: Side::Foe,
            gun: Some(gun),
        } => said(
            Tone::Plain,
            format!("{the_foe} fired its {}.", gun.spec().name),
        ),
        Moment::Fired {
            side: Side::Foe,
            gun: None,
        } => said(Tone::Plain, format!("{the_foe} fired.")),
        Moment::Dodged { at: Side::Captain } => said(Tone::Good, "Your ship slips the shot."),
        Moment::Dodged { at: Side::Foe } => said(Tone::Plain, format!("{the_foe} dodged.")),
        Moment::Stopped { at: Side::Captain } => said(Tone::Good, "Your shield takes the shot."),
        Moment::Stopped { at: Side::Foe } => match guard {
            Guard::Shut => said(Tone::Plain, "Your shot glances off its shut shell."),
            Guard::Sound | Guard::Open => said(Tone::Plain, "Its shield takes the shot."),
        },
        Moment::Hit {
            at: Side::Captain,
            room,
            hull,
        } => {
            let place = match room {
                Some(room) => format!("Hit in the {}.", our(*room)),
                None => "Your ship is hit.".to_string(),
            };
            said(Tone::Bad, with_hull(place, *hull))
        }
        Moment::Hit {
            at: Side::Foe,
            room,
            hull,
        } => {
            let target = match room.and_then(|room| part_name(&view.foe, room)) {
                Some(part) => format!("its {part}"),
                None => foe.clone(),
            };
            said(
                Tone::Good,
                match hull {
                    HullPoints(0) => format!("You hit {target}."),
                    HullPoints(n) => format!("You hit {target} for {n}."),
                },
            )
        }
        Moment::Down { on, system } => {
            let (whose, tone) = whose(*on, Tone::Bad, Tone::Good);
            let (name, many) = system_name(*system);
            let are = if many { "are" } else { "is" };
            said(tone, format!("{whose} {name} {are} down."))
        }
        Moment::Up { on, system } => {
            let (whose, tone) = whose(*on, Tone::Good, Tone::Bad);
            let (name, many) = system_name(*system);
            let work = if many { "work" } else { "works" };
            said(tone, format!("{whose} {name} {work} again."))
        }
        Moment::Jammed { on, room } => match (on, room) {
            (Side::Captain, Some(room)) => said(Tone::Bad, format!("A jam in the {}.", our(*room))),
            (Side::Captain, None) => said(Tone::Bad, "A jam aboard."),
            (Side::Foe, room) => match room.and_then(|room| part_name(&view.foe, room)) {
                Some(part) => said(Tone::Good, format!("You jam its {part}.")),
                None => said(Tone::Good, format!("You jam {foe}.")),
            },
        },
        Moment::StaticTook { on, room } => match (on, room) {
            (Side::Captain, Some(room)) => {
                let room = our(*room);
                let words = match gauge::read(view.ours, view.condition).bends.static_powers {
                    0 => format!("Static in the {room}."),
                    _ => format!("Static in the {room}, and it feeds the reactor."),
                };
                said(Tone::Bad, words)
            }
            (Side::Captain, None) => said(Tone::Bad, "Static aboard."),
            (Side::Foe, room) => match room.and_then(|room| part_name(&view.foe, room)) {
                Some(part) => said(Tone::Good, format!("Static in its {part}.")),
                None => said(Tone::Good, format!("Static on {foe}.")),
            },
        },
        Moment::StaticCrawled { on, from, to } => match on {
            Side::Captain => said(
                Tone::Bad,
                format!(
                    "Static crawls from the {} into the {}.",
                    our(*from),
                    our(*to)
                ),
            ),
            Side::Foe => part_name(&view.foe, *to)
                .and_then(|part| said(Tone::Good, format!("Static crawls into its {part}."))),
        },
        Moment::StaticGone { on, room } => match on {
            Side::Captain => said(Tone::Good, format!("No more static in the {}.", our(*room))),
            Side::Foe => part_name(&view.foe, *room)
                .and_then(|part| said(Tone::Plain, format!("No more static in its {part}."))),
        },
        Moment::Boarded { on, room, motes } => match on {
            Side::Captain => said(
                Tone::Bad,
                match motes {
                    1 => format!("A mote is in the {}.", our(*room)),
                    n => format!("{n} motes are in the {}.", our(*room)),
                },
            ),
            Side::Foe => said(Tone::Good, format!("Somebody is aboard {foe}.")),
        },
        Moment::BoardersGone { on } => match on {
            Side::Captain => said(Tone::Good, "The last of the motes is gone."),
            Side::Foe => said(Tone::Plain, format!("Nobody is aboard {foe} any more.")),
        },
        Moment::BadlyHurt { person } => crew_name(view.ours, *person)
            .and_then(|name| said(Tone::Bad, format!("{name} is badly hurt."))),
        Moment::Died { name, room } => {
            said(Tone::Bad, format!("{} died in the {}.", name.0, our(*room)))
        }
        Moment::Learned { person } => crew_name(view.ours, *person)
            .and_then(|name| said(Tone::Good, format!("{name} got better at this."))),
        Moment::DriveReady {
            side: Side::Captain,
        } => said(Tone::Good, "The jump drive is ready."),
        Moment::DriveReady { side: Side::Foe } => {
            said(Tone::Bad, format!("{the_foe} can jump away now."))
        }
        Moment::Waits {
            from: Side::Captain,
        } => said(Tone::Good, "Your shot waits outside its shut shell."),
        Moment::Waits { from: Side::Foe } => {
            said(Tone::Bad, "Its shot waits outside your shut shell.")
        }
        Moment::Turned {
            by: Side::Captain,
            shot,
        } => said(
            Tone::Good,
            match shot {
                Some(gun) => format!("You turn its {} back at it.", gun.spec().name),
                None => "You turn its shot back at it.".to_string(),
            },
        ),
        Moment::Turned {
            by: Side::Foe,
            shot,
        } => said(
            Tone::Bad,
            match shot {
                Some(gun) => format!("{the_foe} turns your {} back at you.", gun.spec().name),
                None => format!("{the_foe} turns your shot back at you."),
            },
        ),
        Moment::Burned {
            on,
            room: _,
            hull: HullPoints(n),
        } => match on {
            Side::Captain => said(Tone::Bad, format!("Your gun burns {n} of your own hull.")),
            Side::Foe => said(Tone::Good, format!("Its gun burns {n} of its own hull.")),
        },
        Moment::LayerKept { by } => match by {
            Side::Captain => said(Tone::Good, "The layer it lost is on your shield now."),
            Side::Foe => said(Tone::Bad, "The layer you lost is on its shield now."),
        },
        Moment::LayerForCrew { on } => match on {
            Side::Captain => said(
                Tone::Good,
                "A layer goes down, and nobody in there is hurt.",
            ),
            Side::Foe => said(
                Tone::Plain,
                "It gives a layer, and nobody aboard it is hurt.",
            ),
        },
        Moment::LineStopped { on } => match on {
            Side::Captain => said(Tone::Good, "The line stops at your first door."),
            Side::Foe => said(Tone::Plain, "Your line stops at its first door."),
        },
        Moment::StaticKeptOut { on, room } => match on {
            Side::Captain => said(
                Tone::Good,
                format!("Static finds no way into the {}.", our(*room)),
            ),
            Side::Foe => part_name(&view.foe, *room).and_then(|part| {
                said(Tone::Plain, format!("Static finds no way into its {part}."))
            }),
        },
        Moment::Ended(end) => said(end_tone(*end), ending(*end, shape(&view.foe).name)),
    }
}

pub(super) fn ending(end: FightEnd, foe: &str) -> String {
    let foe = opening(&called(foe));
    match end {
        FightEnd::Won => format!("{foe} fell apart. The sector is yours."),
        FightEnd::Left => "You jumped away. Nothing is won.".to_string(),
        FightEnd::FoeLeft => format!("{foe} got away. Nothing is won."),
        FightEnd::HullLost => "The hull gives way. The fight is lost.".to_string(),
        FightEnd::CrewLost => "Nobody is left alive aboard. The fight is lost.".to_string(),
    }
}

/// What a foe does otherwise from one phase to the next.
pub(super) fn turned(before: &Phase, now: &Phase) -> String {
    let guard = match (before.guard, now.guard) {
        (Guard::Shut, Guard::Shut) | (Guard::Open, Guard::Open) | (Guard::Sound, Guard::Sound) => {
            None
        }
        (_, Guard::Shut) => Some("Its shell shuts."),
        (_, Guard::Open) => Some("Its shell opens."),
        (Guard::Shut | Guard::Open, Guard::Sound) => Some("Its shell is as usual."),
    };
    let fire = match (before.fire, now.fire) {
        (Fire::Holds, Fire::Holds) | (Fire::Fires, Fire::Fires) | (Fire::Pours, Fire::Pours) => {
            None
        }
        (_, Fire::Holds) => Some("It holds its fire."),
        (_, Fire::Fires) => Some("It fires."),
        (_, Fire::Pours) => Some("It starts to pour."),
    };
    let air = match (before.air, now.air) {
        (Air::Clear, Air::Clear) | (Air::Thick, Air::Thick) => None,
        (Air::Clear, Air::Thick) => Some("The air turns thick."),
        (Air::Thick, Air::Clear) => Some("The air clears."),
    };
    let changes: Vec<&str> = [guard, fire, air].into_iter().flatten().collect();
    changes.join(" ")
}

/// Why the foe is only a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blind {
    /// The scanner shows what it had on the last beat, and has more now.
    Waiting,
    NoPower,
    /// It has some, and the storm takes all that sees.
    LowPower,
    /// The storm takes all it could ever have.
    Storm,
    Static,
    Jammed,
    Broken,
}

impl Blind {
    /// Asked only of a view with a shape for a foe.
    pub(super) fn why(view: &FightView<'_>) -> Blind {
        let now = gauge::read(view.ours, view.condition);
        let mut fed = now;
        fed.works.scanner = now.sound.scanner;
        let sees = |reading| gauge::sight(reading) > Level(0);
        if sees(&now) {
            return Blind::Waiting;
        }
        if now.sound.scanner == 0 {
            let room = gauge::room_of(view.ours, RoomUse::System(System::Scanner))
                .map(|room| &view.ours.rooms[usize::from(room.0)]);
            // Static first: nobody mends anything in it.
            return match room {
                Some(room) if room.noise.is_some() => Blind::Static,
                Some(room) if room.jam.is_some() => Blind::Jammed,
                Some(_) | None => Blind::Broken,
            };
        }
        match (sees(&fed), now.works.scanner) {
            (false, _) => Blind::Storm,
            (true, 0) => Blind::NoPower,
            (true, _) => Blind::LowPower,
        }
    }

    /// Where the foe's parts would be.
    pub(super) fn instead_of_parts(self) -> &'static str {
        match self {
            Blind::Waiting => "The scanner shows its parts after a beat.",
            Blind::NoPower => "Only a shape. Scanner power shows its parts.",
            Blind::LowPower => "Only a shape. More scanner power shows its parts.",
            Blind::Storm => "Only a shape. The storm hides its parts.",
            Blind::Static => "Static in the scanner, so its parts are hidden.",
            Blind::Jammed => "The scanner is jammed, so its parts are hidden.",
            Blind::Broken => "The scanner is broken, so its parts are hidden.",
        }
    }

    /// On the clock's row, before the clock first runs.
    pub(super) fn opening(self) -> &'static str {
        match self {
            Blind::Waiting => "The scanner needs a beat to see. Space runs the clock.",
            Blind::NoPower => "Give the scanner power to see it. Space runs the clock.",
            Blind::LowPower => "Give the scanner more power to see it. Space runs the clock.",
            Blind::Storm | Blind::Static | Blind::Jammed | Blind::Broken => LOOK_FIRST,
        }
    }

    /// On the scanner's own row.
    pub(super) fn note(self) -> &'static str {
        match self {
            Blind::Waiting => "waiting",
            Blind::NoPower
            | Blind::LowPower
            | Blind::Storm
            | Blind::Static
            | Blind::Jammed
            | Blind::Broken => "blind",
        }
    }
}

pub(super) const LOOK_FIRST: &str = "Look first. Space runs the clock.";

/// What can be done about what set an alarm off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Advice {
    ClearStatic,
    Mend,
    WaitForJam,
    FightMotes,
    /// On a ship whose dark rooms are bad for them.
    ChokeMotes,
    Heal,
}

impl Advice {
    /// `None` where there is nothing to be done, or it is no trouble.
    /// `view` is the fight right after the moment.
    pub(super) fn on(view: &FightView<'_>, moment: &Moment) -> Option<Advice> {
        match moment {
            Moment::Down {
                on: Side::Captain,
                system,
            } => {
                let rooms = view.ours.design.blueprint().rooms;
                let at = rooms
                    .iter()
                    .position(|room| room.holds == RoomUse::System(*system))?;
                let room = &view.ours.rooms[at];
                // Static first: nobody mends anything in it.
                if room.noise.is_some() {
                    Some(Advice::ClearStatic)
                } else if room.damage > Level(0) {
                    Some(Advice::Mend)
                } else {
                    room.jam.map(|_| Advice::WaitForJam)
                }
            }
            Moment::Boarded {
                on: Side::Captain,
                room,
                motes: _,
            } => {
                let reading = gauge::read(view.ours, view.condition);
                let is_fed = gauge::is_dark(view.ours, &reading, *room) == Some(false);
                match reading.bends.chokes_boarders > 0 && is_fed {
                    true => Some(Advice::ChokeMotes),
                    false => Some(Advice::FightMotes),
                }
            }
            Moment::BadlyHurt { .. } => {
                (view.ours.systems.medbay.level > Level(0)).then_some(Advice::Heal)
            }
            Moment::Down { on: Side::Foe, .. }
            | Moment::Boarded { on: Side::Foe, .. }
            | Moment::Fired { .. }
            | Moment::Dodged { .. }
            | Moment::Stopped { .. }
            | Moment::Hit { .. }
            | Moment::Up { .. }
            | Moment::Jammed { .. }
            | Moment::StaticTook { .. }
            | Moment::StaticCrawled { .. }
            | Moment::StaticGone { .. }
            | Moment::BoardersGone { .. }
            | Moment::Died { .. }
            | Moment::Learned { .. }
            | Moment::DriveReady { .. }
            | Moment::Waits { .. }
            | Moment::Turned { .. }
            | Moment::Burned { .. }
            | Moment::LayerKept { .. }
            | Moment::LayerForCrew { .. }
            | Moment::LineStopped { .. }
            | Moment::StaticKeptOut { .. }
            | Moment::Ended(_) => None,
        }
    }

    /// For a row of its own.
    pub(super) fn whole(self) -> &'static str {
        match self {
            Advice::ClearStatic => {
                "Static: send someone in to clear it, or cut the room's power and it fades."
            }
            Advice::Mend => {
                "Send someone into the broken room to mend it, and back to their post after."
            }
            Advice::WaitForJam => "It is only jammed, and works again by itself in a few seconds.",
            Advice::FightMotes => {
                "Send crew into that room to fight them, more than one if you can."
            }
            Advice::ChokeMotes => {
                "Cut that room's power and they choke in the dark, or send crew in to fight."
            }
            Advice::Heal => "The medbay heals whoever stands in it, as long as it has power.",
        }
    }

    /// For the rest of the clock's.
    pub(super) fn short(self) -> &'static str {
        match self {
            Advice::ClearStatic => "Clear the static, or cut the power.",
            Advice::Mend => "Crew in the room mend it.",
            Advice::WaitForJam => "The jam wears off by itself.",
            Advice::FightMotes => "Send crew in to fight them.",
            Advice::ChokeMotes => "Cut the room's power: they choke.",
            Advice::Heal => "The medbay heals, with power.",
        }
    }
}

pub(super) fn end_tone(end: FightEnd) -> Tone {
    match end {
        FightEnd::Won => Tone::Good,
        FightEnd::Left | FightEnd::FoeLeft => Tone::Plain,
        FightEnd::HullLost | FightEnd::CrewLost => Tone::Bad,
    }
}

pub(super) fn refusal(refusal: OrderRefusal) -> String {
    match refusal {
        OrderRefusal::Over => "The fight is over.".to_string(),
        OrderRefusal::NoSuchGun => "There is no gun there.".to_string(),
        OrderRefusal::NotEnoughPower { free: Power(0) } => {
            "No power is free. Take some from another system.".to_string()
        }
        OrderRefusal::NotEnoughPower { free: Power(n) } => format!("Only {n} power is free."),
        OrderRefusal::OverLevel { level: Level(0) } => "The ship has none of that.".to_string(),
        OrderRefusal::OverLevel { level: Level(n) } => {
            format!("It is built to take {n} power, no more.")
        }
        OrderRefusal::WrongAim => "That gun cannot be aimed like that.".to_string(),
        OrderRefusal::PartNotSeen => "The scanner does not show that part.".to_string(),
        OrderRefusal::NoSuchRoom => "There is no such room.".to_string(),
        OrderRefusal::NoSuchPerson => "Nobody aboard answers to that.".to_string(),
        OrderRefusal::DriveNotReady => "The jump drive is still charging.".to_string(),
        OrderRefusal::NoHelm => "No jump: the helm needs somebody at it, and mended.".to_string(),
        OrderRefusal::NoSpikes => "No spikes left to fire.".to_string(),
    }
}

fn with_hull(place: String, hull: HullPoints) -> String {
    match hull {
        HullPoints(0) => place,
        HullPoints(n) => format!("{place} Hull down {n}."),
    }
}

fn whose(on: Side, ours: Tone, theirs: Tone) -> (&'static str, Tone) {
    match on {
        Side::Captain => ("Your", ours),
        Side::Foe => ("Its", theirs),
    }
}

/// And whether it is a plural.
fn system_name(system: System) -> (&'static str, bool) {
    match system {
        System::Guns => ("guns", true),
        System::Shields => ("shields", true),
        System::Engines => ("engines", true),
        System::Scanner => ("scanner", false),
        System::Medbay => ("medbay", false),
    }
}

/// A foe in the middle of a sentence. Some carry their article in the name.
fn called(foe: &str) -> String {
    match foe.starts_with("the ") {
        true => foe.to_string(),
        false => format!("the {foe}"),
    }
}

/// The same at the start of one.
fn opening(called: &str) -> String {
    called.replacen('t', "T", 1)
}

// What things are called, for every file of the screen

/// Beats as somebody waits them out.
pub(super) fn seconds(beats: Beats) -> String {
    let millis = u128::from(beats.0) * BEAT.as_millis();
    format!("{}s", millis.div_ceil(1000))
}

pub(super) fn vessel_name(vessel: &Vessel) -> &'static str {
    match vessel.design {
        Design::Hull(id) => id.spec().name,
        Design::Foe(id) => id.spec().name,
    }
}

pub(super) fn room_name(vessel: &Vessel, room: RoomId) -> &'static str {
    vessel.design.blueprint().rooms[usize::from(room.0)].name
}

pub(super) fn part_name(foe: &FoeSight, room: RoomId) -> Option<&'static str> {
    parts(foe)?
        .parts
        .iter()
        .find(|part| part.room == room)
        .map(|part| part.name)
}

/// One of the captain's own, by name.
pub(super) fn crew_name(ours: &Vessel, person: PersonId) -> Option<&str> {
    ours.people
        .iter()
        .find(|aboard| aboard.id == person)
        .and_then(|aboard| match (&aboard.who, aboard.side) {
            (Who::Crew { name, .. }, Side::Captain) => Some(name.0.as_str()),
            (Who::Crew { .. }, Side::Foe) | (Who::Mote, Side::Captain | Side::Foe) => None,
        })
}

pub(super) fn shape(foe: &FoeSight) -> &FoeShape {
    match foe {
        FoeSight::Shape(shape)
        | FoeSight::Parts { shape, .. }
        | FoeSight::Guns { shape, .. }
        | FoeSight::Whole { shape, .. } => shape,
    }
}

pub(super) fn parts(foe: &FoeSight) -> Option<&FoeParts> {
    match foe {
        FoeSight::Shape(_) => None,
        FoeSight::Parts { parts, .. }
        | FoeSight::Guns { parts, .. }
        | FoeSight::Whole { parts, .. } => Some(parts),
    }
}
