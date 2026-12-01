use super::{
    FRAME_TABS, app_frame_bottom_titles, app_frame_sponsor_title, chat_title_hint,
    dashboard_home_selected, line_width, sponsor_line, tab_is_lit,
};
use crate::app::common::primitives::Screen;
use uuid::Uuid;

fn line_text(line: &ratatui::text::Line<'_>) -> String {
    line.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn toast_banners_use_cell_width_and_are_centered() {
    use super::{DIRECT_DRAIN_TOAST_MESSAGE, DRAIN_TOAST_MESSAGE, draw_toast_banner};
    use crate::app::common::primitives::{Banner, BannerKind};
    use ratatui::{Terminal, backend::TestBackend, layout::Rect, text::Line};

    for (message, width) in [
        ("Saved", 90),
        ("Saved ☕", 90),
        ("こんにちは、世界！", 90),
        (DRAIN_TOAST_MESSAGE, 90),
        (DIRECT_DRAIN_TOAST_MESSAGE, 36),
    ] {
        let mut terminal = Terminal::new(TestBackend::new(100, 20)).expect("terminal");
        let area = Rect::new(5, 2, width, 12);
        let banner = Banner {
            message: message.to_string(),
            kind: BannerKind::Info,
            created_at: std::time::Instant::now(),
        };
        terminal
            .draw(|frame| draw_toast_banner(frame, area, &banner))
            .expect("draw toast");
        let buffer = terminal.backend().buffer();
        let left = (area.x..area.right())
            .find(|&x| buffer[(x, area.y)].symbol() == "┌")
            .expect("left border");
        let right = (area.x..area.right())
            .find(|&x| buffer[(x, area.y)].symbol() == "┐")
            .expect("right border");
        let expected_width = (Line::raw(message).width() + 7).clamp(20, usize::from(width));
        assert_eq!(usize::from(right - left + 1), expected_width, "{message:?}");
        let left_margin = left - area.x;
        let right_margin = area.right() - right - 1;
        assert!(
            left_margin.abs_diff(right_margin) <= 1,
            "toast must leave equal margins: {message:?}, {left_margin} vs {right_margin}"
        );
    }
}

#[test]
fn dashboard_home_selected_for_lounge_room_without_synthetic_entry() {
    let lounge = Uuid::from_u128(1);
    assert!(dashboard_home_selected(Some(lounge), Some(lounge), false));
}

#[test]
fn dashboard_home_selected_rejects_synthetic_and_non_lounge_rooms() {
    let lounge = Uuid::from_u128(1);
    let topic = Uuid::from_u128(2);
    assert!(!dashboard_home_selected(Some(lounge), Some(lounge), true));
    assert!(!dashboard_home_selected(Some(lounge), Some(topic), false));
    assert!(!dashboard_home_selected(None, Some(topic), false));
}

/// The sponsor line has one flexible part: its thanks. The link itself is
/// all or nothing.
#[test]
fn sponsor_title_drops_its_thanks_before_its_link() {
    let full_width = line_width(&sponsor_line(true));
    let link_width = line_width(&sponsor_line(false));

    let full = app_frame_sponsor_title(full_width).expect("full sponsor should fit");
    assert_eq!(
        line_text(&full),
        " thanks for hanging out ☕ https://late.sh/thanks "
    );

    // The link keeps the blank cell on both sides: the title is drawn over
    // the bottom border, so a URL flush against `─` gets the glyph linkified
    // along with it.
    let link_only = app_frame_sponsor_title(full_width - 1).expect("the link should fit");
    assert_eq!(line_text(&link_only), " https://late.sh/thanks ");

    assert!(app_frame_sponsor_title(link_width - 1).is_none());
}

/// The sponsor's link is set aside before the bar gets any room: however many
/// segments are switched on, the bar is the one that drops them.
#[test]
fn sponsor_link_keeps_its_place_however_full_the_status_bar_is() {
    use crate::app::statusline::data::StatusData;
    use late_core::models::statusline::{StatusComponentSetting, default_statusline_components};
    use ratatui::layout::Rect;

    let everything_on: Vec<StatusComponentSetting> = default_statusline_components()
        .into_iter()
        .map(|setting| StatusComponentSetting {
            enabled: true,
            auto_hide: false,
            ..setting
        })
        .collect();
    let data = StatusData {
        clock_24: "14:32",
        clock_ampm: "2:32 pm",
        station_name: "chillsynth",
        ..StatusData::default()
    };
    let area = Rect::new(0, 0, 120, 40);

    let (bar, sponsor) = app_frame_bottom_titles(&everything_on, &data, area);

    let sponsor = sponsor.expect("the sponsor link survives a full bar");
    assert!(line_text(&sponsor).contains("https://late.sh/thanks"));
    let bar = bar.expect("the bar keeps what fits beside the sponsor");
    assert!(
        line_width(&bar.line) + line_width(&sponsor) <= usize::from(area.width - 2),
        "the two titles share the row without overlapping"
    );
    assert!(line_text(&bar.line).contains("Settings"));
}

/// With room to spare the sponsor line carries its thanks too.
#[test]
fn sponsor_line_adds_its_thanks_when_the_status_bar_leaves_room() {
    use crate::app::statusline::data::StatusData;
    use late_core::models::statusline::default_statusline_components;
    use ratatui::layout::Rect;

    let (bar, sponsor) = app_frame_bottom_titles(
        &default_statusline_components(),
        &StatusData::default(),
        Rect::new(0, 0, 200, 40),
    );

    assert!(bar.is_some());
    assert_eq!(
        line_text(&sponsor.expect("sponsor")),
        " thanks for hanging out ☕ https://late.sh/thanks "
    );
}

/// No segment is special: on a terminal too narrow for the Keyhints beside
/// the sponsor's link, the hints are dropped like anything else and the
/// narrower segments after them still paint.
#[test]
fn keyhints_too_wide_for_the_row_are_dropped_like_any_other_segment() {
    use crate::app::statusline::data::StatusData;
    use late_core::models::statusline::default_statusline_components;
    use ratatui::layout::Rect;

    let (bar, sponsor) = app_frame_bottom_titles(
        &default_statusline_components(),
        &StatusData::default(),
        Rect::new(0, 0, 80, 24),
    );

    assert_eq!(
        line_text(&sponsor.expect("sponsor link")),
        " https://late.sh/thanks "
    );
    let bar = line_text(&bar.expect("the narrower segments still fit").line);
    assert!(!bar.contains("Settings"), "{bar:?}");
    assert!(bar.contains("unread 0"), "{bar:?}");
}

/// The lit tab is the page a screen belongs to, the one Tab steps back to:
/// a screen off the cycle lights exactly that tab.
#[test]
fn the_lit_tab_is_the_page_the_screen_belongs_to() {
    let lit = |screen: Screen| -> Vec<Screen> {
        FRAME_TABS
            .iter()
            .map(|(tab, _)| *tab)
            .filter(|tab| tab_is_lit(*tab, screen))
            .collect()
    };
    for (screen, tab) in [
        (Screen::Games, Screen::Games),
        (Screen::Nethack, Screen::Games),
        (Screen::Darkroom, Screen::Games),
        (Screen::Realm, Screen::Games),
        (Screen::DailyMatch, Screen::Dashboard),
        (Screen::HouseTable, Screen::Dashboard),
        (Screen::Scratchpad, Screen::Dashboard),
        (Screen::Nightcap, Screen::Clubhouse),
        (Screen::City, Screen::Clubhouse),
    ] {
        assert_eq!(lit(screen), vec![tab], "{screen:?}");
    }
}

/// The frame title's word for a game's shut chat: dim with nothing new,
/// bright with the count once somebody has talked, nothing while there is no
/// chat to open.
#[test]
fn the_chat_title_hint_counts_what_was_said_while_the_chat_was_shut() {
    use crate::app::common::theme;
    let text = |unread: Option<i64>| {
        chat_title_hint(unread).map(|span| (span.content.to_string(), span.style.fg))
    };

    assert_eq!(
        text(Some(0)),
        Some(("\u{b7} F4 chat ".to_string(), Some(theme::TEXT_DIM())))
    );
    assert_eq!(
        text(Some(3)),
        Some(("\u{b7} F4 chat (3 new) ".to_string(), Some(theme::AMBER())))
    );
    assert_eq!(text(None), None);
}

#[tokio::test]
async fn the_frame_title_offers_the_hop_only_where_backtick_answers() {
    use crate::test_helpers::{make_app, new_test_db, render_plain};
    use late_core::{
        models::leaderboard::{ArcadeGame, DailyPuzzle},
        test_utils::create_test_user,
    };

    const HINT: &str = "` hop in & out";
    let test_db = new_test_db().await;
    let user = create_test_user(&test_db.db, "hop-title-it").await;
    let mut app = make_app(test_db.db.clone(), user.id, "hop-title-token");
    app.resize(120, 30).expect("resize test terminal");

    // The Arcade's own page does nothing on backtick, so it says nothing.
    app.set_screen(Screen::Arcade);
    app.game_selection = ArcadeGame::Puzzle(DailyPuzzle::LeWord);
    assert!(!render_plain(&mut app).contains(HINT));

    // An open daily is a stop on the cycle, and the title says so after its name.
    app.is_playing_game = true;
    let playing = render_plain(&mut app);
    assert!(
        playing.contains(&format!("The Arcade · Le Word · {HINT}")),
        "{playing}"
    );

    // Home is the cycle's base.
    app.is_playing_game = false;
    app.set_screen(Screen::Dashboard);
    assert!(render_plain(&mut app).contains(HINT));

    // Another main page does nothing on backtick either.
    app.set_screen(Screen::Leaderboard);
    assert!(!render_plain(&mut app).contains(HINT));
}
