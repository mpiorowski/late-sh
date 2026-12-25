use super::expedition::{
    BadGround, Bases, Chart, Flight, Fuel, Hours, Loadout, Misfit, OUTPOST_COST, Outcome, Outpost,
    Plan, Reach, Refusal, RollSeed, Salvage, ShipPoints, Sky, Survey, check_ground, fuel_needed,
    plan, resolve,
};
use super::world::{
    Coord, Danger, Distance, HOME, HiddenSlot, Richness, SiteSlot, World, WorldSeed,
};

const LIT: Survey = Survey::Lit {
    one_found: false,
    two_found: false,
};

fn world() -> World {
    World::new(WorldSeed(7))
}

fn at(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

/// A ship just big enough for the split.
fn packed(fuel: u8, scanner: u8, hold: u8) -> Loadout {
    let ship = ShipPoints::new(fuel + scanner + hold).expect("a ship that size");
    Loadout::new(ship, fuel, scanner, hold).expect("it adds up")
}

/// The first sector on the map that is `wanted`.
fn somewhere(world: &World, wanted: impl Fn(Coord) -> bool) -> Coord {
    Coord::all()
        .find(|at| world.sector(*at).site(SiteSlot::Main).is_some() && wanted(*at))
        .expect("a world has one")
}

#[test]
fn a_loadout_spends_the_whole_ship_and_no_more() {
    let ship = ShipPoints::START;
    assert_eq!(
        Loadout::new(ship, 3, 1, 1),
        Err(Misfit::Unpacked { points: 1 })
    );
    assert_eq!(
        Loadout::new(ship, 3, 2, 3),
        Err(Misfit::Overpacked { points: 2 })
    );
    assert_eq!(
        Loadout::new(ship, 255, 255, 255),
        Err(Misfit::Overpacked { points: 759 })
    );
    let loadout = Loadout::new(ship, 3, 1, 2).expect("six points");
    assert_eq!(
        (loadout.fuel(), loadout.scanner(), loadout.hold()),
        (Fuel(3), 1, 2)
    );
    assert_eq!(ShipPoints::new(5), None);
    assert_eq!(ShipPoints::new(17), None);
}

#[test]
fn a_ship_grows_a_dearer_point_at_a_time_up_to_the_cap() {
    let mut ship = ShipPoints::START;
    let mut costs = Vec::new();
    while let Some(upgrade) = ship.upgrade() {
        assert_eq!(upgrade.to.get(), ship.get() + 1);
        costs.push(upgrade.cost.0);
        ship = upgrade.to;
    }
    assert_eq!(ship, ShipPoints::CAP);
    assert_eq!(costs, [6, 14, 22, 30, 38, 46, 54, 62, 70, 78]);
}

#[test]
fn a_trip_is_refused_home_past_the_wall_and_past_the_tank() {
    let (world, chart) = (world(), Chart::dark());
    let home_only = Bases::new(Vec::new());
    let go =
        |bases: &Bases, target, loadout, reach| plan(&world, &chart, bases, target, loadout, reach);

    assert_eq!(
        go(&home_only, HOME, packed(3, 0, 3), Reach::Deep),
        Err(Refusal::Home)
    );
    // The last sector this side of the wall, and the first beyond it.
    let (wall, beyond) = (at(46, 16), at(47, 16));
    assert_eq!(
        go(&home_only, beyond, packed(16, 0, 0), Reach::Near),
        Err(Refusal::BeyondTheWall)
    );
    assert!(go(&home_only, beyond, packed(16, 0, 0), Reach::Deep).is_ok());
    assert!(go(&home_only, wall, packed(14, 0, 0), Reach::Near).is_ok());
    assert_eq!(
        go(&home_only, wall, packed(13, 0, 0), Reach::Near),
        Err(Refusal::OutOfRange {
            distance: Distance(14),
            tank: Fuel(13)
        })
    );

    // An outpost brings it into a small ship's range.
    let outpost = at(43, 16);
    let bases = Bases::new(vec![at(20, 16), outpost]);
    let loadout = packed(3, 0, 3);
    assert_eq!(
        go(&bases, wall, loadout, Reach::Near),
        Ok(Plan {
            from: outpost,
            target: wall,
            distance: Distance(3),
            flight: Flight::Hop,
            sky: Sky::Dark {
                forecast: world.forecast(wall, 0),
                exact: false
            },
            loadout,
        })
    );
    // And its own sector is a trip like any other.
    assert_eq!(
        go(&bases, outpost, loadout, Reach::Near).map(|plan| (plan.from, plan.distance)),
        Ok((outpost, Distance(1)))
    );
}

#[test]
fn a_trip_takes_a_quarter_day_a_day_or_three_days() {
    let hours = |distance| Flight::over(Distance(distance)).hours();
    assert_eq!([hours(1), hours(3)], [Hours(6); 2]);
    assert_eq!([hours(4), hours(8)], [Hours(24); 2]);
    assert_eq!([hours(9), hours(30)], [Hours(72); 2]);
}

/// A storm costs four more than the distance. A point short turns back with
/// the sector still dark, and leaves its danger on the chart.
#[test]
fn a_ship_short_of_fuel_turns_back() {
    let world = world();
    let target = somewhere(&world, |at| world.sector(at).danger == Danger::Storm);
    let mut chart = Chart::dark();
    let fly = |fuel, survey| {
        resolve(
            &world,
            target,
            survey,
            packed(fuel, 0, 3),
            Distance(4),
            RollSeed(1),
        )
    };
    assert_eq!(fuel_needed(Distance(4), Danger::Storm), Fuel(8));

    let short = fly(7, Survey::Dark);
    assert_eq!(
        short,
        Outcome::TurnedBack {
            danger: Danger::Storm,
            short: Fuel(1)
        }
    );
    chart.record(target, short);
    assert_eq!(chart.survey(target), Survey::Scouted);
    assert_eq!(
        Sky::over(&world, &chart, target),
        Sky::Dark {
            forecast: Danger::Storm,
            exact: true
        }
    );
    assert_eq!(
        fly(7, chart.survey(target)),
        short,
        "scouted is not lit: the storm is still there"
    );

    let there = fly(8, chart.survey(target));
    assert!(
        matches!(there, Outcome::Found { hidden: None, .. }),
        "{there:?}"
    );
    chart.record(target, there);
    assert_eq!(chart.survey(target), LIT);
    assert!(
        !matches!(fly(4, LIT), Outcome::TurnedBack { .. }),
        "a lit sector is safe"
    );
}

/// Two ships left for the same dark sector, packed alike: the first to land
/// finds the site and fills its hold, the second gets half of it.
#[test]
fn the_first_ship_to_land_is_the_finder() {
    let world = world();
    let target = somewhere(&world, |at| world.sector(at).richness == Richness::Rich);
    let mut chart = Chart::dark();
    let land = |chart: &Chart| {
        resolve(
            &world,
            target,
            chart.survey(target),
            packed(8, 0, 4),
            Distance(4),
            RollSeed(9),
        )
    };
    let first = land(&chart);
    let Outcome::Found {
        main,
        hidden: None,
        salvage,
    } = first
    else {
        panic!("{first:?}");
    };
    assert_eq!(world.sector(target).site(SiteSlot::Main), Some(main));

    chart.record(target, first);
    assert_eq!(
        land(&chart),
        Outcome::SalvageOnly {
            salvage: Salvage(salvage.0.div_ceil(2))
        }
    );
}

/// A hidden site is never found without a scanner, sooner or later with one,
/// one a trip and in order: the first beside the main site on the way into
/// the dark, then one at a time, and never more than there are.
#[test]
fn a_hidden_site_needs_the_scanner() {
    const MAIN: SiteSlot = SiteSlot::Main;
    const ONE: SiteSlot = SiteSlot::Hidden(HiddenSlot::One);
    const TWO: SiteSlot = SiteSlot::Hidden(HiddenSlot::Two);
    let world = world();
    let target = somewhere(&world, |at| world.sector(at).site(TWO).is_some());
    // Everything two hundred trips came home with, each kind once.
    let finds = |survey, loadout: Loadout| -> Vec<Vec<SiteSlot>> {
        let mut finds: Vec<Vec<SiteSlot>> = (0..200)
            .map(|roll| {
                let outcome = resolve(&world, target, survey, loadout, Distance(2), RollSeed(roll));
                for (slot, site) in outcome.finds() {
                    assert_eq!(world.sector(target).site(slot), Some(site));
                }
                outcome.finds().iter().map(|(slot, _)| *slot).collect()
            })
            .collect();
        finds.sort();
        finds.dedup();
        finds
    };
    let one = Survey::Lit {
        one_found: true,
        two_found: false,
    };
    let both = Survey::Lit {
        one_found: true,
        two_found: true,
    };
    let (blind, scanning) = (packed(6, 0, 4), packed(6, 4, 0));
    assert_eq!(finds(Survey::Dark, blind), [vec![MAIN]]);
    assert_eq!(finds(Survey::Dark, scanning), [vec![MAIN], vec![MAIN, ONE]]);
    assert_eq!(finds(LIT, blind), [vec![]]);
    assert_eq!(finds(LIT, scanning), [vec![], vec![ONE]]);
    assert_eq!(finds(one, scanning), [vec![], vec![TWO]]);
    assert_eq!(finds(both, scanning), [vec![]]);
}

/// Both finds of one trip go on the chart.
#[test]
fn a_trip_that_found_two_sites_charts_both() {
    let world = world();
    let target = somewhere(&world, |at| {
        world
            .sector(at)
            .site(SiteSlot::Hidden(HiddenSlot::One))
            .is_some()
    });
    let outcome = (0..200)
        .map(|roll| {
            resolve(
                &world,
                target,
                Survey::Dark,
                packed(6, 4, 0),
                Distance(2),
                RollSeed(roll),
            )
        })
        .find(|outcome| outcome.finds().len() == 2)
        .expect("a scanner that size sees it within two hundred trips");
    let mut chart = Chart::dark();
    chart.record(target, outcome);
    assert_eq!(
        chart.survey(target),
        Survey::Lit {
            one_found: true,
            two_found: false
        }
    );
}

#[test]
fn an_outpost_stands_on_lit_ground_away_from_other_bases() {
    let mut chart = Chart::dark();
    let bases = Bases::new(vec![at(40, 16)]);
    let check = |chart: &Chart, rising: &[Coord], at| check_ground(chart, &bases, rising, at);
    let ground = at(45, 16);

    assert_eq!(check(&chart, &[], ground), Err(BadGround::Dark));
    chart.scout(ground);
    assert_eq!(check(&chart, &[], ground), Err(BadGround::Dark));
    chart.light(ground);
    assert_eq!(check(&chart, &[], ground), Ok(()));
    assert_eq!(
        check(&chart, &[at(45, 20)], ground),
        Err(BadGround::TooClose { to: at(45, 20) }),
        "one being built keeps its distance too"
    );
    assert_eq!(
        check(&chart, &[], HOME),
        Err(BadGround::TooClose { to: HOME })
    );
}

/// The house builds it together, and nobody pays past its cost.
#[test]
fn an_outpost_takes_only_what_it_needs() {
    let first = Outpost::with(Salvage(0)).deliver(Salvage(OUTPOST_COST.0 - 1));
    assert_eq!(first.taken, Salvage(OUTPOST_COST.0 - 1));
    assert!(!first.outpost.is_standing());

    let last = first.outpost.deliver(Salvage(10));
    assert_eq!(last.taken, Salvage(1));
    assert!(last.outpost.is_standing());
    assert_eq!(last.outpost.paid(), OUTPOST_COST);
}
