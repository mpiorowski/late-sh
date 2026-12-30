use super::expedition::{
    BadGround, Bases, Chart, Falls, Flight, Hours, Light, Survey, check_ground,
};
use super::world::{Coord, Distance, HOME, HiddenSlot, SiteSlot};

fn at(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

#[test]
fn a_trip_takes_a_quarter_day_a_day_or_three_days() {
    let hours = |distance| Flight::over(Distance(distance)).hours();
    assert_eq!([hours(1), hours(3)], [Hours(6); 2]);
    assert_eq!([hours(4), hours(8)], [Hours(24); 2]);
    assert_eq!([hours(9), hours(30)], [Hours(72); 2]);
}

/// The way back of a trip flown by hand is one way: a night at most from
/// where a day's trip goes, and a day from anywhere.
#[test]
fn the_autopilot_is_home_within_a_day_from_anywhere() {
    let hours = |distance| Flight::over(Distance(distance)).hours_home();
    assert_eq!([hours(1), hours(3)], [Hours(6); 2]);
    assert_eq!([hours(4), hours(8)], [Hours(12); 2]);
    assert_eq!([hours(9), hours(30)], [Hours(24); 2]);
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

/// Lit, dim, taken and lit again: what was found there stays found, and how
/// often it fell is not forgotten.
#[test]
fn a_sector_the_dark_took_keeps_its_finds() {
    let here = at(40, 16);
    let mut chart = Chart::dark();
    let one = SiteSlot::Hidden(HiddenSlot::One);
    let two = SiteSlot::Hidden(HiddenSlot::Two);
    chart.dim(here);
    chart.take(here);
    assert_eq!(
        chart.survey(here),
        Survey::Dark,
        "there is no light to take"
    );

    chart.find(here, one);
    let lit = |light, fell, two_found| Survey::Lit {
        light,
        fell: Falls::new(fell),
        one_found: true,
        two_found,
    };
    assert_eq!(chart.survey(here), lit(Light::Steady, 0, false));
    chart.dim(here);
    assert_eq!(chart.survey(here), lit(Light::Dim, 0, false));
    assert!(chart.is_lit(here) && chart.is_dim(here));
    chart.find(here, two);
    assert_eq!(
        chart.survey(here),
        lit(Light::Dim, 0, true),
        "a find is no hold"
    );
    chart.light(here);
    assert_eq!(chart.survey(here), lit(Light::Steady, 0, true));

    for fell in 1..=2 {
        chart.take(here);
        let taken = Survey::Taken {
            fell: Falls::new(fell).expect("it fell"),
            one_found: true,
            two_found: true,
        };
        assert_eq!(chart.survey(here), taken);
        assert!(!chart.is_lit(here) && !chart.is_dim(here));
        chart.scout(here);
        chart.find(here, one);
        assert_eq!(chart.survey(here), taken);
        chart.light(here);
        assert_eq!(chart.survey(here), lit(Light::Steady, fell, true));
    }
}
