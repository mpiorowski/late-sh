//! What a captain reads off the fight.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::scenes_test::*;
use super::state::{Alarms, Desk, Picked};
use super::ui::{Pen, Spot};
use super::words;
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::{Guard, Phase};
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::engine_test::out_of_joint;
use crate::app::atlas::fight::model::{
    Aim, Doing, Fight, FightEnd, GunSlot, Jam, Moment, Person, PersonId, RoomState, Shot, Side,
    Static, Trigger, Who,
};
use crate::app::atlas::fight::numbers;
use crate::app::atlas::fight::sight;
use crate::app::atlas::ship::blueprint::{RoomId, System};
use crate::app::atlas::ship::model::CrewName;
use crate::app::atlas::unit::{Beats, Health, HullPoints, Layers, Level, Percent, Power};

const GALLERY: &str = include_str!("gallery.txt");

const OSK: PersonId = PersonId(0);
const MARLO: PersonId = PersonId(1);
const TEODRA: PersonId = PersonId(2);

/// Half way through and going badly: static in the shields, the engines
/// shot up, Teodra hurt in the middle of it, both sides shooting.
fn mid_fight() -> Fight {
    let mut fight = fight();
    let (engines, shields) = (room(&fight, "engines"), room(&fight, "shields"));
    let (eyes, throat) = (part(&fight, "eyes"), part(&fight, "throat"));
    fight.beat = Beats(142);
    fight.captain.hull = HullPoints(17);
    fight.captain.shields.up = Layers(0);
    fight.captain.rooms[usize::from(engines.0)].damage = Level(1);
    fight.captain.drive.charge = Percent(64);
    leave_static(&mut fight, "shields", 60);
    stand(&mut fight, TEODRA, "shields");
    for person in &mut fight.captain.people {
        if person.id == TEODRA {
            person.health = Health(28);
            person.doing = Doing::Clearing;
        }
        if person.id == MARLO {
            person.going = Some(engines);
            person.doing = Doing::Walking;
        }
    }
    fight.captain.guns[0].charge = GunId::LightPulse.spec().charge;
    fight.captain.guns[0].aim = Aim::Room(throat);
    fight.captain.guns[1].charge = Beats(10);
    fight.captain.guns[1].aim = Aim::Room(eyes);
    fight.captain.guns[1].trigger = Trigger::Free;
    fight.foe.hull = HullPoints(9);
    fight.foe.rooms[usize::from(eyes.0)].damage = Level(1);
    fight.foe.guns[0].charge = Beats(19);
    fight.foe.guns[0].aim = Aim::Room(shields);
    let (ours, theirs) = (fight.captain.guns[0].gun, fight.foe.guns[0].gun);
    fight.shots = vec![
        Shot {
            from: Side::Captain,
            gun: ours,
            aim: Aim::Room(eyes),
            lands_in: Beats(1),
            has_waited: false,
        },
        Shot {
            from: Side::Foe,
            gun: theirs,
            aim: Aim::Room(engines),
            lands_in: Beats(2),
            has_waited: false,
        },
    ];
    fight
}

/// What the beats before told, on a clock that runs.
fn mid_desk(fight: &Fight) -> Desk {
    let mut desk = Desk::new(Alarms {
        system_down: false,
        boarders: true,
        crew_hurt: false,
        rhythm: false,
    });
    desk.turn_clock();
    let view = sight::view(fight);
    let shields = room(fight, "shields");
    desk.hear(
        &view,
        &[
            Moment::Hit {
                at: Side::Foe,
                room: Some(part(fight, "eyes")),
                hull: HullPoints(2),
            },
            Moment::StaticTook {
                on: Side::Captain,
                room: Some(shields),
            },
            Moment::Down {
                on: Side::Captain,
                system: System::Shields,
            },
        ],
    );
    desk.hear(&view, &[Moment::BadlyHurt { person: TEODRA }]);
    desk.hear(
        &view,
        &[
            Moment::Fired {
                side: Side::Foe,
                gun: None,
            },
            Moment::Hit {
                at: Side::Captain,
                room: Some(room(fight, "engines")),
                hull: HullPoints(2),
            },
        ],
    );
    for _ in 0..3 {
        desk.tick();
    }
    desk
}

fn motes(fight: &mut Fight, name: &str, many: u8) {
    let floor = fight.captain.design.blueprint().rooms[usize::from(room(fight, name).0)].floor;
    for (id, at) in (0..many).zip(floor.tiles().skip(2)) {
        fight.captain.people.push(Person {
            id: PersonId(100 + id),
            side: Side::Foe,
            who: Who::Mote,
            health: Health(60),
            at,
            going: None,
            doing: Doing::Wrecking,
        });
    }
}

/// A shot of a patient knock on the shut shell of a howler, and a tally that
/// has saved up two and a half.
fn kept_waiting() -> Fight {
    let mut fight = phase(FoeId::Howler, 12, SHUT);
    fight.captain.guns[0].gun = GunId::PatientKnock;
    let tally = &mut fight.captain.guns[1];
    tally.gun = GunId::Tally;
    tally.charge = Beats(GunId::Tally.spec().charge.0 * 5 / 2);
    fight.shots = vec![Shot {
        from: Side::Captain,
        gun: GunId::PatientKnock,
        aim: Aim::Body,
        lands_in: Beats(0),
        has_waited: true,
    }];
    fight
}

fn waiting(fight: &Fight) -> Desk {
    let mut desk = desk();
    desk.turn_clock();
    let from = Side::Captain;
    desk.hear(&sight::view(fight), &[Moment::Waits { from }]);
    desk
}

/// The parts the stations keep, at work: static in the shields, a gun with no
/// power and most of its charge.
fn fitted_out() -> Fight {
    let mut fight = fight();
    fight.captain.parts = vec![
        PartId::StaticStove,
        PartId::SlowCoil,
        PartId::LeadCurtain,
        PartId::FireDoors,
        PartId::SaltLine,
    ];
    leave_static(&mut fight, "shields", 60);
    let gun = &mut fight.captain.guns[1];
    gun.on = false;
    gun.charge = Beats(GunId::LightPulse.spec().charge.0 * 3 / 4);
    see(&mut fight, 3);
    fight
}

fn saved(fight: &Fight) -> Desk {
    let mut desk = desk();
    desk.turn_clock();
    let on = Side::Captain;
    let view = sight::view(fight);
    let [guns, shields] = ["guns", "shields"].map(|name| room(fight, name));
    let took = Moment::StaticTook {
        on,
        room: Some(shields),
    };
    desk.hear(&view, &[took, Moment::StaticKeptOut { on, room: guns }]);
    desk.hear(
        &view,
        &[Moment::LineStopped { on }, Moment::LayerForCrew { on }],
    );
    desk
}

fn gallery() -> String {
    let mut plain = String::new();
    let mut frame = |title: &str, size, desk: &Desk, fight: &Fight| {
        plain.push_str(&format!("{title}\n"));
        for line in read(size, desk, fight).lines() {
            plain.push_str(&format!("|{line}\n"));
        }
        plain.push('\n');
    };
    frame("a fresh fight, 120 by 36", LARGE, &desk(), &fight());

    let mut mid = mid_fight();
    see(&mut mid, 3);
    frame(
        "half way, static in the shields, scanner 3, 120 by 36",
        LARGE,
        &mid_desk(&mid),
        &mid,
    );
    frame("the same, 80 by 24", SMALL, &mid_desk(&mid), &mid);
    for power in [2, 1, 0] {
        see(&mut mid, power);
        let title = format!("the same, scanner {power}, 80 by 24");
        frame(&title, SMALL, &mid_desk(&mid), &mid);
    }

    let mut boarded = fight();
    boarded.condition = Some(ConditionId::StaticStorm);
    look(&mut boarded);
    motes(&mut boarded, "medbay", 3);
    let mut hand = desk();
    hand.turn_clock();
    hand.hear(
        &sight::view(&boarded),
        &[Moment::Boarded {
            on: Side::Captain,
            room: room(&boarded, "medbay"),
            motes: 3,
        }],
    );
    hand.pick(Picked::Crew(OSK));
    frame(
        "boarders stop the clock and Osk is picked, 80 by 24",
        SMALL,
        &hand,
        &boarded,
    );

    let mut hissed = meeting(HullId::Skiff, FoeId::Hiss);
    leave_static(&mut hissed, "shields", 60);
    see(&mut hissed, 1);
    let mut hand = desk();
    hand.turn_clock();
    let down = Moment::Down {
        on: Side::Captain,
        system: System::Shields,
    };
    hand.hear(&sight::view(&hissed), &[down]);
    frame(
        "static takes the shields and an alarm stops the clock, 80 by 24",
        SMALL,
        &hand,
        &hissed,
    );

    let mut ferry = meeting(HullId::Bell, FoeId::Ferry);
    see(&mut ferry, 3);
    frame(
        "a full bell meets a lost ferry, scanner 3, 80 by 24",
        SMALL,
        &desk(),
        &ferry,
    );

    let mut howling = phase(FoeId::Howler, 12, SHUT);
    see(&mut howling, 3);
    howling.shots = vec![Shot {
        from: Side::Captain,
        gun: GunId::LightPulse,
        aim: Aim::Body,
        lands_in: Beats(2),
        has_waited: false,
    }];
    let mut hand = desk();
    hand.turn_clock();
    hand.hear(&sight::view(&howling), &[]);
    let glance = Moment::Stopped { at: Side::Foe };
    hand.hear(&sight::view(&howling), &[glance]);
    hand.tick();
    frame(
        "a howler shut, a shot glancing off, scanner 3, 120 by 36",
        LARGE,
        &hand,
        &howling,
    );
    let mut turning = phase(FoeId::Howler, 0, OPEN);
    see(&mut turning, 2);
    let mut hand = Desk::new(Alarms {
        rhythm: true,
        ..Alarms::AT_FIRST
    });
    hand.turn_clock();
    hand.hear(&sight::view(&howling), &[]);
    hand.hear(&sight::view(&turning), &[]);
    hand.pick(Picked::Alarms);
    frame(
        "a howler opens and the rhythm's alarm stops the clock, the alarms on show, 80 by 24",
        SMALL,
        &hand,
        &turning,
    );
    let mut moth = phase(FoeId::Moth, 10, OPEN);
    see(&mut moth, 3);
    frame("a moth open, scanner 3, 80 by 24", SMALL, &desk(), &moth);
    let mut breathing = phase(FoeId::Howler, 20, OPEN);
    for power in [2, 1] {
        see(&mut breathing, power);
        let title = format!("a howler holding its fire, scanner {power}, 80 by 24");
        frame(&title, SMALL, &desk(), &breathing);
    }
    let mut signal = phase(FoeId::SignalHeart, 9, SHUT);
    see(&mut signal, 3);
    frame(
        "the tallest there is, with one row for its rhythm and its guns, 80 by 24",
        SMALL,
        &desk(),
        &signal,
    );

    let mut saving = kept_waiting();
    see(&mut saving, 3);
    frame(
        "a patient knock waits outside a shut howler and a tally has saved two, 120 by 36",
        LARGE,
        &waiting(&saving),
        &saving,
    );
    frame("the same, 80 by 24", SMALL, &waiting(&saving), &saving);
    let mut turned = fight_with(&[GunId::ReturnPost, GunId::BoneGun]);
    see(&mut turned, 3);
    let guns = room(&turned, "guns");
    let mut hand = desk();
    hand.turn_clock();
    hand.hear(
        &sight::view(&turned),
        &[
            Moment::Turned {
                by: Side::Captain,
                shot: Some(GunId::Spit),
            },
            Moment::Burned {
                on: Side::Captain,
                room: Some(guns),
                hull: HullPoints(1),
            },
        ],
    );
    frame(
        "a shot turned back and a bone gun fired, 80 by 24",
        SMALL,
        &hand,
        &turned,
    );
    let fitted = fitted_out();
    frame(
        "static feeds the reactor, a dark gun keeps its charge, a layer and a door save the crew, 120 by 36",
        LARGE,
        &saved(&fitted),
        &fitted,
    );
    frame("the same, 80 by 24", SMALL, &saved(&fitted), &fitted);

    let mut won = mid_fight();
    see(&mut won, 1);
    won.shots.clear();
    won.foe.hull = HullPoints(0);
    won.end = Some(FightEnd::Won);
    let mut hand = mid_desk(&won);
    hand.hear(&sight::view(&won), &[Moment::Ended(FightEnd::Won)]);
    frame("won, 80 by 24", SMALL, &hand, &won);
    plain
}

/// The owner judges the look by this file. After a change that means to
/// redraw (new art for the skiff or the lurk is one), read the new frames and
/// paste them from the failure.
#[test]
fn the_gallery_is_unchanged() {
    let now = gallery();
    assert!(now == GALLERY, "the gallery changed, it is now:\n{now}");
}

/// The rows of the frame that hold `words`.
fn rows_with(frame: &str, words: &str) -> Vec<String> {
    frame
        .lines()
        .filter(|row| row.contains(words))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_fight_opens_with_the_clock_stopped_and_says_so() {
    let mut desk = desk();
    assert!(desk.is_paused());
    let frame = read(SMALL, &desk, &fight());
    assert!(frame.contains("▮▮ PAUSED"), "{frame}");
    assert!(frame.contains("Space runs the clock"), "{frame}");
    desk.turn_clock();
    let frame = read(SMALL, &desk, &fight());
    assert!(frame.contains("RUNNING"), "{frame}");
    assert!(!frame.contains("PAUSED"), "{frame}");
}

/// Everything the screen says about the foe that the scanner has to earn.
#[test]
fn the_foe_shows_what_the_scanner_reaches_and_no_more() {
    let mut fight = mid_fight();
    fight.shots.truncate(0);
    let desk = desk();
    let spit = fight.foe.guns[0].gun.spec().name;
    let parts = "T throat";
    let hurt = "E eyes down";
    let aim = "at shields";
    let hull = format!("9/{}", FoeId::Lurk.spec().hull.0);
    for (power, seen, hidden) in [
        (
            0,
            vec!["B lurk", hull.as_str(), "blind"],
            vec![parts, spit, aim],
        ),
        (1, vec![parts, hurt], vec![spit, aim]),
        (2, vec![parts, hurt, spit], vec![aim]),
        (3, vec![parts, hurt, spit, aim], vec![]),
    ] {
        see(&mut fight, power);
        for size in [SMALL, LARGE] {
            let frame = read(size, &desk, &fight);
            for words in &seen {
                assert!(frame.contains(words), "scanner {power}: {words}\n{frame}");
            }
            for words in &hidden {
                assert!(!frame.contains(words), "scanner {power}: {words}\n{frame}");
            }
        }
    }
}

/// The scanner shows what it had on the last beat, so a fight opens on a
/// shape whatever its power. The frame says which it is: a beat to wait for or
/// power to give.
#[test]
fn a_fight_opens_with_what_the_scanner_needs() {
    let mut fight = fight();
    for size in [SMALL, LARGE] {
        fight.captain.systems.scanner.asked = Power(2);
        let waits = read(size, &desk(), &fight);
        assert!(
            waits.contains("The scanner needs a beat to see. Space runs the clock."),
            "{waits}"
        );
        assert!(waits.contains("The scanner shows its parts after a beat."));
        assert!(waits.contains("c scanner ▮▮· waiting"), "{waits}");
        fight.captain.systems.scanner.asked = Power(0);
        let dark = read(size, &desk(), &fight);
        assert!(
            dark.contains("Give the scanner power to see it. Space runs the clock."),
            "{dark}"
        );
        assert!(dark.contains("Only a shape. Scanner power shows its parts."));
        assert!(dark.contains("c scanner ··· blind"), "{dark}");
    }
    // Half of one power is none, and no beat to wait for changes that.
    fight.captain.systems.scanner.asked = Power(1);
    fight.condition = Some(ConditionId::StaticStorm);
    let storm = read(SMALL, &desk(), &fight);
    assert!(
        storm.contains("Give the scanner more power to see it."),
        "{storm}"
    );
    assert!(
        storm.contains("More scanner power shows its parts."),
        "{storm}"
    );
    assert!(storm.contains("c scanner ▮·· blind"), "{storm}");
    // A scanner of one level has no more to be given.
    fight.captain.systems.scanner.level = Level(1);
    let hidden = read(SMALL, &desk(), &fight);
    assert!(hidden.contains("The storm hides its parts."), "{hidden}");
    assert!(!hidden.contains("Give the scanner"), "{hidden}");
    fight.captain.systems.scanner.level = Level(3);
    fight.condition = None;
    fight.captain.systems.scanner.asked = Power(2);
    engine::beat(&mut fight);
    let seen = read(SMALL, &desk(), &fight);
    assert!(seen.contains("Look first. Space runs the clock."), "{seen}");
    assert!(
        seen.contains("T throat") && !seen.contains("after a beat"),
        "{seen}"
    );
}

/// Power is no answer to a scanner that is broken, and is not said to be.
#[test]
fn a_scanner_that_does_not_work_is_why_the_parts_are_gone() {
    let scanner = usize::from(room(&fight(), "scanner").0);
    type Happens = fn(&mut RoomState);
    let cases: [(Happens, &str); 3] = [
        (
            |room| room.damage = Level(3),
            "The scanner is broken, so its parts are hidden.",
        ),
        (
            |room| {
                room.jam = Some(Jam {
                    power: Power(3),
                    left: Beats(9),
                });
            },
            "The scanner is jammed, so its parts are hidden.",
        ),
        (
            |room| {
                room.noise = Some(Static {
                    strength: Percent(50),
                    crawls_in: Beats(9),
                });
            },
            "Static in the scanner, so its parts are hidden.",
        ),
    ];
    for (happens, words) in cases {
        for power in [0, 2] {
            let mut fight = fight();
            happens(&mut fight.captain.rooms[scanner]);
            see(&mut fight, power);
            let frame = read(SMALL, &desk(), &fight);
            assert!(frame.contains(words), "{words}\n{frame}");
            assert!(!frame.contains("Scanner power"), "{frame}");
            assert!(!frame.contains("scanner needs a beat"), "{frame}");
        }
    }
}

/// With no scanner the body is static: not one character of its drawing, and
/// not its parts, whatever they are.
#[test]
fn a_shape_gives_none_of_its_drawing_away() {
    let mut fight = fight();
    see(&mut fight, 0);
    let (buffer, _) = draw(SMALL, &desk(), &fight);
    let art = fight.foe.design.blueprint().art;
    let frame = rows(&buffer).join("\n");
    for line in art {
        let line = line.trim();
        assert!(!frame.contains(line), "{line}\n{frame}");
    }
    let noise = frame.chars().filter(|ch| "░▒▓▚▞▖▗▘▝".contains(*ch)).count();
    let inked: usize = art.iter().map(|row| row.trim().chars().count()).sum();
    assert_eq!(noise, inked, "the whole body is static\n{frame}");
}

#[test]
fn an_unknown_shot_coming_in_does_not_say_what_it_is_or_where_it_goes() {
    let mut fight = mid_fight();
    fight.shots.remove(0);
    let desk = desk();
    see(&mut fight, 1);
    let unknown = read(LARGE, &desk, &fight);
    assert!(unknown.contains("?─"), "{unknown}");
    see(&mut fight, 2);
    let known = read(LARGE, &desk, &fight);
    assert!(!known.contains('?'), "{known}");
}

/// A heavy shot is slow, and there to be seen on every beat of its way.
#[test]
fn a_heavy_shot_is_drawn_from_the_muzzle_on() {
    let mut fight = fight();
    see(&mut fight, 3);
    for size in [SMALL, LARGE] {
        let clear = read(size, &desk(), &fight);
        for from in [Side::Foe, Side::Captain] {
            for left in 1..=numbers::FLIGHT_HEAVY {
                let mut fight = fight.clone();
                fight.shots = vec![Shot {
                    from,
                    gun: GunId::FirstNote,
                    aim: Aim::Body,
                    lands_in: Beats(left),
                    has_waited: false,
                }];
                let frame = read(size, &desk(), &fight);
                assert_ne!(frame, clear, "{from:?}, {left} beats to go");
            }
        }
    }
}

/// A layer kept from theirs stands before ours, and is not the one the power
/// is bringing back.
#[test]
fn a_borrowed_layer_does_not_fill_the_shield() {
    let mut fight = fight();
    fight.captain.shields.up = Layers(1);
    fight.captain.shields.spare = Layers(1);
    for size in [SMALL, LARGE] {
        let frame = read(size, &desk(), &fight);
        assert!(frame.contains("s shields ▮▮ +0%"), "{frame}");
        assert!(frame.contains("shield )·"), "{frame}");
    }
    let frame = read(LARGE, &desk(), &fight);
    assert!(frame.contains('┊'), "the one to come is a trace\n{frame}");
    fight.captain.shields.up = Layers(2);
    let frame = read(LARGE, &desk(), &fight);
    assert!(frame.contains("s shields ▮▮ full"), "{frame}");
}

#[test]
fn a_dark_tally_says_how_many_shots_it_has_saved() {
    let mut fight = fight_with(&[GunId::Tally, GunId::LightPulse]);
    fight.captain.parts = vec![PartId::SlowCoil];
    let whole = GunId::Tally.spec().charge.0;
    fight.captain.guns[0].on = false;
    for (charge, long, short) in [
        (whole / 2, " dark 50% ", " 50% "),
        (whole, " dark 1/3 ", " 1/3 "),
        (whole * 5 / 2, " dark 2/3 ", " 2/3 "),
    ] {
        fight.captain.guns[0].charge = Beats(charge);
        for (size, words) in [(LARGE, long), (SMALL, short)] {
            let frame = read(size, &desk(), &fight);
            let row = rows_with(&frame, "tally").pop().expect("a row");
            assert!(row.contains(words), "{words}\n{frame}");
        }
    }
}

/// A stored fight may hold any number, and has to be drawn all the same.
#[test]
fn a_fight_out_of_joint_is_drawn() {
    for broken in [false, true] {
        let mut fight = out_of_joint(broken);
        for size in [SMALL, LARGE] {
            let frame = read(size, &desk(), &fight);
            assert!(frame.contains("borrower"), "{frame}");
        }
        engine::beat(&mut fight);
        read(LARGE, &desk(), &fight);
    }
}

#[test]
fn a_ship_shows_its_trouble_on_the_picture_and_on_the_board() {
    let mut fight = mid_fight();
    see(&mut fight, 1);
    let frame = read(SMALL, &desk(), &fight);
    assert!(frame.contains("s shields ▯▯ static"), "{frame}");
    assert!(frame.contains("17/30"), "{frame}");
    // Marlo's way is on the ship and in the list, and Teodra clears.
    assert!(frame.contains('²'), "{frame}");
    assert!(frame.contains(">e"), "{frame}");
    assert!(frame.contains("clear"), "{frame}");
    let mut whole = super::scenes_test::fight();
    look(&mut whole);
    let whole = read(SMALL, &desk(), &whole);
    let noise = |frame: &str| frame.chars().filter(|ch| "░▒▓▚▞▖▗▘▝".contains(*ch)).count();
    assert_eq!(noise(&whole), 0, "static is nowhere else\n{whole}");
    assert!(noise(&frame) > 4, "and it eats the picture\n{frame}");
}

#[test]
fn power_reads_step_by_step() {
    let mut fight = fight();
    fight.captain.systems.shields.asked = Power(1);
    let shields = room(&fight, "shields");
    let row = |fight: &Fight| {
        let frame = read(SMALL, &desk(), fight);
        rows_with(&frame, "s shields ").pop().expect("a row")
    };
    assert!(row(&fight).contains("▮· "), "{}", row(&fight));
    fight.captain.rooms[usize::from(shields.0)].damage = Level(1);
    assert!(row(&fight).contains("▮x "), "{}", row(&fight));
    leave_static(&mut fight, "shields", 50);
    assert!(row(&fight).contains("▯x static"), "{}", row(&fight));
}

#[test]
fn a_gun_says_how_charged_it_is_where_it_points_and_when_it_fires() {
    let mut fight = mid_fight();
    see(&mut fight, 1);
    let frame = read(SMALL, &desk(), &fight);
    let guns = rows_with(&frame, "light pulse");
    assert!(guns[0].contains("READY  throat  hold"), "{frame}");
    assert!(guns[1].contains("━───── eyes    auto"), "{frame}");
    fight.captain.guns[1].on = false;
    let frame = read(SMALL, &desk(), &fight);
    assert!(
        rows_with(&frame, "light pulse")[1].contains("off"),
        "{frame}"
    );
}

/// The clock, both vessels, every row of the board and the keys are there at
/// the smallest size, and nothing runs off the edge at a big one.
#[test]
fn the_keys_stay_at_both_sizes() {
    let full = |hull: HullPoints| format!("{0}/{0}", hull.0);
    let ours = full(HullId::Skiff.spec().hull);
    let foes = full(FoeId::Lurk.spec().hull);
    for size in [SMALL, LARGE, (198, 58)] {
        let frame = read(size, &desk(), &fight());
        for words in [
            "skiff",
            "lurk",
            ours.as_str(),
            foes.as_str(),
            "s shields",
            "e engines",
            "c scanner",
            "light pulse",
            "1 Osk",
            "2 Marlo",
            "3 Teodra",
            "f fire all",
            "j jump",
            "Space clock",
            "A-Z aim",
            "Enter fire",
            "arrows power",
        ] {
            assert!(frame.contains(words), "{size:?} has no {words}\n{frame}");
        }
    }
    let tiny = read((60, 20), &desk(), &fight());
    assert!(tiny.contains("78"), "it says what it needs: {tiny}");
}

/// Real fights to their end, drawn on every beat with the scanner at every
/// step: nothing it can come to breaks the page.
#[test]
fn whole_fights_draw() {
    let mut fight = fight();
    let mut desk = Desk::new(Alarms {
        system_down: false,
        boarders: false,
        crew_hurt: false,
        rhythm: false,
    });
    desk.turn_clock();
    for gun in &mut fight.captain.guns {
        gun.trigger = Trigger::Free;
    }
    for beat in 0..4_000_u32 {
        let moments = engine::beat(&mut fight);
        desk.hear(&sight::view(&fight), &moments);
        if fight.end.is_some() {
            break;
        }
        see(&mut fight, (beat / 20 % 4) as u8);
        for size in [SMALL, LARGE] {
            let frame = read(size, &desk, &fight);
            assert!(frame.contains("RUNNING"), "beat {beat}\n{frame}");
        }
        for _ in 0..6 {
            desk.tick();
        }
    }
    assert!(fight.end.is_some(), "it ends");
    assert!(desk.is_paused(), "and the clock with it");
    let frame = read(SMALL, &desk, &fight);
    assert!(frame.contains("OVER"), "{frame}");
}

/// Every design against every foe at the smallest size: both are on it, and
/// every room and every part can be clicked, the parts once the scanner
/// shows them.
#[test]
fn every_meeting_fits() {
    let desk = desk();
    for design in HullId::ALL {
        for foe in FoeId::ALL {
            let mut fight = meeting(design, foe);
            let what = format!("{} and {}", design.spec().name, foe.spec().name);
            for power in [0, 1] {
                see(&mut fight, power);
                let (buffer, drawn) = draw(SMALL, &desk, &fight);
                let frame = rows(&buffer).join("\n");
                let clicks: Vec<Spot> = buffer
                    .area
                    .positions()
                    .filter_map(|at| drawn.spot_at(at.x, at.y))
                    .collect();
                for name in [design.spec().name, foe.spec().name, "Space clock"] {
                    assert!(frame.contains(name), "{what}: no {name}\n{frame}");
                }
                for (room, _) in (0..).zip(design.spec().blueprint.rooms) {
                    let spot = Spot::Room(RoomId(room));
                    assert!(clicks.contains(&spot), "{what}: {room}\n{frame}");
                }
                for (part, _) in (0..).zip(foe.spec().body.rooms) {
                    let spot = Spot::Part(RoomId(part));
                    assert_eq!(clicks.contains(&spot), power > 0, "{what}: {part}\n{frame}");
                }
            }
        }
    }
}

/// A liner has more rooms than a small terminal has names for.
#[test]
fn every_part_is_on_the_row_of_parts() {
    let mut fight = meeting(HullId::Skiff, FoeId::Liner);
    for power in [1, 3] {
        see(&mut fight, power);
        let frame = read(SMALL, &desk(), &fight);
        let row = rows_with(&frame, " aim B body").pop().expect("a row");
        let named = |name: &str| row.contains(&format!(" {}", &name[..3]));
        for part in FoeId::Liner.spec().body.rooms {
            assert!(named(part.name), "{}\n{frame}", part.name);
        }
    }
}

/// How a gun of the foe is written on the row of its guns, in the two lengths
/// it has.
const EMPTY: [&str; 2] = ["────────", "────"];
const READY: [&str; 2] = [" READY", "FULL"];
const DARK: [&str; 2] = ["dark", "dark"];

/// Whether every gun is on the row, whole and in its place: each with its
/// name, or its name once for those alike that stand together.
fn has_every_gun(row: &str, guns: &[GunId], cell: &str) -> bool {
    let named = |gun: GunId| format!("  {} {cell}", gun.spec().name);
    let each: Vec<String> = guns.iter().map(|gun| named(*gun)).collect();
    let once: Vec<String> = guns
        .chunk_by(|one, other| one == other)
        .map(|alike| named(alike[0]) + &format!(" {cell}").repeat(alike.len() - 1))
        .collect();
    [each, once].iter().any(|told| {
        let mut rest = row;
        told.iter().all(|words| match rest.split_once(words) {
            Some((_, after)) => {
                rest = after;
                true
            }
            None => false,
        })
    })
}

/// Of every ship, for a full crew takes the row a rhythm would have, and the
/// two share one: at every charge, for a gun that is ready or dark is written
/// another way.
#[test]
fn every_gun_and_the_rhythm_of_a_foe_fit() {
    for design in HullId::ALL {
        for foe in FoeId::ALL {
            for cells in [EMPTY, READY, DARK] {
                every_gun_and_the_rhythm_fit(design, foe, cells);
            }
        }
    }
}

fn every_gun_and_the_rhythm_fit(design: HullId, foe: FoeId, cells: [&str; 2]) {
    let what = format!("{} and {}", design.spec().name, foe.spec().name);
    let mut fight = meeting(design, foe);
    see(&mut fight, 3);
    match cells {
        EMPTY => {}
        READY => {
            for gun in &mut fight.foe.guns {
                gun.charge = gun.gun.spec().charge;
            }
        }
        _ => fight.foe.systems.guns = Level(0),
    }
    for phase in 0..foe.spec().rhythm.len().max(1) {
        let before = &foe.spec().rhythm[..phase];
        fight.beat = Beats(before.iter().map(|phase| phase.lasts.0).sum());
        let frame = read(SMALL, &desk(), &fight);
        let guns = foe.spec().guns;
        let told = frame.lines().find_map(|row| {
            let cell = cells.iter().find(|cell| has_every_gun(row, guns, cell))?;
            Some((row, *cell))
        });
        let (row, cell) = told.unwrap_or_else(|| panic!("{what}: a gun is cut\n{frame}"));
        // Nothing is aimed anywhere yet, and the last of them says so
        // where there is room: beside three of them at most, and not on
        // a row they share. A dark one points nowhere.
        let shared = !row.contains(" its guns");
        let is_silent = shared || guns.len() > 3 || cells == DARK;
        let ends = row.ends_with("ship") || (is_silent && row.ends_with(cell));
        assert!(ends, "{what}\n{frame}");
        if let Some(now) = foe.spec().rhythm.get(phase) {
            let left = words::seconds(now.lasts);
            let row = rows_with(&frame, &format!(" {left} ")).pop();
            let row = row.unwrap_or_else(|| panic!("{what} says how long\n{frame}"));
            assert!(
                row.contains("then ") || row.contains(" > "),
                "{what}\n{frame}"
            );
        }
    }
}

/// Guns alike keep a charge each where they share a name: the next shot is
/// the fullest of them.
#[test]
fn guns_that_share_a_name_keep_their_own_charge() {
    let mut fight = meeting(HullId::Bell, FoeId::Whisper);
    see(&mut fight, 3);
    let whole = GunId::YourName.spec().charge.0;
    fight.foe.guns[1].charge = Beats(whole / 2);
    fight.foe.guns[3].charge = Beats(whole);
    let frame = read(SMALL, &desk(), &fight);
    assert!(frame.contains("your name ──── ━━── ──── FULL"), "{frame}");
}

const SHUT: fn(&Phase) -> bool = |phase| phase.guard == Guard::Shut;
const OPEN: fn(&Phase) -> bool = |phase| phase.guard == Guard::Open;

/// What a foe is at is told at any scanner, how long and what then from 2.
#[test]
fn a_rhythm_is_told_and_timed_by_the_scanner() {
    let mut fight = phase(FoeId::Howler, 5, OPEN);
    for power in 0..=3 {
        see(&mut fight, power);
        let small = read(SMALL, &desk(), &fight);
        let large = read(LARGE, &desk(), &fight);
        assert!(small.contains("breathing in"), "{small}");
        assert!(
            large.contains("shell open, holding its fire"),
            "scanner {power}\n{large}"
        );
        let is_timed = power >= 2;
        for (frame, then) in [
            (&small, "20s  then shut, pours"),
            (&large, "20s  then howling: shell shut, pouring"),
        ] {
            assert_eq!(frame.contains(then), is_timed, "scanner {power}\n{frame}");
        }
        assert_eq!(large.contains("howling"), is_timed, "{large}");
    }
    let steady = read(LARGE, &desk(), &super::scenes_test::fight());
    assert!(!steady.contains("rhythm"), "{steady}");
}

/// Without a colour or a word: a wall all round, or its corners.
#[test]
fn a_shut_shell_and_an_open_one_look_different() {
    let walls = |fight: &mut Fight, power: u8| {
        see(fight, power);
        let frame = read(SMALL, &desk(), fight);
        frame.chars().filter(|ch| *ch == '┃').count()
    };
    for foe in [FoeId::Howler, FoeId::SignalHeart] {
        let tall = foe.spec().body.art.len();
        for power in [0, 3] {
            let shut = walls(&mut phase(foe, 0, SHUT), power);
            assert!(shut >= 2 * (tall - 2), "{foe:?}, scanner {power}: {shut}");
            assert_eq!(walls(&mut phase(foe, 0, OPEN), power), 4, "{foe:?}");
        }
    }
    assert_eq!(walls(&mut fight(), 3), 0, "a steady foe has no shell");
}

/// The engines had their power taken and given back.
#[test]
fn engines_show_what_is_still_coming_up() {
    let mut fight = fight();
    let row = |fight: &Fight, size| {
        let frame = read(size, &desk(), fight);
        rows_with(&frame, "e engines ").pop().expect("a row")
    };
    fight.captain.turning = Level(0);
    assert!(
        row(&fight, SMALL).contains("++ turning"),
        "{}",
        row(&fight, SMALL)
    );
    fight.captain.turning = Level(1);
    let large = row(&fight, LARGE);
    assert!(
        large.contains("▮+ ") && large.contains("%, turning up"),
        "{large}"
    );
    for _ in 0..8 {
        engine::beat(&mut fight);
    }
    assert!(
        row(&fight, SMALL).contains("▮▮ dodge "),
        "{}",
        row(&fight, SMALL)
    );
}

/// A half cut number is another number.
#[test]
fn a_dodge_is_never_cut_short() {
    let mut fight = fight();
    fight.captain.reactor = Power(16);
    for level in 1..=8 {
        fight.captain.systems.engines.level = Level(level);
        fight.captain.systems.engines.asked = Power(level);
        fight.captain.turning = Level(level);
        let dodge = format!("{}%", sight::view(&fight).gauges.dodge.0);
        let frame = read(SMALL, &desk(), &fight);
        let row = rows_with(&frame, "e engines ").pop().expect("a row");
        assert!(row.contains(&dodge), "level {level}: {dodge}\n{frame}");
    }
}

#[test]
fn free_power_says_how_much_faster_it_makes_the_guns() {
    let mut fight = fight();
    let heading = |fight: &Fight, size| {
        let frame = read(size, &desk(), fight);
        rows_with(&frame, "guns +").pop().expect("a heading")
    };
    assert!(heading(&fight, SMALL).contains("free 0/8, guns +0%"));
    fight.captain.systems.shields.asked = Power(0);
    assert!(heading(&fight, SMALL).contains("free 2/8, guns +24%"));
    assert!(heading(&fight, LARGE).contains("power 2 free of 8, guns +24%"));
    // As wide as its column, it would touch the border.
    fight.captain.reactor = Power(10);
    see(&mut fight, 0);
    assert!(heading(&fight, LARGE).contains("/10, guns +48% "));
    // The most the guns can use, and the widest the words get.
    fight.captain.reactor = Power(16);
    see(&mut fight, 0);
    assert!(heading(&fight, SMALL).contains("/16, guns +48% "));
}

#[test]
fn a_big_crew_and_four_guns_have_a_row_each() {
    let bell = read(SMALL, &desk(), &meeting(HullId::Bell, FoeId::Lurk));
    for (digit, name) in ('1'..).zip(["Osk", "Marlo", "Teodra", "Abel", "Delphi", "Ingrid"]) {
        assert!(bell.contains(&format!("{digit} {name}")), "{bell}");
    }
    let knife = read(SMALL, &desk(), &meeting(HullId::Knife, FoeId::Lurk));
    assert_eq!(rows_with(&knife, "light pulse").len(), 4, "{knife}");
}

/// Six aboard and a foe as tall as they come: whoever has no row is told of.
#[test]
fn a_crew_there_is_no_room_for_is_named_by_digit() {
    let frame = read(SMALL, &desk(), &meeting(HullId::Bell, FoeId::Carrier));
    assert!(frame.contains("3 Teodra"), "{frame}");
    assert!(frame.contains(" and 4 5 6"), "{frame}");
    let mut ferry = meeting(HullId::Bell, FoeId::Ferry);
    look(&mut ferry);
    let ferry = read(SMALL, &desk(), &ferry);
    assert!(ferry.contains("6 Ingrid"), "{ferry}");
    assert!(ferry.contains("open, holds fire"), "{ferry}");
}

#[test]
fn a_gun_in_hand_is_marked_and_its_target_on_the_foe() {
    let mut fight = mid_fight();
    see(&mut fight, 1);
    let mut desk = desk();
    let frame = read(SMALL, &desk, &fight);
    assert!(rows_with(&frame, "▹light pulse").len() == 1, "{frame}");
    desk.go_to(super::state::Row::Gun(GunSlot(1)));
    let frame = read(SMALL, &desk, &fight);
    assert!(
        rows_with(&frame, "▸light pulse")[0].contains("eyes"),
        "{frame}"
    );
    assert!(frame.contains("▸E"), "the eyes are marked\n{frame}");
}

/// An alarm stops the clock for a new player too: beside what happened stands
/// what can be done about it, whole, at the smallest size. Under the tallest
/// foe it is on the clock's row and shorter.
#[test]
fn an_alarm_says_what_can_be_done() {
    fn down(system: System) -> Moment {
        Moment::Down {
            on: Side::Captain,
            system,
        }
    }
    fn at(fight: &Fight, name: &str) -> usize {
        usize::from(room(fight, name).0)
    }
    type Happens = fn(&mut Fight) -> Moment;
    let noisy = |fight: &mut Fight| {
        leave_static(fight, "shields", 60);
        down(System::Shields)
    };
    let broken = |fight: &mut Fight| {
        let engines = at(fight, "engines");
        fight.captain.rooms[engines].damage = fight.captain.systems.engines.level;
        down(System::Engines)
    };
    let jammed = |fight: &mut Fight| {
        let scanner = at(fight, "scanner");
        fight.captain.rooms[scanner].jam = Some(Jam {
            power: Power(4),
            left: Beats(9),
        });
        down(System::Scanner)
    };
    let boarded = |fight: &mut Fight| Moment::Boarded {
        on: Side::Captain,
        room: room(fight, "medbay"),
        motes: 3,
    };
    let choking = |fight: &mut Fight| {
        fight.captain.parts = vec![PartId::BilgeValve];
        Moment::Boarded {
            on: Side::Captain,
            room: room(fight, "shields"),
            motes: 3,
        }
    };
    let hurt = |_: &mut Fight| Moment::BadlyHurt { person: TEODRA };
    let died = |fight: &mut Fight| Moment::Died {
        name: CrewName("Abel".to_string()),
        room: room(fight, "helm"),
    };
    let cases: [(Happens, &str, &str); 7] = [
        (
            noisy,
            "Static: send someone in to clear it, or cut the room's power and it fades.",
            "Clear the static, or cut the power.",
        ),
        (
            broken,
            "Send someone into the broken room to mend it, and back to their post after.",
            "Crew in the room mend it.",
        ),
        (
            jammed,
            "It is only jammed, and works again by itself in a few seconds.",
            "The jam wears off by itself.",
        ),
        (
            boarded,
            "Send crew into that room to fight them, more than one if you can.",
            "Send crew in to fight them.",
        ),
        (
            choking,
            "Cut that room's power and they choke in the dark, or send crew in to fight.",
            "Cut the room's power: they choke.",
        ),
        (
            hurt,
            "The medbay heals whoever stands in it, as long as it has power.",
            "The medbay heals, with power.",
        ),
        (died, "", ""),
    ];
    for (happens, whole, short) in cases {
        for (foe, words, other) in [(FoeId::Hiss, whole, short), (FoeId::Carrier, short, whole)] {
            let mut fight = meeting(HullId::Skiff, foe);
            let moment = happens(&mut fight);
            let mut desk = desk();
            desk.turn_clock();
            desk.hear(&sight::view(&fight), &[moment]);
            assert!(desk.is_paused());
            let frame = read(SMALL, &desk, &fight);
            assert!(frame.contains(words), "{words}\n{frame}");
            assert!(other.is_empty() || !frame.contains(other), "{frame}");
            desk.turn_clock();
            let frame = read(SMALL, &desk, &fight);
            assert!(words.is_empty() || !frame.contains(words), "{frame}");
        }
    }
}

/// What the pause says of a new phase is never cut.
#[test]
fn every_turn_of_a_rhythm_fits_beside_the_clock() {
    for foe in FoeId::ALL {
        let rhythm = foe.spec().rhythm;
        for (at, now) in rhythm.iter().enumerate() {
            let next = &rhythm[(at + 1) % rhythm.len()];
            let words = words::turned(now, next);
            assert!(!words.is_empty(), "{}: {}", foe.spec().name, next.name);
            let room = usize::from(SMALL.0) - " ▮▮ PAUSED   ".chars().count();
            assert!(words.len() <= room, "{}: {words}", foe.spec().name);
        }
    }
}

#[test]
fn a_bar_with_one_column_left_for_it_is_drawn() {
    let area = Rect::new(0, 0, 1, 1);
    for (share, cell) in [(0.0, "─"), (0.5, "━"), (1.0, "━")] {
        let mut buf = Buffer::empty(area);
        Pen::new(&mut buf, area).bar(share, 8, Color::White);
        assert_eq!(buf[(0, 0)].symbol(), cell, "{share}");
    }
}
