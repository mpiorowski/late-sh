//! Keys and clicks to orders. Pure.
//!
//! The rest of the atlas calls [`handle`] and does what the [`Reply`] says.
//! The keys are tables, as in the atlas' own `input.rs`: a row is the keys,
//! what they do, and the words under the fight for them, so a hint cannot
//! name a key that does something else. The letters of the rooms and the
//! parts are dealt by `letters.rs`.
//!
//! Space stops and starts the clock. Escape never leaves a fight: it backs
//! out of what is picked, and with nothing picked it is [`Reply::Pass`], for
//! the page to ask what leaving means. In a fight that is over every key is.

use super::letters;
use super::state::{self, Alarm, Desk, Picked, Row, Why};
use super::ui::{Drawn, Spot};
use super::words;
use crate::app::atlas::content::model::GunAction;
use crate::app::atlas::fight::model::{Aim, Dial, GunSlot, GunState, Order, PersonId, Trigger};
use crate::app::atlas::fight::view::{FightView, HelmState};
use crate::app::atlas::ship::blueprint::{RoomId, RoomUse, System};
use crate::app::atlas::ui::{Hint, Stays};
use crate::app::atlas::unit::{Percent, Power};
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind, ParsedInput};

/// What became of a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// For `engine::order`, in order. A refusal goes to `Desk::refused`.
    Orders(Vec<Order>),
    /// The desk took it: a pause, another gun picked.
    Taken,
    /// Not a key of the fight's.
    Pass,
}

/// A key, whichever way the terminal sent it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Key(u8),
    Arrow(u8),
    BackTab,
}

use Press::{Arrow, BackTab, Key};
use Stays::{Always, WithRoom};

/// What a key on the board does.
#[derive(Clone, Copy)]
enum Verb {
    Clock,
    Up,
    Down,
    More,
    Less,
    NextGun,
    LastGun,
    /// The gun in hand, once.
    Fire,
    /// The gun in hand, whenever it is ready.
    Auto,
    Volley,
    Jump,
    Alarms,
    Person(u8),
    Back,
}

struct Binding<K: 'static> {
    on: &'static [Press],
    does: K,
    hint: Option<Hint>,
}

const fn quiet<K>(on: &'static [Press], does: K) -> Binding<K> {
    Binding {
        on,
        does,
        hint: None,
    }
}

const fn shown<K>(
    on: &'static [Press],
    does: K,
    key: &'static str,
    words: &'static str,
    stays: Stays,
) -> Binding<K> {
    Binding {
        on,
        does,
        hint: Some(Hint { key, words, stays }),
    }
}

const ESC: u8 = 0x1B;

const BOARD: &[Binding<Verb>] = &[
    shown(&[Key(b' ')], Verb::Clock, "Space", "clock", Always),
    shown(&[Key(b'1')], Verb::Person(1), "1-9", "crew", Always),
    quiet(&[Key(b'2')], Verb::Person(2)),
    quiet(&[Key(b'3')], Verb::Person(3)),
    quiet(&[Key(b'4')], Verb::Person(4)),
    quiet(&[Key(b'5')], Verb::Person(5)),
    quiet(&[Key(b'6')], Verb::Person(6)),
    quiet(&[Key(b'7')], Verb::Person(7)),
    quiet(&[Key(b'8')], Verb::Person(8)),
    quiet(&[Key(b'9')], Verb::Person(9)),
    quiet(&[Arrow(b'A')], Verb::Up),
    quiet(&[Arrow(b'B')], Verb::Down),
    shown(&[Arrow(b'C')], Verb::More, "arrows", "power", Always),
    quiet(&[Arrow(b'D')], Verb::Less),
    shown(&[Key(b'\t')], Verb::NextGun, "Tab", "gun", WithRoom(2)),
    quiet(&[BackTab], Verb::LastGun),
    shown(
        &[Key(b'\r'), Key(b'\n')],
        Verb::Fire,
        "Enter",
        "fire",
        Always,
    ),
    shown(&[Key(b'r')], Verb::Auto, "r", "auto", WithRoom(3)),
    shown(&[Key(b'f')], Verb::Volley, "f", "fire all", WithRoom(1)),
    shown(&[Key(b'j')], Verb::Jump, "j", "jump", Always),
    shown(&[Key(b'a')], Verb::Alarms, "a", "alarms", WithRoom(4)),
    quiet(&[Key(ESC)], Verb::Back),
];

/// With a crew member or the start of a line picked, what the hints say in
/// front of the two keys that still matter.
const BACK: Hint = Hint {
    key: "Esc",
    words: "never mind",
    stays: Always,
};

const LIST: &[Binding<Alarm>] = &[
    shown(
        &[Key(b'1')],
        Alarm::SystemDown,
        "1-4",
        "switch an alarm",
        Always,
    ),
    quiet(&[Key(b'2')], Alarm::Boarders),
    quiet(&[Key(b'3')], Alarm::CrewHurt),
    quiet(&[Key(b'4')], Alarm::Rhythm),
];

const ROOMS: Hint = Hint {
    key: "a-z",
    words: "system",
    stays: WithRoom(5),
};
const PARTS: Hint = Hint {
    key: "A-Z",
    words: "aim",
    stays: Always,
};
const SEND: Hint = Hint {
    key: "a-z",
    words: "the room they go to",
    stays: Always,
};
const LINE: Hint = Hint {
    key: "A-Z",
    words: "where the cut ends",
    stays: Always,
};

/// The hints for what the next key is about.
pub(super) fn hints(desk: &Desk) -> Vec<Hint> {
    match desk.picked() {
        Picked::Nothing => {
            let mut hints = of(BOARD);
            // The letters go where the eye looks for them: after the crew.
            hints.splice(2..2, [ROOMS, PARTS]);
            hints
        }
        Picked::Crew(_) => vec![SEND, BACK],
        Picked::LineFrom(_) => vec![LINE, BACK],
        Picked::Alarms => [of(LIST), vec![BACK]].concat(),
    }
}

fn of<K>(table: &[Binding<K>]) -> Vec<Hint> {
    table.iter().filter_map(|binding| binding.hint).collect()
}

/// What a key or a click comes to. `drawn` is where `ui::draw` last put
/// things, for clicks.
pub fn handle(desk: &mut Desk, view: &FightView<'_>, drawn: &Drawn, event: &ParsedInput) -> Reply {
    if view.end.is_some() {
        return Reply::Pass;
    }
    match event {
        ParsedInput::Mouse(mouse) => click(desk, view, drawn, *mouse),
        event => match press(event) {
            Some(press) => key(desk, view, press),
            None => Reply::Pass,
        },
    }
}

fn press(event: &ParsedInput) -> Option<Press> {
    match event {
        ParsedInput::Byte(byte) => Some(Key(*byte)),
        ParsedInput::Char(ch) if ch.is_ascii() => Some(Key(*ch as u8)),
        ParsedInput::Arrow(key) => Some(Arrow(*key)),
        ParsedInput::BackTab => Some(BackTab),
        _ => None,
    }
}

fn find<K: Copy>(table: &[Binding<K>], press: Press) -> Option<K> {
    table
        .iter()
        .find(|binding| binding.on.contains(&press))
        .map(|binding| binding.does)
}

fn key(desk: &mut Desk, view: &FightView<'_>, press: Press) -> Reply {
    desk.clear_notice();
    if desk.picked() == Picked::Alarms
        && let Some(alarm) = find(LIST, press)
    {
        desk.turn_alarm(alarm);
        return Reply::Taken;
    }
    if let Some(verb) = find(BOARD, press) {
        return act(desk, view, verb);
    }
    let Key(byte) = press else {
        return Reply::Pass;
    };
    letter(desk, view, char::from(byte))
}

/// A room or a part, by its letter. A small letter nobody has is not the
/// fight's; a capital is always about aiming.
fn letter(desk: &mut Desk, view: &FightView<'_>, letter: char) -> Reply {
    let rooms = view.ours.design.blueprint().rooms;
    if let Some(at) = letters::our_room(rooms, letter) {
        return room(desk, view, at);
    }
    if letter == letters::BODY {
        return aim(desk, view, Aim::Body);
    }
    match words::parts(&view.foe) {
        Some(foe) => match letters::their_part(&foe.parts, letter) {
            Some(at) => part(desk, view, at),
            None if letter.is_ascii_uppercase() => Reply::Taken,
            None => Reply::Pass,
        },
        None if letter.is_ascii_uppercase() => {
            desk.notice("The scanner shows no parts. B aims at the body.");
            Reply::Taken
        }
        None => Reply::Pass,
    }
}

fn act(desk: &mut Desk, view: &FightView<'_>, verb: Verb) -> Reply {
    match verb {
        Verb::Clock => {
            desk.turn_clock();
            Reply::Taken
        }
        Verb::Up => walk(desk, view, Step::Back),
        Verb::Down => walk(desk, view, Step::On),
        Verb::More => feed(desk, view, desk.row(), Feed::More),
        Verb::Less => feed(desk, view, desk.row(), Feed::Less),
        Verb::NextGun => next_gun(desk, view, Step::On),
        Verb::LastGun => next_gun(desk, view, Step::Back),
        Verb::Fire => fire(desk, view),
        Verb::Auto => auto(desk, view, desk.hand()),
        Verb::Volley => Reply::Orders(vec![Order::Volley]),
        Verb::Jump => jump(desk, view),
        Verb::Alarms => {
            desk.pick(match desk.picked() {
                Picked::Alarms => Picked::Nothing,
                Picked::Nothing | Picked::Crew(_) | Picked::LineFrom(_) => Picked::Alarms,
            });
            Reply::Taken
        }
        Verb::Person(digit) => person(desk, view, person_at(digit)),
        Verb::Back => match desk.picked() {
            Picked::Nothing => Reply::Pass,
            Picked::Crew(_) | Picked::LineFrom(_) | Picked::Alarms => {
                desk.pick(Picked::Nothing);
                Reply::Taken
            }
        },
    }
}

/// The crew are numbered from 0 and the keys from 1.
fn person_at(digit: u8) -> PersonId {
    PersonId(digit - 1)
}

/// The digit somebody is called by, on the ship and in the list.
pub(super) fn digit(person: PersonId) -> char {
    match char::from_digit(u32::from(person.0) + 1, 10) {
        Some(digit) => digit,
        None => '&',
    }
}

fn person(desk: &mut Desk, view: &FightView<'_>, person: PersonId) -> Reply {
    match words::crew_name(view.ours, person) {
        Some(_) if desk.picked() == Picked::Crew(person) => desk.pick(Picked::Nothing),
        Some(_) => desk.pick(Picked::Crew(person)),
        None => desk.notice(format!("Nobody aboard answers to {}.", digit(person))),
    }
    Reply::Taken
}

/// Send whoever is picked there, or go to the row of the system in it.
fn room(desk: &mut Desk, view: &FightView<'_>, at: RoomId) -> Reply {
    if let Picked::Crew(person) = desk.picked() {
        desk.pick(Picked::Nothing);
        return Reply::Orders(vec![Order::Send { person, to: at }]);
    }
    let plan = view.ours.design.blueprint().rooms[usize::from(at.0)];
    let dial = match plan.holds {
        RoomUse::System(System::Guns) => {
            desk.go_to(Row::Gun(desk.hand()));
            return Reply::Taken;
        }
        RoomUse::System(System::Shields) => Dial::Shields,
        RoomUse::System(System::Engines) => Dial::Engines,
        RoomUse::System(System::Scanner) => Dial::Scanner,
        RoomUse::System(System::Medbay) => Dial::Medbay,
        RoomUse::Helm | RoomUse::Heart | RoomUse::Plain => {
            desk.notice(format!(
                "The {} takes no power. Pick somebody first to send them there.",
                plan.name
            ));
            return Reply::Taken;
        }
    };
    if state::dials(&view.ours.systems).contains(&dial) {
        desk.go_to(Row::Dial(dial));
    }
    Reply::Taken
}

fn gun_at<'a>(view: &FightView<'a>, slot: GunSlot) -> Option<&'a GunState> {
    view.ours.guns.get(usize::from(slot.0))
}

/// Aim the gun in hand at a part. A cutter takes two: where its line starts
/// and where it ends.
fn part(desk: &mut Desk, view: &FightView<'_>, at: RoomId) -> Reply {
    let Some(gun) = gun_at(view, desk.hand()) else {
        return no_gun(desk);
    };
    match (gun.gun.spec().action, desk.picked()) {
        (GunAction::Cutter { .. }, Picked::LineFrom(from)) if from == at => {
            desk.pick(Picked::Nothing);
            Reply::Taken
        }
        (GunAction::Cutter { .. }, Picked::LineFrom(from)) => {
            aim(desk, view, Aim::Line { from, to: at })
        }
        (GunAction::Cutter { .. }, Picked::Nothing | Picked::Crew(_) | Picked::Alarms) => {
            desk.pick(Picked::LineFrom(at));
            Reply::Taken
        }
        (
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Scatter { .. }
            | GunAction::Brood { .. },
            Picked::Nothing | Picked::Crew(_) | Picked::LineFrom(_) | Picked::Alarms,
        ) => aim(desk, view, Aim::Room(at)),
    }
}

fn aim(desk: &mut Desk, view: &FightView<'_>, at: Aim) -> Reply {
    let gun = desk.hand();
    if gun_at(view, gun).is_none() {
        return no_gun(desk);
    }
    if let Picked::LineFrom(_) = desk.picked() {
        desk.pick(Picked::Nothing);
    }
    Reply::Orders(vec![Order::Aim { gun, at }])
}

fn no_gun(desk: &mut Desk) -> Reply {
    desk.notice("The ship has no gun.");
    Reply::Taken
}

fn fire(desk: &mut Desk, view: &FightView<'_>) -> Reply {
    let slot = desk.hand();
    let Some(gun) = gun_at(view, slot) else {
        return no_gun(desk);
    };
    let trigger = match gun.trigger {
        Trigger::Free | Trigger::Held => Trigger::Once,
        Trigger::Once => Trigger::Held,
    };
    Reply::Orders(vec![Order::SetTrigger { gun: slot, trigger }])
}

fn auto(desk: &mut Desk, view: &FightView<'_>, slot: GunSlot) -> Reply {
    let Some(gun) = gun_at(view, slot) else {
        return no_gun(desk);
    };
    let trigger = match gun.trigger {
        Trigger::Free => Trigger::Held,
        Trigger::Held | Trigger::Once => Trigger::Free,
    };
    Reply::Orders(vec![Order::SetTrigger { gun: slot, trigger }])
}

/// Leaving ends the fight on the next beat, so the clock stops for a second
/// look; the same key takes it back.
fn jump(desk: &mut Desk, view: &FightView<'_>) -> Reply {
    if view.ours.drive.leaving {
        desk.stop(Why::Asked);
        return Reply::Orders(vec![Order::Stay]);
    }
    if view.gauges.drive == Percent(100) && view.gauges.helm == HelmState::Worked {
        desk.stop(Why::Leaving);
    }
    Reply::Orders(vec![Order::Leave])
}

#[derive(Clone, Copy)]
enum Step {
    On,
    Back,
}

impl Step {
    /// From one of `len` to its neighbour, round the ends.
    fn from(self, at: usize, len: usize) -> usize {
        match self {
            Step::On => (at + 1) % len,
            Step::Back => (at + len - 1) % len,
        }
    }
}

fn walk(desk: &mut Desk, view: &FightView<'_>, step: Step) -> Reply {
    let rows = Row::all(view.ours);
    let next = match rows.iter().position(|row| *row == desk.row()) {
        Some(at) => rows.get(step.from(at, rows.len())),
        None => rows.first(),
    };
    if let Some(row) = next {
        desk.go_to(*row);
    }
    Reply::Taken
}

fn next_gun(desk: &mut Desk, view: &FightView<'_>, step: Step) -> Reply {
    let guns = view.ours.guns.len();
    if guns == 0 {
        return no_gun(desk);
    }
    let at = match desk.row() {
        Row::Gun(_) => step.from(usize::from(desk.hand().0), guns),
        // From the systems, the gun in hand comes first.
        Row::Dial(_) => usize::from(desk.hand().0),
    };
    if let Ok(slot) = u8::try_from(at) {
        desk.go_to(Row::Gun(GunSlot(slot)));
    }
    Reply::Taken
}

#[derive(Clone, Copy)]
enum Feed {
    More,
    Less,
}

fn feed(desk: &mut Desk, view: &FightView<'_>, row: Row, feed: Feed) -> Reply {
    let order = match (row, feed) {
        (Row::Dial(dial), feed) => {
            let asked = state::fed(&view.ours.systems, dial).asked;
            let to = match feed {
                Feed::More => asked.0.checked_add(1),
                Feed::Less => asked.0.checked_sub(1),
            };
            to.map(|to| Order::SetPower {
                dial,
                to: Power(to),
            })
        }
        (Row::Gun(gun), feed) => {
            let on = match feed {
                Feed::More => true,
                Feed::Less => false,
            };
            match gun_at(view, gun) {
                Some(state) if state.on != on => Some(Order::SwitchGun { gun, on }),
                Some(_) => None,
                None => return no_gun(desk),
            }
        }
    };
    match order {
        Some(order) => Reply::Orders(vec![order]),
        None => Reply::Taken,
    }
}

/// The left button does what the key of the thing under it does; the wheel
/// feeds a system or a gun. The terminal counts cells from 1.
fn click(desk: &mut Desk, view: &FightView<'_>, drawn: &Drawn, mouse: MouseEvent) -> Reply {
    let (Some(x), Some(y)) = (mouse.x.checked_sub(1), mouse.y.checked_sub(1)) else {
        return Reply::Pass;
    };
    let turned = match (mouse.kind, mouse.button) {
        (MouseEventKind::Down, Some(MouseButton::Left)) => None,
        (MouseEventKind::ScrollUp, _) => Some(Feed::More),
        (MouseEventKind::ScrollDown, _) => Some(Feed::Less),
        _ => return Reply::Pass,
    };
    let Some(spot) = drawn.spot_at(x, y) else {
        return Reply::Pass;
    };
    desk.clear_notice();
    if let Some(turned) = turned {
        let row = match spot {
            Spot::Dial(dial) | Spot::Pip { dial, .. } => Row::Dial(dial),
            Spot::Gun(slot) | Spot::Switch(slot) | Spot::Trigger(slot) => Row::Gun(slot),
            Spot::Clock
            | Spot::Person(_)
            | Spot::Room(_)
            | Spot::Part(_)
            | Spot::Body
            | Spot::Volley
            | Spot::Jump
            | Spot::Alarms
            | Spot::Alarm(_) => return Reply::Taken,
        };
        desk.go_to(row);
        return feed(desk, view, row, turned);
    }
    match spot {
        Spot::Clock => act(desk, view, Verb::Clock),
        Spot::Person(at) => match (desk.picked(), drawn.room_at(x, y)) {
            // Somebody else is picked: they are sent to where this one is.
            (Picked::Crew(other), Some(here)) if other != at => room(desk, view, here),
            (
                Picked::Crew(_) | Picked::Nothing | Picked::LineFrom(_) | Picked::Alarms,
                Some(_) | None,
            ) => person(desk, view, at),
        },
        Spot::Room(at) => room(desk, view, at),
        Spot::Part(at) => part(desk, view, at),
        Spot::Body => aim(desk, view, Aim::Body),
        Spot::Dial(dial) => {
            desk.go_to(Row::Dial(dial));
            Reply::Taken
        }
        Spot::Pip { dial, to } => {
            desk.go_to(Row::Dial(dial));
            // The last pip that is asked for gives itself back.
            let asked = state::fed(&view.ours.systems, dial).asked;
            let to = match asked == to {
                true => Power(to.0.saturating_sub(1)),
                false => to,
            };
            Reply::Orders(vec![Order::SetPower { dial, to }])
        }
        Spot::Gun(slot) => {
            desk.go_to(Row::Gun(slot));
            Reply::Taken
        }
        Spot::Switch(slot) => {
            desk.go_to(Row::Gun(slot));
            match gun_at(view, slot) {
                Some(gun) => Reply::Orders(vec![Order::SwitchGun {
                    gun: slot,
                    on: !gun.on,
                }]),
                None => no_gun(desk),
            }
        }
        Spot::Trigger(slot) => {
            desk.go_to(Row::Gun(slot));
            auto(desk, view, slot)
        }
        Spot::Volley => act(desk, view, Verb::Volley),
        Spot::Jump => act(desk, view, Verb::Jump),
        Spot::Alarms => act(desk, view, Verb::Alarms),
        Spot::Alarm(alarm) => {
            desk.turn_alarm(alarm);
            Reply::Taken
        }
    }
}
