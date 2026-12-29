//! What a captain reads, a page at a time. `gallery.txt` holds whole pages
//! as text, to be judged by eye.

use chrono::Duration;
use uuid::Uuid;

use super::dock::{self, Thing};
use super::input::Reply;
use super::scenes_test::{
    DOWN, ENTER, IDA, LARGE, ME, SMALL, Stage, TOMEK, a_busy_house, ago, at_the_end, by_a_hunt,
    by_a_nest, by_the_signal, command, dark_with, fitting_on_a_trip, in_an_event, is_nest, now,
    picking_a_voice, spot,
};
use super::state::{Ask, choices, tabs};
use super::words;
use crate::app::atlas::base::model::{DockOrder, Good, WareSlot};
use crate::app::atlas::base::store;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Chart, RollSeed, Salvage};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{FightEnd, FightSetup};
use crate::app::atlas::house::model::{Deed, LogLine};
use crate::app::atlas::records::FindRecord;
use crate::app::atlas::service::command::{CaptainAnswer, CaptainCommand, CaptainDone};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{ExpeditionId, HullPoints};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{
    Cargo, Encounter, Expedition, ExpeditionEnd, ExpeditionReport, Facing, HelmOrder, SharedFight,
    Situation, Stakes, Told, VoyageEnd,
};
use crate::app::atlas::world::{Coord, HOME, SiteSlot};
use crate::app::input::ParsedInput;

const GALLERY: &str = include_str!("gallery.txt");

/// A captain with something to choose between at the dock.
fn well_stocked() -> Stage {
    let mut stage = a_busy_house();
    let captain = &mut stage.captain;
    captain.bank = Salvage(64);
    captain.locker = vec![
        Item::Gun(GunId::ALL[2]),
        Item::Part(PartId::ALL[0]),
        Item::Part(PartId::ALL[1]),
    ];
    captain.designs.push(HullId::Lantern);
    captain.ship.hull.0 = 22;
    captain.ship.tank.0 = 4;
    captain.ship.crew[0].health.0 = 40;
    stage
}

/// Won against the nest they were looking at.
fn a_fight_won() -> Stage {
    let mut stage = by_a_nest();
    let nest = stage.pages.cursor(&stage.scene());
    let Encounter::Nest(foe) = encounter::holds(&stage.house.map.world, nest).encounter else {
        panic!("a nest");
    };
    fight_over(&mut stage, nest, foe, Stakes::Nest, WON);
    stage
}

/// Won against the hunt they were looking at.
fn a_hunt_won() -> Stage {
    let mut stage = by_a_hunt();
    let at = stage.pages.cursor(&stage.scene());
    let foe = stage.scene().hunt(at).expect("a hunt").foe;
    fight_over(&mut stage, at, foe, Stakes::Hunt, WON);
    stage
}

/// How a fight ends, and what it leaves of the hull.
const WON: (FightEnd, u16) = (FightEnd::Won, 13);

fn fight_over(
    stage: &mut Stage,
    at: Coord,
    foe: FoeId,
    stakes: Stakes,
    (end, hull): (FightEnd, u16),
) {
    let fight = engine::start(&FightSetup {
        ship: stage.captain.ship.clone(),
        foe,
        condition: None,
        luck: RollSeed(4),
    });
    let voyage = stage.voyage();
    voyage.at = at;
    voyage.now = Situation::Fight {
        fight: Box::new(fight.clone()),
        stakes,
    };
    let before = stage.captain.clone();
    let mut fight = fight;
    fight.end = Some(end);
    fight.captain.hull.0 = hull;
    fight.captain.people[0].health.0 = 35;
    if end == FightEnd::CrewLost {
        fight.captain.people.clear();
        fight.captain.lost = before.ship.crew.iter().map(|hand| hand.id).collect();
    }
    let clock = stage.scene().clock;
    let done = flight::fight_over(&mut stage.captain, ME, &stage.house.map, &fight, clock)
        .expect("a fight that is over");
    if stakes == Stakes::Nest && end == FightEnd::Won {
        stage.light(at, ME);
    }
    stage.answer(done.told, &before);
}

fn an_expedition(end: ExpeditionEnd, target: Coord, brought: Cargo) -> ExpeditionReport {
    ExpeditionReport {
        flown: Expedition {
            id: ExpeditionId(Uuid::from_u128(70)),
            from: HOME,
            target,
            luck: RollSeed(1),
            left_at: ago(9),
            lands_at: ago(3),
        },
        end,
        brought,
        finds: Vec::new(),
    }
}

fn a_report() -> Stage {
    let mut stage = a_busy_house();
    let (nest, _) = dark_with(&stage, is_nest);
    let Encounter::Nest(foe) = encounter::holds(&stage.house.map.world, nest).encounter else {
        panic!("a nest");
    };
    stage.map().chart.scout(nest);
    stage.captain.ship.hull.0 = 9;
    stage.captain.ship.crew[0].health.0 = 30;
    let report = an_expedition(ExpeditionEnd::TurnedBack { foe }, nest, Cargo::EMPTY);
    let before = stage.captain.clone();
    let mut pages = std::mem::take(&mut stage.pages);
    pages.answered(
        &CaptainAnswer::Done(CaptainDone::ReportRead(Box::new(report))),
        &before,
        &stage.scene(),
    );
    stage.pages = pages;
    stage
}

/// Docked with a full hold.
fn a_trip_banked() -> Stage {
    let mut stage = by_a_nest();
    stage.voyage().at = HOME;
    stage.voyage().lit = vec![spot(4, 1), spot(5, 1)];
    let before = stage.captain.clone();
    let told = stage.order(HelmOrder::Dock).told;
    stage.answer(told, &before);
    stage
}

fn wrecked() -> Stage {
    lost(FightEnd::HullLost, by_a_nest())
}

/// Lost against the nest they were looking at, by the rules: towed in, with
/// what was in the hold left there.
fn lost(end: FightEnd, mut stage: Stage) -> Stage {
    let nest = stage.pages.cursor(&stage.scene());
    let Encounter::Nest(foe) = encounter::holds(&stage.house.map.world, nest).encounter else {
        panic!("a nest");
    };
    let wreck = &mut stage.map().wrecks[0];
    wreck.owner = Some(ME);
    wreck.wreck.at = nest;
    fight_over(&mut stage, nest, foe, Stakes::Nest, (end, 0));
    stage
}

fn at_the_siege() -> Stage {
    let mut stage = a_busy_house();
    stage.turn_to("House");
    stage.pick("Siege of");
    stage
}

fn naming() -> Stage {
    let mut stage = a_fight_won();
    stage.press(ENTER);
    stage
}

fn gallery() -> String {
    let mut plain = String::new();
    let mut frame = |title: &str, size, stage: &Stage| {
        plain.push_str(&format!("{title}\n"));
        for line in stage.read(size).lines() {
            plain.push_str(&format!("|{line}\n"));
        }
        plain.push('\n');
    };
    let on = |mut stage: Stage, page: &str, row: &str| {
        stage.turn_to(page);
        stage.pick(row);
        stage
    };
    let ship = well_stocked();
    frame("the dock, 120 by 36", LARGE, &ship);
    let shields = on(well_stocked(), "Ship", "shields");
    frame("the dock, about to build, 80 by 24", SMALL, &shields);
    let fitting = on(well_stocked(), "Fitting", GunId::ALL[2].spec().name);
    frame("fitting, a gun in the locker, 120 by 36", LARGE, &fitting);
    frame("the same, 80 by 24", SMALL, &fitting);
    let hull = on(well_stocked(), "Ship", "lantern");
    frame("another hull, 120 by 36", LARGE, &hull);
    let mut hunt = well_stocked();
    hunt.pick(" pays ");
    frame("the hunts of the day, 120 by 36", LARGE, &hunt);
    frame("the same, 80 by 24", SMALL, &hunt);
    let mut store = well_stocked();
    store.turn_to("Store");
    frame("the store, 120 by 36", LARGE, &store);
    let crew = on(well_stocked(), "Crew", "free berth");
    frame("the crew, 80 by 24", SMALL, &crew);
    let nest = by_a_nest();
    frame("out beside a scouted nest, 120 by 36", LARGE, &nest);
    frame("the same, 80 by 24", SMALL, &nest);
    let hunt = by_a_hunt();
    frame("out beside a hunt, 120 by 36", LARGE, &hunt);
    frame("the same, 80 by 24", SMALL, &hunt);
    let trip = fitting_on_a_trip();
    frame("fitting on a trip, 120 by 36", LARGE, &trip);
    frame("the same, 80 by 24", SMALL, &trip);
    let event = in_an_event();
    frame(
        "an event, one choice out of reach, 120 by 36",
        LARGE,
        &event,
    );
    frame("the same, 80 by 24", SMALL, &event);
    frame("a fight won, 80 by 24", SMALL, &a_fight_won());
    frame("a hunt won, 80 by 24", SMALL, &a_hunt_won());
    frame("naming what was there, 120 by 36", LARGE, &naming());
    frame("a trip banked, 80 by 24", SMALL, &a_trip_banked());
    frame("wrecked, 80 by 24", SMALL, &wrecked());
    frame("what an expedition did, 80 by 24", SMALL, &a_report());
    frame("a siege, 120 by 36", LARGE, &at_the_siege());
    let mut dock = a_busy_house();
    dock.turn_to("Chart");
    for _ in 0..4 {
        dock.press(ParsedInput::Arrow(b'A'));
    }
    frame("the chart from the dock, 80 by 24", SMALL, &dock);
    let outpost = on(a_busy_house(), "House", "Outpost");
    frame("an outpost, 80 by 24", SMALL, &outpost);
    let mut log = a_busy_house();
    log.turn_to("Log");
    frame("the log, 80 by 24", SMALL, &log);
    frame("the Old Signal, found, 120 by 36", LARGE, &by_the_signal());
    frame("which voice, 80 by 24", SMALL, &picking_a_voice());
    frame("the last page, 80 by 24", SMALL, &at_the_end());
    plain
}

/// A beaten captain is told what is true of their ship now, not what was
/// true this morning.
#[test]
fn a_loss_says_what_the_ship_is_now_and_what_a_repair_costs() {
    let stage = wrecked();
    let (hull, whole) = (
        stage.captain.ship.hull.0,
        stage.captain.ship.design.spec().hull.0,
    );
    assert!(hull > 0);
    let page = boxed(&stage.read(LARGE));
    let patched = format!("patched to {hull} of {whole}, and it can fly as it is.");
    assert!(page.contains(&patched), "{page}");
    assert!(page.contains("A full repair is free today."), "{page}");
    assert!(!page.contains("off the hull"), "{page}");

    let mut before = by_a_nest();
    before.captain.today.free_repair_used = true;
    let stage = lost(FightEnd::HullLost, before);
    let price = stage.scene().price(DockOrder::Repair).expect("a price").0;
    assert!(price > 0);
    let page = boxed(&stage.read(LARGE));
    let costs = format!("A full repair costs {price} salvage.");
    assert!(page.contains(&costs), "{page}");
    assert!(!page.contains("free"), "{page}");
}

/// A ship nobody is left on does not fly as it is, and says where hands are.
#[test]
fn a_loss_of_everybody_says_somebody_signs_on_for_nothing() {
    let mut before = by_a_nest();
    before.captain.ship.crew.truncate(1);
    let stage = lost(FightEnd::CrewLost, before);
    let page = boxed(&stage.read(LARGE));
    assert!(
        page.contains("At home somebody signs on for nothing"),
        "{page}"
    );
    let is_empty = stage.captain.ship.crew.is_empty();
    assert_eq!(page.contains("can fly as it is"), !is_empty, "{page}");
}

/// A free hand says why it is free, also one hired today already, and the
/// price is back once there are two.
#[test]
fn a_hand_for_nothing_says_why() {
    let mut stage = a_busy_house();
    let wares = store::stock(&stage.house.map, HOME, stage.scene().today())
        .expect("a store")
        .wares;
    let place = wares
        .iter()
        .position(|ware| matches!(ware.good, Good::Crew(_)))
        .expect("somebody at home");
    let Good::Crew(recruit) = &wares[place].good else {
        panic!("a recruit");
    };
    let name = recruit.name.0.clone();
    let slot = WareSlot(u8::try_from(place).expect("a short shelf"));
    let day = stage.scene().today();
    stage.captain.today.day = day;
    stage.captain.today.bought.push((HOME, slot));
    stage.captain.ship.crew.truncate(1);
    stage.turn_to("Store");
    stage.pick(&name);
    let page = stage.read(LARGE);
    assert!(row(&page, &name).contains("free"), "{page}");
    assert!(page.contains("fewer than two aboard"), "{page}");
    let mut stage = a_busy_house();
    stage.turn_to("Store");
    stage.pick(&name);
    let page = stage.read(LARGE);
    let price = format!("{} salvage", wares[place].price.0);
    assert!(row(&page, &name).contains(&price), "{page}");
    assert!(!page.contains("fewer than two aboard"), "{page}");
}

#[test]
fn the_last_two_of_a_crew_stay() {
    let mut stage = a_busy_house();
    assert_eq!(stage.captain.ship.crew.len(), 2);
    let name = stage.captain.ship.crew[0].name.0.clone();
    stage.turn_to("Crew");
    stage.pick(&name);
    stage.key('x');
    assert!(!stage.pages.is_reading());
    let page = stage.read(LARGE);
    assert!(page.contains("The last two of a crew stay"), "{page}");
}

/// The rows of a dock do not promise what the day has given already.
#[test]
fn a_repair_and_a_tank_say_whether_the_free_one_is_left() {
    let mut stage = well_stocked();
    stage.pick("Repair the hull");
    assert!(stage.read(LARGE).contains("A full repair is free today."));
    stage.captain.today.free_repair_used = true;
    stage.captain.today.free_tank_used = true;
    let page = stage.read(LARGE);
    assert!(page.contains("Today's free repair is used."), "{page}");
    stage.pick("Fill the tank");
    let page = stage.read(LARGE);
    assert!(page.contains("Today's free tank is used."), "{page}");
}

/// Whole pages, so a change to how one looks is seen by whoever makes it.
/// After a change that is meant to redraw them (new art or new numbers in
/// `content/` is one), read the new pages and paste them from the failure.
#[test]
fn the_gallery_is_unchanged() {
    let now = gallery();
    assert!(now == GALLERY, "the gallery changed, it is now:\n{now}");
}

#[test]
fn every_price_is_on_the_page_before_it_is_paid() {
    let stage = well_stocked();
    let page = stage.read(LARGE);
    assert!(
        row(&page, "Repair the hull").contains("free today"),
        "{page}"
    );
    assert!(row(&page, "Fill the tank").contains("free today"), "{page}");
    let mut stage = well_stocked();
    stage.captain.today.free_repair_used = true;
    let page = stage.read(LARGE);
    assert!(!row(&page, "Repair the hull").contains("free"), "{page}");
    assert!(
        row(&page, "Repair the hull")
            .chars()
            .any(|ch| ch.is_ascii_digit()),
        "{page}"
    );
}

#[test]
fn a_gun_in_the_locker_says_what_it_does_and_what_it_costs_the_ship() {
    let mut stage = well_stocked();
    let gun = GunId::ALL[2].spec();
    stage.turn_to("Fitting");
    stage.pick(gun.name);
    let page = stage.read(LARGE);
    assert!(
        page.contains(&format!("{} power, ready in", gun.power.0)),
        "{page}"
    );
    assert!(page.contains("Every gun slot is taken"), "{page}");
}

#[test]
fn a_level_the_reactor_cannot_feed_is_not_sold_as_a_gain() {
    let mut stage = well_stocked();
    stage.captain.ship.reactor = crate::app::atlas::expedition::ShipPoints::START;
    stage.pick("medbay");
    let page = stage.read(LARGE);
    assert!(page.contains("The reactor has nothing left"), "{page}");
}

/// A captain in a fight has no page to be on, whatever they had picked.
#[test]
fn there_is_no_page_in_a_fight() {
    let mut stage = by_a_nest();
    let nest = stage.pages.cursor(&stage.scene());
    stage.turn_to("Fitting");
    stage.order(HelmOrder::Jump { to: nest });
    assert_eq!(tabs(&stage.scene()), &[]);
    assert_eq!(stage.read(SMALL).trim(), "");
}

/// A page picked at the dock is not the page of a ship that left.
#[test]
fn launching_leaves_the_store_behind() {
    let mut stage = Stage::new();
    stage.turn_to("Store");
    stage.order(HelmOrder::Launch { from: HOME });
    let page = stage.read(LARGE);
    assert!(!page.contains("Store"), "{page}");
    assert!(page.contains("out at"), "{page}");
}

#[test]
fn a_scouted_nest_is_told_to_the_last_gun() {
    let stage = by_a_nest();
    let nest = stage.pages.cursor(&stage.scene());
    let Encounter::Nest(foe) = encounter::holds(&stage.house.map.world, nest).encounter else {
        panic!("a nest");
    };
    for size in [SMALL, LARGE] {
        let page = stage.read(size);
        let spec = foe.spec();
        assert!(page.contains(&format!("hull {}", spec.hull.0)), "{page}");
        for gun in spec.guns {
            assert!(page.contains(gun.spec().name), "{page}");
        }
        assert!(page.contains("jump into the dark"), "{page}");
        assert!(page.contains("at risk 23/"), "{page}");
    }
}

/// What waits in the light is known before the ship is on its way: on the
/// board at the dock, and on the map.
#[test]
fn a_hunt_is_told_of_before_anybody_flies_into_it() {
    let mut stage = a_busy_house();
    let hunts = stage.scene().hunts();
    assert!(!hunts.is_empty());
    for hunt in &hunts {
        let foe = hunt.foe.spec();
        let at = format!("{},{}", hunt.at.x(), hunt.at.y());
        stage.pick(&format!("{} at {at}", words::opening(foe.name)));
        let page = stage.read(LARGE);
        assert!(page.contains(&format!("pays {}", hunt.pays.0)), "{page}");
        for gun in foe.guns {
            assert!(page.contains(gun.spec().name), "{page}");
        }
        assert!(page.contains("a win lights nothing"), "{page}");
    }
    // Enter shows the last of them on the chart.
    let last = hunts[hunts.len() - 1].at;
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert_eq!(stage.pages.cursor(&stage.scene()), last);

    let stage = by_a_hunt();
    let at = stage.pages.cursor(&stage.scene());
    let foe = stage.scene().hunt(at).expect("a hunt").foe.spec();
    for size in [SMALL, LARGE] {
        let page = stage.read(size);
        assert!(page.contains("◆ hunt"), "{page}");
        assert!(page.contains("a fight waits here"), "{page}");
        assert!(page.contains(foe.guns[0].spec().name), "{page}");
        assert!(page.contains("jump in and fight"), "{page}");
    }
}

#[test]
fn a_hunt_that_is_won_says_it_paid_and_lit_nothing() {
    let mut stage = a_hunt_won();
    let at = stage.scene().at();
    let page = stage.read(SMALL);
    assert!(page.contains("In the hold:"), "{page}");
    assert!(page.contains("It lit nothing"), "{page}");
    assert!(!page.contains("for everyone"), "{page}");
    stage.press(ENTER);
    stage.look_at(at);
    assert!(!stage.read(LARGE).contains("a fight waits here"));
    stage.turn_to("Ship");
    let page = stage.read(LARGE);
    let won = row(&page, "won");
    assert!(won.contains(&format!("{},{}", at.x(), at.y())), "{page}");
}

/// A way home through somebody waiting is not one to call safe.
#[test]
fn the_way_home_does_not_lead_through_a_hunt() {
    let mut stage = Stage::new();
    stage.map().chart = Chart::dark();
    for x in 1..=4 {
        stage.map().chart.light(spot(x, 0));
    }
    let hunts = stage.scene().hunts();
    assert!(!hunts.is_empty());
    let is_lit = |stage: &Stage| {
        let way = stage.scene().way_home(spot(5, 0)).expect("a way");
        (way.jumps, way.lit)
    };
    assert_eq!(is_lit(&stage), (5, false));
    let all = hunts.iter().map(|hunt| hunt.at);
    stage.captain.today.hunted.extend(all);
    assert_eq!(is_lit(&stage), (5, true));
}

/// "Nothing" read as a scanner that is broken.
#[test]
fn a_scanner_without_power_says_what_it_would_show() {
    let mut stage = Stage::new();
    stage.pick("scanner");
    for size in [SMALL, LARGE] {
        let page = stage.read(size);
        assert!(page.contains("no power yet"), "{page}");
    }
    let scanner = Thing::System(System::Scanner);
    let told = format!("{:?}", dock::detail(&stage.scene(), &scanner).rows);
    for words in ["1 its parts", "2 its guns", "3 everything", "Give it some"] {
        assert!(told.contains(words), "no {words} in {told}");
    }
}

/// Words that do not fit say so, and every line of them can be read.
#[test]
fn long_words_can_be_read_to_their_end_on_a_small_terminal() {
    let gun = GunId::ALL[2];
    let mut fitting = well_stocked();
    fitting.turn_to("Fitting");
    fitting.pick(gun.spec().name);
    let last_voice = words::opening(VoiceId::ALL[3].name());
    for (mut stage, end) in [
        (fitting, "Sells for".to_string()),
        (by_the_signal(), last_voice),
    ] {
        let first = stage.read(SMALL);
        assert!(first.contains("PgDn"), "{first}");
        assert!(!first.contains(&end), "{first}");
        for _ in 0..4 {
            stage.press_at(SMALL, ParsedInput::PageDown);
        }
        let last = stage.read(SMALL);
        assert!(last.contains(&end), "{last}");
        assert!(last.contains("PgUp"), "{last}");
        for _ in 0..4 {
            stage.press_at(SMALL, ParsedInput::PageUp);
        }
        assert_eq!(stage.read(SMALL), first);
    }
}

/// A mark nobody explains is a riddle. The grave is under the wreck here.
#[test]
fn the_chart_says_what_its_marks_are_at_the_least_size() {
    let page = by_a_nest().read(SMALL);
    let marks = [
        "◆ hunt",
        "& nest",
        "▲ base",
        "△ rising",
        "% wreck",
        "o adrift",
        "› ship",
        "* named",
        "! siege",
    ];
    for mark in marks {
        assert!(page.contains(mark), "no {mark} in\n{page}");
    }
}

/// What a dark sector truly holds is for whoever scouts it.
#[test]
fn a_dark_sector_gives_nothing_away() {
    let mut stage = a_busy_house();
    let (nest, from) = dark_with(&stage, is_nest);
    stage.fly_to(from);
    stage.look_at(nest);
    let Encounter::Nest(foe) = encounter::holds(&stage.house.map.world, nest).encounter else {
        panic!("a nest");
    };
    let page = stage.read(LARGE);
    assert!(page.contains("Forecast"), "{page}");
    assert!(!page.to_lowercase().contains(foe.spec().name), "{page}");
}

#[test]
fn a_choice_the_ship_cannot_take_says_what_it_needs() {
    let mut stage = in_an_event();
    let shut = choices(&stage.scene())
        .into_iter()
        .find(|choice| choice.lack.is_some())
        .expect("a choice out of reach");
    let needs = words::lacks(shut.lack.expect("something it needs"));
    let page = stage.read(SMALL);
    assert!(row(&page, shut.label).contains(&needs), "{page}");
    // This one wants to be heard, so a scanner is all it takes.
    stage.captain.ship.systems.scanner.0 = 4;
    let page = stage.read(SMALL);
    assert!(row(&page, shut.label).contains("you have"), "{page}");
}

#[test]
fn a_won_fight_tells_what_it_gave_and_what_it_took() {
    let stage = a_fight_won();
    let page = stage.read(SMALL);
    assert!(page.contains("is beaten"), "{page}");
    assert!(page.contains("In the hold:"), "{page}");
    let ship = &stage.captain.ship;
    let left = format!(
        "off the hull: {} of {} left",
        ship.hull.0,
        ship.design.spec().hull.0
    );
    assert!(page.contains(&left), "{page}");
    assert!(page.contains("name it"), "{page}");
}

/// The text of a choice that turned into a fight is read before the fight.
#[test]
fn what_led_to_a_fight_is_read_first() {
    let mut stage = by_a_nest();
    let nest = stage.pages.cursor(&stage.scene());
    let before = stage.captain.clone();
    stage.order(HelmOrder::Jump { to: nest });
    let told = Told::Chosen {
        text: "It was not somebody.",
        gained: Cargo::EMPTY,
    };
    stage.answer(told, &before);
    assert!(stage.pages.is_reading());
    let page = stage.read(SMALL);
    assert!(page.contains("It was not somebody."), "{page}");
    assert!(page.contains("It is a fight."), "{page}");
    stage.press(ENTER);
    assert!(!stage.pages.is_reading());
}

/// An expedition only ever scouts an event.
#[test]
fn an_expedition_that_met_an_event_lights_nothing() {
    use crate::app::atlas::content::events::EventId;
    let stage = a_busy_house();
    let report = an_expedition(
        ExpeditionEnd::Event {
            event: EventId::TappingHull,
        },
        spot(9, 0),
        Cargo::EMPTY,
    );
    let sheet = super::told::expedition(&report, &stage.scene());
    let words = format!("{:?}", sheet.rows);
    assert!(words.contains("something is tapping"), "{words}");
    assert!(!words.contains(" lit"), "{words}");
}

#[test]
fn an_empty_tank_far_out_says_what_can_be_done() {
    let mut stage = by_a_nest();
    stage.captain.ship.tank.0 = 0;
    let before = stage.captain.clone();
    let Whereabouts::Voyage(voyage) = stage.captain.whereabouts.clone() else {
        panic!("a trip");
    };
    let at = voyage.at;
    stage.captain.whereabouts = Whereabouts::Adrift(crate::app::atlas::voyage::model::Adrift {
        voyage: *voyage,
        since: now(),
        tow_at: now() + Duration::hours(12),
    });
    stage.answer(Told::Ended(VoyageEnd::Adrift { at }), &before);
    let page = stage.read(LARGE);
    assert!(page.contains("can pass you fuel"), "{page}");
    stage.press(ENTER);
    let page = stage.read(LARGE);
    assert!(page.contains("adrift, tow in 12h 0m"), "{page}");
    assert!(page.contains("give up the cargo"), "{page}");
}

#[test]
fn a_ship_that_came_back_by_itself_is_told_of() {
    let mut stage = a_busy_house();
    let before = {
        let mut away = stage.captain.clone();
        away.whereabouts = Whereabouts::Expedition(
            an_expedition(ExpeditionEnd::Still, spot(9, 0), Cargo::EMPTY).flown,
        );
        away
    };
    let mut pages = std::mem::take(&mut stage.pages);
    pages.looked_again(&before, &stage.scene());
    stage.pages = pages;
    let page = stage.read(SMALL);
    assert!(page.contains("The expedition is back"), "{page}");
}

#[test]
fn a_siege_shows_how_far_it_is_and_who_was_there() {
    let page = at_the_siege().read(LARGE);
    assert!(page.contains("1 of 4"), "{page}");
    assert!(page.contains("43h") || page.contains("1d 19h"), "{page}");
    assert!(page.contains("Waves beaten by ida."), "{page}");
}

/// A voice the captain has won against, or that is silent, is not theirs to
/// fight again.
#[test]
fn a_voice_is_picked_and_faced() {
    let mut stage = picking_a_voice();
    let page = stage.read(SMALL);
    assert!(page.contains("you have won this one"), "{page}");
    assert!(page.contains("silent for"), "{page}");
    let face = |voice| CaptainCommand::Helm(HelmOrder::Face(Facing::Voice(voice)));
    stage.press(DOWN);
    assert_eq!(stage.press(ENTER), Reply::Taken);
    stage.press(DOWN);
    assert_eq!(stage.press(ENTER), Reply::Taken);
    stage.press(DOWN);
    assert_eq!(command(stage.press(ENTER)), face(VoiceId::ALL[3]));
}

/// A voice they have lost to today says so before it is picked.
#[test]
fn a_voice_tried_today_says_so() {
    let mut stage = picking_a_voice();
    let voice = VoiceId::ALL[3];
    let today = stage.scene().clock.now.date_naive();
    let tried = &mut stage.captain.today.tried;
    tried.push((today, SharedFight::Voice { voice }));
    let page = stage.read(SMALL);
    assert_eq!(page.matches("tried today").count(), 1, "{page}");
    for _ in 0..3 {
        stage.press(DOWN);
    }
    assert_eq!(stage.press(ENTER), Reply::Taken);
}

/// Nobody is told where the source is before somebody has seen it.
#[test]
fn the_old_signal_is_on_no_page_before_it_is_found() {
    let mut stage = a_busy_house();
    stage.turn_to("House");
    assert!(!stage.read(LARGE).contains("Old Signal"));
    let source = Coord::all()
        .find(|at| stage.house.map.world.is_source(*at))
        .expect("a source");
    stage.map().chart.scout(source);
    let page = stage.read(LARGE);
    assert!(page.contains("The Old Signal"), "{page}");
    assert!(page.contains("0 of 4 silent"), "{page}");
}

#[test]
fn the_log_says_a_sector_once_and_by_name() {
    let mut stage = a_busy_house();
    stage.turn_to("Log");
    let page = stage.read(LARGE);
    let lit: Vec<&str> = page.lines().filter(|row| row.contains("You lit")).collect();
    assert_eq!(lit.len(), 1, "{page}");
    assert!(lit[0].contains("found"), "{page}");
    assert!(page.contains("Yesterday"), "{page}");
}

#[test]
fn a_wreck_recovered_says_whose_share_is_whose() {
    let mut stage = a_busy_house();
    let wreck = stage.house.map.wrecks[0].wreck.id;
    let deed = |owner| Deed::WreckRecovered {
        wreck,
        at: spot(-2, 1),
        owner,
        owed: Cargo {
            salvage: Salvage(9),
            items: Vec::new(),
        },
    };
    let line = |captain, owner| LogLine {
        at: ago(1),
        captain: Some(captain),
        deed: deed(Some(owner)),
    };
    stage.house.log = vec![line(IDA, ME), line(ME, TOMEK), line(TOMEK, TOMEK)];
    stage.turn_to("Log");
    let page = stage.read(LARGE);
    assert!(page.contains("ida recovered your wreck"), "{page}");
    assert!(page.contains("You recovered tomek's wreck"), "{page}");
    assert!(page.contains("tomek got back what was lost"), "{page}");
}

#[test]
fn the_last_page_has_everybody_and_marks_nobody_else() {
    let page = at_the_end().read(SMALL);
    for words in ["The atlas is finished", "ida", "You", "tomek", "1240"] {
        assert!(page.contains(words), "no {words} in\n{page}");
    }
}

/// Every page draws at the least size, whatever the ship is in.
#[test]
fn every_page_fits_an_80_by_24_terminal() {
    for make in [
        well_stocked,
        by_a_nest,
        fitting_on_a_trip,
        in_an_event,
        at_the_end,
    ] {
        let mut stage = make();
        for tab in tabs(&stage.scene()) {
            stage.turn_to(tab.title());
            let page = stage.read(SMALL);
            assert!(page.contains("Esc"), "no way back from {tab:?}:\n{page}");
        }
    }
}

/// The cards are those of the sector, with a place to type the name in.
#[test]
fn the_finder_is_asked_for_a_name() {
    let stage = naming();
    let page = stage.read(LARGE);
    assert!(page.contains("Name:"), "{page}");
    assert!(page.contains("keep it"), "{page}");
    let nest: &Vec<FindRecord> = &stage.house.finds[&stage.scene().at()];
    assert_eq!(nest[0].slot, SiteSlot::Main);
    assert!(page.contains(&nest[0].site.suggested_name()[1..]), "{page}");
}

/// On the smallest page too, and only once there is a page to go to.
#[test]
fn a_find_with_a_name_shows_its_address_on_the_web() {
    let mut stage = naming();
    let at = stage.scene().at();
    let address = format!("https://late.sh/atlas/1/{}-{}-0", at.x(), at.y());
    assert!(!stage.read(SMALL).contains("https://"));

    let Reply::Ask(Ask::Command(CaptainCommand::Name { at, slot, name })) = stage.press(ENTER)
    else {
        panic!("a name is sent");
    };
    let waiting = stage.read(SMALL);
    assert!(!waiting.contains("https://"), "{waiting}");
    let (mut pages, before) = (std::mem::take(&mut stage.pages), stage.captain.clone());
    let done = CaptainAnswer::Done(CaptainDone::Named { at, slot, name });
    pages.answered(&done, &before, &stage.scene());
    stage.pages = pages;
    let page = stage.read(SMALL);
    assert!(page.contains(&address), "no {address} in\n{page}");
}

/// The card on the hub says what cannot wait, and nothing where all is well.
#[test]
fn the_hub_card_says_what_is_new() {
    use crate::app::atlas::landing_ui::{News, news};
    assert_eq!(news(&Stage::new().scene()), []);
    let mut stage = a_busy_house();
    let wreck = stage.house.map.wrecks[0].wreck.id;
    stage.house.log.insert(
        0,
        LogLine {
            at: ago(2),
            captain: Some(IDA),
            deed: Deed::WreckRecovered {
                wreck,
                at: spot(-2, 1),
                owner: Some(ME),
                owed: Cargo {
                    salvage: Salvage(9),
                    items: Vec::new(),
                },
            },
        },
    );
    stage.reports = vec![an_expedition(
        ExpeditionEnd::Still,
        spot(9, 0),
        Cargo::EMPTY,
    )];
    let siege = &stage.house.map.sieges[0];
    let expected = [
        News::Reports(1),
        News::Siege {
            at: siege.at,
            closes_at: siege.closes_at,
        },
        News::WreckRecovered {
            by: "ida".to_string(),
        },
    ];
    assert_eq!(news(&stage.scene()), expected);
}

/// A towed ship is news with what its repair costs now, a ship that is only
/// scratched is none.
#[test]
fn the_hub_card_says_what_a_battered_hull_costs() {
    use crate::app::atlas::landing_ui::{News, news};
    let mut stage = Stage::new();
    let whole = stage.captain.ship.design.spec().hull;
    let towed = HullPoints(whole.0.div_ceil(3));
    stage.captain.ship.hull = towed;
    let battered = |repair| News::Battered {
        hull: towed,
        whole,
        repair,
    };
    assert_eq!(news(&stage.scene()), [battered(Salvage(0))]);
    stage.captain.today.free_repair_used = true;
    let price = stage.scene().price(DockOrder::Repair).expect("a price");
    assert!(price > Salvage(0));
    assert_eq!(news(&stage.scene()), [battered(price)]);
    stage.captain.ship.hull = HullPoints(whole.0 - 1);
    assert_eq!(news(&stage.scene()), []);
}

/// What the box over a page says, in one line however it was wrapped.
fn boxed(page: &str) -> String {
    let rows: Vec<Vec<char>> = page.lines().map(|row| row.chars().collect()).collect();
    let find = |row: &[char], corner| row.iter().position(|ch| *ch == corner);
    let is_top = |row: &Vec<char>| row.windows(2).any(|two| two == ['╭', ' ']);
    let top = rows.iter().position(is_top).expect("a box");
    let left = rows[top].windows(2).position(|two| two == ['╭', ' ']);
    let left = left.expect("its left side");
    let right = left + find(&rows[top][left..], '╮').expect("its right side");
    rows[top + 1..]
        .iter()
        .take_while(|row| row.get(left) == Some(&'│'))
        .map(|row| row[left + 1..right].iter().collect::<String>())
        .flat_map(|row| {
            row.split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first row that says it.
fn row<'a>(page: &'a str, words: &str) -> &'a str {
    page.lines()
        .find(|row| row.contains(words))
        .unwrap_or_else(|| panic!("no row says {words}:\n{page}"))
}
