//! What things are called and said to do holds for everything in `content/`.

use super::words;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::model::{GunAction, GunSpec, Knack};
use crate::app::atlas::content::parts::PartId;

/// A gun on a shelf has to say why one would want it.
#[test]
fn every_gun_says_what_it_does_and_every_part_too() {
    for gun in GunId::ALL {
        let said = words::gun_does(gun.spec());
        assert!(
            !said.is_empty() && said.iter().all(|line| line.ends_with('.')),
            "{gun:?}"
        );
    }
    for part in PartId::ALL {
        let said = words::part_does(part);
        assert!(
            !said.is_empty() && said.iter().all(|line| line.ends_with('.')),
            "{part:?}"
        );
    }
}

/// A part whose only use is a lock says which.
#[test]
fn a_key_says_what_it_opens() {
    use crate::app::atlas::content::model::PartEffect;
    for part in PartId::ALL {
        if part.spec().effect == PartEffect::Key {
            let said = words::part_does(part).join(" ");
            assert!(
                said.contains("opens every") || said.contains("choice"),
                "{part:?}: {said}"
            );
        }
    }
}

/// `the test card`, never `the the choir`.
#[test]
fn nothing_carries_two_articles() {
    for foe in FoeId::ALL {
        let name = foe.spec().name;
        for said in [words::a(name), words::the(name)] {
            assert!(
                !said.contains("the the") && !said.contains("a the"),
                "{said}"
            );
        }
    }
}

#[test]
fn a_single_shot_is_not_told_as_many() {
    for gun in GunId::ALL {
        if let GunAction::Pulse { shots: 1, .. } = gun.spec().action {
            let said = words::gun_does(gun.spec()).join(" ");
            assert!(said.contains("It takes"), "{gun:?}: {said}");
        }
    }
}

/// What a gun of the stations is bought for is the rule it bends.
#[test]
fn a_gun_that_bends_a_rule_says_which() {
    for gun in GunId::ALL.map(GunId::spec) {
        let bare = GunSpec {
            knack: Knack::Plain,
            ..*gun
        };
        let rules = words::gun_does(gun).len() - words::gun_does(&bare).len();
        assert_eq!(rules, usize::from(gun.knack != Knack::Plain), "{gun:?}");
    }
    let tally = words::gun_does(GunId::Tally.spec()).join(" ");
    assert!(tally.contains("saves up to three shots"), "{tally}");
}
