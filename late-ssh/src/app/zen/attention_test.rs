use uuid::Uuid;

use super::{Inputs, Item, Match, items};
use crate::app::zen::state::HouseKey;

fn quiet() -> Inputs {
    Inputs {
        bulletin_unread: 0,
        results: Vec::new(),
        unread: Vec::new(),
        tank_due: false,
        tree_due: false,
        pet_due: false,
    }
}

#[test]
fn nothing_waiting_is_an_empty_list() {
    assert!(items(quiet()).is_empty());
}

#[test]
fn the_list_puts_the_bulletin_first_then_results_people_tree_pet_and_tank() {
    let dm = Item::Dm {
        room_id: Uuid::nil(),
        peer: "ana".to_string(),
        unread: 3,
    };
    let mention = Item::Mention {
        room_id: Uuid::nil(),
        message_id: Uuid::nil(),
        actor: "bo".to_string(),
        room: Some("lounge".to_string()),
    };
    let listed = items(Inputs {
        bulletin_unread: 2,
        results: vec![Match {
            game: "battleship",
            opponent: "lee".to_string(),
        }],
        unread: vec![dm.clone(), mention.clone()],
        tank_due: true,
        tree_due: true,
        pet_due: true,
    });
    assert_eq!(
        listed,
        vec![
            Item::Bulletin { unread: 2 },
            Item::Result {
                game: "battleship",
                opponent: "lee".to_string(),
            },
            dm,
            mention,
            Item::WaterTree,
            Item::PetPet,
            Item::FeedTank,
        ]
    );
    let words: Vec<String> = listed.iter().map(Item::label).collect();
    assert_eq!(
        words,
        vec![
            "bulletin · 2 new",
            "result: battleship vs lee",
            "@ana · 3 new",
            "@bo in #lounge",
            "tree",
            "pet",
            "tank",
        ]
    );
    let keys: Vec<Option<HouseKey>> = listed.iter().map(Item::care_key).collect();
    assert_eq!(
        keys,
        vec![
            None,
            None,
            None,
            None,
            Some(HouseKey::Tend),
            Some(HouseKey::Care),
            Some(HouseKey::Reef),
        ]
    );
}

#[test]
fn a_single_unread_dm_and_a_nameless_room_read_in_words() {
    let dm = Item::Dm {
        room_id: Uuid::nil(),
        peer: "ana".to_string(),
        unread: 1,
    };
    assert_eq!(dm.label(), "@ana · 1 new");
    let mention = Item::Mention {
        room_id: Uuid::nil(),
        message_id: Uuid::nil(),
        actor: "bo".to_string(),
        room: None,
    };
    assert_eq!(mention.label(), "@bo mentioned you");
    assert_eq!(Item::WaterTree.label(), "tree");
}
