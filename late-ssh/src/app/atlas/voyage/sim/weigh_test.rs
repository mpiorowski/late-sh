use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::kit::answer;
use super::weigh::{Meeting, longest_line};
use crate::app::atlas::base::{dock, store};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::ShipPoints;
use crate::app::atlas::ship::blueprint::{Area, Blueprint, RoomPlan, RoomUse};
use crate::app::atlas::ship::model::{Item, Ship, SystemLevels};
use crate::app::atlas::unit::{CaptainId, Level, Spikes};
use crate::app::atlas::world::{World, WorldSeed};

/// With nothing left to build.
fn ship() -> Ship {
    let today = DateTime::<Utc>::UNIX_EPOCH.date_naive();
    let me = CaptainId(Uuid::from_u128(1));
    let mut ship = dock::new_captain(&World::new(WorldSeed(1)), me, today).ship;
    ship.reactor = ShipPoints::CAP;
    ship.systems = SystemLevels {
        guns: Level(8),
        shields: Level(8),
        engines: Level(6),
        scanner: Level(4),
        medbay: Level(3),
    };
    ship
}

fn stands(ship: &Ship, design: HullId, voice: VoiceId, guns: &[GunId], parts: &[PartId]) -> u32 {
    let spikes = design.spec().spikes;
    Meeting::new(ship, design, spikes, voice.foe()).chance(guns, parts)
}

/// A room of one tile, for a drawing nobody sees.
const fn spot(x: u8, y: u8) -> RoomPlan {
    RoomPlan {
        name: "spot",
        floor: Area::new(x, y, 1, 1),
        holds: RoomUse::Plain,
    }
}

#[test]
fn a_line_crosses_what_lies_between_its_ends() {
    let body = |rooms: &'static [RoomPlan]| Blueprint {
        art: &[],
        rooms,
        doors: &[],
    };
    static ONE: [RoomPlan; 1] = [spot(0, 0)];
    static ROW: [RoomPlan; 4] = [spot(0, 0), spot(4, 0), spot(9, 0), spot(2, 5)];
    assert_eq!(longest_line(&body(&ONE)), 1);
    assert_eq!(longest_line(&body(&ROW)), 3);
}

/// Whatever the tables say: a second pulse and one part more, whichever, are
/// never worse, and no gun at all beats nobody.
#[test]
fn more_of_a_ship_is_never_worse() {
    let ship = ship();
    let pulse = GunId::LightPulse;
    for voice in VoiceId::ALL {
        let stands =
            |guns: &[GunId], parts: &[PartId]| stands(&ship, HullId::Knife, voice, guns, parts);
        assert_eq!(stands(&[], &[]), 0, "{voice:?}");
        let plain = stands(&[pulse], &[]);
        assert!(stands(&[pulse, pulse], &[]) >= plain, "{voice:?}");
        for part in PartId::ALL {
            assert!(stands(&[pulse], &[part]) >= plain, "{voice:?} {part:?}");
        }
    }
}

/// The parts that answer a voice by what it fires show in it. The salt line
/// does not: what static does to the ship's own rooms is not looked at.
#[test]
fn an_answer_makes_the_ship_better_at_its_voice() {
    let ship = ship();
    let guns = [GunId::Stutter, GunId::Torch];
    for voice in [VoiceId::Whisper, VoiceId::Carrier] {
        let Item::Part(part) = answer(voice) else {
            panic!("{voice:?} is answered by a gun");
        };
        let stands = |parts: &[PartId]| stands(&ship, HullId::Barge, voice, &guns, parts);
        assert!(stands(&[part]) > stands(&[]), "{voice:?}");
    }
}

/// A jammer beats nothing by itself, and takes down layers for what goes with
/// it.
#[test]
fn a_jammer_is_worth_something_beside_a_gun() {
    let ship = ship();
    let stands = |guns: &[GunId]| stands(&ship, HullId::Knife, VoiceId::Carrier, guns, &[]);
    assert_eq!(stands(&[GunId::LongHush]), 0);
    assert!(stands(&[GunId::Torch, GunId::LongHush]) > stands(&[GunId::Torch]));
}

/// Slots count for what can be put into them: the same two guns do no better in
/// a small hull with room for four. The click takes a pair of its own, as next
/// to nothing gets past its tail and its layers.
#[test]
fn slots_are_worth_the_guns_in_them() {
    let ship = ship();
    for voice in VoiceId::ALL {
        let pair = match voice {
            VoiceId::Click => [GunId::PatientKnock, GunId::Needle],
            VoiceId::Hum | VoiceId::Whisper | VoiceId::Carrier => [GunId::Stutter, GunId::Torch],
        };
        let full = [pair[0], pair[1], GunId::Splinter, GunId::Splinter];
        let knife = |guns: &[GunId]| stands(&ship, HullId::Knife, voice, guns, &[]);
        assert!(knife(&full) > knife(&pair), "{voice:?}");
        let barge = stands(&ship, HullId::Barge, voice, &pair, &[]);
        assert!(knife(&pair) < barge, "{voice:?}");
    }
}

/// Two needles have twelve spikes and the click more hull than those bring down,
/// so it never falls, however well they began. Nor does it to two splinters, whose
/// static goes with the last spike. Whatever the guns are, nobody wins more than
/// always.
#[test]
fn a_spike_that_is_not_there_does_nothing() {
    let ship = ship();
    let sold = GunId::ALL
        .into_iter()
        .filter(|gun| store::worth(Item::Gun(*gun)).is_some());
    let sold: Vec<GunId> = sold.collect();
    for design in HullId::ALL {
        for spikes in [[GunId::Needle; 2], [GunId::Splinter; 2]] {
            let click = stands(&ship, design, VoiceId::Click, &spikes, &[]);
            assert_eq!(click, 0, "{design:?} {spikes:?}");
        }
        for voice in VoiceId::ALL {
            let meeting = Meeting::new(&ship, design, design.spec().spikes, voice.foe());
            for (place, one) in sold.iter().enumerate() {
                for other in &sold[place..] {
                    let chance = meeting.chance(&[*one, *other], &[]);
                    assert!(chance <= 1000, "{design:?} {voice:?} {one:?} {other:?}");
                }
            }
        }
    }
}

/// Two splinters with three spikes are two splinters with none before long.
#[test]
fn a_rack_that_is_nearly_empty_shows() {
    let ship = ship();
    let stands = |spikes: u8| {
        let meeting = Meeting::new(&ship, HullId::Barge, Spikes(spikes), VoiceId::Whisper.foe());
        meeting.chance(&[GunId::Splinter; 2], &[PartId::LongEar])
    };
    assert!(stands(3) < stands(12));
}
