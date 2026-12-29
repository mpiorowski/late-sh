use super::encounter::{foes, holds, known, tier};
use super::model::{Encounter, Known};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{Rank, Tier};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::OutpostOnMap;
use crate::app::atlas::world::{Coord, Danger, HOME, SiteSlot, World, WorldSeed};

const WORLDS: u64 = 5;

fn sectors() -> impl Iterator<Item = (World, Coord)> {
    (0..WORLDS)
        .map(|seed| World::new(WorldSeed(seed)))
        .flat_map(|world| Coord::all().map(move |at| (world, at)))
}

#[test]
fn every_sector_holds_what_its_danger_and_its_place_allow() {
    for (world, at) in sectors() {
        let holds = holds(&world, at);
        let sector = world.sector(at);
        assert_eq!(
            holds.condition.is_some(),
            sector.danger == Danger::Storm,
            "only a storm bends a fight: {at:?}"
        );
        match holds.encounter {
            Encounter::OldSignal => assert_eq!(tier(&world, at), Tier::Source),
            Encounter::Nest(foe) => {
                assert!(at.distance(HOME).0 > 1, "nothing lives beside home");
                assert!(foe.spec().tier <= tier(&world, at));
            }
            Encounter::Event(event) => assert!(event.spec().tier <= tier(&world, at)),
            Encounter::Still => assert!(
                at == HOME || sector.site(SiteSlot::Main).is_some(),
                "a jump finds something: {at:?}"
            ),
        }
    }
    let sources =
        sectors().filter(|(world, at)| holds(world, *at).encounter == Encounter::OldSignal);
    assert_eq!(sources.count() as u64, WORLDS);
}

/// Most rough and storm sectors are a fight, and a quiet one is more often
/// not.
#[test]
fn danger_says_how_likely_a_fight_is() {
    let share = |danger| {
        let all: Vec<bool> = sectors()
            .filter(|(world, at)| world.sector(*at).danger == danger && at.distance(HOME).0 > 1)
            .map(|(world, at)| matches!(holds(&world, at).encounter, Encounter::Nest(_)))
            .collect();
        100 * all.iter().filter(|nest| **nest).count() / all.len()
    };
    assert!((25..=35).contains(&share(Danger::Quiet)));
    assert!((75..=85).contains(&share(Danger::Rough)));
    assert!((87..=97).contains(&share(Danger::Storm)));
}

#[test]
fn a_storm_holds_a_strong_one_wherever_the_table_has_one() {
    for tier in [Tier::Near, Tier::Mid, Tier::Far, Tier::Deep] {
        for rank in [Rank::Plain, Rank::Strong] {
            let has = FoeId::ALL
                .into_iter()
                .any(|foe| foe.spec().tier == tier && foe.spec().rank == rank);
            for foe in foes(tier, rank) {
                assert_ne!(foe.spec().tier, Tier::Source);
                if has {
                    assert_eq!((foe.spec().tier, foe.spec().rank), (tier, rank));
                }
            }
        }
    }
}

#[test]
fn a_captain_is_shown_what_the_house_knows() {
    let world = World::new(WorldSeed(3));
    let mut map = ending::open(world, 1);
    let (at, there) = Coord::all()
        .map(|at| (at, holds(&world, at)))
        .find(|(at, holds)| holds.lock.is_some() && at.distance(HOME).0 > 8)
        .expect("a world has locks");
    let truth = world.sector(at).danger;
    match known(&map, at) {
        Known::Dark { exact, .. } => assert!(!exact, "nobody has been near it"),
        shown => panic!("{shown:?}"),
    }

    map.outposts.push(OutpostOnMap {
        at: Coord::new(i32::from(at.x()), i32::from(at.y()) ^ 4).expect("on the map"),
        state: OutpostState::Standing {
            level: OutpostLevel::Beacon,
            toward_next: Salvage(0),
        },
    });
    let exact = Known::Dark {
        forecast: truth,
        exact: true,
    };
    assert_eq!(known(&map, at), exact, "beside a beacon");

    map.chart.scout(at);
    assert_eq!(known(&map, at), Known::Scouted(there));
    map.chart.light(at);
    assert_eq!(known(&map, at), Known::Lit { lock: there.lock });
    map.opened.push(at);
    assert_eq!(known(&map, at), Known::Lit { lock: None });
}
