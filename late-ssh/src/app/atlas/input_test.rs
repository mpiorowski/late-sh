//! The helm as a player drives it: keys in, and what is on the page after.

use chrono::NaiveDate;
use ratatui::{Terminal, backend::TestBackend};

use super::card_ui::Plate;
use super::expedition::{Loadout, ShipPoints};
use super::input::{Reply, handle_escape, handle_event, hints};
use super::state::{Ask, CardFind, FindName, Helm};
use super::ui::{Draft, Gauge, Hint, draw_keys};
use super::world::{
    Coord, HEIGHT, HOME, HiddenSlot, SUGGESTED_NAME_MAX, Site, SiteSlot, WIDTH, World, WorldSeed,
};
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
    /// The name on the card that is up, which card, and of how many.
    card: Option<(Name, usize, usize)>,
}

#[derive(Debug, PartialEq)]
enum Name {
    Kept(String),
    Unnamed,
    Typed(String),
    Sent(String),
}

fn hand(helm: &Helm) -> Hand {
    Hand {
        cursor: helm.cursor(),
        draft: helm.draft(),
        focus: helm.focus(),
        card: helm.card(&[]).map(|card| {
            let name = match card.plate {
                Plate::Named(name) => Name::Kept(name.to_string()),
                Plate::Unnamed => Name::Unnamed,
                Plate::Naming { input, .. } => Name::Typed(input.lines().join(" ")),
                Plate::Sent(name) => Name::Sent(name.to_string()),
            };
            (name, card.place.number, card.place.total)
        }),
    }
}

fn helm() -> Helm {
    Helm::new(ShipPoints::new(8).expect("a ship"))
}

fn press(helm: &mut Helm, event: ParsedInput) -> Reply {
    handle_event(helm, None, &event)
}

/// The slot of the player's own find.
const SLOT: SiteSlot = SiteSlot::Hidden(HiddenSlot::Two);

fn find(name: FindName) -> CardFind {
    let world = World::new(WorldSeed(7));
    let (at, site): (Coord, Site) = Coord::all()
        .find_map(|at| Some((at, world.sector(at).site(SiteSlot::Main)?)))
        .expect("a site");
    CardFind {
        at,
        site,
        finder: Some("mira".to_string()),
        found_on: NaiveDate::from_ymd_opt(2026, 5, 3).unwrap(),
        name,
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
        ('f', Ask::ShowFinds { at }),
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
    let find = find(FindName::Yours(SLOT));
    let keep = |name: &str| {
        Reply::Ask(Ask::KeepName {
            at: find.at,
            slot: SLOT,
            name: name.to_string(),
        })
    };
    let mut helm = helm();
    helm.show_finds(find.clone(), Vec::new());
    // Enter, and the answer is no, which leaves what was typed.
    let enter = |helm: &mut Helm| {
        let sent = press(helm, ENTER);
        helm.name_refused();
        sent
    };
    let suggested = keep(&find.site.suggested_name());
    assert_eq!(enter(&mut helm), suggested);
    // Spaces are not a name.
    press(&mut helm, Char(' '));
    assert_eq!(enter(&mut helm), suggested);

    // The page's own keys are letters here, and Tab goes nowhere.
    for ch in "q7 hub".chars() {
        assert_eq!(press(&mut helm, Char(ch)), Reply::Taken);
    }
    assert_eq!(press(&mut helm, TAB), Reply::Taken);
    assert_eq!(enter(&mut helm), keep("q7 hub"));

    // Typed or pasted, a name stops at the limit.
    press(&mut helm, ParsedInput::Paste(vec![b'x'; 60]));
    press(&mut helm, Char('y'));
    let cut = format!("q7 hub{}", "x".repeat(SUGGESTED_NAME_MAX - 7));
    assert_eq!(enter(&mut helm), keep(&cut));

    // The limit is columns: a wide character takes two. One that takes none
    // is not typed at all.
    press(&mut helm, Byte(0x15));
    press(&mut helm, Char('\u{202e}'));
    for _ in 0..SUGGESTED_NAME_MAX {
        press(&mut helm, Char('灯'));
    }
    let lamps = "灯".repeat(SUGGESTED_NAME_MAX / 2);
    assert_eq!(enter(&mut helm), keep(&lamps));
}

/// Three finds in one sector: named, the player's own, somebody else's. The
/// cards turn round the ends, a half typed name stays on its card, and a
/// name on its way is asked for once.
#[test]
fn the_cards_of_a_sector_turn_and_send_a_name_once() {
    let mut helm = helm();
    let yours = find(FindName::Yours(SLOT));
    helm.show_finds(
        find(FindName::Named("Lamplight".to_string())),
        vec![yours.clone(), find(FindName::Unnamed)],
    );
    let card = |helm: &Helm| hand(helm).card.expect("a card is up");
    assert_eq!(card(&helm), (Name::Kept("Lamplight".to_string()), 1, 3));
    press(&mut helm, LEFT);
    assert_eq!(card(&helm), (Name::Unnamed, 3, 3));
    press(&mut helm, BackTab);
    for ch in "Wick".chars() {
        press(&mut helm, Char(ch));
    }
    press(&mut helm, TAB);
    press(&mut helm, BackTab);
    assert_eq!(card(&helm), (Name::Typed("Wick".to_string()), 2, 3));

    let sent = Reply::Ask(Ask::KeepName {
        at: yours.at,
        slot: SLOT,
        name: "Wick".to_string(),
    });
    assert_eq!(press(&mut helm, ENTER), sent);
    for event in [ENTER, Char('s'), TAB] {
        assert_eq!(press(&mut helm, event), Reply::Taken);
    }
    assert_eq!(card(&helm), (Name::Sent("Wick".to_string()), 2, 3));

    // Refused, it can be sent again; kept, it is the card's name.
    helm.name_refused();
    assert_eq!(press(&mut helm, ENTER), sent);
    helm.name_kept(yours.at, SLOT, "Wick".to_string());
    assert_eq!(card(&helm), (Name::Kept("Wick".to_string()), 2, 3));
}

#[test]
fn esc_puts_away_what_is_up_before_it_leaves_the_page() {
    let mut helm = helm();
    let map = hand(&helm);
    for name in [
        FindName::Yours(SLOT),
        FindName::Unnamed,
        FindName::Named("Lamplight".to_string()),
    ] {
        helm.show_finds(find(name), Vec::new());
        assert_eq!(handle_escape(&mut helm), Reply::Taken);
        assert_eq!(hand(&helm), map);
    }

    press(&mut helm, TAB);
    assert_eq!(handle_escape(&mut helm), Reply::Taken);
    assert_eq!(hand(&helm), map);

    assert_eq!(handle_escape(&mut helm), Reply::Ask(Ask::Leave));
}

/// An 80 column terminal leaves the page 78 columns and a wide one shows
/// every key; the way to launch, to a result and out is on all of them.
#[test]
fn the_hints_that_matter_most_stay_on_a_narrow_row() {
    let row = |width: u16, hints: &[Hint]| {
        let mut terminal = Terminal::new(TestBackend::new(width, 1)).expect("terminal");
        terminal
            .draw(|frame| draw_keys(frame, frame.area(), 0, hints))
            .expect("draw");
        let cells = terminal.backend().buffer().content().iter();
        let row: String = cells.map(|cell| cell.symbol()).collect();
        row.trim_end().to_string()
    };
    let mut helm = helm();
    let map = hints(&helm);
    assert_eq!(
        row(78, &map),
        " Tab pack · Enter launch · o report · f finds · b build · s give · Esc leave"
    );
    assert_eq!(
        row(120, &map),
        " arrows move · Tab pack · Enter launch · o report · f finds · b build · s give · u upgrade · Esc leave"
    );
    assert_eq!(row(40, &map), " Enter launch · o report · Esc leave");

    // The fullest card, on the card's own width.
    let yours = find(FindName::Yours(SLOT));
    helm.show_finds(yours.clone(), vec![yours]);
    assert_eq!(
        row(38, &hints(&helm)),
        " Enter keep it · Tab next · Esc later"
    );
}
