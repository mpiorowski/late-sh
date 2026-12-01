use uuid::Uuid;

use super::{Inputs, Item, Match, items};
use crate::app::zen::state::HouseKey;

fn quiet() -> Inputs {
    Inputs {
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
fn the_list_puts_results_first_then_people_and_the_companions() {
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
        results: vec![Match {
            game: "battleship",
            opponent: "lee".to_string(),
        }],
        unread: vec![dm.clone(), mention.clone()],
        tank_due: true,
        tree_due: false,
        pet_due: true,
    });
    assert_eq!(
        listed,
        vec![
            Item::Result {
                game: "battleship",
                opponent: "lee".to_string(),
            },
            dm,
            mention,
            Item::FeedTank,
            Item::PetPet,
        ]
    );
    let words: Vec<String> = listed.iter().map(Item::label).collect();
    assert_eq!(
        words,
        vec![
            "result: battleship vs lee",
            "@ana · 3 new",
            "@bo in #lounge",
            "tank",
            "pet",
        ]
    );
    let keys: Vec<Option<HouseKey>> = listed.iter().map(Item::care_key).collect();
    assert_eq!(
        keys,
        vec![None, None, None, Some(HouseKey::Reef), Some(HouseKey::Care)]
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
