use super::arena_test::finished;
use super::engine::start;
use super::model::FightSetup;
use super::pilots::{Hand, fly};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::expedition::RollSeed;

/// A knock goes off by itself while the shell is shut. The harpoon beside it is
/// fired about as often as it is alone, and does not wait for the two of them to
/// be ready on the same beat.
#[test]
fn a_volley_does_not_wait_for_a_gun_that_waits_outside() {
    // The spikes spent in twenty fights.
    let spent = |guns: &[GunId]| -> u32 {
        let ship = finished(HullId::Barge, guns, &[]);
        let fights = (0..20).map(|luck| {
            let fight = start(&FightSetup {
                ship: ship.clone(),
                foe: FoeId::Click,
                condition: None,
                luck: RollSeed(luck),
            });
            let left = fly(fight, Hand::Aim).captain.spikes;
            u32::from(ship.spikes.0 - left.0)
        });
        fights.sum()
    };
    let alone = spent(&[GunId::Harpoon]);
    let beside = spent(&[GunId::PatientKnock, GunId::Harpoon]);
    assert!(
        4 * beside >= 3 * alone,
        "{beside} beside a knock, {alone} alone"
    );
}
