use super::chronicle::{Dark, Day, Fought, Out};
use super::house::House;
use super::roster::house;
use super::stations::{is_over, section};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::voyage::model::Stakes;
use crate::app::atlas::world::WorldSeed;

#[test]
fn two_in_three_is_not_over_two_in_three() {
    assert!(!is_over(0, 0));
    assert!(!is_over(2, 3));
    assert!(is_over(67, 100));
}

/// An answer counts where it was aboard, and the hull and the guns are told as
/// they were flown, whatever they fly now and whatever lay in the locker, beside
/// what the trials had said of them.
#[test]
fn a_voice_is_told_by_what_was_aboard() {
    let seats = house("daily:timing").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.day = Day(1);
    house.join();
    let knock = Item::Gun(GunId::PatientKnock);
    house.players[0].captain.locker.push(knock);
    let voice = VoiceId::Click;
    let left = Fought {
        day: Day(1),
        by: 0,
        design: HullId::Barge,
        out: Out::Source,
        foe: voice.foe(),
        stakes: Stakes::Voice { voice },
        end: FightEnd::Left,
        expected: None,
        hull: 90,
        hull_cost: 60,
        foe_hull: 70,
        crew_lost: 0,
        beats: 601,
    };
    let won = Fought {
        design: HullId::Knife,
        end: FightEnd::Won,
        expected: Some(55),
        foe_hull: 0,
        ..left
    };
    house.told.fights = vec![left, won];
    let hammer = Item::Gun(GunId::Hammer);
    let stutter = Item::Gun(GunId::Stutter);
    let ear = Item::Part(PartId::LongEar);
    house.told.carried = vec![(0, stutter), (0, hammer), (0, ear), (1, knock), (1, hammer)];
    let told = section(&house.told);
    let rows = |start: &str| -> Vec<String> {
        let told = told.lines().map(str::trim_start);
        told.filter(|line| line.starts_with(start))
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    };
    assert_eq!(rows("barge"), ["barge 1 0 0% 1 0 0% 0 0 -"]);
    assert_eq!(rows("knife"), ["knife 1 1 100% 0 0 - 1 1 100%"]);
    assert_eq!(
        rows("the click"),
        [
            "the click patient knock 2 1 50% 1 0 0% 1 1 100% no fix",
            "the click 0 0 0 0",
            "the click barge hammer, stutter 1 0 0% - 1 90% 70%",
            "the click knife hammer, patient knock 1 1 100% 55% 0 90% -",
        ]
    );
}

#[test]
fn a_voice_is_told_with_the_days_it_took_from_the_fix() {
    let seats = house("daily:timing").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    house.now = Day(3).noon();
    let fix = line(&house, Deed::FixMade);
    house.now = Day(5).noon();
    let voice = VoiceId::Click;
    let silenced = line(&house, Deed::VoiceSilenced { voice });
    house.told.log = vec![fix, silenced];
    let told = section(&house.told);
    let took = |voice: &str| {
        let row = told.lines().find(|line| line.trim().starts_with(voice));
        let row = row.expect("every voice has a row");
        row.split_whitespace().last().map(str::to_string)
    };
    assert_eq!(took("the click").as_deref(), Some("2"));
    assert_eq!(took("the hum").as_deref(), Some("never"));
}

fn line(house: &House, deed: Deed) -> (Day, LogLine) {
    let line = LogLine {
        at: house.now,
        captain: None,
        deed,
    };
    (house.day, line)
}
