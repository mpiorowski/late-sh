use uuid::Uuid;

use super::chronicle::{Chose, Dark, Day, Played};
use super::house::House;
use super::roster::house;
use super::tables::{choice_row, last_pages};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::unit::CaptainId;
use crate::app::atlas::voyage::model::ChoiceId;
use crate::app::atlas::world::{HOME, SiteSlot, WorldSeed};

/// A choice made twice is not twice what it is made once.
#[test]
fn a_choice_is_shown_by_what_one_of_them_came_to() {
    let once = Chose {
        event: EventId::TappingHull,
        choice: ChoiceId::Safe,
        salvage: 4,
        items: 0,
        fuel: 0,
        hull: -3,
        crew: 0,
        hurt: false,
        scouted: 0,
        fight: None,
    };
    let row = |took: &[&Chose]| choice_row("Open it", took)[2..].to_vec();
    assert_eq!(row(&[&once, &once]), row(&[&once]));
    let other = Chose { salvage: 1, ..once };
    assert_eq!(row(&[&once, &other])[0], "+2.5");
}

/// Finds are named, and the source is lit, after the heart fell. They are of
/// the world it fell in.
#[test]
fn a_last_page_goes_on_until_the_next_world_opens() {
    let seats = house("daily:aim").expect("it is a house");
    let mut told = House::open(seats, WorldSeed(1), Dark::Falls).told;
    let world = |opened: u32, fell: u32| Played {
        seed: WorldSeed(1),
        opened: Day(opened),
        fell: Some(Day(fell)),
        sung: Default::default(),
    };
    told.worlds = vec![world(1, 2), world(5, 6)];
    let named = Deed::Named {
        at: HOME,
        slot: SiteSlot::Main,
    };
    let log = [
        (2, None, Deed::HeartFell),
        (2, Some(1), Deed::Lit { at: HOME }),
        (3, Some(1), named),
        (5, None, Deed::WorldOpened),
        (6, None, Deed::HeartFell),
    ];
    told.log = log
        .into_iter()
        .map(|(day, captain, deed)| {
            let line = LogLine {
                at: Day(day).noon(),
                captain: captain.map(|id| CaptainId(Uuid::from_u128(id))),
                deed,
            };
            (Day(day), line)
        })
        .collect();

    let pages = last_pages(&told);
    let rows: Vec<Vec<&str>> = pages
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    let head = ["captain", "lit", "named", "given", "waves"];
    assert_eq!(
        rows,
        [
            "world 1 was finished on day 2".split(' ').collect(),
            head.to_vec(),
            vec!["Ada", "1", "1", "0", "0"],
            "world 1 was finished on day 6".split(' ').collect(),
            head.to_vec(),
        ]
    );
}
