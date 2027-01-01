//! What leaves the house for the web, and when it is written.

use std::collections::HashMap;

use chrono::{DateTime, Duration, TimeZone, Utc};
use late_core::models::atlas::{AtlasFind, AtlasFindParams, AtlasPlayer, AtlasWorld};
use late_core::models::atlas_public::{
    AtlasPublic, AtlasPublicBearings, AtlasPublicCell, AtlasPublicFront, AtlasPublicMark,
    AtlasPublicOutpostState, AtlasPublicPicture, AtlasPublicShips, AtlasPublicSignal,
    AtlasPublicSnapshot, AtlasPublicVoiceState,
};
use uuid::Uuid;

use super::fixture::{a_nest, house, sky};
use super::public::{Hung, snapshot};
use super::rows::{HouseSnapshot, Memorial, ShipOut, Trip};
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::signal::VoiceId;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{Deed, LogLine, OldSignal, OutpostOnMap, OwnedWreck, Siege};
use crate::app::atlas::name::SiteName;
use crate::app::atlas::records::{FindRecord, Giver, public_place, public_site, spot};
use crate::app::atlas::ship::model::{CrewName, Item};
use crate::app::atlas::unit::{CaptainId, SiegeId, Wins, WreckId};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::model::{Cargo, Encounter, Wreck};
use crate::app::atlas::voyage::station;
use crate::app::atlas::world::{Coord, HOME, SiteSlot};
use crate::pg_listener::Signal;

const IDA: CaptainId = CaptainId(Uuid::from_u128(2));
const TOMEK: CaptainId = CaptainId(Uuid::from_u128(3));

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 14, 20, 15, 0).unwrap()
}

fn at(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

/// A map nobody has been out on.
fn new_house() -> HouseSnapshot {
    HouseSnapshot {
        map: ending::open(sky(), 5),
        opened_at: now() - Duration::hours(96),
        finds: HashMap::new(),
        plates: HashMap::new(),
        defenders: HashMap::new(),
        memorials: HashMap::new(),
        keepers: HashMap::new(),
        out: Vec::new(),
        log: Vec::new(),
        last_page: Vec::new(),
        captains: HashMap::from([(IDA, "ida".to_string()), (TOMEK, "tomek".to_string())]),
    }
}

/// A sector `ida` lit, and its main site under `name`.
fn light(house: &mut HouseSnapshot, at: Coord, name: Option<&str>) {
    let site = house.map.world.sector(at).site(SiteSlot::Main);
    house.map.chart.find(at, SiteSlot::Main);
    house.finds.insert(
        at,
        vec![FindRecord {
            slot: SiteSlot::Main,
            site: site.expect("a site"),
            name: name.map(|name| SiteName::parse(name).expect("a name")),
            finder: Some(AtlasPlayer {
                user_id: IDA.0,
                username: "ida".to_string(),
            }),
            found_at: now(),
            web_path: public_site(at, SiteSlot::Main).path(1),
        }],
    );
}

/// The nearest sectors with something to find, home's neighbours first.
fn grounds() -> impl Iterator<Item = Coord> {
    let mut all: Vec<Coord> = Coord::all()
        .filter(|at| *at != HOME && sky().sector(*at).site(SiteSlot::Main).is_some())
        .collect();
    all.sort_by_key(|at| (at.distance(HOME), *at));
    all.into_iter()
}

fn cell(snapshot: &AtlasPublicSnapshot, at: Coord) -> AtlasPublicCell {
    snapshot.rows[usize::from(at.y())][usize::from(at.x())]
}

fn told(house: &mut HouseSnapshot, captain: Option<CaptainId>, deed: Deed) {
    house.log.push(LogLine {
        at: now(),
        captain,
        deed,
    });
}

#[test]
fn a_sector_nobody_lit_says_that_and_no_more() {
    let mut house = new_house();
    let nest = a_nest();
    let Encounter::Nest(foe) = encounter::holds(&sky(), nest).encounter else {
        panic!("no nest at {nest:?}");
    };
    let far = at(3, 3);
    // Everything the house itself is shown of a place it has not lit.
    house.map.chart.scout(nest);
    let cargo = Cargo {
        salvage: Salvage(4321),
        ..Cargo::EMPTY
    };
    house.map.wrecks.push(OwnedWreck {
        wreck: Wreck {
            id: WreckId(Uuid::from_u128(9)),
            at: nest,
            cargo: cargo.clone(),
            fell_at: now(),
        },
        owner: Some(IDA),
    });
    house.memorials.insert(
        nest,
        vec![Memorial {
            name: CrewName("Oriel".to_string()),
            captain: Some(IDA),
            died_at: now(),
        }],
    );
    house.out.push(ShipOut {
        captain: IDA,
        trip: Trip::Adrift {
            at: far,
            since: now(),
            tow_at: now() + Duration::hours(12),
        },
    });
    house.out.push(ShipOut {
        captain: TOMEK,
        trip: Trip::ByHand {
            from: HOME,
            at: nest,
            left_at: now(),
        },
    });
    told(&mut house, Some(IDA), Deed::Scouted { at: nest });
    told(
        &mut house,
        Some(IDA),
        Deed::CrewLost {
            at: nest,
            name: CrewName("Oriel".to_string()),
        },
    );
    told(
        &mut house,
        Some(IDA),
        Deed::Wrecked {
            at: nest,
            by: foe,
            cargo,
        },
    );
    told(&mut house, Some(IDA), Deed::WentAdrift { at: far });

    let out = snapshot(&house);

    assert_eq!(cell(&out, far), AtlasPublicCell::Deep);
    assert_eq!(cell(&out, at(35, 16)), AtlasPublicCell::Dark);
    assert_eq!(out.signal, AtlasPublicSignal::Unfound);
    assert_eq!(
        out.ships,
        AtlasPublicShips {
            by_hand: 1,
            alone: 0,
            adrift: 1
        }
    );
    // The rest of it is as if nobody had been out at all.
    assert_eq!(
        AtlasPublicSnapshot {
            ships: AtlasPublicShips::default(),
            ..out
        },
        snapshot(&new_house())
    );
}

#[test]
fn the_log_names_no_sector_that_is_not_lit() {
    let mut house = new_house();
    let nest = a_nest();
    house.map.chart.scout(nest);
    told(
        &mut house,
        Some(TOMEK),
        Deed::WreckRecovered {
            wreck: WreckId(Uuid::from_u128(9)),
            at: nest,
            owner: Some(IDA),
            owed: Cargo::EMPTY,
        },
    );
    told(
        &mut house,
        Some(TOMEK),
        Deed::OutpostStarted { at: at(3, 3) },
    );
    assert_eq!(snapshot(&house).log, []);

    house.map.chart.light(nest);
    let out = snapshot(&house);
    assert_eq!(out.log.len(), 1, "{:?}", out.log);
    let place = format!("{},{}", nest.x(), nest.y());
    assert_eq!(
        out.log[0].words,
        format!("tomek recovered ida's wreck at {place}.")
    );
}

/// Where the dark is and what it took is on the page, and a line counts what
/// went without saying which.
#[test]
fn the_front_goes_out_and_its_lines_name_no_ground_that_is_lost() {
    let mut house = new_house();
    let (dim, taken, post) = (at(40, 16), at(41, 16), at(38, 16));
    for at in [dim, taken, post] {
        house.map.chart.light(at);
    }
    house.map.chart.dim(dim);
    house.map.chart.take(taken);
    for (captain, deed) in [
        (Some(IDA), Deed::Held { at: dim }),
        (Some(IDA), Deed::TakenBack { at: dim }),
        (Some(TOMEK), Deed::Held { at: taken }),
        (Some(TOMEK), Deed::TakenBack { at: taken }),
        (
            None,
            Deed::WentDim {
                past: post,
                sectors: vec![dim].try_into().expect("one"),
            },
        ),
        (
            None,
            Deed::Lost {
                past: HOME,
                sectors: vec![taken, at(41, 17)].try_into().expect("two"),
            },
        ),
    ] {
        told(&mut house, captain, deed);
    }

    let out = snapshot(&house);

    let front = AtlasPublicFront {
        dim: vec![public_place(dim)],
        taken: vec![public_place(taken)],
    };
    assert_eq!(out.front, front);
    assert!(matches!(cell(&out, dim), AtlasPublicCell::Lit { .. }));
    assert_eq!(cell(&out, taken), AtlasPublicCell::Dark);
    let words: Vec<&str> = out.log.iter().map(|line| line.words.as_str()).collect();
    assert_eq!(
        words,
        [
            "ida held 40,16 against the dark.",
            "ida took 40,16 back from the dark.",
            "The dark is on 1 sector past outpost 38,16.",
            "The dark took 2 sectors past home.",
        ]
    );
}

/// How far the house is and who took it there goes out, and never where: not
/// of a bearing whose ground the dark has, and not of the source.
#[test]
fn the_bearings_go_out_with_who_took_them_and_no_place() {
    let mut house = new_house();
    let taken = |snapshot: &AtlasPublicSnapshot| snapshot.bearings.expect("it is known");
    let none = AtlasPublicBearings::Taking { taken: 0, of: 50 };
    assert_eq!(taken(&snapshot(&house)), none);

    let ground = at(50, 16);
    house.map.chart.light(ground);
    house.map.chart.take(ground);
    let mut last = None;
    let mut take = |house: &mut HouseSnapshot, days: std::ops::Range<i64>| {
        for day in days {
            let day = (now() + Duration::days(day)).date_naive();
            last = house.map.bearings.take(day);
        }
        let nth = last.expect("one of that day");
        told(house, Some(IDA), Deed::BearingTaken { at: ground, nth });
    };
    take(&mut house, 0..17);
    let out = snapshot(&house);
    let some = AtlasPublicBearings::Taking { taken: 17, of: 50 };
    assert_eq!(taken(&out), some);
    assert_eq!(out.log[0].words, "ida took a bearing, 17 of 50.");

    take(&mut house, 17..50);
    told(&mut house, Some(IDA), Deed::FixMade);
    let out = snapshot(&house);
    assert_eq!(taken(&out), AtlasPublicBearings::Fix);
    let words: Vec<&str> = out.log.iter().map(|line| line.words.as_str()).collect();
    assert_eq!(
        words[1..],
        [
            "ida took a bearing, 50 of 50.",
            "The house has a fix on the source.",
        ]
    );
    assert_eq!(out.signal, AtlasPublicSignal::Unfound);
}

/// The fight there is everybody's to follow, and where it is stays with the
/// house: not in a mark that turns up as the signal is found, not in a line.
#[test]
fn the_fight_at_the_source_is_told_without_its_place_until_it_is_lit() {
    let mut house = new_house();
    let source = Coord::all()
        .find(|at| sky().is_source(*at))
        .expect("a source");
    let voice = VoiceId::ALL[0];
    told(&mut house, Some(IDA), Deed::Scouted { at: source });
    told(
        &mut house,
        Some(TOMEK),
        Deed::WreckRecovered {
            wreck: WreckId(Uuid::from_u128(9)),
            at: source,
            owner: Some(IDA),
            owed: Cargo::EMPTY,
        },
    );
    told(&mut house, Some(IDA), Deed::VoiceBeaten { voice });
    told(&mut house, Some(IDA), Deed::HeartBeaten);
    for deed in [
        Deed::VoiceSilenced { voice },
        Deed::VoiceReturned { voice },
        Deed::HeartOpened { until: now() },
        Deed::HeartShut,
    ] {
        told(&mut house, None, deed);
    }
    house.map.chart.scout(source);

    let out = snapshot(&house);
    let AtlasPublicSignal::Singing { voices } = &out.signal else {
        panic!("the signal does not sing: {:?}", out.signal);
    };
    assert_eq!(voices[0].name, "the hum");
    assert!(matches!(
        voices[0].state,
        AtlasPublicVoiceState::Sings { won: 0, .. }
    ));
    let words: Vec<&str> = out.log.iter().map(|line| line.words.as_str()).collect();
    assert_eq!(
        words,
        [
            "ida won against the hum.",
            "ida won against the heart of the Old Signal.",
            "The hum is silent.",
            "The hum is back.",
            "Every voice is silent. The heart of the Old Signal is open.",
            "The heart is shut again, and the voices are back.",
        ]
    );
    // And but for those two, it is the map of a house that never left home.
    let untouched = snapshot(&new_house());
    assert_eq!(
        AtlasPublicSnapshot {
            signal: AtlasPublicSignal::Unfound,
            log: Vec::new(),
            ..out
        },
        untouched
    );

    let until = now() + Duration::hours(40);
    house.map.signal = OldSignal::Open {
        until,
        needs: Wins(3),
        won_by: vec![IDA],
    };
    let open = AtlasPublicSignal::Open {
        until,
        won: 1,
        needs: 3,
    };
    let out = snapshot(&house);
    assert_eq!((out.signal, out.rows), (open, untouched.rows));

    house.map.signal = OldSignal::Fallen { at: now() };
    house.map.chart.light(source);
    let out = snapshot(&house);
    assert_eq!(out.signal, AtlasPublicSignal::Fallen { at: now() });
    assert!(matches!(
        cell(&out, source),
        AtlasPublicCell::Lit {
            stands: Some(AtlasPublicMark::Source),
            ..
        }
    ));
}

#[test]
fn a_find_goes_out_once_it_has_a_name_and_without_a_finder_who_is_gone() {
    let mut house = new_house();
    let ground: Vec<Coord> = grounds().take(3).collect();
    light(&mut house, ground[0], Some("Low Lantern"));
    light(&mut house, ground[1], None);
    light(&mut house, ground[2], Some("Cold Harbor"));
    let gone = house.finds.get_mut(&ground[2]).expect("a find");
    gone[0].finder = None;
    gone[0].found_at = now() - Duration::hours(1);
    told(&mut house, Some(IDA), Deed::Lit { at: ground[1] });
    told(
        &mut house,
        None,
        Deed::Named {
            at: ground[2],
            slot: SiteSlot::Main,
        },
    );

    let out = snapshot(&house);

    let finds: Vec<(&str, Option<&str>)> = out
        .finds
        .iter()
        .map(|find| (find.name.as_str(), find.finder.as_deref()))
        .collect();
    assert_eq!(finds, [("Low Lantern", Some("ida")), ("Cold Harbor", None)]);
    assert_eq!(out.unnamed, 1);
    for at in ground.iter() {
        assert!(matches!(
            cell(&out, *at),
            AtlasPublicCell::Lit {
                glow: Some(_),
                stands: None
            }
        ));
    }
    let kind = sky().sector(ground[1]).site(SiteSlot::Main).expect("one");
    assert!(out.log[0].words.starts_with("ida lit "));
    assert!(out.log[0].words.contains(kind.kind.label()));
    assert_eq!(
        out.log[1].words,
        format!(
            "Someone named {},{}: Cold Harbor.",
            ground[2].x(),
            ground[2].y()
        )
    );
}

/// Whoever reads the page knows of a station what a captain does who has not
/// been there: that it is one, who found it and what they called it. Before
/// it is found the page says nothing.
#[test]
fn a_station_goes_out_as_a_find_and_never_what_it_keeps() {
    let sky = sky();
    for station in sky.stations() {
        let mut house = new_house();
        house.map.chart.scout(station.at);
        told(&mut house, Some(IDA), Deed::Scouted { at: station.at });
        assert_eq!(snapshot(&house), snapshot(&new_house()));

        light(&mut house, station.at, Some("Last Lamp"));
        told(&mut house, Some(IDA), Deed::Lit { at: station.at });
        let stranger = station::known(&house.map, &house.finds, None);
        assert_eq!(stranger.len(), 1);
        assert_eq!(stranger[0].counter, None);

        let out = snapshot(&house);
        let find = &out.finds[0];
        assert_eq!(
            (find.name.as_str(), find.kind.as_str(), &find.finder),
            ("Last Lamp", "station", &Some("ida".to_string()))
        );
        assert!(out.log[0].words.ends_with(" and found a station."));
        let page = serde_json::to_string(&out).expect("json");
        let spec = station.kind.spec();
        let keeps = spec.keeps.iter().map(|kept| match kept.item {
            Item::Gun(gun) => gun.spec().name,
            Item::Part(part) => part.spec().name,
        });
        let secrets = [spec.kind, spec.looks].into_iter();
        for secret in secrets.chain(spec.keeper.iter().copied()).chain(keeps) {
            assert!(!page.contains(secret), "{secret:?} is in {page}");
        }
    }
}

#[test]
fn what_the_house_holds_together_goes_out_with_who_did_it() {
    let mut house = new_house();
    let (held, rising) = (at(38, 16), at(32, 22));
    for (at, state) in [
        (
            held,
            OutpostState::Standing {
                level: OutpostLevel::Yard,
                toward_next: Salvage(5),
            },
        ),
        (rising, OutpostState::Rising { paid: Salvage(12) }),
    ] {
        house.map.chart.light(at);
        house.map.outposts.push(OutpostOnMap { at, state });
    }
    house.plates.insert(
        held,
        vec![Giver {
            player: AtlasPlayer {
                user_id: TOMEK.0,
                username: "tomek".to_string(),
            },
            salvage: Salvage(60),
        }],
    );
    house.defenders.insert(held, vec![IDA]);
    house.map.sieges.push(Siege {
        id: SiegeId(Uuid::from_u128(5)),
        at: held,
        foe: FoeId::Lurk,
        needs: Wins(4),
        won_by: vec![IDA],
        opened_at: now(),
        closes_at: now() + Duration::hours(30),
    });
    let out = snapshot(&house);

    assert_eq!(
        [cell(&out, HOME), cell(&out, held), cell(&out, rising)].map(|cell| match cell {
            AtlasPublicCell::Lit { stands, .. } => stands,
            AtlasPublicCell::Dark | AtlasPublicCell::Deep => None,
        }),
        [
            Some(AtlasPublicMark::Home),
            Some(AtlasPublicMark::Besieged),
            Some(AtlasPublicMark::Rising)
        ]
    );
    assert_eq!(
        out.outposts[0].state,
        AtlasPublicOutpostState::Standing {
            level: "yard".to_string()
        }
    );
    assert_eq!(out.outposts[0].built_by, ["tomek"]);
    assert_eq!(out.outposts[0].held_by, ["ida"]);
    assert!(matches!(
        out.outposts[1].state,
        AtlasPublicOutpostState::Rising { paid: 12, to_go } if to_go > 0
    ));
    assert_eq!((out.sieges[0].won, out.sieges[0].needs), (1, 4));
}

#[tokio::test]
async fn it_is_written_when_the_map_says_something_new_with_the_picture_first() {
    let house = house().await;
    let mut client = house.test_db.db.get().await.expect("db client");
    let hang = async |now| {
        house.house(now).await;
        house.svc.hang_house_at(now).await.expect("hang")
    };
    let later = house.start + Duration::minutes(5);
    assert_eq!(hang(house.start).await, Hung::New);
    assert_eq!(hang(later).await, Hung::Same);

    let at = grounds().next().expect("a sector");
    let tx = client.transaction().await.expect("tx");
    let world = AtlasWorld::lock_open(&tx)
        .await
        .expect("lock")
        .expect("a world");
    let params = AtlasFindParams {
        world_id: world.id,
        finder_id: house.kira.id,
        at: spot(at),
        slot: 0,
        found_at: house.start,
    };
    let claimed = AtlasFind::claim_in_tx(&tx, params).await;
    assert!(claimed.expect("claim"));
    tx.commit().await.expect("commit");
    assert_eq!(hang(later).await, Hung::New);
    let sites = async || {
        AtlasPublicPicture::list_sites(&**client, world.id)
            .await
            .expect("sites")
    };
    assert_eq!(sites().await, []);

    let named = AtlasFind::name_by_user(
        &**client,
        world.id,
        house.kira.id,
        spot(at),
        0,
        "Low Lantern",
    )
    .await;
    assert!(named.expect("name"));
    let named_at = later + Duration::minutes(5);
    // Two replicas hear of it at once.
    let (one, two) = tokio::join!(hang(named_at), hang(named_at));
    assert!(one == Hung::New || two == Hung::New);
    assert_eq!(hang(named_at + Duration::minutes(5)).await, Hung::Same);

    let shown = AtlasPublic::find_open(&**client)
        .await
        .expect("find")
        .expect("a map");
    assert_eq!(shown.written_at, named_at);
    let find = &shown.snapshot.finds[0];
    assert_eq!(
        (find.name.as_str(), find.finder.as_deref()),
        ("Low Lantern", Some("kira"))
    );
    assert_eq!(sites().await, [find.site]);
    let picture = AtlasPublicPicture::find(&**client, world.id, find.site)
        .await
        .expect("find")
        .expect("a picture");
    assert_eq!(picture.lines.len(), 12);
    for line in &picture.lines {
        let across: usize = line.iter().map(|stroke| stroke.text.chars().count()).sum();
        assert_eq!(across, 32);
    }
}

/// Nobody asks for it: the worker that hears of a change writes it down.
#[tokio::test]
async fn the_worker_writes_it_after_it_read_the_map() {
    let house = house().await;
    let client = house.test_db.db.get().await.expect("db client");
    let find = async || AtlasPublic::find_open(&**client).await.expect("find");
    assert_eq!(find().await, None);

    let (signals_tx, signals) = tokio::sync::mpsc::unbounded_channel();
    let worker = house.svc.start_notify_worker(signals);
    signals_tx.send(Signal::Resync).expect("a worker");
    // It ends once it is through with what was sent.
    drop(signals_tx);
    worker.await.expect("worker");

    let written = find().await.expect("written");
    assert_eq!(written.snapshot.opened_at, house.start);
}
