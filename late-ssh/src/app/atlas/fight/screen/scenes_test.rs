//! The fights the tests of this folder look at, set up through the engine
//! and then hurt by hand.

use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, layout::Rect};

use super::state::{Alarms, Desk};
use super::ui::{self, Drawn};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::{FIRST_SHIP, HullId};
use crate::app::atlas::content::model::Phase;
use crate::app::atlas::expedition::{Fuel, RollSeed, ShipPoints};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::gauge;
use crate::app::atlas::fight::model::{Fight, FightSetup, PersonId, Static};
use crate::app::atlas::fight::sight;
use crate::app::atlas::ship::blueprint::RoomId;
use crate::app::atlas::ship::model::{CrewId, CrewMember, CrewName, Practice, Ship, Skills};
use crate::app::atlas::unit::{Beats, Health, Level, Percent, Power, Spikes};

/// What the root leaves a page of an 80 by 24 terminal, inside its frame.
pub(super) const SMALL: (u16, u16) = (78, 22);
/// And of a 120 by 36 one.
pub(super) const LARGE: (u16, u16) = (118, 34);

const GREEN: Skills = Skills {
    helm: Practice(0),
    engines: Practice(0),
    shields: Practice(0),
    guns: Practice(0),
    repair: Practice(0),
    fighting: Practice(0),
};

/// The first ship a few trips in: three aboard, a second gun and more levels
/// than its reactor feeds. Built this far, the scanner can be turned from
/// nothing to everything.
fn skiff(guns: &[GunId]) -> Ship {
    full_ship(FIRST_SHIP.design, guns)
}

/// A design with everybody it takes aboard and these guns.
fn full_ship(design: HullId, guns: &[GunId]) -> Ship {
    let names = ["Osk", "Marlo", "Teodra", "Abel", "Delphine", "Ingrid"];
    let crew = names
        .into_iter()
        .take(usize::from(design.spec().crew_limit))
        .zip(0..)
        .map(|(name, id)| CrewMember {
            id: CrewId(id),
            name: CrewName(name.to_string()),
            skills: GREEN,
            health: Health::FULL,
        })
        .collect();
    let mut systems = FIRST_SHIP.systems;
    systems.guns = Level(3);
    systems.scanner = Level(3);
    Ship {
        design,
        hull: design.spec().hull,
        reactor: ShipPoints::new(8).expect("a ship can have eight"),
        systems,
        guns: guns.to_vec(),
        parts: Vec::new(),
        crew,
        tank: Fuel(6),
        spikes: Spikes(0),
    }
}

pub(super) fn fight() -> Fight {
    fight_with(&[GunId::LightPulse, GunId::LightPulse])
}

pub(super) fn fight_with(guns: &[GunId]) -> Fight {
    set_up(skiff(guns), FoeId::Lurk)
}

/// Any design against any foe, its slots full of light guns.
pub(super) fn meeting(design: HullId, foe: FoeId) -> Fight {
    let guns = vec![GunId::LightPulse; usize::from(design.spec().gun_slots)];
    set_up(full_ship(design, &guns), foe)
}

fn set_up(ship: Ship, foe: FoeId) -> Fight {
    engine::start(&FightSetup {
        ship,
        foe,
        condition: None,
        luck: RollSeed(7),
    })
}

/// The skiff against a foe on the first beat of a phase like this, or so many
/// beats into it.
pub(super) fn phase(foe: FoeId, into: u32, like: impl Fn(&Phase) -> bool) -> Fight {
    let rhythm = foe.spec().rhythm;
    let at = rhythm.iter().position(like).expect("it has such a phase");
    let before: u32 = rhythm[..at].iter().map(|phase| phase.lasts.0).sum();
    let mut fight = meeting(HullId::Skiff, foe);
    fight.beat = Beats(before + into);
    fight
}

/// The scanner at `power`, whatever the reactor says to it, for a beat now.
pub(super) fn see(fight: &mut Fight, power: u8) {
    fight.captain.systems.scanner.asked = Power(power);
    fight.captain.systems.engines.asked = Power(0);
    fight.captain.systems.medbay.asked = Power(0);
    look(fight);
}

/// What the scanner makes of the scene as it stands. A beat would do it, and
/// move everything else.
pub(super) fn look(fight: &mut Fight) {
    fight.sight = gauge::sight(&gauge::read(&fight.captain, fight.condition));
}

pub(super) fn room(fight: &Fight, name: &str) -> RoomId {
    named(fight.captain.design.blueprint().rooms, name)
}

pub(super) fn part(fight: &Fight, name: &str) -> RoomId {
    named(fight.foe.design.blueprint().rooms, name)
}

fn named(rooms: &[crate::app::atlas::ship::blueprint::RoomPlan], name: &str) -> RoomId {
    let at = rooms
        .iter()
        .position(|room| room.name == name)
        .unwrap_or_else(|| panic!("no {name}"));
    RoomId(at as u8)
}

pub(super) fn leave_static(fight: &mut Fight, name: &str, strength: u8) {
    let at = room(fight, name);
    fight.captain.rooms[usize::from(at.0)].noise = Some(Static {
        strength: Percent(strength),
        crawls_in: Beats(5),
    });
}

/// Put somebody in a room, as if they had walked there.
pub(super) fn stand(fight: &mut Fight, person: PersonId, name: &str) {
    let floor = fight.captain.design.blueprint().rooms[usize::from(room(fight, name).0)].floor;
    let somebody = fight
        .captain
        .people
        .iter_mut()
        .find(|aboard| aboard.id == person)
        .expect("they are aboard");
    somebody.at = floor.tiles().nth(1).expect("a floor");
}

pub(super) fn desk() -> Desk {
    Desk::new(Alarms::AT_FIRST)
}

pub(super) fn draw(size: (u16, u16), desk: &Desk, fight: &Fight) -> (Buffer, Drawn) {
    let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).expect("a terminal");
    let mut drawn = Drawn::default();
    terminal
        .draw(|frame| {
            let area = Rect::new(0, 0, size.0, size.1);
            drawn = ui::draw(frame, area, desk, &sight::view(fight));
        })
        .expect("a frame");
    (terminal.backend().buffer().clone(), drawn)
}

pub(super) fn rows(buffer: &Buffer) -> Vec<String> {
    let area = buffer.area;
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// The whole frame as somebody reads it.
pub(super) fn read(size: (u16, u16), desk: &Desk, fight: &Fight) -> String {
    rows(&draw(size, desk, fight).0).join("\n")
}
