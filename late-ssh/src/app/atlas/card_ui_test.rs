//! The card as a person sees it, on the 80 by 24 terminal it must fit.

use chrono::NaiveDate;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

use super::card_ui::{self, CardView, Place, Plate};
use super::picture;
use super::ui::{Hint, Stays};
use super::world::{Coord, SiteSlot, World, WorldSeed};
use crate::app::common::composer::new_themed_textarea;

const KEYS: [Hint; 1] = [Hint {
    key: "Enter",
    words: "keep it",
    stays: Stays::Always,
}];

fn rows(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

#[test]
fn the_card_shows_the_find_and_takes_its_name() {
    let world = World::new(WorldSeed(7));
    let (sector, site) = Coord::all()
        .find_map(|at| Some((at, world.sector(at).site(SiteSlot::Main)?)))
        .expect("a world has a site");
    let picture = picture::draw(site.kind, site.seed);
    let name = &site.suggested_name();
    let card = |plate| {
        let view = CardView {
            picture: &picture,
            site,
            at: sector,
            plate,
            finder: Some("mira"),
            found_on: NaiveDate::from_ymd_opt(2026, 5, 3).unwrap(),
            place: Place {
                number: 2,
                total: 3,
            },
            keys: &KEYS,
        };
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("terminal");
        terminal
            .draw(|frame| card_ui::draw(frame, frame.area(), &view))
            .expect("draw");
        rows(terminal.backend().buffer()).join("\n")
    };

    // The longest there is room for: the 999th atlas, a far sector.
    let address = "https://late.sh/atlas/999/41-12-0";
    let named = card(Plate::Named {
        name,
        address: address.to_string(),
    });
    for line in picture.plain().lines() {
        assert!(named.contains(line), "the picture lost a row:\n{named}");
    }
    for part in [
        name,
        site.kind.label(),
        site.kind.rarity().label(),
        "signal",
        "found by mira",
        "3 May 2026",
        &format!("{},{}", sector.x(), sector.y()),
        "Enter keep it",
        "2 of 3",
        address,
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
    let unnamed = card(Plate::Unnamed);
    assert!(unnamed.contains("Not named yet"));
    assert!(!unnamed.contains("https://"), "{unnamed}");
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
