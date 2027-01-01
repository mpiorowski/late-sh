use super::encounter::{foes, holds, known, locals, shade, shelter_ahead, sheltered, tier};
use super::model::{Encounter, Known};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::model::{Effect, EventFoe, Habit, Rank, Tier};
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::OutpostOnMap;
use crate::app::atlas::world::{Coord, Danger, Distance, HOME, SiteSlot, World, WorldSeed};

const WORLDS: u64 = 5;

fn sectors() -> impl Iterator<Item = (World, Coord)> {
    (0..WORLDS)
        .map(|seed| World::new(WorldSeed(seed)))
        .flat_map(|world| Coord::all().map(move |at| (world, at)))
}

#[test]
fn a_storm_ahead_takes_the_shelter_of_the_shallows_and_not_the_doorsteps() {
    let ahead = |out, forecast| {
        let at = Coord::all().find(|at| at.distance(HOME) == Distance(out));
        shelter_ahead(at.expect("a sector that far out"), forecast)
    };
    let (doorstep, shallows) = (ConditionId::ShelteredWater, ConditionId::Shallows);
    for forecast in [Danger::Quiet, Danger::Rough, Danger::Storm] {
        assert_eq!(ahead(2, forecast), Some(doorstep));
        assert_eq!(ahead(5, forecast), None);
    }
    assert_eq!(ahead(3, Danger::Rough), Some(shallows));
    assert_eq!(ahead(4, Danger::Storm), None);
}

#[test]
fn every_sector_holds_what_its_danger_and_its_place_allow() {
    for (world, at) in sectors() {
        let holds = holds(&world, at);
        let sector = world.sector(at);
        let storm = sector.danger == Danger::Storm;
        match (storm, at.distance(HOME).0) {
            (true, _) if world.is_source(at) => {
                assert_eq!(holds.condition, None, "the eye of the storm: {at:?}");
            }
            (true, out) => {
                assert!(out > 2, "no storm on the doorstep: {at:?}");
                let storm = holds.condition.expect("a storm bends its fights");
                assert!(ConditionId::STORMS.contains(&storm), "{at:?}");
            }
            (false, 0..=2) => {
                assert_eq!(holds.condition, Some(ConditionId::ShelteredWater), "{at:?}");
            }
            (false, 3..=4) => assert_eq!(holds.condition, Some(ConditionId::Shallows), "{at:?}"),
            (false, _) => assert_eq!(holds.condition, None, "{at:?}"),
        }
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
    let lit = |lock, shade| Known::Lit { lock, shade };
    assert_eq!(known(&map, at), lit(there.lock, None));
    map.opened.push(at);
    assert_eq!(known(&map, at), lit(None, None));

    map.chart.dim(at);
    let on_it = shade(&map, at).expect("the dark is on it");
    assert_eq!(known(&map, at), lit(None, Some(on_it)));
    map.chart.take(at);
    let in_it = shade(&map, at).expect("the dark has it");
    assert_eq!(known(&map, at), Known::Taken(in_it));
}

/// One that lives that far out, the same for whoever asks, and another now
/// and then when the dark comes back to a sector it took before.
#[test]
fn a_shade_is_a_local_of_its_sector() {
    let mut kinds = 0;
    for (world, at) in sectors().filter(|(world, at)| *at != HOME && !world.is_source(*at)) {
        let mut map = ending::open(world, 1);
        assert_eq!(shade(&map, at), None, "nobody has lit it");
        map.chart.light(at);
        assert_eq!(shade(&map, at), None, "the light is steady");
        let mut seen = Vec::new();
        for _ in 0..4 {
            map.chart.dim(at);
            let dim = shade(&map, at).expect("the dark is on it");
            assert_eq!(dim.condition, sheltered(at), "no storm is in the light");
            map.chart.take(at);
            let taken = shade(&map, at).expect("the dark has it");
            assert_eq!(taken.condition, holds(&world, at).condition);
            for one in [dim, taken] {
                assert!(locals(&world, at).contains(&one.foe), "{one:?} at {at:?}");
            }
            seen.push(taken.foe);
            map.chart.light(at);
        }
        seen.sort_unstable_by_key(|foe| format!("{foe:?}"));
        seen.dedup();
        kinds = kinds.max(seen.len());
    }
    assert!(kinds > 1);
}

/// What a captain with the first ship and no idea yet flies into: one of the
/// plain ones around home, and none that fills the ship with static. An event
/// there sends nothing else at them.
#[test]
fn the_doorstep_is_for_learning() {
    let is_gentle = |foe: FoeId| {
        let spec = foe.spec();
        (spec.tier, spec.rank) == (Tier::Near, Rank::Plain) && spec.habit != Habit::Smothers
    };
    let mut met = Vec::new();
    for world in (0..40).map(|seed| World::new(WorldSeed(seed))) {
        for at in Coord::all().filter(|at| at.distance(HOME) <= Distance(2)) {
            assert_ne!(world.sector(at).danger, Danger::Storm, "{at:?}");
            let holds = holds(&world, at);
            match holds.encounter {
                Encounter::Nest(foe) => {
                    assert!(is_gentle(foe), "{foe:?} at {at:?}");
                    met.push(foe);
                }
                Encounter::Event(event) => {
                    let spec = event.spec();
                    let bold = spec.bold.iter().flat_map(|choice| choice.outcomes);
                    for effect in bold.flat_map(|outcome| outcome.effects) {
                        match effect {
                            Effect::Fight(EventFoe::Kind(foe)) => assert!(is_gentle(*foe)),
                            Effect::Fight(EventFoe::Local) => {
                                assert!(locals(&world, at).into_iter().all(is_gentle));
                            }
                            _ => {}
                        }
                    }
                }
                Encounter::Still => {}
                Encounter::OldSignal => panic!("the source at {at:?}"),
            }
        }
    }
    for foe in FoeId::ALL.into_iter().filter(|foe| is_gentle(*foe)) {
        assert!(met.contains(&foe), "{foe:?} is never met");
    }
}
