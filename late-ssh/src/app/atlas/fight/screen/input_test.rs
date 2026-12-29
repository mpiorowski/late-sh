use super::input::{Reply, handle};
use super::scenes_test::*;
use super::state::{Alarms, Clock, Desk, Picked, Row, Why};
use super::ui::{Drawn, Spot};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::GunAction;
use crate::app::atlas::fight::model::{
    Aim, Dial, Fight, FightEnd, GunSlot, Order, PersonId, Trigger,
};
use crate::app::atlas::fight::sight;
use crate::app::atlas::ship::blueprint::RoomId;
use crate::app::atlas::unit::{Percent, Power};
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind, MouseModifiers, ParsedInput};

const ESC: ParsedInput = ParsedInput::Byte(0x1B);
const ENTER: ParsedInput = ParsedInput::Byte(b'\r');
const TAB: ParsedInput = ParsedInput::Byte(b'\t');
const UP: ParsedInput = ParsedInput::Arrow(b'A');
const DOWN: ParsedInput = ParsedInput::Arrow(b'B');
const RIGHT: ParsedInput = ParsedInput::Arrow(b'C');
const LEFT: ParsedInput = ParsedInput::Arrow(b'D');

fn ch(key: char) -> ParsedInput {
    ParsedInput::Char(key)
}

fn press(desk: &mut Desk, fight: &Fight, key: ParsedInput) -> Reply {
    handle(desk, &sight::view(fight), &Drawn::default(), &key)
}

fn one(order: Order) -> Reply {
    Reply::Orders(vec![order])
}

/// A fight whose scanner shows the foe's parts.
fn seen() -> Fight {
    let mut fight = fight();
    see(&mut fight, 1);
    fight
}

#[test]
fn space_stops_and_starts_the_clock() {
    let (fight, mut desk) = (fight(), desk());
    assert!(desk.is_paused());
    assert_eq!(press(&mut desk, &fight, ch(' ')), Reply::Taken);
    assert!(!desk.is_paused());
    assert_eq!(
        press(&mut desk, &fight, ParsedInput::Byte(b' ')),
        Reply::Taken
    );
    assert!(desk.is_paused());
}

#[test]
fn a_number_then_a_room_sends_somebody_there() {
    let (fight, mut desk) = (fight(), desk());
    assert_eq!(press(&mut desk, &fight, ch('2')), Reply::Taken);
    let frame = read(SMALL, &desk, &fight);
    assert!(frame.contains("a-z the room they go to"), "{frame}");
    assert_eq!(
        press(&mut desk, &fight, ch('s')),
        one(Order::Send {
            person: PersonId(1),
            to: room(&fight, "shields"),
        })
    );
    // Sent, nobody is picked: the next letter is about power again.
    assert_eq!(press(&mut desk, &fight, ch('e')), Reply::Taken);
    assert_eq!(desk.row(), Row::Dial(Dial::Engines));
    // A second time on the same number, or Esc, is never mind.
    for undo in [ch('2'), ESC] {
        press(&mut desk, &fight, ch('2'));
        assert_eq!(press(&mut desk, &fight, undo), Reply::Taken);
        assert_eq!(desk.picked(), Picked::Nothing);
    }
    assert_eq!(press(&mut desk, &fight, ch('9')), Reply::Taken);
    assert_eq!(desk.picked(), Picked::Nothing, "there is no ninth");
}

#[test]
fn a_letter_or_the_arrows_find_a_system_and_the_arrows_feed_it() {
    let (mut fight, mut desk) = (fight(), desk());
    fight.captain.systems.engines.asked = Power(1);
    press(&mut desk, &fight, ch('e'));
    let to = |to| {
        one(Order::SetPower {
            dial: Dial::Engines,
            to: Power(to),
        })
    };
    assert_eq!(press(&mut desk, &fight, RIGHT), to(2));
    assert_eq!(press(&mut desk, &fight, LEFT), to(0));
    fight.captain.systems.engines.asked = Power(0);
    assert_eq!(press(&mut desk, &fight, LEFT), Reply::Taken);

    // Down the board, over the guns and round.
    press(&mut desk, &fight, ch('s'));
    let walked: Vec<Row> = (0..6)
        .map(|_| {
            press(&mut desk, &fight, DOWN);
            desk.row()
        })
        .collect();
    assert_eq!(
        walked,
        [
            Row::Dial(Dial::Engines),
            Row::Dial(Dial::Scanner),
            Row::Dial(Dial::Medbay),
            Row::Gun(GunSlot(0)),
            Row::Gun(GunSlot(1)),
            Row::Dial(Dial::Shields),
        ]
    );
    press(&mut desk, &fight, UP);
    assert_eq!(desk.row(), Row::Gun(GunSlot(1)));
    assert_eq!(
        press(&mut desk, &fight, LEFT),
        one(Order::SwitchGun {
            gun: GunSlot(1),
            on: false,
        })
    );
}

#[test]
fn a_capital_aims_the_gun_in_hand_wherever_the_arrows_are() {
    let (fight, mut desk) = (seen(), desk());
    let aim = |gun, at| {
        one(Order::Aim {
            gun: GunSlot(gun),
            at,
        })
    };
    let throat = Aim::Room(part(&fight, "throat"));
    assert_eq!(press(&mut desk, &fight, ch('T')), aim(0, throat));
    press(&mut desk, &fight, TAB);
    assert_eq!(desk.hand(), GunSlot(0), "the first Tab goes to the guns");
    press(&mut desk, &fight, TAB);
    press(&mut desk, &fight, ch('s'));
    assert_eq!(press(&mut desk, &fight, ch('T')), aim(1, throat));
    assert_eq!(press(&mut desk, &fight, ch('B')), aim(1, Aim::Body));
}

#[test]
fn with_no_scanner_only_the_body_can_be_aimed_at() {
    let (mut fight, mut desk) = (fight(), desk());
    see(&mut fight, 0);
    assert_eq!(press(&mut desk, &fight, ch('T')), Reply::Taken);
    assert!(read(SMALL, &desk, &fight).contains("The scanner shows no parts."));
    assert_eq!(
        press(&mut desk, &fight, ch('B')),
        one(Order::Aim {
            gun: GunSlot(0),
            at: Aim::Body,
        })
    );
}

/// Told by what the gun does, so it holds for every cutter there will be.
#[test]
fn a_cutter_takes_two_parts_and_every_other_gun_one() {
    for gun in GunId::ALL {
        let mut fight = fight_with(&[gun]);
        see(&mut fight, 1);
        let mut desk = desk();
        let (eyes, tail) = (part(&fight, "eyes"), part(&fight, "tail"));
        let first = press(&mut desk, &fight, ch('E'));
        match gun.spec().action {
            GunAction::Cutter { .. } => {
                assert_eq!(first, Reply::Taken);
                assert_eq!(desk.picked(), Picked::LineFrom(eyes));
                assert_eq!(
                    press(&mut desk, &fight, ch('A')),
                    one(Order::Aim {
                        gun: GunSlot(0),
                        at: Aim::Line {
                            from: eyes,
                            to: tail,
                        },
                    })
                );
                assert_eq!(desk.picked(), Picked::Nothing);
            }
            GunAction::Pulse { .. }
            | GunAction::Spike { .. }
            | GunAction::Jammer { .. }
            | GunAction::Scatter { .. }
            | GunAction::Brood { .. } => assert_eq!(
                first,
                one(Order::Aim {
                    gun: GunSlot(0),
                    at: Aim::Room(eyes),
                })
            ),
        }
    }
}

#[test]
fn a_gun_fires_once_at_will_or_with_the_rest() {
    let (mut fight, mut desk) = (fight(), desk());
    let set = |trigger| {
        one(Order::SetTrigger {
            gun: GunSlot(0),
            trigger,
        })
    };
    for (now, enter, r) in [
        (Trigger::Held, Trigger::Once, Trigger::Free),
        (Trigger::Once, Trigger::Held, Trigger::Free),
        (Trigger::Free, Trigger::Once, Trigger::Held),
    ] {
        fight.captain.guns[0].trigger = now;
        assert_eq!(press(&mut desk, &fight, ENTER), set(enter), "{now:?}");
        assert_eq!(press(&mut desk, &fight, ch('r')), set(r), "{now:?}");
    }
    assert_eq!(press(&mut desk, &fight, ch('f')), one(Order::Volley));
}

#[test]
fn a_jump_stops_the_clock_for_a_second_look() {
    let (mut fight, mut desk) = (fight(), desk());
    desk.turn_clock();
    // Not charged: the rules say no, and time goes on.
    assert_eq!(press(&mut desk, &fight, ch('j')), one(Order::Leave));
    assert!(!desk.is_paused());
    fight.captain.drive.charge = Percent(100);
    assert_eq!(press(&mut desk, &fight, ch('j')), one(Order::Leave));
    assert_eq!(desk.clock(), Clock::Stopped(Why::Leaving));
    fight.captain.drive.leaving = true;
    assert!(read(SMALL, &desk, &fight).contains("j to stay"));
    assert_eq!(press(&mut desk, &fight, ch('j')), one(Order::Stay));
    assert!(desk.is_paused());
}

#[test]
fn every_alarm_can_be_switched() {
    let (fight, mut desk) = (fight(), desk());
    press(&mut desk, &fight, ch('a'));
    let frame = read(SMALL, &desk, &fight);
    assert!(frame.contains("1 system down on"), "{frame}");
    assert!(frame.contains("4 rhythm      off"), "{frame}");
    for key in ['1', '2', '3', '4'] {
        assert_eq!(press(&mut desk, &fight, ch(key)), Reply::Taken);
    }
    assert_eq!(
        desk.alarms(),
        Alarms {
            system_down: false,
            boarders: false,
            crew_hurt: false,
            rhythm: true,
        }
    );
    let frame = read(SMALL, &desk, &fight);
    assert!(frame.contains("3 crew hurt   off"), "{frame}");
    press(&mut desk, &fight, ESC);
    press(&mut desk, &fight, ch('1'));
    assert_eq!(
        desk.picked(),
        Picked::Crew(PersonId(0)),
        "a number is crew again"
    );
}

/// Escape and the keys of every page are left to the page, and so is all of
/// it once the fight is over.
#[test]
fn what_is_not_the_fights_is_passed_on() {
    let (mut fight, mut desk) = (seen(), desk());
    for key in [ESC, ch('q'), ch('m'), ch('v'), ch('?'), ch('+'), ch('`')] {
        assert_eq!(
            press(&mut desk, &fight, key.clone()),
            Reply::Pass,
            "{key:?}"
        );
    }
    fight.end = Some(FightEnd::Won);
    for key in [ch(' '), ch('1'), ENTER, ch('T')] {
        assert_eq!(
            press(&mut desk, &fight, key.clone()),
            Reply::Pass,
            "{key:?}"
        );
    }
}

// The mouse

/// A click on the middle of what is marked `spot`. The terminal counts
/// from 1.
fn click(desk: &mut Desk, fight: &Fight, spot: Spot) -> Reply {
    let (buffer, drawn) = draw(SMALL, desk, fight);
    let (x, y) = buffer
        .area
        .positions()
        .map(|at| (at.x, at.y))
        .find(|(x, y)| drawn.spot_at(*x, *y) == Some(spot))
        .unwrap_or_else(|| panic!("{spot:?} is nowhere"));
    let event = mouse(MouseEventKind::Down, x + 1, y + 1);
    handle(desk, &sight::view(fight), &drawn, &event)
}

fn mouse(kind: MouseEventKind, x: u16, y: u16) -> ParsedInput {
    ParsedInput::Mouse(MouseEvent {
        kind,
        button: Some(MouseButton::Left),
        x,
        y,
        modifiers: MouseModifiers::default(),
    })
}

#[test]
fn clicks_do_what_the_keys_do() {
    let (fight, mut desk) = (seen(), desk());
    let shields = room(&fight, "shields");
    let throat = part(&fight, "throat");
    click(&mut desk, &fight, Spot::Person(PersonId(0)));
    assert_eq!(
        click(&mut desk, &fight, Spot::Room(shields)),
        one(Order::Send {
            person: PersonId(0),
            to: shields,
        })
    );
    click(&mut desk, &fight, Spot::Room(shields));
    assert_eq!(desk.row(), Row::Dial(Dial::Shields));
    click(&mut desk, &fight, Spot::Gun(GunSlot(1)));
    let aim = |at| {
        one(Order::Aim {
            gun: GunSlot(1),
            at,
        })
    };
    assert_eq!(
        click(&mut desk, &fight, Spot::Part(throat)),
        aim(Aim::Room(throat))
    );
    assert_eq!(click(&mut desk, &fight, Spot::Body), aim(Aim::Body));
    assert_eq!(
        click(
            &mut desk,
            &fight,
            Spot::Pip {
                dial: Dial::Engines,
                to: Power(2),
            }
        ),
        one(Order::SetPower {
            dial: Dial::Engines,
            to: Power(2),
        })
    );
    assert_eq!(
        click(&mut desk, &fight, Spot::Switch(GunSlot(0))),
        one(Order::SwitchGun {
            gun: GunSlot(0),
            on: false,
        })
    );
    click(&mut desk, &fight, Spot::Clock);
    assert!(!desk.is_paused());
}

/// Every tile of every room of the ship as it is drawn is that room to a
/// click, whoever stands on it.
#[test]
fn a_click_lands_in_the_room_it_is_over() {
    let fight = fight();
    let plan = fight.captain.design.blueprint();
    let (buffer, drawn) = draw(LARGE, &desk(), &fight);
    // The corner of the first room, by what the wall over it says.
    let engines = plan.rooms[0].floor;
    let corner = rows(&buffer)
        .iter()
        .enumerate()
        .find_map(|(y, row)| {
            let at = row.find("e engi").or(row.find("e eng"))?;
            Some((row[..at].chars().count() as u16, y as u16 + 1))
        })
        .expect("the engines have a name");
    let (left, top) = (
        corner.0 - u16::from(engines.x),
        corner.1 - u16::from(engines.y),
    );
    for (at, room) in plan.rooms.iter().enumerate() {
        for tile in room.floor.tiles() {
            assert_eq!(
                drawn.room_at(left + u16::from(tile.x), top + u16::from(tile.y)),
                Some(RoomId(at as u8)),
                "{} at {tile:?}",
                room.name
            );
        }
    }
}

/// With one of them picked, a click on another is about where they stand.
#[test]
fn a_click_on_somebody_sends_the_one_who_is_picked_to_them() {
    let (fight, mut desk) = (fight(), desk());
    click(&mut desk, &fight, Spot::Person(PersonId(0)));
    // The first place the drawing has the second of them is on the ship.
    let reply = click(&mut desk, &fight, Spot::Person(PersonId(1)));
    let Reply::Orders(orders) = reply else {
        panic!("{reply:?}");
    };
    assert!(matches!(
        orders[..],
        [Order::Send {
            person: PersonId(0),
            ..
        }]
    ));
}

#[test]
fn the_wheel_feeds_what_it_is_over() {
    let (mut fight, mut desk) = (fight(), desk());
    fight.captain.systems.shields.asked = Power(1);
    let (buffer, drawn) = draw(SMALL, &desk, &fight);
    let at = buffer
        .area
        .positions()
        .find(|at| drawn.spot_at(at.x, at.y) == Some(Spot::Dial(Dial::Shields)))
        .expect("a row");
    for (kind, to) in [
        (MouseEventKind::ScrollUp, 2),
        (MouseEventKind::ScrollDown, 0),
    ] {
        let event = mouse(kind, at.x + 1, at.y + 1);
        assert_eq!(
            handle(&mut desk, &sight::view(&fight), &drawn, &event),
            one(Order::SetPower {
                dial: Dial::Shields,
                to: Power(to),
            })
        );
    }
}

/// To the page a capital is a key of the app's, like the sound's `M`.
#[test]
fn a_capital_no_part_answers_to_stays_in_the_fight() {
    let (fight, mut desk) = (seen(), desk());
    for key in 'A'..='Z' {
        assert_ne!(press(&mut desk, &fight, ch(key)), Reply::Pass, "{key}");
        desk.pick(Picked::Nothing);
    }
}
