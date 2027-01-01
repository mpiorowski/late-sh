//! What the tests of the pages share: a house a few days into its atlas,
//! and captains in the middle of things. Ships fly by the rules that fly
//! them in the game; only the map is laid out by hand.

use std::collections::HashMap;

use chrono::{DateTime, Days, Duration, TimeZone, Utc};
use late_core::models::atlas::AtlasPlayer;
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use uuid::Uuid;

use super::input::{Reply, handle};
use super::scene::Scene;
use super::state::{Ask, Pages};
use super::ui::{self, Drawn};
use crate::app::atlas::base::dock;
use crate::app::atlas::base::model::{OutpostLevel, OutpostState};
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::guns::GunId;
use crate::app::atlas::content::parts::PartId;
use crate::app::atlas::expedition::{RollSeed, Salvage};
use crate::app::atlas::house::bearing::{Bearing, Bearings};
use crate::app::atlas::house::ending;
use crate::app::atlas::house::model::{
    AdriftOnMap, Deed, HouseMap, LogLine, OldSignal, OutpostOnMap, OwnedWreck, Siege, Voice,
    WorldPhase,
};
use crate::app::atlas::name::SiteName;
use crate::app::atlas::records::{FindRecord, Giver, keepers, public_site};
use crate::app::atlas::service::command::{CaptainAnswer, CaptainDone};
use crate::app::atlas::service::rows::{HouseSnapshot, Memorial, ShipOut, Trip};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{CrewName, Item};
use crate::app::atlas::unit::{CaptainId, SiegeId, Wins, WreckId};
use crate::app::atlas::voyage::encounter;
use crate::app::atlas::voyage::flight;
use crate::app::atlas::voyage::model::{
    Cargo, Clock, Encounter, ExpeditionReport, HelmDone, HelmOrder, Situation, Told, Voyage, Wreck,
};
use crate::app::atlas::voyage::rumour::Ring;
use crate::app::atlas::world::{Coord, HOME, SiteSlot, World, WorldSeed};
use crate::app::input::ParsedInput;

pub(super) const SMALL: (u16, u16) = (78, 22);
pub(super) const LARGE: (u16, u16) = (118, 34);
pub(super) const ENTER: ParsedInput = ParsedInput::Byte(b'\r');
pub(super) const DOWN: ParsedInput = ParsedInput::Arrow(b'B');

pub(super) const ME: CaptainId = CaptainId(Uuid::from_u128(1));
pub(super) const IDA: CaptainId = CaptainId(Uuid::from_u128(2));
pub(super) const TOMEK: CaptainId = CaptainId(Uuid::from_u128(3));

pub(super) fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 14, 20, 15, 0)
        .single()
        .expect("a time")
}

pub(super) fn ago(hours: i64) -> DateTime<Utc> {
    now() - Duration::hours(hours)
}

/// Everything a page is drawn from, to be changed at will.
pub(super) struct Stage {
    pub captain: Captain,
    pub reports: Vec<ExpeditionReport>,
    pub house: HouseSnapshot,
    pub now: DateTime<Utc>,
    pub pages: Pages,
}

impl Stage {
    /// Docked at home with a new ship, under a map lit three sectors round.
    pub(super) fn new() -> Stage {
        let world = World::new(WorldSeed(7));
        let captain = dock::new_captain(&world, ME, now().date_naive());
        let mut stage = Stage {
            captain,
            reports: Vec::new(),
            house: HouseSnapshot {
                map: ending::open(world, 5),
                opened_at: ago(96),
                finds: HashMap::new(),
                plates: HashMap::new(),
                defenders: HashMap::new(),
                memorials: HashMap::new(),
                keepers: HashMap::new(),
                out: Vec::new(),
                log: Vec::new(),
                last_page: Vec::new(),
                captains: HashMap::from([
                    (ME, "mat".to_string()),
                    (IDA, "ida".to_string()),
                    (TOMEK, "tomek".to_string()),
                ]),
            },
            now: now(),
            pages: Pages::default(),
        };
        for at in Coord::all().filter(|at| *at != HOME && at.distance(HOME).0 <= 3) {
            stage.light(at, IDA);
        }
        stage
    }

    pub(super) fn scene(&self) -> Scene<'_> {
        Scene {
            me: ME,
            captain: &self.captain,
            reports: &self.reports,
            house: &self.house,
            clock: Clock {
                now: self.now,
                hour: std::time::Duration::from_secs(3600),
            },
        }
    }

    pub(super) fn map(&mut self) -> &mut HouseMap {
        &mut self.house.map
    }

    /// So many bearings, one a day up to today.
    pub(super) fn take_bearings(&mut self, taken: u8) {
        let today = self.now.date_naive();
        let mut bearings = Bearings::NONE;
        for ago in (0..taken).rev() {
            bearings.take(today - Days::new(ago.into()));
        }
        self.map().bearings = bearings;
        if bearings.is_fix() {
            self.fix();
        }
    }

    /// The house has its fix after as many as it has, and the source is on
    /// the chart with it.
    pub(super) fn fix(&mut self) {
        let map = self.map();
        map.bearings.fix();
        let source = Coord::all().find(|at| map.world.is_source(*at));
        map.chart.scout(source.expect("a source"));
    }

    /// A lit sector with what is there found and, for every other, named.
    pub(super) fn light(&mut self, at: Coord, by: CaptainId) {
        self.house.map.chart.light(at);
        let Some(site) = self.house.map.world.sector(at).site(SiteSlot::Main) else {
            return;
        };
        let name = (by != ME && (at.x() + at.y()) % 2 == 0)
            .then(|| SiteName::parse(&site.suggested_name()).expect("a name"));
        self.house.map.chart.find(at, SiteSlot::Main);
        self.house.finds.insert(
            at,
            vec![FindRecord {
                slot: SiteSlot::Main,
                site,
                name,
                finder: Some(AtlasPlayer {
                    user_id: by.0,
                    username: self.house.captains[&by].clone(),
                }),
                found_at: ago(20),
                web_path: public_site(at, SiteSlot::Main).path(1),
            }],
        );
    }

    pub(super) fn order(&mut self, order: HelmOrder) -> HelmDone {
        let clock = self.scene().clock;
        flight::act(
            &mut self.captain,
            ME,
            &self.house.map,
            order,
            clock,
            RollSeed(3),
        )
        .expect("an order the ship can follow")
    }

    pub(super) fn voyage(&mut self) -> &mut Voyage {
        match &mut self.captain.whereabouts {
            Whereabouts::Voyage(voyage) => voyage,
            other => panic!("not out by hand: {other:?}"),
        }
    }

    /// Out by hand at `at`, with nothing going on there.
    pub(super) fn fly_to(&mut self, at: Coord) {
        self.order(HelmOrder::Launch { from: HOME });
        let voyage = self.voyage();
        voyage.came_from = at;
        voyage.at = at;
        voyage.now = Situation::Clear;
    }

    pub(super) fn draw(&self, size: (u16, u16)) -> (String, Drawn) {
        let mut terminal =
            Terminal::new(TestBackend::new(size.0, size.1)).expect("a test terminal");
        let mut drawn = Drawn::default();
        terminal
            .draw(|frame| {
                let area = Rect::new(0, 0, size.0, size.1);
                drawn = ui::draw(frame, area, &self.pages, &self.scene(), "https://late.sh");
            })
            .expect("draw");
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..size.1)
            .map(|y| {
                let row: String = (0..size.0).map(|x| buffer[(x, y)].symbol()).collect();
                row.trim_end().to_string()
            })
            .collect();
        (rows.join("\n"), drawn)
    }

    pub(super) fn read(&self, size: (u16, u16)) -> String {
        self.draw(size).0
    }

    pub(super) fn press(&mut self, event: ParsedInput) -> Reply {
        let mut pages = std::mem::take(&mut self.pages);
        let reply = handle(&mut pages, &self.scene(), &Drawn::default(), &event);
        self.pages = pages;
        reply
    }

    /// The same with the page drawn first, for a key that asks what fitted.
    pub(super) fn press_at(&mut self, size: (u16, u16), event: ParsedInput) -> Reply {
        let drawn = self.draw(size).1;
        let mut pages = std::mem::take(&mut self.pages);
        let reply = handle(&mut pages, &self.scene(), &drawn, &event);
        self.pages = pages;
        reply
    }

    /// The cursor of the chart onto a sector.
    pub(super) fn look_at(&mut self, at: Coord) {
        let mut pages = std::mem::take(&mut self.pages);
        pages.look_at(&self.scene(), at);
        self.pages = pages;
    }

    /// What the game said to an order of a captain who was `before`, with
    /// nothing heard on the way.
    pub(super) fn answer(&mut self, told: Told, before: &Captain) {
        self.answer_hearing(told, Vec::new(), before);
    }

    pub(super) fn answer_hearing(&mut self, told: Told, heard: Vec<Ring>, before: &Captain) {
        let mut pages = std::mem::take(&mut self.pages);
        pages.answered(
            &CaptainAnswer::Done(CaptainDone::Helm { told, heard }),
            before,
            &self.scene(),
        );
        self.pages = pages;
    }

    pub(super) fn key(&mut self, key: char) -> Reply {
        self.press(ParsedInput::Char(key))
    }

    /// Turn to a page by its title.
    pub(super) fn turn_to(&mut self, title: &str) {
        for _ in 0..9 {
            let header = self.read(LARGE);
            let on = self.pages.tab(&self.scene()).map(|tab| tab.title());
            if on == Some(title) {
                return;
            }
            assert!(header.contains(title), "no page {title} in\n{header}");
            self.press(ParsedInput::Byte(b'\t'));
        }
        panic!("no way to {title}");
    }

    /// Down a list until its picked row says `words`.
    pub(super) fn pick(&mut self, words: &str) {
        for _ in 0..40 {
            let picked = self.read(LARGE);
            if picked
                .lines()
                .any(|row| row.contains('▸') && row.contains(words))
            {
                return;
            }
            self.press(DOWN);
        }
        panic!("no row says {words}:\n{}", self.read(LARGE));
    }
}

pub(super) fn command(reply: Reply) -> crate::app::atlas::service::command::CaptainCommand {
    match reply {
        Reply::Ask(Ask::Command(command)) => command,
        other => panic!("expected a command, got {other:?}"),
    }
}

/// The nearest dark sector that holds what is wanted, and a lit one to look
/// at it from.
pub(super) fn dark_with(stage: &Stage, wanted: impl Fn(Encounter) -> bool) -> (Coord, Coord) {
    let map = &stage.house.map;
    let at = Coord::all()
        .filter(|at| *at != HOME && !map.chart.is_lit(*at))
        .filter(|at| wanted(encounter::holds(&map.world, *at).encounter))
        .filter(|at| at.neighbours().any(|near| map.chart.is_lit(near)))
        .min_by_key(|at| at.distance(HOME))
        .expect("a sector like that at the edge of the light");
    let from = at
        .neighbours()
        .filter(|near| map.chart.is_lit(*near))
        .min_by_key(|near| near.distance(HOME))
        .expect("a lit neighbour");
    (at, from)
}

pub(super) fn is_nest(encounter: Encounter) -> bool {
    match encounter {
        Encounter::Nest(_) => true,
        Encounter::Event(_) | Encounter::Still | Encounter::OldSignal => false,
    }
}

/// Beside a nest that is scouted, with something in the hold and a scratch
/// on the ship, looking at it.
pub(super) fn by_a_nest() -> Stage {
    let mut stage = a_busy_house();
    let (nest, from) = dark_with(&stage, is_nest);
    stage.map().chart.scout(nest);
    stage.fly_to(from);
    stage.captain.ship.hull.0 = 21;
    stage.captain.ship.tank.0 = 6;
    stage.captain.ship.crew[1].health.0 = 58;
    stage.voyage().cargo = Cargo {
        salvage: Salvage(23),
        items: vec![Item::Gun(GunId::Needle)],
    };
    stage.look_at(nest);
    stage
}

/// Beside the first hunt of the day, looking at it.
pub(super) fn by_a_hunt() -> Stage {
    let mut stage = a_busy_house();
    let hunt = stage.scene().hunts()[0];
    let from = hunt
        .at
        .neighbours()
        .filter(|near| stage.house.map.chart.is_lit(*near) && stage.scene().hunt(*near).is_none())
        .min_by_key(|near| near.distance(HOME))
        .expect("a lit neighbour");
    stage.fly_to(from);
    stage.look_at(hunt.at);
    stage
}

/// Out with a part loose in the hold and another in the locker at home, on
/// the page that fits them.
pub(super) fn fitting_on_a_trip() -> Stage {
    let mut stage = a_busy_house();
    stage.fly_to(spot(2, 0));
    stage.voyage().cargo.items = vec![Item::Part(PartId::ALL[0])];
    stage.captain.locker = vec![Item::Part(PartId::ALL[1])];
    stage.turn_to("Fitting");
    stage.pick(PartId::ALL[0].spec().name);
    stage
}

/// In the event with a choice a new ship cannot take.
pub(super) fn in_an_event() -> Stage {
    let mut stage = Stage::new();
    let (at, _) = dark_with(&stage, |holds| !is_nest(holds));
    stage.fly_to(at);
    stage.voyage().now = Situation::Event {
        event: EventId::TappingHull,
    };
    stage
}

pub(super) fn spot(x: i32, y: i32) -> Coord {
    let (x, y) = (i32::from(HOME.x()) + x, i32::from(HOME.y()) + y);
    Coord::new(x, y).expect("a sector of the map")
}

/// A yard under siege, a post on its way, a wreck, a ship adrift and one
/// out, a grave, and a log.
pub(super) fn a_busy_house() -> Stage {
    let mut stage = Stage::new();
    let (yard, rising) = (spot(6, 1), spot(-6, -1));
    for x in 4..=7 {
        stage.light(spot(x, 1), TOMEK);
        stage.light(spot(-x, -1), IDA);
    }
    let house = &mut stage.house;
    house.map.outposts = vec![
        OutpostOnMap {
            at: yard,
            state: OutpostState::Standing {
                level: OutpostLevel::Yard,
                toward_next: Salvage(40),
            },
        },
        OutpostOnMap {
            at: rising,
            state: OutpostState::Rising { paid: Salvage(25) },
        },
    ];
    let giver = |captain: CaptainId, name: &str, salvage| Giver {
        player: AtlasPlayer {
            user_id: captain.0,
            username: name.to_string(),
        },
        salvage: Salvage(salvage),
    };
    house.plates = HashMap::from([
        (yard, vec![giver(IDA, "ida", 90), giver(ME, "mat", 60)]),
        (rising, vec![giver(TOMEK, "tomek", 25)]),
    ]);
    house.map.sieges = vec![Siege {
        id: SiegeId(Uuid::from_u128(40)),
        at: yard,
        foe: FoeId::Hiss,
        needs: Wins(4),
        won_by: vec![IDA],
        opened_at: ago(5),
        closes_at: now() + Duration::hours(43),
    }];
    house.map.wrecks = vec![OwnedWreck {
        wreck: Wreck {
            id: WreckId(Uuid::from_u128(50)),
            at: spot(-2, 1),
            cargo: Cargo {
                salvage: Salvage(18),
                items: vec![Item::Part(PartId::ALL[0])],
            },
            fell_at: ago(30),
        },
        owner: Some(TOMEK),
    }];
    house.map.adrift = vec![AdriftOnMap {
        captain: TOMEK,
        at: spot(7, 1),
    }];
    house.out = vec![
        ShipOut {
            captain: TOMEK,
            trip: Trip::Adrift {
                at: spot(7, 1),
                since: ago(3),
                tow_at: now() + Duration::hours(9),
            },
        },
        ShipOut {
            captain: IDA,
            trip: Trip::ByHand {
                from: HOME,
                at: spot(1, -3),
                left_at: ago(1),
            },
        },
    ];
    house.memorials = HashMap::from([(
        spot(-2, 1),
        vec![Memorial {
            name: CrewName("Marlo".to_string()),
            captain: Some(TOMEK),
            died_at: ago(30),
        }],
    )]);
    let line = |hours, captain: Option<CaptainId>, deed| LogLine {
        at: ago(hours),
        captain,
        deed,
    };
    let site = SiteSlot::Main;
    house.log = vec![
        line(3, Some(TOMEK), Deed::WentAdrift { at: spot(7, 1) }),
        line(
            4,
            Some(IDA),
            Deed::WaveBeaten {
                siege: SiegeId(Uuid::from_u128(40)),
                at: yard,
            },
        ),
        line(
            5,
            None,
            Deed::SiegeOpened {
                siege: SiegeId(Uuid::from_u128(40)),
                at: yard,
                needs: Wins(4),
                closes_at: now() + Duration::hours(43),
            },
        ),
        line(6, Some(ME), Deed::Lit { at: spot(-7, -1) }),
        line(
            6,
            Some(ME),
            Deed::Found {
                at: spot(-7, -1),
                slot: site,
            },
        ),
        line(
            21,
            Some(TOMEK),
            Deed::OutpostGiven {
                at: rising,
                salvage: Salvage(25),
            },
        ),
        line(21, Some(TOMEK), Deed::OutpostStarted { at: rising }),
        line(
            30,
            Some(TOMEK),
            Deed::Wrecked {
                at: spot(-2, 1),
                by: FoeId::Lurk,
                cargo: Cargo {
                    salvage: Salvage(18),
                    items: vec![Item::Part(PartId::ALL[0])],
                },
            },
        ),
        line(
            30,
            Some(TOMEK),
            Deed::CrewLost {
                at: spot(-2, 1),
                name: CrewName("Marlo".to_string()),
            },
        ),
        line(
            44,
            None,
            Deed::OutpostRaised {
                at: yard,
                to: OutpostLevel::Yard,
            },
        ),
        line(
            50,
            Some(IDA),
            Deed::Named {
                at: spot(1, 1),
                slot: site,
            },
        ),
        line(96, None, Deed::WorldOpened),
    ];
    stage
}

/// What the dark is on in [`the_front`], the nearest to home first.
pub(super) fn dim_ground() -> [Coord; 3] {
    [spot(10, 1), spot(11, 1), spot(10, 2)]
}

/// Beside the first of it, a sector the dark has that something was found in.
pub(super) fn lost_ground() -> Coord {
    let [dim, ..] = dim_ground();
    let world = World::new(WorldSeed(7));
    [
        spot(11, 2),
        spot(10, 0),
        spot(11, 0),
        spot(9, 2),
        spot(9, 0),
    ]
    .into_iter()
    .filter(|at| at.neighbours().any(|near| near == dim))
    .find(|at| world.sector(*at).site(SiteSlot::Main).is_some())
    .expect("a sector with something in it")
}

/// The house pushed past its yard, Cold Lantern, and the dark pushes back:
/// three sectors dim, two lost last night, one held and one taken back.
pub(super) fn the_front() -> Stage {
    let mut stage = a_busy_house();
    let yard = spot(6, 1);
    let dim = dim_ground();
    let lost = [lost_ground(), spot(12, 1)];
    for at in [spot(8, 1), spot(9, 1)].into_iter().chain(dim).chain(lost) {
        stage.light(at, IDA);
    }
    let name = |words: &str| Some(SiteName::parse(words).expect("a name"));
    let finds = &mut stage.house.finds;
    finds.get_mut(&yard).expect("a find")[0].name = name("Cold Lantern");
    finds.get_mut(&lost[0]).expect("a find")[0].name = name("Low Orchard");
    let chart = &mut stage.house.map.chart;
    dim.into_iter().for_each(|at| chart.dim(at));
    lost.into_iter().for_each(|at| chart.take(at));
    let line = |hours, captain: Option<CaptainId>, deed| LogLine {
        at: ago(hours),
        captain,
        deed,
    };
    let past = yard;
    stage.house.log.extend([
        line(2, Some(IDA), Deed::Held { at: spot(9, 1) }),
        line(7, Some(TOMEK), Deed::TakenBack { at: spot(8, 1) }),
        line(
            20,
            None,
            Deed::WentDim {
                past,
                sectors: [dim.as_slice(), &[spot(9, 1)]]
                    .concat()
                    .try_into()
                    .expect("some went dim"),
            },
        ),
        line(
            20,
            None,
            Deed::Lost {
                past,
                sectors: lost.to_vec().try_into().expect("some were lost"),
            },
        ),
    ]);
    let log = &mut stage.house.log;
    log.sort_by_key(|line| std::cmp::Reverse(line.at));
    stage.house.keepers = keepers(log);
    stage
}

/// Out on a dim sector, looking at it.
pub(super) fn on_a_dim_sector() -> Stage {
    let mut stage = the_front();
    stage.fly_to(dim_ground()[0]);
    stage
}

/// Beside ground the dark took, looking at it.
pub(super) fn by_lost_ground() -> Stage {
    let mut stage = on_a_dim_sector();
    stage.look_at(lost_ground());
    stage
}

/// What the station of a scene has on its counter.
#[derive(Clone, Copy)]
pub(super) enum Keeps {
    Gun,
    Part,
}

/// Beside a station ida found, which this captain has never been to, looking
/// at it. It is the nearest to home of those that keep such a thing.
pub(super) fn by_a_station(keeps: Keeps) -> Stage {
    let mut stage = a_busy_house();
    let at = station_with(&stage, keeps);
    let from = at
        .neighbours()
        .min_by_key(|near| near.distance(HOME))
        .expect("a sector beside it");
    stage.light(from, IDA);
    stage.light(at, IDA);
    let name = SiteName::parse("Last Lamp").expect("a name");
    stage.house.finds.get_mut(&at).expect("a find")[0].name = Some(name);
    stage.captain.bank = Salvage(120);
    stage.fly_to(from);
    stage.look_at(at);
    stage
}

fn station_with(stage: &Stage, keeps: Keeps) -> Coord {
    let stations = stage.house.map.world.stations().iter();
    let such = stations.filter(|station| match (keeps, station.kind.spec().keeps[0].item) {
        (Keeps::Gun, Item::Gun(_)) | (Keeps::Part, Item::Part(_)) => true,
        (Keeps::Gun, Item::Part(_)) | (Keeps::Part, Item::Gun(_)) => false,
    });
    such.map(|station| station.at)
        .min_by_key(|at| at.distance(HOME))
        .expect("a station that keeps one")
}

/// There for the first time, with the keeper talking.
pub(super) fn at_a_station(keeps: Keeps) -> Stage {
    let mut stage = by_a_station(keeps);
    let to = stage.pages.cursor(&stage.scene());
    let before = stage.captain.clone();
    let done = stage.order(HelmOrder::Jump { to });
    stage.answer_hearing(done.told, done.heard, &before);
    stage
}

/// Docked at the yard with the road home dark, looking at the ship.
pub(super) fn at_a_cut_off_dock() -> Stage {
    let mut stage = a_busy_house();
    stage.captain.whereabouts = Whereabouts::Docked { at: spot(6, 1) };
    for y in -4..=4 {
        let at = spot(4, y);
        if stage.house.map.chart.is_lit(at) {
            stage.map().chart.take(at);
        }
    }
    stage.turn_to("Chart");
    stage
}

/// The atlas is done and everybody is on its last page.
pub(super) fn at_the_end() -> Stage {
    use crate::app::atlas::house::model::Tally;
    let mut stage = a_busy_house();
    let tally = |captain, lit, named, given, defended| Tally {
        captain,
        lit,
        named,
        given: Salvage(given),
        defended,
    };
    stage.house.last_page = vec![
        tally(IDA, 212, 140, 860, 9),
        tally(ME, 155, 121, 1240, 12),
        tally(TOMEK, 47, 12, 90, 1),
    ];
    let phase: WorldPhase = ending::close(ago(4));
    stage.map().phase = phase;
    stage
}

/// The source is known, one voice is silent and another half way there.
pub(super) fn by_the_signal() -> Stage {
    let mut stage = a_busy_house();
    stage.take_bearings(Bearing::FIX.get());
    // Enough of them that a voice takes three.
    stage.map().active = 18;
    let OldSignal::Singing { voices } = &mut stage.map().signal else {
        panic!("a world that has just begun");
    };
    voices[1] = Voice::Silent {
        until: now() + Duration::hours(30),
    };
    voices[2] = Voice::Sings {
        needs: Wins(3),
        won_by: vec![ME],
        last_win: Some(ago(2)),
    };
    stage.turn_to("House");
    stage
}

pub(super) fn picking_a_voice() -> Stage {
    let mut stage = by_the_signal();
    let source = stage.scene().source().expect("it is scouted");
    stage.fly_to(source);
    stage.key('w');
    stage
}
