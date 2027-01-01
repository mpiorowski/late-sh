use super::chronicle::{Dark, Day, Fought, Out};
use super::house::House;
use super::roster::house;
use super::stations::{is_over, section};
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::fight::model::FightEnd;
use crate::app::atlas::fight::pilots::Hand;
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
        hand: Hand::Timing,
        design: HullId::Barge,
        is_built_up: false,
        out: Out::Source,
        foe: voice.foe(),
        stakes: Stakes::Voice { voice },
        end: FightEnd::Left,
        expected: None,
        looked: Some(40),
        hull: 90,
        hull_cost: 60,
        rack: None,
        foe_hull: 70,
        crew_lost: 0,
        beats: 601,
    };
    let won = Fought {
        design: HullId::Knife,
        is_built_up: true,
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
            "the click barge hammer, stutter 1 0 0% - 40% 1 90% - 70%",
            "the click knife hammer, patient knock 1 1 100% 55% 40% 0 90% - -",
        ]
    );
}

/// By the hand and the state of the ship on the day of the fight, by captain, and
/// with how often somebody left a voice alone and the house stopped waiting for it.
#[test]
fn the_fights_with_the_voices_are_told_by_who_had_them() {
    let seats = house("2x daily:aim").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    let voice = VoiceId::Hum;
    let fought = |by: usize, is_built_up: bool, end: FightEnd, expected: Option<u32>| Fought {
        day: Day(1),
        by,
        hand: Hand::Aim,
        design: HullId::Barge,
        is_built_up,
        out: Out::Source,
        foe: voice.foe(),
        stakes: Stakes::Voice { voice },
        end,
        expected,
        looked: Some(50),
        hull: 100,
        hull_cost: 60,
        rack: None,
        foe_hull: 0,
        crew_lost: 0,
        beats: 300,
    };
    let hunt = Fought {
        stakes: Stakes::Hunt,
        ..fought(1, true, FightEnd::Won, None)
    };
    house.told.fights = vec![
        fought(0, false, FightEnd::Left, None),
        fought(1, true, FightEnd::Won, Some(60)),
        fought(1, true, FightEnd::Left, Some(70)),
        fought(1, true, FightEnd::Won, None),
        hunt,
    ];
    let click = VoiceId::Click;
    house.told.given_up = vec![(Day(1), 0, click), (Day(2), 0, click), (Day(2), 1, click)];
    house.told.moved_on = vec![(Day(9), click)];
    let told = section(&house.told);
    let told: Vec<String> = told
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let after = |head: &str| {
        let at = told.iter().position(|line| line.starts_with(head));
        &told[at.expect("it has a table") + 1..][..2]
    };
    assert_eq!(
        after("hand at a voice"),
        [
            "aims finished 3 2 66% 2 1 1 3 2 2",
            "aims still building 1 0 0% 0 0 0 1 0 1"
        ]
    );
    assert_eq!(after("captain at a voice"), ["Bo 3 2 66%", "Ada 1 0 0%"]);
    for said in ["the click 3 days by 2 captains", "the click 1 times"] {
        assert!(told.iter().any(|line| line.contains(said)), "{told:?}");
    }
}

/// One dry rack shows among full ones.
#[test]
fn how_full_the_racks_were_is_told() {
    let seats = house("daily:timing").expect("it is a house");
    let mut house = House::open(seats, WorldSeed(1), Dark::Falls);
    let voice = VoiceId::Click;
    let mut told = |racks: &[u32]| {
        let fights = racks.iter().map(|rack| Fought {
            day: Day(1),
            by: 0,
            hand: Hand::Timing,
            design: HullId::Barge,
            is_built_up: true,
            out: Out::Source,
            foe: voice.foe(),
            stakes: Stakes::Voice { voice },
            end: FightEnd::Left,
            expected: None,
            looked: None,
            hull: 100,
            hull_cost: 60,
            rack: Some(*rack),
            foe_hull: 70,
            crew_lost: 0,
            beats: 601,
        });
        house.told.fights = fights.collect();
        let needle = Item::Gun(GunId::Needle);
        house.told.carried = (0..racks.len()).map(|fight| (fight, needle)).collect();
        let told = section(&house.told);
        let row = told.lines().find(|line| line.contains("needle"));
        let row = row.expect("the guns have a row");
        row.split_whitespace().skip(9).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(told(&[100, 100]), "2 100% 100% 70%");
    assert_eq!(told(&[100, 25, 100]), "3 100% 100%, least 25% 70%");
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
