//! What a captain reads, a page at a time. `gallery.txt` holds whole pages
//! as text, to be judged by eye.

use chrono::Duration;
use uuid::Uuid;

use super::dock::{self, Thing};
use super::input::Reply;
use super::lay;
use super::scenes_test::{
    DOWN, ENTER, IDA, Keeps, LARGE, ME, SMALL, Stage, TOMEK, a_busy_house, ago, at_a_cut_off_dock,
    at_a_station, at_the_end, by_a_hunt, by_a_nest, by_a_station, by_lost_ground, by_the_signal,
    command, dark_with, dim_ground, fitting_on_a_trip, in_an_event, is_nest, lost_ground, now,
    on_a_dim_sector, picking_a_voice, spot, the_front,
};
use super::state::{Ask, choices, tabs};
use super::words;
use crate::app::atlas::base::model::{DockOrder, Good, WareSlot};
use crate::app::atlas::base::store;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::hulls::HullId;
use crate::app::atlas::content::model::Effect;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::{Chart, Fuel, RollSeed, Salvage};
use crate::app::atlas::fight::engine;
use crate::app::atlas::fight::model::{FightEnd, FightSetup};
use crate::app::atlas::house::bearing::Bearing;
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{AdriftOnMap, Deed, HouseMap, LogLine, OldSignal};
use crate::app::atlas::records::{FindRecord, keepers};
use crate::app::atlas::service::command::{CaptainAnswer, CaptainCommand, CaptainDone};
use crate::app::atlas::ship::blueprint::System;
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{CaptainId, ExpeditionId, HullPoints, Wins};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::hunt;
use crate::app::atlas::voyage::model::{
    Cargo, Encounter, Expedition, ExpeditionEnd, ExpeditionReport, Facing, HelmOrder, SharedFight,
    Situation, Stakes, Told, VoyageEnd,
};
use crate::app::atlas::voyage::rumour::{Reach, Ring};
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
    fight_over(&mut stage, nest, foe, Stakes::Nest, WON, |stage| {
        stage.light(nest, ME);
    });
    stage
}

/// Won against the hunt they were looking at.
fn a_hunt_won() -> Stage {
    let mut stage = by_a_hunt();
    let at = stage.pages.cursor(&stage.scene());
    let foe = stage.scene().hunt(at).expect("a hunt").foe;
    fight_over(&mut stage, at, foe, Stakes::Hunt, WON, |_| {});
    stage
}

/// Won against the shade in the sector they were looking at, and `first` won
/// it for the house.
fn a_shade_beaten(mut stage: Stage, first: CaptainId) -> Stage {
    let at = stage.pages.cursor(&stage.scene());
    let foe = shade_at(&stage, at);
    let (deed, stakes) = match stage.house.map.chart.is_dim(at) {
        true => (Deed::Held { at }, Stakes::Hold),
        false => (Deed::TakenBack { at }, Stakes::TakeBack),
    };
    fight_over(&mut stage, at, foe, stakes, WON, |stage| {
        stage.house.map.chart.light(at);
        stage.house.log.insert(
            0,
            LogLine {
                at: now(),
                captain: Some(first),
                deed,
            },
        );
        stage.house.keepers = keepers(&stage.house.log);
    });
    stage
}

fn shade_at(stage: &Stage, at: Coord) -> FoeId {
    let shade = encounter::shade(&stage.house.map, at);
    shade.expect("the dark is there").foe
}

/// How a fight ends, and what it leaves of the hull.
const WON: (FightEnd, u16) = (FightEnd::Won, 13);

/// `after` is what the end of it changes on the map.
fn fight_over(
    stage: &mut Stage,
    at: Coord,
    foe: FoeId,
    stakes: Stakes,
    (end, hull): (FightEnd, u16),
    after: impl FnOnce(&mut Stage),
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
    after(stage);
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
        heard: Vec::new(),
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
    fight_over(&mut stage, nest, foe, Stakes::Nest, (end, 0), |_| {});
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
    let dim = on_a_dim_sector();
    frame("out on a dim sector, 120 by 36", LARGE, &dim);
    frame("the same, 80 by 24", SMALL, &dim);
    let lost = by_lost_ground();
    frame("beside ground the dark took, 80 by 24", SMALL, &lost);
    let front = on(the_front(), "House", "is dim");
    frame("the front, 120 by 36", LARGE, &front);
    frame("the same, 80 by 24", SMALL, &front);
    let held = a_shade_beaten(on_a_dim_sector(), ME);
    frame("a sector held, 80 by 24", SMALL, &held);
    let mut news = the_front();
    news.turn_to("Log");
    frame("the log with the front in it, 80 by 24", SMALL, &news);
    let station = by_a_station(Keeps::Part);
    frame(
        "beside a station, never been there, 120 by 36",
        LARGE,
        &station,
    );
    frame("the same, 80 by 24", SMALL, &station);
    let mut keeper = at_a_station(Keeps::Part);
    frame("the keeper, the first time, 80 by 24", SMALL, &keeper);
    keeper.press(ENTER);
    frame(
        "at the station, a ring on the chart, 120 by 36",
        LARGE,
        &keeper,
    );
    frame("the same, 80 by 24", SMALL, &keeper);
    keeper.key('k');
    frame("the counter, 80 by 24", SMALL, &keeper);
    let mut armed = at_a_station(Keeps::Gun);
    armed.press(ENTER);
    armed.key('k');
    frame("a gun and no slot free, 80 by 24", SMALL, &armed);
    let mut ring = at_a_station(Keeps::Part);
    ring.press(ENTER);
    let middle = ring.scene().rings()[0].middle;
    ring.look_at(middle);
    frame("looking into the ring, 80 by 24", SMALL, &ring);
    let cut_off = at_a_cut_off_dock();
    frame("docked with the road home cut, 80 by 24", SMALL, &cut_off);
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

/// The dark on lit ground, and ground it took, are told apart without a
/// colour, and the card says what can be done about each.
#[test]
fn the_front_is_on_the_chart_and_on_the_card_of_its_sectors() {
    let mut stage = the_front();
    stage.turn_to("Chart");
    let mut calm = a_busy_house();
    calm.turn_to("Chart");
    assert!(!calm.read(SMALL).contains('◐'));
    let page = stage.read(SMALL);
    assert!(page.contains("◐ dim") && page.contains("∅ lost"), "{page}");

    stage.look_at(dim_ground()[0]);
    let page = stage.read(LARGE);
    let foe = words::opening(shade_at(&stage, dim_ground()[0]).spec().name);
    let pays = hunt::pays(shade_at(&stage, dim_ground()[0]), &stage.captain.ship);
    let pays = format!("A win pays {} salvage.", pays.0);
    for words in ["gone in 3h 45m", "press w", &foe, &pays, "to fight for it"] {
        assert!(page.contains(words), "no {words} in\n{page}");
    }
    stage.look_at(lost_ground());
    let page = stage.read(LARGE);
    for words in ["The dark took it", "Low Orchard", "to fight for it"] {
        assert!(page.contains(words), "no {words} in\n{page}");
    }
    // Nothing about whoever waits there is below the fold.
    for stage in [on_a_dim_sector(), by_lost_ground()] {
        let page = stage.read(SMALL);
        let foe = shade_at(&stage, stage.pages.cursor(&stage.scene()));
        assert!(!page.contains("PgDn"), "{page}");
        for gun in foe.spec().guns {
            assert!(page.contains(gun.spec().name), "{page}");
        }
    }
    stage.look_at(spot(9, 1));
    assert!(stage.read(LARGE).contains("Held by ida."));
    stage.look_at(spot(8, 1));
    assert!(stage.read(LARGE).contains("Taken back by tomek."));
}

#[test]
fn a_dim_sector_is_held_by_its_key_and_the_page_says_what_came_of_it() {
    let hold = CaptainCommand::Helm(HelmOrder::Hold);
    assert_eq!(command(on_a_dim_sector().key('w')), hold);
    assert_eq!(command(on_a_dim_sector().press(ENTER)), hold);
    let mut steady = on_a_dim_sector();
    steady.map().chart.light(dim_ground()[0]);
    assert_eq!(steady.key('w'), Reply::Taken);

    let page = boxed(&a_shade_beaten(on_a_dim_sector(), ME).read(LARGE));
    assert!(page.contains("The dark is off it"), "{page}");
    let page = boxed(&a_shade_beaten(by_lost_ground(), ME).read(LARGE));
    assert!(page.contains("lit again, for everyone"), "{page}");
    let page = boxed(&a_shade_beaten(on_a_dim_sector(), IDA).read(LARGE));
    assert!(page.contains("Somebody was faster"), "{page}");
    assert!(!page.contains("You held"), "{page}");
}

/// The map is read after the fight, and a night or somebody else may have
/// been there since it began.
#[test]
fn leaving_a_shade_says_how_its_sector_stands_now() {
    let at = dim_ground()[0];
    let left = |since: fn(&mut HouseMap, Coord)| {
        let mut stage = on_a_dim_sector();
        let foe = shade_at(&stage, at);
        let end = (FightEnd::Left, 13);
        fight_over(&mut stage, at, foe, Stakes::Hold, end, |stage| {
            since(stage.map(), at);
        });
        boxed(&stage.read(LARGE))
    };
    let page = left(|_, _| {});
    assert!(page.contains("The dark is still on"), "{page}");
    let page = left(|map, at| map.chart.light(at));
    assert!(page.contains("Somebody has won there since"), "{page}");
    assert!(!page.contains("still on"), "{page}");
    let page = left(|map, at| map.chart.take(at));
    assert!(page.contains("The dark has"), "{page}");
}

/// The rules pay nothing for a win in an atlas that is finished, and light
/// nothing by it.
#[test]
fn a_win_after_the_end_is_not_told_as_a_gain() {
    let at = dim_ground()[0];
    for stakes in [Stakes::Hold, Stakes::TakeBack] {
        let mut stage = on_a_dim_sector();
        let foe = shade_at(&stage, at);
        stage.map().phase = ending::close(ago(1));
        fight_over(&mut stage, at, foe, stakes, WON, |_| {});
        let page = boxed(&stage.read(LARGE));
        assert!(page.contains("It pays nothing"), "{page}");
        for untrue in ["In the hold:", "Somebody was faster", "is lit", "stays lit"] {
            assert!(!page.contains(untrue), "{untrue} in {page}");
        }
    }
}

/// A sector a base shelters is dim and no more than that: there is no front
/// to tell of, and in a finished atlas nothing dim is an affair.
#[test]
fn what_a_base_shelters_is_no_front() {
    let mut stage = a_busy_house();
    stage.map().chart.dim(spot(3, 0));
    stage.turn_to("House");
    stage.pick("is dim");
    let page = stage.read(LARGE);
    assert!(row(&page, "is dim").contains("sheltered"), "{page}");
    assert!(!page.contains("The front"), "{page}");

    let mut stage = the_front();
    stage.map().chart.dim(spot(3, 0));
    stage.map().phase = ending::close(ago(1));
    stage.turn_to("House");
    let page = stage.read(LARGE);
    assert!(!page.contains("is dim"), "{page}");
}

/// The page a captain opens to see where they are needed.
#[test]
fn the_house_page_says_what_is_dim_what_was_lost_and_who_held() {
    let mut stage = the_front();
    stage.turn_to("House");
    stage.pick("is dim");
    let page = stage.read(LARGE);
    assert_eq!(page.matches("gone in 3h 45m").count(), 4, "{page}");
    let said = "The dark is on three sectors past Cold Lantern.";
    assert!(page.contains(said), "{page}");
    assert_eq!(page.matches("went dark").count(), 2, "{page}");
    assert!(row(&page, "was held").contains("by ida"), "{page}");
    assert!(row(&page, "was taken back").contains("by tomek"), "{page}");
    stage.press(ENTER);
    let shown = stage.pages.cursor(&stage.scene());
    assert!(stage.house.map.chart.is_dim(shown));
}

/// A road the dark cut says so, and what mends it.
#[test]
fn a_cut_road_says_what_to_do_about_it() {
    let mut stage = a_busy_house();
    stage.turn_to("Chart");
    stage.look_at(spot(6, 1));
    assert!(stage.read(SMALL).contains("take the ship to"));
    assert!(!stage.read(LARGE).contains("Dark lies"));
    for y in -4..=4 {
        let at = spot(4, y);
        if stage.house.map.chart.is_lit(at) {
            stage.map().chart.take(at);
        }
    }
    let page = stage.read(LARGE);
    assert!(page.contains("Dark lies across the road there"), "{page}");
}

/// What the ship did against the dark, and how the sector stands now.
#[test]
fn an_expedition_against_the_dark_says_how_the_sector_stands() {
    let mut stage = the_front();
    let told = |stage: &Stage, end, at| {
        let report = an_expedition(end, at, Cargo::EMPTY);
        format!(
            "{:?}",
            super::told::expedition(&report, &stage.scene()).rows
        )
    };
    let foe = FoeId::Hiss;
    let held = told(&stage, ExpeditionEnd::Held { foe }, dim_ground()[0]);
    assert!(held.contains("is held, and stays lit"), "{held}");
    let back = told(&stage, ExpeditionEnd::TookBack { foe }, lost_ground());
    assert!(back.contains("is lit again"), "{back}");
    let turned = ExpeditionEnd::TurnedBack { foe };
    let on_dim = told(&stage, turned, dim_ground()[0]);
    assert!(on_dim.contains("The dark is still on"), "{on_dim}");
    let on_taken = told(&stage, turned, lost_ground());
    assert!(on_taken.contains("The dark still has"), "{on_taken}");
    assert!(!on_dim.contains("scouted") && !on_taken.contains("scouted"));
    stage.map().chart.light(dim_ground()[0]);
    let since = told(&stage, turned, dim_ground()[0]);
    assert!(since.contains("Somebody has won there since"), "{since}");
}

/// What a station keeps is known to those who have stood there and nobody
/// else, on the chart and off it.
#[test]
fn a_station_says_what_it_keeps_only_to_who_has_been_there() {
    let counter = |stage: &Stage| {
        let at = stage.pages.cursor(&stage.scene());
        stage.scene().station(at).expect("a station").counter
    };
    let kept = counter(&at_a_station(Keeps::Part))
        .expect("they are there")
        .keeps[0];
    let (name, price) = (words::item_name(kept.item), kept.price.0);

    let stage = by_a_station(Keeps::Part);
    let page = stage.read(LARGE);
    assert!(page.contains("$ station"), "{page}");
    assert!(page.contains("Somebody keeps a counter here"), "{page}");
    assert!(!page.contains(name), "{page}");

    let mut stage = at_a_station(Keeps::Part);
    let box_says = boxed(&stage.read(LARGE));
    for words in [
        "Somebody looks up",
        name,
        "You heard of a station somewhere",
    ] {
        assert!(box_says.contains(words), "no {words} in\n{box_says}");
    }
    stage.press(ENTER);
    let page = stage.read(LARGE);
    assert!(
        row(&page, name).contains(&format!("{price} salvage")),
        "{page}"
    );
    // The dark puts the lamp out, and what they know they still know.
    let at = stage.scene().at();
    stage.map().chart.take(at);
    let page = stage.read(LARGE);
    assert!(page.contains("The counter is shut"), "{page}");
    assert!(page.contains(name), "{page}");
    assert_eq!(stage.key('k'), Reply::Taken);
    assert!(!stage.pages.is_reading());
}

#[test]
fn a_thing_is_bought_off_the_counter_and_is_at_risk_in_the_hold() {
    let mut stage = at_a_station(Keeps::Part);
    stage.press(ENTER);
    let item = stage.scene().counter().expect("a counter").keeps[0].item;
    stage.captain.bank = Salvage(1);
    stage.press(ENTER);
    assert!(stage.read(LARGE).contains("the bank has 1."));
    assert_eq!(stage.press(ENTER), Reply::Taken);
    stage.captain.bank = Salvage(500);
    let order = HelmOrder::Buy { item };
    assert_eq!(command(stage.press(ENTER)), CaptainCommand::Helm(order));
    let before = stage.captain.clone();
    let told = stage.order(order).told;
    stage.answer(told, &before);
    let page = boxed(&stage.read(LARGE));
    assert!(page.contains(words::item_name(item)), "{page}");
    assert!(page.contains("lost with the ship"), "{page}");
    stage.press(ENTER);
    stage.key('k');
    let page = boxed(&stage.read(LARGE));
    assert!(page.contains("You have one already"), "{page}");
}

/// The dark or the end of the atlas can come while the counter is looked at.
/// The box says so, and the next key is the page's again.
#[test]
fn a_counter_that_shuts_says_so_and_is_put_away() {
    let shuts: [fn(&mut HouseMap, Coord); 2] = [
        |map, at| map.chart.take(at),
        |map, _| map.phase = ending::close(now()),
    ];
    for shut in shuts {
        let mut stage = at_a_station(Keeps::Part);
        stage.press(ENTER);
        stage.key('k');
        let at = stage.scene().at();
        shut(stage.map(), at);
        let page = boxed(&stage.read(SMALL));
        assert!(page.contains("Nothing can be bought here now"), "{page}");
        assert!(page.contains("close"), "{page}");
        assert_eq!(stage.press(DOWN), Reply::Taken);
        assert!(!stage.pages.is_reading());
        assert!(stage.read(SMALL).contains("The counter is shut."));
        stage.press(DOWN);
        assert_ne!(stage.pages.cursor(&stage.scene()), at);
    }
}

/// Nobody trades from a ship that came in on its last fuel.
#[test]
fn a_first_visit_names_no_key_that_does_nothing() {
    let mut stage = by_a_station(Keeps::Part);
    stage.captain.ship.tank = Fuel(1);
    let to = stage.pages.cursor(&stage.scene());
    let before = stage.captain.clone();
    let done = stage.order(HelmOrder::Jump { to });
    stage.answer_hearing(done.told, done.heard, &before);
    let page = boxed(&stage.read(LARGE));
    assert!(page.contains("The tank is empty"), "{page}");
    assert!(page.contains("On the counter"), "{page}");
    assert!(!page.contains("Press k"), "{page}");
}

/// Nobody faces the source from a ship that came in on its last fuel.
#[test]
fn coming_to_the_source_adrift_names_no_key_that_does_nothing() {
    let mut stage = by_the_signal();
    let source = stage.scene().source().expect("it is scouted");
    let beside = source.neighbours().next().expect("a sector beside it");
    stage.fly_to(beside);
    stage.captain.ship.tank = Fuel(1);
    let before = stage.captain.clone();
    let done = stage.order(HelmOrder::Jump { to: source });
    stage.answer_hearing(done.told, done.heard, &before);
    let page = stage.read(LARGE);
    assert!(page.contains("This is the source"), "{page}");
    assert!(!page.contains("Press w"), "{page}");
}

/// A counter nobody can explain yet is not shown, and one that is there says
/// what it counts and where the next one is.
#[test]
fn bearings_are_counted_once_there_is_one() {
    let mut stage = a_busy_house();
    for size in [SMALL, LARGE] {
        for tab in ["Chart", "House"] {
            stage.turn_to(tab);
            stage.take_bearings(0);
            assert!(!stage.read(size).contains("bearings"));
            stage.take_bearings(17);
            let page = stage.read(size);
            assert!(page.contains("17 of 50 bearings"), "{page}");
        }
    }
    stage.pick("The source");
    let page = stage.read(LARGE);
    assert!(page.contains("The nearest new ground is"), "{page}");
    stage.press(ENTER);
    let next = stage.pages.cursor(&stage.scene());
    assert!(next.is_deep() && !stage.house.map.chart.is_lit(next));
}

/// With the fix the count is over, however many it took: the chart says so,
/// and on the House page the Old Signal takes the place of the bearings.
#[test]
fn a_fix_ends_the_count_and_shows_the_old_signal() {
    let after_all: fn(&mut Stage) = |stage| stage.take_bearings(Bearing::FIX.get());
    let after_fewer: fn(&mut Stage) = |stage| {
        stage.take_bearings(17);
        stage.fix();
    };
    for fixed in [after_all, after_fewer] {
        let mut stage = a_busy_house();
        fixed(&mut stage);
        for size in [SMALL, LARGE] {
            stage.turn_to("Chart");
            let page = stage.read(size);
            assert!(page.contains("the house has its fix"), "{page}");
            assert!(!page.contains("of 50"), "{page}");
            stage.turn_to("House");
            stage.pick("The Old Signal");
            let page = stage.read(size);
            assert!(page.contains("The house has its fix."), "{page}");
            assert!(!page.contains("The source"), "{page}");
            assert!(!page.contains("bearings"), "{page}");
        }
    }
}

/// Of a voice or the heart the page offers what the helm would do, from
/// wherever the ship is.
#[test]
fn no_voice_is_offered_that_the_helm_would_refuse() {
    let docked = by_the_signal();
    let there = picking_a_voice();
    let mut early = picking_a_voice();
    early.take_bearings(17);
    for (stage, open) in [(docked, 0), (there, 2), (early, 0)] {
        let scene = stage.scene();
        let faces = super::chart::faces(&scene);
        for face in &faces {
            let helm = scene.try_helm(HelmOrder::Face(face.facing));
            assert_eq!(face.refused.is_none(), helm.is_ok(), "{face:?}");
        }
        let offered = faces.iter().filter(|face| face.refused.is_none());
        assert_eq!(offered.count(), open);
    }
}

/// A second of what only stations sell stays out, and the page says why.
#[test]
fn a_second_signature_thing_is_not_fitted() {
    let mut stage = Stage::new();
    stage.captain.ship.parts = vec![PartId::SaltLine];
    stage.captain.locker = vec![Item::Part(PartId::SaltLine)];
    stage.turn_to("Fitting");
    stage.pick("one is fitted");
    assert_eq!(stage.press(ENTER), Reply::Taken);
    let page = stage.read(LARGE);
    assert!(page.contains("it takes one of each"), "{page}");
}

/// Static is not a fault of the game: it says why, and what to do about it.
/// The chart does not say where the source is for all that.
#[test]
fn static_says_what_the_house_has_to_do() {
    let mut stage = a_busy_house();
    let world = stage.house.map.world;
    let source = Coord::all().find(|at| world.is_source(*at));
    let source = source.expect("a source");
    stage.take_bearings(17);
    stage.fly_to(source.neighbours().next().expect("a sector beside it"));
    let before = stage.captain.clone();
    let done = stage.order(HelmOrder::Jump { to: source });
    stage.answer_hearing(done.told, done.heard, &before);
    let page = boxed(&stage.read(SMALL));
    assert!(page.contains("Nothing but static"), "{page}");
    assert!(page.contains("takes 50 bearings, and it has 17"), "{page}");
    assert!(page.contains("light new ground past the wall"), "{page}");
    stage.press(ENTER);
    assert!(!stage.read(LARGE).contains("source"));

    let report = an_expedition(ExpeditionEnd::Static, source, Cargo::EMPTY);
    let told = |stage: &Stage| {
        let sheet = super::told::expedition(&report, &stage.scene());
        format!("{:?}", sheet.rows)
    };
    assert!(told(&stage).contains("takes 50 bearings, and it has 17"));
    stage.take_bearings(Bearing::FIX.get());
    assert!(told(&stage).contains("The house has its fix since then"));
}

/// The least size a page is drawn at.
const LEAST: (u16, u16) = (76, 20);

/// Every line there is to read at the least size, a page at a time.
fn read_to_the_end(stage: &mut Stage) -> String {
    let mut pages = stage.read(LEAST);
    for _ in 0..4 {
        stage.press_at(LEAST, ParsedInput::PageDown);
        pages.push_str(&stage.read(LEAST));
    }
    pages
}

/// What stands in the way of the last thing on offer is as far down as words
/// go: a dim station far out, with somebody adrift there and no fuel left.
#[test]
fn no_offer_is_cut_where_there_are_many() {
    let mut stage = Stage::new();
    let far = |at: Coord| at.distance(HOME).0 > 8;
    let stations = stage.house.map.world.stations();
    let station = *stations
        .iter()
        .find(|one| far(one.at))
        .expect("most of them are");
    let at = station.at;
    stage.light(at, IDA);
    stage.fly_to(at);
    stage.map().chart.dim(at);
    stage.map().adrift = vec![AdriftOnMap { captain: TOMEK, at }];
    let name = "somebody with a longer name".to_string();
    stage.house.captains.insert(TOMEK, name);
    stage.captain.been = vec![station.kind];
    stage.captain.ship.tank = Fuel(1);

    let offers = super::chart::offers(&stage.scene(), at);
    let pages = read_to_the_end(&mut stage);
    for offer in offers {
        let under = offer.refused.unwrap_or(offer.cost);
        let last = lay::wrap(&under, 30).pop().expect("a line");
        assert!(pages.contains(&last), "no {last} in\n{pages}");
    }
}

/// Every gun that may have to come out can be read, on the ship with the most
/// of them.
#[test]
fn a_counter_can_be_read_to_the_last_fitted_gun() {
    let mut stage = at_a_station(Keeps::Gun);
    stage.press(ENTER);
    stage.captain.ship.design = HullId::Knife;
    stage.captain.ship.hull = HullId::Knife.spec().hull;
    stage.captain.ship.guns = GunId::ALL[..4].to_vec();
    stage.key('k');
    let pages = read_to_the_end(&mut stage);
    for gun in &stage.captain.ship.guns {
        let fitted = format!("{}: {} power", gun.spec().name, gun.spec().power.0);
        assert!(pages.contains(&fitted), "no {fitted} in\n{pages}");
    }
}

/// The ring is on the chart and on the card of every sector in it, and gone
/// when somebody finds the station.
#[test]
fn a_rumour_is_a_ring_on_the_captains_own_chart() {
    let mut stage = by_a_station(Keeps::Part);
    assert!(!stage.read(SMALL).contains("° heard of"));
    let visited = at_a_station(Keeps::Part);
    stage.captain.rumours = visited.captain.rumours.clone();
    let ring = stage.scene().rings()[0];
    assert!(stage.read(SMALL).contains("° heard of"));
    let dark = |stage: &Stage, at: &Coord| !stage.house.map.chart.is_lit(*at);
    let inside = Coord::all().find(|at| ring.holds(*at) && dark(&stage, at));
    stage.look_at(inside.expect("a dark sector in it"));
    assert!(
        stage
            .read(LARGE)
            .contains("You heard of a station somewhere")
    );
    let outside = Coord::all().find(|at| !ring.holds(*at));
    stage.look_at(outside.expect("a sector outside"));
    assert!(!stage.read(LARGE).contains("You heard of"));
    let world = stage.house.map.world;
    for station in world.stations() {
        stage.map().chart.light(station.at);
    }
    assert!(!stage.read(SMALL).contains("° heard of"));
}

#[test]
fn an_expedition_tells_what_it_heard_on_the_way() {
    let stage = a_busy_house();
    let mut report = an_expedition(ExpeditionEnd::Still, spot(9, 0), Cargo::EMPTY);
    report.heard = vec![Ring {
        middle: spot(-9, -9),
        reach: Reach::Vague,
    }];
    let told = format!(
        "{:?}",
        super::told::expedition(&report, &stage.scene()).rows
    );
    let heard = "They heard of a station somewhere north-west of home.";
    assert!(told.contains(heard), "{told}");
}

/// Nobody is stuck at a dock the dark cut off, and nobody else is towed.
#[test]
fn a_ship_at_a_cut_off_dock_can_be_towed_home() {
    let mut stage = at_a_cut_off_dock();
    let page = stage.read(LARGE);
    assert!(page.contains("No lit road leads home from here"), "{page}");
    assert!(
        row(&page, "have the ship towed home").contains("hour"),
        "{page}"
    );
    stage.look_at(HOME);
    assert!(stage.read(LARGE).contains("have the ship towed home"));
    assert_eq!(stage.key('h'), Reply::Taken);
    let tow = CaptainCommand::Helm(HelmOrder::TowHome);
    assert_eq!(command(stage.press(ENTER)), tow);
    let before = stage.captain.clone();
    let told = stage.order(HelmOrder::TowHome).told;
    stage.answer(told, &before);
    assert!(stage.read(LARGE).contains("The tow has the ship"));

    let mut joined = a_busy_house();
    joined.captain.whereabouts = Whereabouts::Docked { at: spot(6, 1) };
    joined.turn_to("Chart");
    assert!(!joined.read(LARGE).contains("towed home"));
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

/// What every outcome takes is read before it is paid, the least of it that is
/// sure, in every event there is. What only may come is the bet, and the page
/// does not tell it.
#[test]
fn a_sure_price_is_beside_its_choice_and_a_chance_is_not() {
    let takes = |effect: &Effect| {
        if let Effect::LoseFuel(Fuel(n)) = effect {
            Some(("fuel", u32::from(*n)))
        } else if let Effect::LoseSalvage(Salvage(n)) = effect {
            Some(("salvage", *n))
        } else if let Effect::Damage(HullPoints(n)) = effect {
            Some(("hull", u32::from(*n)))
        } else if let Effect::HurtCrew(_) = effect {
            Some(("a hurt hand", 0))
        } else {
            None
        }
    };
    let mut stage = in_an_event();
    stage.voyage().cargo.salvage = Salvage(60);
    let (mut sure, mut chances) = (0, 0);
    for event in EventId::ALL {
        stage.voyage().now = Situation::Event { event };
        let page = stage.read(SMALL);
        for choice in choices(&stage.scene()) {
            let line = row(&page, choice.label);
            let (_, beside) = line.split_once(choice.label).expect("its own row");
            for thing in ["fuel", "salvage", "hull", "a hurt hand"] {
                let taken: Vec<u32> = choice
                    .outcomes
                    .iter()
                    .filter_map(|end| {
                        end.effects
                            .iter()
                            .filter_map(takes)
                            .find(|it| it.0 == thing)
                    })
                    .map(|(_, n)| n)
                    .collect();
                let Some(least) = taken.iter().min() else {
                    continue;
                };
                if taken.len() < choice.outcomes.len() {
                    assert!(!beside.contains(thing), "{thing}: {line}");
                    chances += 1;
                    continue;
                }
                let price = match thing {
                    "a hurt hand" => thing.to_string(),
                    _ => format!("{least} {thing}"),
                };
                assert!(beside.contains(&price), "{price}: {line}");
                sure += 1;
            }
        }
    }
    assert!(sure > 0 && chances > 0, "{sure} sure, {chances} not");
}

/// Where one outcome takes more than another, the least is sure and the most
/// is what the ship has to have.
#[test]
fn a_ship_short_of_fuel_reads_how_much_it_has_to_have() {
    let mut stage = in_an_event();
    stage.voyage().now = Situation::Event {
        event: EventId::BurningGlass,
    };
    let label = choices(&stage.scene())[0].label;
    let page = stage.read(SMALL);
    assert!(row(&page, label).contains("1 fuel"), "{page}");
    stage.captain.ship.tank = Fuel(1);
    let page = stage.read(SMALL);
    assert!(row(&page, label).contains("2 fuel, not aboard"), "{page}");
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

/// Whoever is picked, all they bring is read at once, with the keys under it
/// and the box closed below them.
#[test]
fn every_voice_and_the_heart_fit_the_picker_on_a_small_terminal() {
    let mut stage = picking_a_voice();
    let mut picked = Vec::new();
    for voice in VoiceId::ALL {
        picked.push((voice.foe(), stage.read(SMALL)));
        stage.press(DOWN);
    }
    let mut stage = picking_a_voice();
    stage.map().signal = OldSignal::Open {
        until: now() + Duration::hours(60),
        needs: Wins(3),
        won_by: Vec::new(),
    };
    picked.push((FoeId::SignalHeart, stage.read(SMALL)));
    for (foe, page) in picked {
        let spec = foe.spec();
        let inside = boxed(&page);
        let head = format!("{} a glyph", words::opening(spec.name));
        assert!(inside.contains(&head), "{page}");
        for part in spec.parts {
            let carried = format!("carries {}", words::a(part.spec().name));
            assert!(inside.contains(&carried), "{page}");
        }
        assert!(!inside.contains("PgDn"), "{page}");
        let mut rows = page.lines();
        let keys = rows.find(|row| row.contains("Enter fight it"));
        assert!(
            keys.is_some_and(|row| row.contains("Esc not now")),
            "{page}"
        );
        let under = rows.next().expect("the bottom of the box");
        assert!(under.contains('╰') && under.contains('╯'), "{page}");
    }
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
    stage.take_bearings(Bearing::FIX.get());
    let page = stage.read(LARGE);
    assert!(page.contains("The Old Signal"), "{page}");
    assert!(page.contains("0 of 4 silent"), "{page}");
}

/// Whoever lit the last new ground was never at the source, and the log does
/// not say so after the end either, when the sector is lit.
#[test]
fn the_log_tells_of_the_last_bearing_the_fix_and_the_source() {
    let mut stage = a_busy_house();
    stage.take_bearings(Bearing::FIX.get());
    let source = stage.scene().source().expect("the fix shows it");
    let bearing = Deed::BearingTaken {
        at: spot(15, 0),
        nth: Bearing::FIX,
    };
    let deeds = [Deed::Scouted { at: source }, Deed::FixMade, bearing];
    let line = |deed| LogLine {
        at: now(),
        captain: Some(IDA),
        deed,
    };
    stage.house.log = deeds.map(line).to_vec();
    stage.turn_to("Log");
    let written = log_lines(&stage);
    let page = stage.read(SMALL);
    assert!(page.contains("ida took a bearing, 50 of 50."), "{page}");
    assert!(
        page.contains("The house has a fix on the source."),
        "{page}"
    );
    assert!(page.contains("The source is at "), "{page}");
    assert!(!page.contains("ida scouted"), "{page}");

    let map = stage.map();
    map.signal = OldSignal::Fallen { at: now() };
    map.phase = ending::close(now());
    map.chart.light(source);
    assert_eq!(log_lines(&stage), written);
}

/// A line of the log is of the day it was written, whatever became of the
/// sector since.
#[test]
fn a_scouted_sector_reads_the_same_whatever_became_of_it() {
    let mut stage = a_busy_house();
    let (nest, _) = dark_with(&stage, is_nest);
    stage.map().chart.scout(nest);
    stage.house.log = vec![LogLine {
        at: now(),
        captain: Some(IDA),
        deed: Deed::Scouted { at: nest },
    }];
    let written = log_lines(&stage);
    let line = written[0].as_ref().expect("a line of its own");
    assert!(line.words.contains(" and found a"), "{line:?}");
    stage.map().chart.light(nest);
    assert_eq!(log_lines(&stage), written);
    stage.map().chart.take(nest);
    assert_eq!(log_lines(&stage), written);
}

fn log_lines(stage: &Stage) -> Vec<Option<words::Said>> {
    let scene = stage.scene();
    let log = stage.house.log.iter();
    log.map(|line| words::deed(&scene, line)).collect()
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

/// The fix is news for a day, and the count before it is none.
#[test]
fn the_hub_card_says_once_that_the_house_has_its_fix() {
    use crate::app::atlas::landing_ui::{News, news};
    let mut stage = Stage::new();
    stage.take_bearings(Bearing::FIX.get());
    let line = |at, deed| LogLine {
        at,
        captain: Some(IDA),
        deed,
    };
    let bearing = Deed::BearingTaken {
        at: spot(15, 0),
        nth: Bearing::FIX,
    };
    stage.house.log = vec![line(ago(2), Deed::FixMade), line(ago(2), bearing)];
    assert_eq!(news(&stage.scene()), [News::Fix]);
    stage.house.log = vec![line(ago(25), Deed::FixMade)];
    assert_eq!(news(&stage.scene()), []);
}

/// The front is news while somebody can still hold it, and none where a base
/// shelters what is dim.
#[test]
fn the_hub_card_says_what_the_dark_is_on() {
    use crate::app::atlas::landing_ui::{News, news};
    let said = "The dark is on three sectors past Cold Lantern.";
    let front = |stage: &Stage| {
        let mut news = news(&stage.scene());
        news.retain(|news| matches!(news, News::Front(_)));
        news
    };
    assert_eq!(front(&the_front()), [News::Front(said.to_string())]);
    let mut stage = a_busy_house();
    stage.map().chart.dim(spot(3, 0));
    assert_eq!(front(&stage), []);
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
