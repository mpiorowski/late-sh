use super::expedition::Reach;
use super::sim::{Aim, Crew, Dusk, Margin, Packing, Spare, first_day, play, sectors, wall_on};
use super::world::{Distance, WorldSeed};

/// Worlds a lone player is measured on: enough for a stable median.
const LONE_WORLDS: u64 = 25;

fn lone() -> Crew {
    Crew {
        packings: vec![Packing::SENSIBLE],
        aim: Aim::Outward,
        reach: Reach::Near,
    }
}

/// Thirty sensible players.
fn house(reach: Reach) -> Crew {
    Crew {
        packings: vec![Packing::SENSIBLE; 30],
        aim: Aim::Anywhere,
        reach,
    }
}

fn lone_runs(days: u32) -> Vec<Vec<Dusk>> {
    (0..LONE_WORLDS)
        .map(|seed| play(lone(), WorldSeed(seed), days))
        .collect()
}

/// The share of trips into the dark that turned back, in a hundred.
fn turned_back(ends: &[Dusk]) -> f64 {
    let turned: u32 = ends.iter().map(|dusk| dusk.turned_back).sum();
    let trips: u32 = ends.iter().map(|dusk| dusk.dark_trips).sum();
    100.0 * f64::from(turned) / f64::from(trips)
}

/// The target: a player on their own, one ship a day, stands at the wall in
/// about two weeks.
#[test]
fn a_lone_player_reaches_the_wall_in_about_two_weeks() {
    let mut days: Vec<u32> = lone_runs(25)
        .iter()
        .map(|run| wall_on(run).unwrap_or(u32::MAX))
        .collect();
    days.sort_unstable();
    let median = days[days.len() / 2];
    assert!(
        (10..=18).contains(&median),
        "the wall on day {median}, target 10 to 18: {days:?}"
    );
}

/// Packed for what the forecast asks, a ship into the dark turns back less than one time in five: alone at the edge of the light, where
/// forecasts are worst, and in a house.
#[test]
fn a_sensibly_packed_ship_seldom_turns_back() {
    let lone: Vec<Dusk> = lone_runs(20).iter().map(|run| run[19].clone()).collect();
    let house = play(house(Reach::Near), WorldSeed(1), 20)[19].clone();
    for (who, share) in [
        ("lone", turned_back(&lone)),
        ("house", turned_back(&[house])),
    ] {
        assert!(
            (1.0..20.0).contains(&share),
            "a {who} ship turns back {share:.1}% of the time"
        );
    }
}

/// The target: after two weeks a house has around half of the near map, and it lasts them about a month.
#[test]
fn the_near_map_lasts_a_house_about_a_month() {
    let near = sectors(Reach::Near);
    for seed in 0..3 {
        let days = play(house(Reach::Near), WorldSeed(seed), 40);
        let fortnight = 100 * days[13].near_lit / near;
        assert!(
            (35..=55).contains(&fortnight),
            "world {seed}: {fortnight}% of the near map lit after two weeks"
        );
        let done = first_day(&days, |dusk| dusk.near_lit * 100 >= near * 95);
        assert!(
            done.is_some_and(|day| (24..=35).contains(&day)),
            "world {seed}: the near map is all but lit on day {done:?}"
        );
    }
}

/// The target: with the wall open the whole map lasts them about three
/// months.
#[test]
fn the_whole_map_lasts_a_house_about_three_months() {
    let all = sectors(Reach::Near) + sectors(Reach::Deep);
    let days = play(house(Reach::Deep), WorldSeed(1), 110);
    let done = first_day(&days, |dusk| {
        (dusk.near_lit + dusk.deep_lit) * 100 >= all * 99
    });
    assert!(
        done.is_some_and(|day| (70..=100).contains(&day)),
        "the whole map is all but lit on day {done:?}"
    );
}

/// A packing that is all one thing, or leaves one thing out.
const LOPSIDED: [(&str, Packing); 4] = [
    (
        "no fuel to spare",
        Packing {
            margin: Margin::Bare,
            ..Packing::SENSIBLE
        },
    ),
    (
        "fuel enough to never turn back",
        Packing {
            margin: Margin::Safe,
            ..Packing::SENSIBLE
        },
    ),
    (
        "no scanner",
        Packing {
            spare: Spare::Hold,
            ..Packing::SENSIBLE
        },
    ),
    (
        "no hold",
        Packing {
            spare: Spare::Scanner,
            ..Packing::SENSIBLE
        },
    ),
];

/// Fuel, scanner, and hold are all worth packing. Measured in sites found in
/// a month, a house where everybody leaves one of them out finds clearly
/// fewer, and one that never risks a turn back gains nothing by it.
#[test]
fn a_house_needs_fuel_scanner_and_hold() {
    let found = |packing| -> u32 {
        (0..2)
            .map(|seed| {
                let crew = Crew {
                    packings: vec![packing; 30],
                    ..house(Reach::Deep)
                };
                play(crew, WorldSeed(seed), 30)[29]
                    .found
                    .iter()
                    .sum::<u32>()
            })
            .sum()
    };
    let sensible = found(Packing::SENSIBLE);
    let shares = LOPSIDED.map(|(name, packing)| (name, 100 * found(packing) / sensible));
    for ((name, share), most) in shares.into_iter().zip([75, 102, 94, 50]) {
        assert!(
            share <= most,
            "a house packing {name} finds {share}% of a sensible one's sites: {shares:?}"
        );
    }
}

/// Nor is there a trick for one player to ride on the others: in a house of
/// sensible players, whoever packs lopsided finds at most a tenth more than
/// they do.
#[test]
fn no_lopsided_loadout_beats_a_mixed_one() {
    const WORLDS: u64 = 8;
    const EACH: usize = 3;
    let mut packings = vec![Packing::SENSIBLE; 30 - EACH * LOPSIDED.len()];
    let sensible = packings.len();
    for (_, packing) in LOPSIDED {
        packings.extend([packing; EACH]);
    }
    let mut found = vec![0; packings.len()];
    for seed in 0..WORLDS {
        let crew = Crew {
            packings: packings.clone(),
            ..house(Reach::Deep)
        };
        for (total, sites) in found
            .iter_mut()
            .zip(&play(crew, WorldSeed(seed), 30)[29].found)
        {
            *total += sites;
        }
    }
    let each = |found: &[u32]| f64::from(found.iter().sum::<u32>()) / found.len() as f64;
    let mixed = each(&found[..sensible]);
    let shares: Vec<(&str, f64)> = LOPSIDED
        .iter()
        .zip(found[sensible..].chunks(EACH))
        .map(|((name, _), found)| (*name, 100.0 * each(found) / mixed))
        .collect();
    assert!(
        shares.iter().all(|(_, share)| *share <= 110.0),
        "sites found next to a sensible player's 100: {shares:.0?}"
    );
}

/// One lone player's first three weeks, as they ended. The bands above hold
/// the medians; this holds one run, so a change that shifts it inside a band
/// still shows up as a diff to read.
#[test]
fn one_lone_run_holds_still() {
    let days = play(lone(), WorldSeed(1), 21);
    assert_eq!(wall_on(&days), Some(11));
    assert_eq!(
        days[20],
        Dusk {
            near_lit: 18,
            deep_lit: 0,
            farthest: Distance(14),
            outposts: 4,
            points: 12,
            dark_trips: 20,
            turned_back: 2,
            found: vec![17],
            hidden_found: 0,
        }
    );
}
