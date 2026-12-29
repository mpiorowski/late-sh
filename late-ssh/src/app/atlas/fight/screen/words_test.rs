use super::scenes_test::*;
use super::words;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::Guard;
use crate::app::atlas::fight::model::{FightEnd, Moment, Side};
use crate::app::atlas::fight::sight;

/// Some foes are called "the hum" and some "lurk".
#[test]
fn every_foe_has_one_article() {
    for foe in FoeId::ALL {
        let fight = meeting(HullId::Skiff, foe);
        let fired = Moment::Fired {
            side: Side::Foe,
            gun: None,
        };
        let said = words::moment(&sight::view(&fight), Guard::Sound, &fired)
            .expect("it is told")
            .words;
        let end = words::ending(FightEnd::FoeLeft, foe.spec().name);
        for line in [said, end] {
            let lower = line.to_lowercase();
            assert!(line.starts_with("The "), "{line}");
            assert_eq!(lower.matches("the ").count(), 1, "{line}");
        }
    }
}
