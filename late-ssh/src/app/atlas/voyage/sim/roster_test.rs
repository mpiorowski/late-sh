use super::chronicle::Day;
use super::roster::{Days, Habit, Seat, house};
use crate::app::atlas::fight::pilots::Hand;

fn helm(days: Days, hand: Hand) -> Habit {
    Habit::Helm { days, hand }
}

#[test]
fn a_house_is_written_as_a_list() {
    let seat = |habit, joins| Seat {
        habit,
        joins: Day(joins),
        leaves: None,
    };
    let aim = helm(Days::Every, Hand::Aim);
    let seats = vec![
        seat(aim, 1),
        seat(aim, 1),
        seat(Habit::Sends, 1),
        seat(helm(Days::Few, Hand::Careless), 21),
    ];
    assert_eq!(house("2x daily:aim, few:careless@21, sends"), Ok(seats));
}

#[test]
fn a_house_that_is_none_says_why() {
    for (written, says) in [
        (
            "daily",
            "\"daily\" is no captain: write days:hand, or sends",
        ),
        (
            "daily:brave",
            "\"brave\" is not careless, autopilot, aim or timing",
        ),
        ("0x sends", "\"0\" is not a number from 1 up"),
        ("sends@3", "somebody has to be there on day 1"),
        (
            "sends, daily:aim@10-5",
            "\"daily:aim@10-5\" stops before the day they join",
        ),
    ] {
        assert_eq!(house(written), Err(says.to_string()));
    }
}

#[test]
fn a_captain_can_stop() {
    let seats = house("daily:aim, daily:aim@3-5").expect("it is a house");
    let days: Vec<u32> = (1..=9)
        .filter(|day| seats[1].plays_on(1, Day(*day)))
        .collect();
    assert_eq!(days, [3, 4, 5]);
}

/// Day 1 is a Monday.
#[test]
fn everybody_plays_on_their_own_days() {
    let days = |habit, place| -> Vec<u32> {
        let seat = Seat {
            habit,
            joins: Day(1),
            leaves: None,
        };
        (1..=14)
            .filter(|day| seat.plays_on(place, Day(*day)))
            .collect()
    };
    let hand = Hand::Aim;
    assert_eq!(days(helm(Days::Weekends, hand), 0), [6, 7, 13, 14]);
    assert_eq!(days(helm(Days::Few, hand), 0), [1, 3, 6, 8, 10, 13]);
    assert_eq!(days(helm(Days::Few, hand), 1), [2, 5, 7, 9, 12, 14]);
    assert_eq!(days(helm(Days::FirstWeek, hand), 0), [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(days(Habit::Sends, 0).len(), 14);
}
