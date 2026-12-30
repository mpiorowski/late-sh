//! Which keys give which orders.

use chrono::Duration;
use ratatui::layout::Rect;
use uuid::Uuid;

use super::chart::{ACTS, Act, offers};
use super::input::{Reply, handle, handle_escape};
use super::scene::jumps;
use super::scenes_test::{
    DOWN, ENTER, IDA, Keeps, LARGE, SMALL, Stage, TOMEK, a_busy_house, ago, at_a_cut_off_dock,
    at_a_station, at_the_end, by_a_nest, command, fitting_on_a_trip, in_an_event, on_a_dim_sector,
    picking_a_voice, spot, the_front,
};
use super::state::{Ask, choices};
use super::ui::{Drawn, Spot};
use super::words;
use crate::app::atlas::base::model::{DockOrder, OutpostLevel, OutpostState, WareSlot};
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::locks::LockId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{Fuel, RollSeed, Salvage};
use crate::app::atlas::house::ending;
use crate::app::atlas::name::SiteName;
use crate::app::atlas::service::command::{
    CaptainAnswer, CaptainCommand, CaptainDone, CaptainRefusal,
};
use crate::app::atlas::ship::captain::Whereabouts;
use crate::app::atlas::ship::model::Item;
use crate::app::atlas::unit::{ExpeditionId, Level, SiegeId};
use crate::app::atlas::voyage::event::Lack;
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{
    Cargo, ChoiceId, Expedition, ExpeditionEnd, ExpeditionReport, HelmOrder, Situation, Told,
};
use crate::app::atlas::world::{Coord, HOME, SiteSlot};
use crate::app::input::{MouseButton, MouseEvent, MouseEventKind, MouseModifiers, ParsedInput};

const ESC: ParsedInput = ParsedInput::Byte(0x1B);

fn helm(order: HelmOrder) -> CaptainCommand {
    CaptainCommand::Helm(order)
}

#[test]
fn enter_does_what_the_row_is_for() {
    let mut stage = a_busy_house();
    stage.captain.bank = Salvage(500);
    stage.captain.ship.hull.0 -= 1;
    stage.captain.locker = vec![Item::Gun(GunId::Needle)];
    let first = command(stage.press(ENTER));
    assert_eq!(first, helm(HelmOrder::Launch { from: HOME }));
    stage.pick("Repair the hull");
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::Dock(DockOrder::Repair)
    );
    stage.pick("reactor");
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::Dock(DockOrder::UpgradeReactor)
    );
    stage.turn_to("Fitting");
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::Dock(DockOrder::TakeOutGun { slot: 0 })
    );
    stage.turn_to("Store");
    let bought = command(stage.press(ENTER));
    assert_eq!(
        bought,
        CaptainCommand::Dock(DockOrder::Buy { ware: WareSlot(0) })
    );
}

/// What would be refused is said, not sent.
#[test]
fn what_cannot_be_paid_is_not_asked_for() {
    let mut stage = Stage::new();
    stage.captain.bank = Salvage(0);
    stage.pick("reactor");
    assert_eq!(stage.press(ENTER), Reply::Taken);
    let page = stage.read(SMALL);
    assert!(page.contains("salvage and you have 0"), "{page}");
}

#[test]
fn a_spare_is_sold_only_when_they_are_sure() {
    let mut stage = Stage::new();
    let part = PartId::ALL[0];
    stage.captain.locker = vec![Item::Part(part)];
    stage.turn_to("Fitting");
    stage.pick(part.spec().name);
    assert_eq!(stage.key('x'), Reply::Taken);
    let asked = format!("Sell the {} for", part.spec().name);
    assert!(stage.read(SMALL).contains(&asked));
    assert_eq!(stage.key('n'), Reply::Taken);
    stage.key('x');
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::Dock(DockOrder::SellSpare { locker: 0 })
    );
}

/// Another session of theirs can change the ship while a box is up: what it
/// asks about is not what an Enter would then do.
#[test]
fn a_box_about_a_ship_that_has_changed_does_nothing_and_goes() {
    let mut selling = Stage::new();
    selling.captain.locker = vec![Item::Part(PartId::ALL[0]), Item::Part(PartId::ALL[1])];
    selling.turn_to("Fitting");
    selling.pick(PartId::ALL[0].spec().name);
    selling.key('x');
    selling.captain.locker.remove(0);
    let mut giving = a_busy_house();
    giving.captain.bank = Salvage(30);
    giving.turn_to("House");
    giving.pick("Outpost");
    giving.press(ENTER);
    giving.key('g');
    giving.captain.bank = Salvage(3);
    for mut stage in [selling, giving] {
        assert!(stage.pages.is_reading());
        assert_eq!(stage.press(ENTER), Reply::Taken);
        assert!(!stage.pages.is_reading());
        let page = stage.read(SMALL);
        assert!(page.contains("Your ship has changed"), "{page}");
    }
}

/// Nothing gets past a box to the app, which would turn to another screen on
/// some of them.
#[test]
fn a_box_takes_every_key() {
    let mut sure = by_a_nest();
    sure.key('h');
    let mut amount = a_busy_house();
    amount.fly_to(spot(7, 1));
    amount.key('p');
    let mut sheet = a_busy_house();
    let before = sheet.captain.clone();
    let told = Told::Unlocked {
        lock: LockId::ALL[0],
        gained: Cargo::EMPTY,
    };
    sheet.answer(told, &before);
    for mut stage in [sure, amount, sheet, picking_a_voice()] {
        let bytes = [b'\t', b'1', b'7', b'm', b'v', b'+'].map(ParsedInput::Byte);
        for key in bytes.into_iter().chain([ParsedInput::BackTab]) {
            assert_eq!(stage.press(key.clone()), Reply::Taken, "{key:?}");
            assert!(stage.pages.is_reading(), "{key:?}");
        }
        // The guide opens over it and changes nothing.
        assert_eq!(stage.key('?'), Reply::Ignored);
    }
}

/// Where things were drawn can be a frame old.
#[test]
fn a_click_on_a_row_that_is_not_there_picks_nothing() {
    let click = |stage: &mut Stage| {
        let drawn = Drawn {
            spots: vec![(Rect::new(0, 0, 9, 9), Spot::Row(9))],
            ..Drawn::default()
        };
        let event = ParsedInput::Mouse(MouseEvent {
            kind: MouseEventKind::Down,
            button: Some(MouseButton::Left),
            x: 1,
            y: 1,
            modifiers: MouseModifiers::default(),
        });
        let mut pages = std::mem::take(&mut stage.pages);
        let reply = handle(&mut pages, &stage.scene(), &drawn, &event);
        stage.pages = pages;
        reply
    };
    let mut voice = picking_a_voice();
    assert_eq!(click(&mut voice), Reply::Ignored);
    command(voice.press(ENTER));
    let mut event = in_an_event();
    assert_eq!(click(&mut event), Reply::Ignored);
    assert_eq!(event.pages.choice(&event.scene()), None);
}

/// The same order as at the dock, counted through the hold.
#[test]
fn what_is_in_the_hold_is_fitted_on_a_trip() {
    let mut stage = fitting_on_a_trip();
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::Dock(DockOrder::Fit { locker: 0 })
    );
    // What is at home is not, though its place in the locker is the same.
    stage.pick(PartId::ALL[1].spec().name);
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert!(stage.read(SMALL).contains("The locker is at a base."));
    let gun = stage.captain.ship.guns[0].spec().name;
    let first = |stage: &mut Stage| {
        for _ in 0..9 {
            stage.press(ParsedInput::Arrow(b'A'));
        }
        assert!(stage.read(SMALL).contains(&format!("▸ {gun}")));
    };
    first(&mut stage);
    let taken_out = CaptainCommand::Dock(DockOrder::TakeOutGun { slot: 0 });
    assert_eq!(command(stage.press(ENTER)), taken_out);
    // And there has to be room for it.
    let room = usize::from(stage.captain.ship.design.spec().hold.items);
    stage.voyage().cargo.items = vec![Item::Part(PartId::ALL[0]); room];
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert!(stage.read(SMALL).contains("The hold is full"));
    // Not in the middle of something either.
    let mut stage = in_an_event();
    stage.turn_to("Fitting");
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert!(stage.read(SMALL).contains("First deal with what is here."));
}

#[test]
fn the_ship_jumps_and_scans_where_the_cursor_is() {
    let mut stage = by_a_nest();
    let nest = stage.pages.cursor(&stage.scene());
    for jump in [ENTER, ParsedInput::Char('j'), ParsedInput::Char('J')] {
        assert_eq!(
            command(stage.press(jump)),
            helm(HelmOrder::Jump { to: nest })
        );
    }
    // Scouted already.
    assert_eq!(stage.key('s'), Reply::Taken);
    stage.house.map.chart = {
        let mut dark = crate::app::atlas::expedition::Chart::dark();
        dark.light(stage.scene().at());
        dark
    };
    assert_eq!(command(stage.key('s')), helm(HelmOrder::Scan { at: nest }));
    // On the ship itself the same key searches.
    stage.key(' ');
    let here = stage.scene().at();
    assert_eq!(command(stage.key('s')), helm(HelmOrder::Scan { at: here }));
}

/// The cursor is on the ship again after a jump.
#[test]
fn the_cursor_goes_with_the_ship() {
    let mut stage = by_a_nest();
    stage.voyage().at = spot(0, 2);
    assert_eq!(stage.pages.cursor(&stage.scene()), spot(0, 2));
}

#[test]
fn flying_home_by_itself_wants_a_yes() {
    let mut stage = by_a_nest();
    assert_eq!(stage.key('h'), Reply::Taken);
    assert_eq!(command(stage.key('y')), helm(HelmOrder::HandOver));
}

#[test]
fn an_expedition_leaves_from_the_chart() {
    let mut stage = a_busy_house();
    stage.turn_to("Chart");
    for _ in 0..4 {
        stage.press(ParsedInput::Arrow(b'A'));
    }
    let target = stage.pages.cursor(&stage.scene());
    assert_eq!(target, spot(0, -4));
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert!(stage.read(SMALL).contains("4 fuel"));
    assert_eq!(stage.press(ENTER), Reply::Ask(Ask::SendOut { target }));
}

#[test]
fn a_wave_is_fought_where_the_ship_is() {
    let mut stage = a_busy_house();
    stage.fly_to(spot(6, 1));
    let siege = SiegeId(Uuid::from_u128(40));
    assert_eq!(command(stage.key('w')), helm(HelmOrder::Defend { siege }));
    assert_eq!(command(stage.key('d')), helm(HelmOrder::Dock));
}

#[test]
fn fuel_is_passed_by_the_jump() {
    let mut stage = a_busy_house();
    stage.fly_to(spot(7, 1));
    stage.captain.ship.tank = Fuel(5);
    assert_eq!(stage.key('p'), Reply::Taken);
    stage.press(ParsedInput::Arrow(b'C'));
    // No further than what keeps their own ship flying.
    for _ in 0..3 {
        stage.press(ParsedInput::Arrow(b'A'));
    }
    stage.press(ParsedInput::Arrow(b'D'));
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::PassFuel {
            to: TOMEK,
            fuel: Fuel(3)
        }
    );
}

#[test]
fn salvage_goes_to_the_outpost_under_the_cursor() {
    let mut stage = a_busy_house();
    stage.captain.bank = Salvage(30);
    stage.turn_to("House");
    stage.pick("Outpost");
    // Onto the chart, where giving is.
    stage.press(ENTER);
    assert_eq!(stage.key('g'), Reply::Taken);
    stage.press(ParsedInput::Arrow(b'B'));
    assert_eq!(
        command(stage.press(ENTER)),
        CaptainCommand::GiveOutpost {
            at: spot(6, 1),
            salvage: Salvage(20)
        }
    );
}

/// An Enter too many after a jump settles nothing.
#[test]
fn an_event_is_not_settled_by_a_stray_enter() {
    let mut stage = in_an_event();
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert_eq!(
        command(stage.press(ENTER)),
        helm(HelmOrder::Choose(ChoiceId::Bold(0)))
    );
    stage.press(DOWN);
    assert_eq!(stage.press(ENTER), Reply::Taken);
    let shut = choices(&stage.scene())[1]
        .lack
        .expect("a choice out of reach");
    let said = format!("That one {}.", words::lacks(shut));
    assert!(stage.read(SMALL).contains(&said));
    stage.press(DOWN);
    assert_eq!(
        command(stage.press(ENTER)),
        helm(HelmOrder::Choose(ChoiceId::Safe))
    );
}

/// A price the hold cannot pay shuts a choice as a scanner does.
#[test]
fn a_choice_that_cannot_be_paid_is_not_asked_for() {
    let mut stage = in_an_event();
    stage.voyage().now = Situation::Event {
        event: EventId::HonestScales,
    };
    let lack = choices(&stage.scene())[0].lack.expect("an empty hold");
    let Lack::Salvage(cost) = lack else {
        panic!("it costs salvage: {lack:?}");
    };
    let costs = format!("{} salvage, not aboard", cost.0);
    assert!(stage.read(SMALL).contains(&costs), "{}", stage.read(SMALL));
    stage.press(DOWN);
    assert_eq!(stage.press(ENTER), Reply::Taken);
    assert!(stage.read(SMALL).contains("That one costs"));
    stage.voyage().cargo.salvage = Salvage(60);
    assert_eq!(
        command(stage.press(ENTER)),
        helm(HelmOrder::Choose(ChoiceId::Bold(0)))
    );
}

/// An outpost is started by whoever stands on the spot.
#[test]
fn an_outpost_is_started_from_the_ship_that_is_there() {
    let mut stage = a_busy_house();
    let at = spot(0, 5);
    stage.light(at, IDA);
    stage.captain.bank = Salvage(200);
    stage.turn_to("Chart");
    stage.look_at(at);
    assert_eq!(stage.key('b'), Reply::Taken);
    assert!(!stage.pages.is_reading());
    assert!(stage.read(SMALL).contains("Fly there first"));
    stage.fly_to(at);
    assert_eq!(stage.key('b'), Reply::Taken);
    let CaptainCommand::StartOutpost { at: there, .. } = command(stage.press(ENTER)) else {
        panic!("not an outpost");
    };
    assert_eq!(there, at);
}

/// Nor is one started on a station, and the row says why.
#[test]
fn a_station_leaves_no_room_for_an_outpost() {
    let mut stage = Stage::new();
    let stations = stage.map().world.stations();
    let far = stations.iter().find(|one| one.at.distance(HOME).0 > 8);
    let at = far.expect("most of them are").at;
    stage.light(at, IDA);
    stage.turn_to("Chart");
    stage.look_at(at);
    assert_eq!(stage.key('b'), Reply::Taken);
    assert!(!stage.pages.is_reading());
    let page = stage.read(SMALL);
    assert!(page.contains("A station stands here"), "{page}");
}

#[test]
fn a_report_is_asked_for_from_any_page() {
    let mut stage = a_busy_house();
    let id = ExpeditionId(Uuid::from_u128(9));
    stage.reports = vec![ExpeditionReport {
        flown: Expedition {
            id,
            from: HOME,
            target: spot(5, 0),
            luck: RollSeed(1),
            left_at: ago(8),
            lands_at: ago(2),
        },
        end: ExpeditionEnd::AlreadyLit,
        brought: Cargo::EMPTY,
        finds: Vec::new(),
        heard: Vec::new(),
    }];
    stage.turn_to("Log");
    assert!(stage.read(SMALL).contains("report"));
    assert_eq!(command(stage.key('o')), CaptainCommand::ReadReport { id });
}

/// Every key is the name's while one is typed, those of the page included.
#[test]
fn a_name_is_typed_and_sent_and_can_be_refused() {
    let mut stage = Stage::new();
    let at = spot(2, 0);
    stage.light(at, super::scenes_test::ME);
    stage.turn_to("Chart");
    stage.press(ParsedInput::Arrow(b'C'));
    stage.press(ParsedInput::Arrow(b'C'));
    assert_eq!(stage.key('c'), Reply::Taken);
    for key in "qo jam".chars() {
        assert_eq!(stage.key(key), Reply::Taken);
    }
    let sent = CaptainCommand::Name {
        at,
        slot: SiteSlot::Main,
        name: SiteName::parse("qo jam").expect("a name"),
    };
    assert_eq!(command(stage.press(ENTER)), sent);
    assert_eq!(stage.key('z'), Reply::Taken, "nothing is typed meanwhile");
    let before = stage.captain.clone();
    let mut pages = std::mem::take(&mut stage.pages);
    pages.answered(&CaptainAnswer::Failed, &before, &stage.scene());
    stage.pages = pages;
    assert_eq!(command(stage.press(ENTER)), sent, "it can be sent again");
    let mut pages = std::mem::take(&mut stage.pages);
    pages.answered(
        &CaptainAnswer::Done(CaptainDone::Named {
            at,
            slot: SiteSlot::Main,
            name: SiteName::parse("qo jam").expect("a name"),
        }),
        &before,
        &stage.scene(),
    );
    stage.pages = pages;
    assert!(stage.read(LARGE).contains("qo jam"));
}

#[test]
fn a_refusal_is_said_in_words() {
    let mut stage = Stage::new();
    let before = stage.captain.clone();
    let mut pages = std::mem::take(&mut stage.pages);
    pages.answered(
        &CaptainAnswer::Refused(CaptainRefusal::NotAtTheHelm),
        &before,
        &stage.scene(),
    );
    stage.pages = pages;
    assert!(
        stage
            .read(SMALL)
            .contains("Another session of yours has the helm")
    );
}

/// Back to where the ship is first, then out.
#[test]
fn esc_goes_back_a_step_at_a_time() {
    let mut stage = a_busy_house();
    stage.turn_to("Log");
    assert_eq!(stage.press(ESC), Reply::Taken);
    let mut pages = std::mem::take(&mut stage.pages);
    assert_eq!(
        handle_escape(&mut pages, &stage.scene()),
        Reply::Ask(Ask::Leave)
    );
}

#[test]
fn a_click_picks_and_does_nothing_more() {
    let mut stage = a_busy_house();
    let click = |stage: &mut Stage, words: &str| {
        let (page, drawn) = stage.draw(LARGE);
        let (y, row) = page
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains(words))
            .expect("the words are on the page");
        let x = row.split(words).next().expect("a start").chars().count();
        let event = ParsedInput::Mouse(MouseEvent {
            kind: MouseEventKind::Down,
            button: Some(MouseButton::Left),
            x: x as u16 + 1,
            y: y as u16 + 1,
            modifiers: MouseModifiers::default(),
        });
        let mut pages = std::mem::take(&mut stage.pages);
        let reply = handle(&mut pages, &stage.scene(), &drawn, &event);
        stage.pages = pages;
        reply
    };
    assert_eq!(click(&mut stage, "Fill the tank"), Reply::Taken);
    assert!(stage.read(LARGE).contains("▸ Fill the tank"));
    assert_eq!(click(&mut stage, "Chart"), Reply::Taken);
    // Onto the ship at home.
    assert_eq!(click(&mut stage, "⌂@"), Reply::Taken);
    assert_eq!(stage.pages.cursor(&stage.scene()), HOME);
}

/// The keys every page of the app has are left alone.
#[test]
fn the_pages_leave_the_global_keys_alone() {
    for mut stage in [a_busy_house(), by_a_nest(), in_an_event(), at_the_end()] {
        for key in ['m', 'v', '?', '+', '-', '`', '1', '9'] {
            assert_eq!(stage.key(key), Reply::Ignored, "{key}");
        }
    }
    for act in ACTS {
        assert!(!['m', 'v', 'q', 'o'].contains(&act.key()), "{act:?}");
    }
}

/// A key means one thing at a time: no place offers two for the same.
#[test]
fn no_place_offers_a_key_twice() {
    let docked = a_busy_house();
    let mut at_the_wreck = a_busy_house();
    at_the_wreck.fly_to(spot(-2, 1));
    let mut besieged = a_busy_house();
    besieged.fly_to(spot(6, 1));
    // The base under siege is on a sector that is dim as well.
    let mut both = the_front();
    both.map().chart.dim(spot(6, 1));
    both.fly_to(spot(6, 1));
    let dim = on_a_dim_sector();
    let mut station = at_a_station(Keeps::Part);
    station.press(ENTER);
    let cut_off = at_a_cut_off_dock();
    for stage in [
        docked,
        by_a_nest(),
        at_the_wreck,
        besieged,
        both,
        dim,
        station,
        cut_off,
    ] {
        let scene = stage.scene();
        for cursor in [scene.at(), HOME, spot(1, 1), spot(6, 1), spot(8, 0)] {
            let mut keys: Vec<char> = super::chart::offers(&scene, cursor)
                .iter()
                .map(|offer| offer.act.key())
                .collect();
            keys.sort_unstable();
            let all = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), all, "{cursor:?}: {keys:?}");
        }
    }
}

/// What an offer takes, in the words of the page, by doing it to a copy of
/// the captain. `None` where nothing is paid in fuel or time, or the rule
/// says no.
fn taken(stage: &Stage, cursor: Coord, act: Act) -> Option<Vec<String>> {
    let scene = stage.scene();
    let map = scene.map();
    let mut captain = stage.captain.clone();
    let order = match act {
        Act::Jump => {
            // One into the dark may light it, which gives the jump back.
            map.chart.is_lit(cursor).then_some(())?;
            HelmOrder::Jump { to: cursor }
        }
        Act::Scan | Act::Search => HelmOrder::Scan { at: cursor },
        Act::SendOut => HelmOrder::SendOut {
            id: ExpeditionId(Uuid::from_u128(9)),
            target: cursor,
        },
        Act::HandOver => HelmOrder::HandOver,
        Act::Tow => HelmOrder::TowHome,
        Act::Give => {
            let all = Salvage(100_000);
            captain.bank = all;
            let given = outpost::give(&mut captain, map, cursor, all).ok()?;
            return Some(vec![format!("{} to go", given.taken.0)]);
        }
        Act::Launch
        | Act::Dock
        | Act::Defend
        | Act::Hold
        | Act::Face
        | Act::Unlock
        | Act::Trade
        | Act::PassFuel
        | Act::TakeShip
        | Act::Start
        | Act::Finds
        | Act::Abandon => return None,
    };
    flight::act(&mut captain, scene.me, map, order, scene.clock, RollSeed(1)).ok()?;
    let fuel = match stage.captain.ship.tank.0 - captain.ship.tank.0 {
        0 => "free".to_string(),
        n => format!("{n} fuel"),
    };
    let away = match &captain.whereabouts {
        Whereabouts::Homeward(homeward) => Some(homeward.lands_at - homeward.left_at),
        Whereabouts::Expedition(flown) => Some(flown.lands_at - flown.left_at),
        Whereabouts::Docked { .. } | Whereabouts::Voyage(_) | Whereabouts::Adrift(_) => None,
    };
    let hours = away.map(|away| format!("{} hours", away.num_hours()));
    Some([fuel].into_iter().chain(hours).collect())
}

/// Out in the light at `at`, with a beacon six sectors out from home.
fn past_a_beacon(at: Coord) -> Stage {
    let mut stage = a_busy_house();
    stage.map().outposts[0].state = OutpostState::Standing {
        level: OutpostLevel::Beacon,
        toward_next: Salvage(0),
    };
    stage.light(at, IDA);
    stage.fly_to(at);
    stage.captain.ship.systems.scanner = Level(3);
    stage
}

/// The page quotes what the rule takes, whatever base is near and wherever a
/// beacon looks, and in a finished atlas too.
#[test]
fn every_price_on_the_chart_is_the_one_the_rule_takes() {
    let mut finished = on_a_dim_sector();
    finished.map().phase = ending::close(ago(1));
    // The beacon is at 6,1 from home and looks six sectors far.
    let (last_seen, first_unseen) = (spot(12, 1), spot(13, 1));
    let mut seen = Vec::new();
    for stage in [
        a_busy_house(),
        by_a_nest(),
        on_a_dim_sector(),
        at_a_cut_off_dock(),
        past_a_beacon(last_seen),
        past_a_beacon(first_unseen),
        finished,
    ] {
        let scene = stage.scene();
        let around = Coord::all().filter(|at| jumps(scene.at(), *at) <= 1);
        for cursor in around.chain([HOME, spot(6, 1), spot(2, 5), spot(9, 4)]) {
            for offer in offers(&scene, cursor) {
                let Some(taken) = taken(&stage, cursor, offer.act) else {
                    continue;
                };
                let quoted = format!(" {} {}", offer.words, offer.cost);
                for price in taken {
                    let price = format!(" {price}");
                    assert!(
                        quoted.contains(&price),
                        "{:?} at {cursor:?} takes{price}:{quoted}",
                        offer.act
                    );
                }
                seen.push(offer.act);
            }
        }
    }
    for act in [
        Act::Jump,
        Act::Scan,
        Act::Search,
        Act::SendOut,
        Act::Give,
        Act::HandOver,
        Act::Tow,
    ] {
        assert!(seen.contains(&act), "nobody was offered {act:?}");
    }
}

/// A captain who is out of the house's map has nobody to lose time to.
#[test]
fn a_siege_that_is_over_is_offered_nowhere() {
    let mut stage = a_busy_house();
    stage.fly_to(spot(6, 1));
    stage.now += Duration::hours(60);
    assert_eq!(stage.key('w'), Reply::Taken);
    assert!(stage.read(LARGE).contains("That does nothing here."));
    assert_eq!(stage.house.map.sieges[0].won_by, [IDA]);
}
