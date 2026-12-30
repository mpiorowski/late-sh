use super::chronicle::Day;
use super::kit::{Job, Rig};
use super::lists::{Lists, MadeOf};
use super::trials::finished;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::model::{Item, Practice, Ship};
use crate::app::atlas::unit::{HullPoints, Spikes};

fn just(gun: GunId) -> Rig {
    Rig {
        guns: vec![gun],
        parts: Vec::new(),
    }
}

fn barge(spikes: u8) -> Ship {
    let rig = just(GunId::LightPulse);
    finished(HullId::Barge, &rig, Spikes(spikes), Practice::ABLE)
}

fn sold(gun: GunId, price: u32) -> Kept {
    Kept {
        item: Item::Gun(gun),
        price: Salvage(price),
    }
}

/// A list is thought out once for as long as what they have, what is for sale, the
/// ship, the foe and what the house has won with are the same, and the purse is
/// about as full. One that was of no use for a day goes when the next is made.
#[test]
fn a_list_is_thought_out_once_while_nothing_has_changed() {
    let mut lists = Lists::default();
    let mut is_new = |day: u32, made_of: MadeOf| {
        let mut is_new = false;
        let list = lists.ask(Day(day), made_of, |_| {
            is_new = true;
            vec![just(GunId::Hammer)]
        });
        assert_eq!(list, [just(GunId::Hammer)]);
        is_new
    };
    let job = |foe: FoeId| Job {
        foes: vec![foe],
        first: Vec::new(),
    };
    let click = job(FoeId::Click);
    let have = [sold(GunId::Hammer, 0), sold(GunId::Torch, 30)];
    let [hammer, torch] = have;
    let ship = barge(12);
    let of =
        |have: &[Kept], purse: u32| MadeOf::new(&ship, have, Salvage(purse), &click, Vec::new());
    assert!(is_new(1, of(&have, 40)));
    assert!(!is_new(1, of(&have, 40)));
    assert!(!is_new(2, of(&[torch, hammer], 49)));
    let mut worn = ship.clone();
    worn.hull = HullPoints(1);
    worn.guns = vec![GunId::Torch];
    let same = MadeOf::new(&worn, &have, Salvage(40), &click, Vec::new());
    assert!(!is_new(3, same));

    assert!(is_new(3, of(&have, 50)));
    assert!(is_new(3, of(&[hammer], 40)));
    assert!(is_new(3, of(&[hammer, sold(GunId::Torch, 20)], 40)));
    let won = vec![just(GunId::Torch)];
    let others = [
        MadeOf::new(&barge(3), &have, Salvage(40), &click, Vec::new()),
        MadeOf::new(&ship, &have, Salvage(40), &job(FoeId::Hum), Vec::new()),
        MadeOf::new(&ship, &have, Salvage(40), &click, won),
    ];
    for other in others {
        assert!(is_new(3, other));
    }
    // Somebody was away for a day.
    assert!(is_new(5, of(&[torch], 40)));
    assert!(is_new(5, of(&have, 40)));
}
