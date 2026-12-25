//! The helm as a player drives it: keys in, and what is on the page after.

use chrono::NaiveDate;
use ratatui::{Terminal, backend::TestBackend};

use super::card_ui::Plate;
use super::expedition::{Loadout, ShipPoints};
use super::input::{Reply, handle_escape, handle_event, hints};
use super::state::{Ask, CardFind, Helm};
use super::ui::{Draft, Gauge};
use super::world::{
    Coord, HEIGHT, HOME, HiddenSlot, SUGGESTED_NAME_MAX, Site, SiteSlot, WIDTH, World, WorldSeed,
};
use crate::app::common::primitives::hint_line;
use crate::app::input::ParsedInput::{self, Arrow, BackTab, Byte, Char, ShiftArrow};

const UP: ParsedInput = Arrow(b'A');
const DOWN: ParsedInput = Arrow(b'B');
const RIGHT: ParsedInput = Arrow(b'C');
const LEFT: ParsedInput = Arrow(b'D');
const TAB: ParsedInput = Byte(b'\t');
const ENTER: ParsedInput = Byte(b'\r');

/// Everything the page shows of a helm.
#[derive(Debug, PartialEq)]
struct Hand {
    cursor: Coord,
    draft: Draft,
    focus: Option<Gauge>,
    card: Option<Name>,
}

/// The name on the card that is up.
#[derive(Debug, PartialEq)]
enum Name {
    Kept(String),
    Typed(String),
}

fn hand(helm: &Helm) -> Hand {
    Hand {
        cursor: helm.cursor(),
        draft: helm.draft(),
        focus: helm.focus(),
        card: helm.card(&[]).map(|card| match card.plate {
            Plate::Named(name) => Name::Kept(name.to_string()),
            Plate::Naming { input, .. } => Name::Typed(input.lines().join(" ")),
        }),
    }
}

fn helm() -> Helm {
    Helm::new(ShipPoints::new(8).expect("a ship"))
}

fn press(helm: &mut Helm, event: ParsedInput) -> Reply {
    handle_event(helm, None, &event)
}

/// A player's own find, waiting for a name, in a hidden slot.
const SLOT: SiteSlot = SiteSlot::Hidden(HiddenSlot::Two);

fn find() -> CardFind {
    let world = World::new(WorldSeed(7));
    let (at, site): (Coord, Site) = Coord::all()
        .find_map(|at| Some((at, world.sector(at).site(SiteSlot::Main)?)))
        .expect("a site");
    CardFind {
        at,
        site,
        finder: "mira".to_string(),
        found_on: NaiveDate::from_ymd_opt(2026, 5, 3).unwrap(),
    }
}

/// A trip set up from the keyboard, start to finish: out to a sector, two
/// points of fuel into the scanner and the hold, and away.
#[test]
fn a_trip_is_aimed_packed_and_launched() {
    let mut helm = helm();
    for event in [
        RIGHT,
        Char('l'),
        UP,
        ShiftArrow(b'C'),
        Byte(b'J'),
        TAB,
        LEFT,
        Char('h'),
        DOWN,
        RIGHT,
        DOWN,
        RIGHT,
        // The ship is full, so nothing.
        RIGHT,
        // The list ends here.
        DOWN,
    ] {
        assert_eq!(press(&mut helm, event), Reply::Taken);
    }
    let target = Coord::new(i32::from(HOME.x()) + 7, i32::from(HOME.y()) + 4).unwrap();
    let packed = Draft {
        fuel: 4,
        scanner: 2,
        hold: 2,
    };
    assert_eq!(
        hand(&helm),
        Hand {
            cursor: target,
            draft: packed,
            focus: Some(Gauge::Hold),
            card: None,
        }
    );

    let launch = Reply::Ask(Ask::Launch {
        target,
        loadout: Loadout::new(ShipPoints::new(8).unwrap(), 4, 2, 2).unwrap(),
    });
    assert_eq!(press(&mut helm, ENTER), launch);
    assert_eq!(press(&mut helm, TAB), Reply::Taken);
    assert_eq!(helm.focus(), None);
    assert_eq!(press(&mut helm, ENTER), launch, "the same from the map");

    // A ship with a point on the dock stays home.
    press(&mut helm, BackTab);
    press(&mut helm, LEFT);
    assert_eq!(press(&mut helm, ENTER), Reply::Taken);
}

#[test]
fn a_gauge_spends_what_the_ship_has_and_no_more() {
    let mut helm = helm();
    let full = helm.draft();
    press(&mut helm, TAB);
    press(&mut helm, RIGHT);
    assert_eq!(helm.draft(), full);
    for _ in 0..20 {
        press(&mut helm, LEFT);
    }
    assert_eq!(helm.draft(), Draft { fuel: 0, ..full });
    for _ in 0..20 {
        press(&mut helm, RIGHT);
    }
    assert_eq!(helm.draft(), full);
}

#[test]
fn the_cursor_stops_at_the_edge_of_the_map() {
    let mut helm = helm();
    for (step, stride, x, y) in [
        (LEFT, 'H', 0, HOME.y()),
        (UP, 'K', 0, 0),
        (RIGHT, 'L', WIDTH - 1, 0),
        (DOWN, 'J', WIDTH - 1, HEIGHT - 1),
    ] {
        for _ in 0..WIDTH {
            press(&mut helm, Char(stride));
        }
        press(&mut helm, step);
        let corner = Coord::new(i32::from(x), i32::from(y)).unwrap();
        assert_eq!(helm.cursor(), corner);
    }
}

#[test]
fn what_the_map_asks_for_is_about_the_sector_under_the_cursor() {
    let mut helm = helm();
    press(&mut helm, RIGHT);
    let at = helm.cursor();
    for (key, ask) in [
        ('o', Ask::OpenLanded),
        ('u', Ask::UpgradeShip),
        ('b', Ask::StartOutpost { at }),
        ('s', Ask::GiveSalvage { to: at }),
        ('q', Ask::Leave),
    ] {
        assert_eq!(press(&mut helm, Char(key)), Reply::Ask(ask));
    }
    // The global keys stay global.
    for key in ['0', '7', '?', '`', 'm', '+', '-', 'v'] {
        assert_eq!(press(&mut helm, Char(key)), Reply::Ignored, "{key}");
    }
}

#[test]
fn a_name_is_typed_kept_or_left_to_the_suggestion() {
    let find = find();
    let keep = |name: &str| {
        Reply::Ask(Ask::KeepName {
            at: find.at,
            slot: SLOT,
            name: name.to_string(),
        })
    };
    let mut helm = helm();
    helm.name_find(find.clone(), SLOT);
    let suggested = keep(&find.site.suggested_name());
    assert_eq!(press(&mut helm, ENTER), suggested);
    // Spaces are not a name.
    press(&mut helm, Char(' '));
    assert_eq!(press(&mut helm, ENTER), suggested);

    // The page's own keys are letters here, and Tab goes nowhere.
    for ch in "q7 hub".chars() {
        assert_eq!(press(&mut helm, Char(ch)), Reply::Taken);
    }
    assert_eq!(press(&mut helm, TAB), Reply::Taken);
    assert_eq!(press(&mut helm, ENTER), keep("q7 hub"));

    // Typed or pasted, a name stops at the limit.
    press(&mut helm, ParsedInput::Paste(vec![b'x'; 60]));
    press(&mut helm, Char('y'));
    let cut = format!(" q7 hub{}", "x".repeat(SUGGESTED_NAME_MAX - 7));
    assert_eq!(
        hand(&helm).card,
        Some(Name::Typed(cut.clone())),
        "cut at {SUGGESTED_NAME_MAX}"
    );
    assert_eq!(press(&mut helm, ENTER), keep(cut.trim()));
}

#[test]
fn esc_puts_away_what_is_up_before_it_leaves_the_page() {
    let mut helm = helm();
    let map = hand(&helm);

    helm.name_find(find(), SLOT);
    assert_eq!(handle_escape(&mut helm), Reply::Taken);
    assert_eq!(hand(&helm), map);

    helm.show_find(find(), "Lamplight".to_string());
    assert_eq!(hand(&helm).card, Some(Name::Kept("Lamplight".to_string())));
    assert_eq!(handle_escape(&mut helm), Reply::Taken);
    assert_eq!(hand(&helm), map);

    press(&mut helm, TAB);
    assert_eq!(handle_escape(&mut helm), Reply::Taken);
    assert_eq!(hand(&helm), map);

    assert_eq!(handle_escape(&mut helm), Reply::Ask(Ask::Leave));
}

/// The hints of every mode fit the row they are drawn on in an 80 column
/// terminal: the page's own width, and the card's.
#[test]
fn the_hints_fit_an_80_column_terminal() {
    let mut helm = helm();
    let width = |helm: &Helm| hint_line(&hints(helm)).width();
    assert!(width(&helm) <= 78, "{}", width(&helm));
    press(&mut helm, TAB);
    assert!(width(&helm) <= 78, "{}", width(&helm));
    helm.name_find(find(), SLOT);
    let naming = hints(&helm);
    assert!(width(&helm) <= 38, "{}", width(&helm));

    // And they reach the card.
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("terminal");
    terminal
        .draw(|frame| {
            let view = helm.card(&naming).expect("a card is up");
            super::card_ui::draw(frame, frame.area(), &view);
        })
        .expect("draw");
    let shown: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(shown.contains("Enter keep the name"), "{shown}");
}
