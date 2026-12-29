use ratatui::layout::Rect;

use crate::app::door::hub::state::{HubGame, RailEntry};
use crate::app::door::hub::ui::{sidebar_hit_test, watch_pane_area};

/// The full-height sidebar: group headers and blanks are dead cells, game
/// rows map to their index in the roster, and everything right of the
/// sidebar falls through to other handlers.
#[test]
fn clicks_select_games_and_ignore_chrome() {
    // 80x33 body: breathing row at y=0, the cards fit without scrolling and
    // the live section sits under them.
    let body = Rect::new(0, 0, 80, 33);
    // The ` hop hint leads the nav (y=1) and is not selectable, nor is the
    // blank under it (y=2). Then "the house" header (y=3), Lateania (y=4),
    // Realm (y=5), Atlas (y=6), blank (y=7), "roguelikes" header (y=8),
    // DCSS (y=9), NetHack (y=10), Brogue (y=11), blank (y=12), "remakes"
    // header (y=13), A Dark Room (y=14), Zork Trilogy (y=15), BashQuest
    // (y=16), blank (y=17), "servers" header (y=18), Minecraft (y=19),
    // Vintage Story (y=20), blank (y=21), "doors" header (y=22), Green
    // Dragon (y=23).
    let at = |y: u16| sidebar_hit_test(body, HubGame::roster(false, true), 0, 0, None, 5, y);
    assert_eq!(at(1), None);
    assert_eq!(at(2), None);
    assert_eq!(at(3), None);
    assert_eq!(at(4), Some(RailEntry::Card(0)));
    assert_eq!(at(5), Some(RailEntry::Card(1)));
    assert_eq!(at(6), Some(RailEntry::Card(2)));
    assert_eq!(at(7), None);
    assert_eq!(at(8), None);
    assert_eq!(at(9), Some(RailEntry::Card(3)));
    assert_eq!(at(11), Some(RailEntry::Card(5)));
    assert_eq!(at(13), None);
    assert_eq!(at(14), Some(RailEntry::Card(6)));
    assert_eq!(at(15), Some(RailEntry::Card(7)));
    assert_eq!(at(16), Some(RailEntry::Card(8)));
    assert_eq!(at(17), None);
    assert_eq!(at(18), None);
    assert_eq!(at(19), Some(RailEntry::Card(9)));
    assert_eq!(at(20), Some(RailEntry::Card(10)));
    assert_eq!(at(21), None);
    assert_eq!(at(22), None);
    assert_eq!(at(23), Some(RailEntry::Card(11)));
    // Last games: Rebels at y=26, CodeKeep at y=27.
    assert_eq!(at(26), Some(RailEntry::Card(14)));
    assert_eq!(at(27), Some(RailEntry::Card(15)));
    // The rule column and the landing pane are not selectable.
    assert_eq!(
        sidebar_hit_test(body, HubGame::roster(false, true), 0, 0, None, 18, 4),
        None
    );
    assert_eq!(
        sidebar_hit_test(body, HubGame::roster(false, true), 0, 0, None, 40, 4),
        None
    );
    // A viewport under the hub's own too-small guard never hit-tests.
    assert_eq!(
        sidebar_hit_test(
            Rect::new(0, 0, 50, 24),
            HubGame::roster(false, true),
            0,
            0,
            None,
            5,
            2
        ),
        None
    );
}

/// A short viewport scrolls the sidebar to keep the selection visible, and
/// the hit test follows the same window.
#[test]
fn hit_test_follows_the_scroll_window() {
    // Height 10: 8 sidebar rows visible of 27, selection on the last game
    // slides the window to the bottom of the list.
    let body = Rect::new(0, 0, 80, 10);
    // Window starts at row 19 (Vintage Story), so y=2 (the blank above
    // "doors") is dead and y=4 lands on Green Dragon...
    assert_eq!(
        sidebar_hit_test(body, HubGame::roster(false, true), 15, 0, None, 5, 2),
        None
    );
    assert_eq!(
        sidebar_hit_test(body, HubGame::roster(false, true), 15, 0, None, 5, 4),
        Some(RailEntry::Card(11))
    );
    // ...and the selected CodeKeep row is visible at the window's bottom.
    assert_eq!(
        sidebar_hit_test(body, HubGame::roster(false, true), 15, 0, None, 5, 8),
        Some(RailEntry::Card(15))
    );
}

/// A runner's sidebar opens the house with Night City: its row sits under
/// the header, and every game below it moves down one row and one index.
#[test]
fn runner_sidebar_puts_night_city_first_in_the_house() {
    let body = Rect::new(0, 0, 80, 30);
    let runner = HubGame::roster(true, true);
    // "the house" header (y=3), Night City (y=4), Lateania (y=5), Realm
    // (y=6), Atlas (y=7), blank (y=8), "roguelikes" (y=9), DCSS (y=10).
    assert_eq!(sidebar_hit_test(body, runner, 0, 0, None, 5, 3), None);
    assert_eq!(
        sidebar_hit_test(body, runner, 0, 0, None, 5, 4),
        Some(RailEntry::Card(0))
    );
    assert_eq!(runner[0], HubGame::NightCity);
    assert_eq!(
        sidebar_hit_test(body, runner, 0, 0, None, 5, 5),
        Some(RailEntry::Card(1))
    );
    assert_eq!(
        sidebar_hit_test(body, runner, 0, 0, None, 5, 6),
        Some(RailEntry::Card(2))
    );
    assert_eq!(
        sidebar_hit_test(body, runner, 0, 0, None, 5, 7),
        Some(RailEntry::Card(3))
    );
    assert_eq!(sidebar_hit_test(body, runner, 0, 0, None, 5, 8), None);
    assert_eq!(
        sidebar_hit_test(body, runner, 0, 0, None, 5, 10),
        Some(RailEntry::Card(4))
    );
    assert_eq!(runner[4], HubGame::Dcss);
}

/// The live section sits straight under the cards: a gap, the rule and the
/// header are dead cells, and each live game answers on both of its rows.
#[test]
fn clicks_select_live_games_under_the_cards() {
    let body = Rect::new(0, 0, 80, 36);
    let public = HubGame::roster(false, true);
    // The cards end with CodeKeep at y=27. Then the gap (y=28), the rule
    // (y=29), the header (y=30), the first game's name (y=31) and status
    // (y=32), the second game's (y=33, y=34).
    assert_eq!(
        sidebar_hit_test(body, public, 0, 2, None, 5, 27),
        Some(RailEntry::Card(15))
    );
    for dead in [28, 29, 30] {
        assert_eq!(sidebar_hit_test(body, public, 0, 2, None, 5, dead), None);
    }
    assert_eq!(
        sidebar_hit_test(body, public, 0, 2, None, 5, 31),
        Some(RailEntry::Live(0))
    );
    assert_eq!(
        sidebar_hit_test(body, public, 0, 2, None, 5, 32),
        Some(RailEntry::Live(0))
    );
    assert_eq!(
        sidebar_hit_test(body, public, 0, 2, Some(1), 5, 34),
        Some(RailEntry::Live(1))
    );
    // With nobody playing the section is its header and one dead line.
    for dead in [28, 29, 30, 31] {
        assert_eq!(sidebar_hit_test(body, public, 0, 0, None, 5, dead), None);
    }
}

/// On a rail too short for both, the live section is pinned to the bottom
/// and the cards scroll in what is left above it.
#[test]
fn a_short_rail_pins_the_live_section_under_scrolling_cards() {
    // Height 16: a 14-row rail. One live game takes five rows (gap, rule,
    // header, name, status), leaving nine for the 27 card rows.
    let body = Rect::new(0, 0, 80, 16);
    let public = HubGame::roster(false, true);
    // The cards window starts at the top with the first card selected:
    // Lateania at y=4, and the ninth card row (DCSS, y=9) is the last;
    // the gap, the rule and the header follow it.
    assert_eq!(
        sidebar_hit_test(body, public, 0, 1, None, 5, 4),
        Some(RailEntry::Card(0))
    );
    assert_eq!(
        sidebar_hit_test(body, public, 0, 1, None, 5, 9),
        Some(RailEntry::Card(3))
    );
    for dead in [10, 11, 12] {
        assert_eq!(sidebar_hit_test(body, public, 0, 1, None, 5, dead), None);
    }
    // The live game's two rows sit at the very bottom of the rail.
    assert_eq!(
        sidebar_hit_test(body, public, 0, 1, None, 5, 13),
        Some(RailEntry::Live(0))
    );
    assert_eq!(
        sidebar_hit_test(body, public, 0, 1, None, 5, 14),
        Some(RailEntry::Live(0))
    );
}

/// More live games than half the rail holds: a window that keeps the watched
/// one in view, and the count of the rest is not a click target.
#[test]
fn a_crowded_live_section_follows_the_watched_game() {
    // Height 22: a 20-row rail gives the section ten rows: gap, rule and
    // header, then three games on two rows each and the "more" line.
    let body = Rect::new(0, 0, 80, 22);
    let public = HubGame::roster(false, true);
    // Nothing watched: the first three of nine. The section fills the last
    // ten rail rows, y=11..=20; names at y=14, 16, 18, "more" at y=20.
    assert_eq!(
        sidebar_hit_test(body, public, 0, 9, None, 5, 14),
        Some(RailEntry::Live(0))
    );
    assert_eq!(
        sidebar_hit_test(body, public, 0, 9, None, 5, 18),
        Some(RailEntry::Live(2))
    );
    assert_eq!(sidebar_hit_test(body, public, 0, 9, None, 5, 20), None);
    // Watching the eighth: the window slides so it is the last one shown.
    assert_eq!(
        sidebar_hit_test(body, public, 0, 9, Some(7), 5, 18),
        Some(RailEntry::Live(7))
    );
    assert_eq!(
        sidebar_hit_test(body, public, 0, 9, Some(7), 5, 14),
        Some(RailEntry::Live(5))
    );
}

/// The watch draws beside the rail, from the row under the frame's top
/// border down to the footer.
#[test]
fn the_watch_pane_is_the_landings_place_plus_its_breathing_row() {
    assert_eq!(
        watch_pane_area(Rect::new(1, 1, 150, 40)),
        Some(Rect::new(20, 1, 131, 39))
    );
    assert_eq!(watch_pane_area(Rect::new(1, 1, 50, 40)), None);
}
