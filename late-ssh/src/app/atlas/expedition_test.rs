use super::expedition::{BadGround, Bases, Chart, Flight, Hours, check_ground};
use super::world::{Coord, Distance, HOME};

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
