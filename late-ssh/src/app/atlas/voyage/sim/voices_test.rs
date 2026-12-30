//! The voices of the Old Signal against the ships a house really has by then,
//! by a hand that keeps time, in the calm air of the source.
//! `fight/shelf_test.rs` holds them to GAMEPLAY.md in any hull with any kit;
//! this only tells, and is what the voices table of a world's report is to be
//! read beside.

use std::fmt::Write as _;
use std::thread;

use super::kit::{self, Rig};
use super::tables::table;
use super::trials::{finished, fly};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
use crate::app::atlas::ship::model::{Item, Practice};

/// Fights a share is of: true to about two in a hundred.
const FIGHTS: u64 = 720;

fn won(rig: &Rig, voice: VoiceId) -> u64 {
    let hull = HullId::Barge;
    let ship = finished(hull, rig, hull.spec().spikes, Practice::VETERAN);
    let fights = (0..FIGHTS).map(|luck| fly(&ship, voice.foe(), Hand::Timing, RollSeed(luck)));
    let wins = fights.filter(|fight| fight.end == Some(FightEnd::Won));
    wins.count() as u64 * 100 / FIGHTS
}

/// What a barge goes at a voice with: with its answer and without.
fn rigs(voice: VoiceId) -> Vec<Rig> {
    use GunId::{Hail, Hammer, Harpoon, SnowGun, Splinter, Stutter};
    let rig = |guns: [GunId; 2], parts: &[PartId]| Rig {
        guns: guns.to_vec(),
        parts: parts.to_vec(),
    };
    let pairs = [[Hammer, Stutter], [Hammer, SnowGun], [Hammer, Hail]];
    let plain = pairs.map(|guns| rig(guns, &[]));
    let answered: Vec<Rig> = match kit::answer(voice) {
        Item::Gun(gun) => [Hammer, Stutter, Hail, SnowGun, Harpoon, Splinter]
            .map(|other| rig([gun, other], &[]))
            .to_vec(),
        Item::Part(part) => pairs.map(|guns| rig(guns, &[part])).to_vec(),
    };
    plain.into_iter().chain(answered).collect()
}

fn told(voice: VoiceId) -> String {
    let rows: Vec<Vec<String>> = rigs(voice)
        .iter()
        .map(|rig| {
            let guns = rig.guns.iter().map(|gun| gun.spec().name);
            let parts = rig.parts.iter().map(|part| part.spec().name);
            let aboard: Vec<&str> = guns.chain(parts).collect();
            vec![aboard.join(", "), format!("{}%", won(rig, voice))]
        })
        .collect();
    table(&[voice.name(), "won"], &rows)
}

/// Named for the time the runner gives an `arena_report`.
#[test]
#[ignore = "a report, and not a check: make test ARGS=\"-p late-ssh --lib --run-ignored all --no-capture -E 'test(arena_report_of_the_voices_in_a_world)'\""]
fn arena_report_of_the_voices_in_a_world() {
    let running = VoiceId::ALL.map(|voice| thread::spawn(move || told(voice)));
    let mut out = String::new();
    for one in running {
        let table = one.join().expect("it was flown");
        writeln!(out, "{table}").expect("a string grows");
    }
    println!("{out}");
}
