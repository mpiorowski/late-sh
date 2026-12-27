//! What a person sees of the atlas, on the 80 by 24 terminal it must fit.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use ratatui::{Frame, Terminal, backend::TestBackend, buffer::Buffer, layout::Rect, style::Color};

use super::card_ui::{self, CardView, Place, Plate};
use super::expedition::{Bases, Chart, OUTPOST_COST, Outpost, Reach, Salvage, ShipPoints};
use super::picture;
use super::ui::{self, AtlasView, Draft, Find, Gauge, Hint, MapGrid, Rising, Stays, Trip};
use super::world::{Coord, Danger, HEIGHT, HOME, SiteSlot, WALL_RADIUS, WIDTH, World, WorldSeed};
use crate::app::common::composer::new_themed_textarea;

const KEYS: [Hint; 2] = [
    Hint {
        key: "arrows",
        words: "move",
        stays: Stays::WithRoom(1),
    },
    Hint {
        key: "Enter",
        words: "launch",
        stays: Stays::Always,
    },
];

/// What the root leaves a page of an 80 by 24 terminal, inside its frame.
const PAGE: (u16, u16) = (78, 22);

fn at(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap()
}

/// A house a week in: a disc of lit sectors round home, an outpost at its
/// edge, another being built, a sector somebody fled, and ships out.
struct House {
    fled: Coord,
    world: World,
    chart: Chart,
    bases: Bases,
    rising: Vec<Rising>,
    finds: HashMap<Coord, Vec<Find>>,
    mine: Option<Trip>,
    others: Vec<Trip>,
}

const OUTPOST: (i32, i32) = (37, 16);
const RISING: (i32, i32) = (28, 13);
/// The first sector past the wall, east of home.
const DEEP: (i32, i32) = (47, 16);

fn house() -> House {
    let world = World::new(WorldSeed(7));
    let mut chart = Chart::dark();
    let mut finds = HashMap::new();
    for sector in Coord::all() {
        let near = sector.distance(HOME).0 <= 3 || sector.distance(at(35, 16)).0 <= 2;
        if !near && sector != at(RISING.0, RISING.1) && sector != at(DEEP.0, DEEP.1) {
            continue;
        }
        chart.light(sector);
        if let Some(site) = world.sector(sector).site(SiteSlot::Main) {
            finds.insert(
                sector,
                vec![Find {
                    name: (sector.x() % 2 == 0).then(|| site.suggested_name()),
                    site,
                    finder: Some("mira".to_string()),
                    found_on: NaiveDate::from_ymd_opt(2026, 5, 3).unwrap(),
                }],
            );
        }
    }
    // Only a sector with a danger to it turns a ship back.
    let outpost = at(OUTPOST.0, OUTPOST.1);
    let fled = Coord::all()
        .find(|sector| {
            sector.distance(outpost).0 == 4
                && !chart.is_lit(*sector)
                && world.sector(*sector).danger == Danger::Rough
        })
        .expect("a rough sector by the outpost");
    chart.scout(fled);
    let trip = |captain: &str, from, target, gone: i64| Trip {
        captain: Some(captain.to_string()),
        from,
        target,
        launched_at: now() - Duration::hours(gone),
        lands_at: now() + Duration::hours(24 - gone),
    };
    House {
        fled,
        world,
        chart,
        bases: Bases::new(vec![at(OUTPOST.0, OUTPOST.1)]),
        rising: vec![Rising {
            at: at(RISING.0, RISING.1),
            outpost: Outpost::with(Salvage(12)),
        }],
        finds,
        mine: Some(trip("mat", HOME, at(31, 24), 12)),
        others: vec![trip("ola", at(OUTPOST.0, OUTPOST.1), at(42, 16), 10)],
    }
}

impl House {
    fn view(&self, cursor: Coord) -> AtlasView<'_> {
        AtlasView {
            world: &self.world,
            chart: &self.chart,
            bases: &self.bases,
            rising: &self.rising,
            finds: &self.finds,
            mine: self.mine.as_ref(),
            others: &self.others,
            reach: Reach::Near,
            cursor,
            ship: ShipPoints::new(8).unwrap(),
            draft: Draft {
                fuel: 5,
                scanner: 2,
                hold: 1,
            },
            focus: Some(Gauge::Fuel),
            salvage: Salvage(14),
            reports: 0,
            now: now(),
            keys: &KEYS,
        }
    }

    /// A dark sector the starting tank reaches.
    fn dark(&self) -> Coord {
        at(31, 20)
    }

    /// A lit sector with a named find.
    fn named(&self) -> Coord {
        Coord::all()
            .find(|sector| match self.finds.get(sector) {
                Some(finds) => finds[0].name.is_some() && sector.distance(HOME).0 <= 3,
                None => false,
            })
            .expect("a named find")
    }
}

fn render<T>(size: (u16, u16), draw: impl FnOnce(&mut Frame, Rect) -> T) -> (Buffer, T) {
    let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).expect("terminal");
    let mut draw = Some(draw);
    let mut landed = None;
    terminal
        .draw(|frame| {
            let area = frame.area();
            landed = draw.take().map(|draw| draw(frame, area));
        })
        .expect("draw");
    (terminal.backend().buffer().clone(), landed.expect("drawn"))
}

fn rows(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

fn page(view: &AtlasView<'_>) -> (Buffer, MapGrid) {
    let (buffer, grid) = render(PAGE, |frame, area| ui::draw(frame, area, view));
    (buffer, grid.expect("room for a map"))
}

/// The panel's rows, from the right of the rule.
fn panel(view: &AtlasView<'_>) -> Vec<String> {
    rows(&page(view).0)
        .iter()
        .map(|row| {
            let words: String = row.chars().skip(usize::from(PAGE.0) - 30).collect();
            words.trim_end().to_string()
        })
        .collect()
}

/// The panel as one line of words, so a sentence reads whole where it wraps.
fn words(view: &AtlasView<'_>) -> String {
    let rows: Vec<String> = panel(view);
    let joined = rows.join(" ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The two cells a sector is drawn in, and the fill under them.
fn sector(buffer: &Buffer, grid: MapGrid, wanted: Coord) -> (String, Color) {
    let area = buffer.area;
    let (x, y) = area
        .positions()
        .map(|spot| (spot.x, spot.y))
        .find(|(x, y)| grid.sector_at(*x, *y) == Some(wanted))
        .expect("the sector is on screen");
    let (left, right) = (&buffer[(x, y)], &buffer[(x + 1, y)]);
    (format!("{}{}", left.symbol(), right.symbol()), left.bg)
}

#[test]
fn each_kind_of_sector_has_its_own_mark() {
    let house = house();
    let view = house.view(house.dark());
    let (buffer, grid) = page(&view);
    let mark = |wanted| sector(&buffer, grid, wanted).0;
    assert!(mark(HOME).starts_with('⌂'));
    assert!(mark(at(OUTPOST.0, OUTPOST.1)).starts_with('▲'));
    assert!(mark(at(RISING.0, RISING.1)).starts_with('△'));
    assert!(mark(house.fled).starts_with('x'));
    assert!(mark(house.named()).ends_with('*'));
    // Halfway there, and pointed down the map.
    assert!(mark(at(32, 20)).ends_with('v'));
    assert!(mark(at(31, 24)).ends_with('o'));
    // A dark sector shows its forecast while the tank reaches it.
    assert!(["·", "~", "!"].contains(&mark(at(31, 21)).trim()));
    assert_eq!(mark(at(22, 24)), "  ");

    // Lit ground is filled, dark ground is the terminal's own.
    assert_ne!(sector(&buffer, grid, house.named()).1, Color::Reset);
    assert_eq!(sector(&buffer, grid, at(31, 21)).1, Color::Reset);
}

#[test]
fn a_signal_gets_brighter_all_the_way_to_the_source() {
    let light = |reading| match ui::heat_at(reading) {
        Color::Rgb(r, g, b) => u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114,
        other => panic!("heat is rgb, got {other:?}"),
    };
    for reading in 1..=100 {
        assert!(
            light(reading) >= light(reading - 1),
            "{reading} is darker than the reading under it"
        );
    }
}

/// The cursor stays on screen at every corner of the world, and a click
/// lands on the sector it is drawn over.
#[test]
fn the_map_follows_the_cursor_to_every_edge() {
    let house = house();
    let (right, bottom) = (i32::from(WIDTH) - 1, i32::from(HEIGHT) - 1);
    for cursor in [
        at(0, 0),
        at(right, 0),
        at(0, bottom),
        at(right, bottom),
        HOME,
    ] {
        let (buffer, grid) = page(&house.view(cursor));
        sector(&buffer, grid, cursor);
        // The panel is no part of the map.
        assert_eq!(grid.sector_at(PAGE.0 - 1, 5), None);
    }
    // A big terminal shows all of it.
    let (_, grid) = render((200, 50), |frame, area| {
        ui::draw(frame, area, &house.view(HOME))
    });
    let grid = grid.expect("room for a map");
    let shown = (0..200)
        .flat_map(|x| (0..50).map(move |y| (x, y)))
        .filter_map(|(x, y)| grid.sector_at(x, y))
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(shown.len(), Coord::all().count());
}

#[test]
fn the_wall_hides_what_is_past_it_until_the_player_may_cross() {
    let house = house();
    let deep = at(DEEP.0, DEEP.1);
    assert_eq!(deep.distance(HOME).0, WALL_RADIUS.0 + 1);

    let near = house.view(deep);
    let (buffer, grid) = page(&AtlasView {
        cursor: at(DEEP.0 - 1, DEEP.1),
        ..house.view(deep)
    });
    assert_eq!(sector(&buffer, grid, deep).1, Color::Reset);
    let said = words(&near);
    assert!(said.contains("Static. No reading from here."), "{said}");
    assert!(said.contains("Past the wall."), "{said}");
    assert!(!said.contains("signal"), "{said}");

    let far = AtlasView {
        reach: Reach::Deep,
        ..house.view(deep)
    };
    let said = words(&far);
    assert!(said.contains("Sector 47,16 lit"), "{said}");
    assert!(!said.contains("Static"), "{said}");
    let (buffer, grid) = page(&AtlasView {
        cursor: at(DEEP.0 - 1, DEEP.1),
        reach: Reach::Deep,
        ..house.view(deep)
    });
    assert_ne!(sector(&buffer, grid, deep).1, Color::Reset);
}

#[test]
fn the_panel_reads_a_dark_a_fled_and_a_lit_sector_apart() {
    let house = house();
    let dark = words(&house.view(house.dark()));
    assert!(dark.contains("Sector 31,20 dark"), "{dark}");
    assert!(dark.contains("4 sectors from home"), "{dark}");
    assert!(dark.contains("Forecast: "), "{dark}");

    let fled = house.fled;
    let danger = house.world.sector(fled).danger.label();
    let said = words(&house.view(fled));
    assert!(said.contains(&format!("Danger: {danger}")), "{said}");
    assert!(said.contains("A ship turned back here."), "{said}");

    let named = house.named();
    let find = &house.finds[&named][0];
    let lit = words(&house.view(named));
    for part in [
        find.name.as_deref().unwrap(),
        find.site.kind.label(),
        find.site.kind.rarity().label(),
        &format!("signal {}", find.site.signal.get()),
        "found by mira",
    ] {
        assert!(lit.contains(part), "no {part:?} in {lit}");
    }
    assert!(!lit.contains("Forecast"), "{lit}");

    let rising = words(&house.view(at(RISING.0, RISING.1)));
    let paid = format!("Outpost: 12 of {} salvage in", OUTPOST_COST.0);
    assert!(rising.contains(&paid), "{rising}");
}

/// Every answer to a packing, in its own words.
#[test]
fn the_ship_says_what_its_packing_comes_to() {
    let house = house();
    let said = |cursor, fuel, scanner, hold| {
        words(&AtlasView {
            draft: Draft {
                fuel,
                scanner,
                hold,
            },
            ..house.view(cursor)
        })
    };
    let dark = house.dark();
    let far = at(24, 24);
    let away = house.bases.nearest(far).1.0;
    let out_of_range = format!("Out of range: {away} sectors away, fuel for 5.");
    for (words, answer) in [
        (said(dark, 5, 1, 0), "2 points left to place."),
        (said(dark, 5, 2, 2), "1 point too many. Take some out."),
        (said(HOME, 5, 2, 1), "The ship is already home."),
        (
            said(at(DEEP.0, DEEP.1), 5, 2, 1),
            "Past the wall. Your ship cannot go there.",
        ),
        (said(far, 5, 2, 1), &out_of_range),
        (said(house.named(), 8, 0, 0), "Safe way in,"),
    ] {
        assert!(words.contains(answer), "no {answer:?} in {words}");
    }

    // Against a forecast, short and not: the fled sector is known to be
    // rough, which costs two.
    let fled = house.fled;
    let needed = house.bases.nearest(fled).1.0 + 2;
    let enough = said(fled, 8, 0, 0);
    let spare = format!("{} fuel to spare. The ship gets in.", 8 - needed);
    assert!(enough.contains(&spare), "no {spare:?} in {enough}");
    let short = said(fled, needed - 1, 8 - (needed - 1), 0);
    assert!(
        short.contains("1 fuel short. The ship will turn back."),
        "{short}"
    );
}

/// The longest things the panel can hold, on the smallest page.
#[test]
fn a_small_page_keeps_the_ship_and_the_keys() {
    let house = house();
    for cursor in [house.dark(), house.named(), at(RISING.0, RISING.1), HOME] {
        let (buffer, _) = page(&house.view(cursor));
        let rows = rows(&buffer);
        let all = rows.join("\n");
        for part in [
            "Your ship",
            "Fuel",
            "Scanner",
            "Hold",
            "In flight to 31,24: 12h 0m",
            "Salvage 14",
        ] {
            assert!(all.contains(part), "no {part:?} in\n{all}");
        }
        assert!(rows[21].contains("Enter launch"), "{}", rows[21]);
    }
    // Everything one sector can hold: three finds, an outpost going up and a
    // ship on its way.
    let mut crowded = self::house();
    let full = at(RISING.0, RISING.1);
    let site = house.finds[&house.named()][0].site;
    let finds = ["Lantern", "Second Lantern", "Third Lantern"].map(|name| Find {
        site,
        name: Some(name.to_string()),
        finder: Some("mira".to_string()),
        found_on: now().date_naive(),
    });
    crowded.finds.insert(full, finds.to_vec());
    crowded.others[0].target = full;
    crowded.others[0].captain = None;
    let said = words(&crowded.view(full));
    for part in [
        "Lantern",
        "Second Lantern",
        "Third Lantern",
        "12 of",
        "someone lands here in 14h 0m",
        "Salvage 14",
    ] {
        assert!(said.contains(part), "no {part:?} in {said}");
    }

    let home = AtlasView {
        mine: None,
        ..house.view(HOME)
    };
    assert!(words(&home).contains("The ship is home."));
    let back = AtlasView { reports: 1, ..home };
    assert!(words(&back).contains("The ship is back. Press o."));
    let out = AtlasView {
        reports: 2,
        ..house.view(HOME)
    };
    let said = words(&out);
    for part in ["In flight to 31,24", "2 reports waiting. Press o."] {
        assert!(said.contains(part), "no {part:?} in {said}");
    }
}

#[test]
fn the_card_shows_the_find_and_takes_its_name() {
    let house = house();
    let sector = house.named();
    let find = &house.finds[&sector][0];
    let picture = picture::draw(find.site.kind, find.site.seed);
    let name = find.name.as_deref().unwrap();
    let card = |plate| {
        let view = CardView {
            picture: &picture,
            site: find.site,
            at: sector,
            plate,
            finder: find.finder.as_deref(),
            found_on: find.found_on,
            place: Place {
                number: 2,
                total: 3,
            },
            keys: &KEYS,
        };
        let (buffer, ()) = render((80, 24), |frame, area| card_ui::draw(frame, area, &view));
        rows(&buffer).join("\n")
    };

    let named = card(Plate::Named(name));
    for line in picture.plain().lines() {
        assert!(named.contains(line), "the picture lost a row:\n{named}");
    }
    for part in [
        name,
        find.site.kind.label(),
        find.site.kind.rarity().label(),
        "signal",
        "found by mira",
        "3 May 2026",
        &format!("{},{}", sector.x(), sector.y()),
        "Enter launch",
        "2 of 3",
    ] {
        assert!(named.contains(part), "no {part:?} in\n{named}");
    }
    assert!(!named.contains("Name:"), "{named}");

    let input = |typed: &str| {
        let mut input = new_themed_textarea("", ratatui_textarea::WrapMode::None, true);
        input.insert_str(typed);
        input
    };
    let (empty, lamplight) = (input(""), input("Lamplight"));
    assert!(card(Plate::Unnamed).contains("Not named yet"));
    let suggested = card(Plate::Naming {
        input: &empty,
        suggested: name,
    });
    assert!(suggested.contains(&format!("Name: {name}")), "{suggested}");
    let typed = card(Plate::Naming {
        input: &lamplight,
        suggested: name,
    });
    assert!(typed.contains("Name: Lamplight"), "{typed}");
    assert!(!typed.contains(name), "{typed}");
}
